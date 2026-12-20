//! `InertiaTypesServiceProvider` and the `inertia:types` console command.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::atomic::{AtomicU64, Ordering};

use laravel::config::{Config, Env};
use laravel::console::{Console, clap};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::config::InertiaTypesConfig;
use crate::emitter::TypeScriptGenerator;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Service provider that registers [`InertiaTypesConfig`] and the `inertia:types` console command.
///
/// ```no_run
/// use laravel::Application;
/// use laravel_inertia_types::{InertiaTypesConfig, InertiaTypesServiceProvider, LargeInt};
///
/// let app = Application::configure()
///     .with_providers(|providers| {
///         providers.add(InertiaTypesServiceProvider);
///     })
///     .with_config(|config, _| {
///         config
///             .section_mut::<InertiaTypesConfig>()
///             .output_file("resources/js/types/inertia.d.ts")
///             .large_int(LargeInt::Number);
///     })
///     .create();
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct InertiaTypesServiceProvider;

impl ServiceProvider for InertiaTypesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.set(InertiaTypesConfig::from_env(env));
    }

    fn register(&self, app: &mut Registrar) {
        app.commands().add::<InertiaTypesCommand>();
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        auto_generate_if_local_serve(app.config(), std::env::args_os().skip(1))
    }
}

/// Generate TypeScript definitions for Inertia pages, shared props, flash data, models, and enums.
#[derive(Debug, clap::Parser)]
#[command(
    name = "inertia:types",
    about = "Generate TypeScript definitions for Inertia pages, shared props, flash data, models, and enums"
)]
pub struct InertiaTypesCommand {
    /// Override the configured output `.d.ts` file path.
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,

    /// Verify that the file on disk matches generated output without writing (exits non-zero on diff).
    #[arg(long)]
    pub check: bool,

    /// Skip running the configured formatter command.
    #[arg(long)]
    pub no_format: bool,

    /// Skip creating or amending a `.gitignore` next to the generated `.d.ts` file.
    #[arg(long)]
    pub no_gitignore: bool,
}

#[laravel::console::command]
impl InertiaTypesCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
        let app_config = laravel::config();
        let config = app_config.section::<InertiaTypesConfig>().clone();
        let output_path = resolve_output_path(&app_config, self.output);
        let generated = TypeScriptGenerator::from_registry(&config)
            .emit()
            .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let formatter = if self.no_format {
            None
        } else {
            config.formatter.as_deref()
        };

        let outcome = sync_types_file(&output_path, &generated, formatter, self.check)?;

        if !self.check && config.gitignore && !self.no_gitignore {
            let _ = ensure_gitignore(&output_path)?;
        }

        match outcome {
            SyncOutcome::Written => {
                console.info(format!(
                    "Generated TypeScript definitions at {}",
                    output_path.display()
                ));
                Ok(0)
            }
            SyncOutcome::Unchanged => {
                console.info(format!(
                    "TypeScript definitions are up to date at {}",
                    output_path.display()
                ));
                Ok(0)
            }
            SyncOutcome::OutOfDate { diff } => {
                console.error(format!(
                    "TypeScript definitions are out of date at {}:\n{diff}",
                    output_path.display()
                ));
                Ok(1)
            }
        }
    }
}

/// Result of syncing generated TypeScript output against disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncOutcome {
    /// The file was created or updated on disk.
    Written,
    /// The existing file on disk already matched byte-for-byte (not rewritten).
    Unchanged,
    /// In `--check` mode, the file was missing or differed from the generated output.
    OutOfDate {
        /// Human-readable summary/diff between disk and generated output.
        diff: String,
    },
}

/// Format (if configured), compare against `output_path`, and write only when changed (or report
/// diff in `check` mode without modifying disk).
///
/// # Errors
///
/// Fails if reading/writing the file fails or if the configured formatter exits unsuccessfully.
pub fn sync_types_file(
    output_path: &Path,
    raw_contents: &str,
    formatter: Option<&[String]>,
    check: bool,
) -> laravel::Result<SyncOutcome> {
    let final_contents = match formatter {
        Some(cmd) if !cmd.is_empty() => format_contents(cmd, raw_contents, output_path)?,
        _ => raw_contents.to_owned(),
    };

    let existing = match fs::read_to_string(output_path) {
        Ok(content) => Some(content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Err(laravel::Error::msg(format!(
                "failed to read `{}`: {err}",
                output_path.display()
            )));
        }
    };

    if existing.as_deref() == Some(final_contents.as_str()) {
        return Ok(SyncOutcome::Unchanged);
    }

    if check {
        let diff = match existing {
            None => format!("file `{}` does not exist", output_path.display()),
            Some(on_disk) => build_diff(&on_disk, &final_contents),
        };
        return Ok(SyncOutcome::OutOfDate { diff });
    }

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            laravel::Error::msg(format!(
                "failed to create parent directory `{}`: {err}",
                parent.display()
            ))
        })?;
    }

    fs::write(output_path, &final_contents).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to write `{}`: {err}",
            output_path.display()
        ))
    })?;

    Ok(SyncOutcome::Written)
}

/// Ensure a `.gitignore` file in `output_path`'s directory ignores `output_path`'s file name.
///
/// Creates `.gitignore` if it does not exist, or appends the entry if not already present.
/// Returns `Ok(true)` if `.gitignore` was created or updated, or `Ok(false)` if the entry was
/// already present (leaving the file untouched on disk).
///
/// # Errors
///
/// Fails if creating the parent directory or reading/writing `.gitignore` fails.
pub fn ensure_gitignore(output_path: &Path) -> laravel::Result<bool> {
    let Some(file_name) = output_path.file_name().and_then(OsStr::to_str) else {
        return Ok(false);
    };

    let gitignore_path = match output_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(".gitignore"),
        _ => PathBuf::from(".gitignore"),
    };

    let existing = match fs::read_to_string(&gitignore_path) {
        Ok(content) => Some(content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Err(laravel::Error::msg(format!(
                "failed to read `{}`: {err}",
                gitignore_path.display()
            )));
        }
    };

    let updated = match existing {
        None => format!("{file_name}\n"),
        Some(content) => {
            if gitignore_has_entry(&content, file_name) {
                return Ok(false);
            }
            let newline = if content.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            let mut next = content;
            if !next.is_empty() && !next.ends_with('\n') {
                next.push_str(newline);
            }
            next.push_str(file_name);
            next.push_str(newline);
            next
        }
    };

    if let Some(parent) = gitignore_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            laravel::Error::msg(format!(
                "failed to create parent directory `{}`: {err}",
                parent.display()
            ))
        })?;
    }

    fs::write(&gitignore_path, updated).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to write `{}`: {err}",
            gitignore_path.display()
        ))
    })?;

    Ok(true)
}

fn gitignore_has_entry(contents: &str, file_name: &str) -> bool {
    contents.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return false;
        }
        let normalized = trimmed
            .strip_prefix("./")
            .or_else(|| trimmed.strip_prefix('/'))
            .unwrap_or(trimmed);
        normalized == file_name
    })
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn format_contents(command: &[String], raw: &str, target_path: &Path) -> laravel::Result<String> {
    let dir = target_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty() && p.exists())
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);

    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = dir.join(format!(
        ".laravel-inertia-types-{}-{seq}.d.ts",
        std::process::id()
    ));
    let _guard = TempFileGuard(tmp_path.clone());

    fs::write(&tmp_path, raw).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to write temporary file `{}` for formatter: {err}",
            tmp_path.display()
        ))
    })?;

    let (program, args) = (&command[0], &command[1..]);
    let output = ProcessCommand::new(program)
        .args(args)
        .arg(&tmp_path)
        .output()
        .map_err(|err| {
            laravel::Error::msg(format!("failed to run formatter `{program}`: {err}"))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(laravel::Error::msg(format!(
            "formatter `{}` exited with status {}:\n{}{}",
            command.join(" "),
            output.status,
            stdout,
            stderr,
        )));
    }

    fs::read_to_string(&tmp_path).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to read formatted output from `{}`: {err}",
            tmp_path.display()
        ))
    })
}

fn build_diff(on_disk: &str, expected: &str) -> String {
    let disk_lines: Vec<&str> = on_disk.lines().collect();
    let expected_lines: Vec<&str> = expected.lines().collect();
    let max_len = disk_lines.len().max(expected_lines.len());

    let mut out = String::new();
    let mut shown = 0usize;
    const MAX_DIFF_LINES: usize = 40;

    for idx in 0..max_len {
        let left = disk_lines.get(idx).copied();
        let right = expected_lines.get(idx).copied();
        if left != right {
            if shown >= MAX_DIFF_LINES {
                let _ = writeln!(out, "... (diff truncated)");
                break;
            }
            let line_no = idx + 1;
            if let Some(l) = left {
                let _ = writeln!(out, "- L{line_no}: {l}");
                shown += 1;
            }
            if let Some(r) = right {
                let _ = writeln!(out, "+ L{line_no}: {r}");
                shown += 1;
            }
        }
    }

    if out.is_empty() {
        out.push_str("trailing newline or whitespace differs\n");
    }
    out
}

fn resolve_output_path(config: &Config, output_override: Option<PathBuf>) -> PathBuf {
    let configured = output_override
        .unwrap_or_else(|| config.section::<InertiaTypesConfig>().output_file.clone());
    if configured.is_absolute()
        || config.app.base_path == Path::new(".")
        || config.app.base_path.as_os_str().is_empty()
    {
        configured
    } else {
        config.app.base_path.join(configured)
    }
}

/// Automatically emit TypeScript definitions when booting the dev server in `APP_ENV=local`
/// (e.g. `laravel dev`), without writing during other console commands or non-local environments.
pub(crate) fn auto_generate_if_local_serve<I, S>(config: &Config, args: I) -> laravel::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let types_config = config.section::<InertiaTypesConfig>();
    if !types_config.auto_generate || !config.app.env.is_local() || !is_serve_invocation(args) {
        return Ok(());
    }

    let output_path = resolve_output_path(config, None);
    let generated = TypeScriptGenerator::from_registry(types_config)
        .emit()
        .map_err(|err| laravel::Error::msg(err.to_string()))?;
    let _ = sync_types_file(
        &output_path,
        &generated,
        types_config.formatter.as_deref(),
        false,
    )?;
    if types_config.gitignore {
        let _ = ensure_gitignore(&output_path)?;
    }
    Ok(())
}

/// Returns `true` if `args` (excluding `argv[0]`) represents a `serve` invocation (either explicit
/// `serve` or no subcommand, matching `laravel-rust`'s `default_to_serve` behavior), and `false`
/// for explicit subcommands (`inertia:types`, `migrate`, `route:list`, etc.), `--help`/`--version`,
/// or `cargo test` runner flags.
#[must_use]
pub fn is_serve_invocation<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let Some(s) = arg.as_ref().to_str() else {
            return false;
        };
        if matches!(
            s,
            "-h" | "--help"
                | "-V"
                | "--version"
                | "--list"
                | "--nocapture"
                | "--show-output"
                | "--exact"
                | "--ignored"
                | "--include-ignored"
                | "--test-threads"
                | "--"
        ) || s.starts_with("--test-threads=")
            || s.starts_with("--format=")
        {
            return false;
        }
        // Global/serve flags that take a separate value argument
        if matches!(s, "--host" | "--port" | "--env") {
            let _ = iter.next();
            continue;
        }
        if s.starts_with('-') {
            continue;
        }
        return s == "serve";
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;

    #[test]
    fn detects_serve_vs_other_cli_invocations() {
        assert!(is_serve_invocation::<[&str; 0], &str>([]));
        assert!(is_serve_invocation(["serve"]));
        assert!(is_serve_invocation(["serve", "--port", "8000"]));
        assert!(is_serve_invocation(["--port", "8000"]));
        assert!(is_serve_invocation(["-v", "serve"]));
        assert!(is_serve_invocation(["--host", "0.0.0.0", "--port", "3000"]));

        assert!(!is_serve_invocation(["inertia:types"]));
        assert!(!is_serve_invocation(["inertia:types", "--check"]));
        assert!(!is_serve_invocation(["route:list"]));
        assert!(!is_serve_invocation(["migrate"]));
        assert!(!is_serve_invocation(["--help"]));
        assert!(!is_serve_invocation(["-h"]));
        assert!(!is_serve_invocation(["--version"]));
        assert!(!is_serve_invocation(["-V"]));
        assert!(!is_serve_invocation(["--nocapture"]));
        assert!(!is_serve_invocation(["--", "--nocapture"]));
    }

    #[test]
    fn auto_generate_only_writes_in_local_serve_when_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let out_file = dir.path().join("auto/inertia.d.ts");

        // 1. Production env -> does not write
        let prod_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "production"),
                ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        auto_generate_if_local_serve(prod_app.config(), ["serve"]).unwrap();
        assert!(!out_file.exists());

        // 2. Testing env -> does not write
        let test_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "testing"),
                ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        auto_generate_if_local_serve(test_app.config(), ["serve"]).unwrap();
        assert!(!out_file.exists());

        // 3. Local env, disabled via env var -> does not write
        let disabled_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
                ("INERTIA_TYPES_AUTO_GENERATE", "false"),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        assert!(
            !disabled_app
                .config()
                .section::<InertiaTypesConfig>()
                .auto_generate
        );
        auto_generate_if_local_serve(disabled_app.config(), ["serve"]).unwrap();
        assert!(!out_file.exists());

        // 4. Local env, running `inertia:types --check` -> does not write before check runs
        let local_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        assert!(
            local_app
                .config()
                .section::<InertiaTypesConfig>()
                .auto_generate
        );
        auto_generate_if_local_serve(local_app.config(), ["inertia:types", "--check"]).unwrap();
        assert!(!out_file.exists());

        // 5. Local env, running `serve` (e.g. `laravel dev`) -> writes file and `.gitignore`!
        auto_generate_if_local_serve(local_app.config(), ["serve"]).unwrap();
        assert!(out_file.exists());
        let written = fs::read_to_string(&out_file).unwrap();
        assert!(written.contains("auto-generated by laravel-inertia-types"));
        let gitignore = out_file.parent().unwrap().join(".gitignore");
        assert_eq!(fs::read_to_string(&gitignore).unwrap(), "inertia.d.ts\n");

        // 6. Local env with `INERTIA_TYPES_GITIGNORE=false` -> writes types, skips `.gitignore`
        let no_gi_file = dir.path().join("no_gi/inertia.d.ts");
        let no_gi_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT", no_gi_file.to_str().unwrap()),
                ("INERTIA_TYPES_GITIGNORE", "false"),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        assert!(!no_gi_app.config().section::<InertiaTypesConfig>().gitignore);
        auto_generate_if_local_serve(no_gi_app.config(), ["serve"]).unwrap();
        assert!(no_gi_file.exists());
        assert!(!no_gi_file.parent().unwrap().join(".gitignore").exists());
    }

    #[test]
    fn ensure_gitignore_creates_amends_and_deduplicates() {
        let dir = tempfile::tempdir().unwrap();
        let types_dir = dir.path().join("resources/js/types");
        let out_file = types_dir.join("inertia.d.ts");
        let gitignore_path = types_dir.join(".gitignore");

        // Creates `.gitignore` when missing
        assert!(ensure_gitignore(&out_file).unwrap());
        assert_eq!(
            fs::read_to_string(&gitignore_path).unwrap(),
            "inertia.d.ts\n"
        );

        // Idempotent when already present
        assert!(!ensure_gitignore(&out_file).unwrap());

        // Amends existing `.gitignore` without trailing newline
        fs::write(&gitignore_path, "# custom\nother.d.ts").unwrap();
        assert!(ensure_gitignore(&out_file).unwrap());
        assert_eq!(
            fs::read_to_string(&gitignore_path).unwrap(),
            "# custom\nother.d.ts\ninertia.d.ts\n"
        );

        // Recognizes leading `/` and `./` forms without duplicating
        fs::write(&gitignore_path, "/inertia.d.ts\n").unwrap();
        assert!(!ensure_gitignore(&out_file).unwrap());
        assert_eq!(
            fs::read_to_string(&gitignore_path).unwrap(),
            "/inertia.d.ts\n"
        );

        fs::write(&gitignore_path, "./inertia.d.ts\n").unwrap();
        assert!(!ensure_gitignore(&out_file).unwrap());
    }
}
