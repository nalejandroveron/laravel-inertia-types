//! `InertiaTypesServiceProvider`, `ApplicationExt`, and the `inertia:types` console command.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::Application;
use laravel::config::{Config, Env};
use laravel::console::{Console, clap};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::routing::RouteTable;

use crate::config::InertiaTypesConfig;
use crate::emitter::{GeneratedOutput, TypeScriptGenerator};
use crate::vite_env::collect_vite_env_keys;

/// Per-application state tracking whether [`ApplicationExt::with_auto_generated_types`] was called.
#[derive(Debug, Default)]
struct AutoGenerateWired(AtomicBool);

/// Service provider that registers [`InertiaTypesConfig`] and the `inertia:types` console command.
///
/// When `auto_generate` is enabled in `APP_ENV=local` (the default), call
/// [`ApplicationExt::with_auto_generated_types`] before `.run()` so local `serve` startups
/// regenerate all TypeScript files (including routes). Booting `serve` locally without calling it
/// returns a startup error unless `auto_generate` is disabled.
///
/// ```no_run
/// use std::process::ExitCode;
///
/// use laravel::Application;
/// use laravel_inertia_types::{
///     ApplicationExt, InertiaTypesConfig, InertiaTypesServiceProvider, LargeInt,
/// };
///
/// fn main() -> ExitCode {
///     Application::configure()
///         .with_providers(|providers| {
///             providers.add(InertiaTypesServiceProvider);
///         })
///         .with_config(|config, _| {
///             config
///                 .section_mut::<InertiaTypesConfig>()
///                 .output_dir("resources/js/types/generated")
///                 .large_int(LargeInt::Number);
///         })
///         .create()
///         .with_auto_generated_types()
///         .run()
/// }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct InertiaTypesServiceProvider;

impl ServiceProvider for InertiaTypesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.set(InertiaTypesConfig::from_env(env));
        config.set(AutoGenerateWired::default());
    }

    fn register(&self, app: &mut Registrar) {
        app.commands().add::<InertiaTypesCommand>();
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        validate_local_auto_generate_wired(app.config(), &args)
    }
}

/// Extension methods on [`laravel::Application`] for syncing generated TypeScript artifacts.
pub trait ApplicationExt {
    /// Synchronize generated TypeScript files (including routes) when running `serve` in
    /// `APP_ENV=local` (e.g. `laravel dev`), then return `self` for chaining into `.run()`.
    ///
    /// Required in `APP_ENV=local` whenever `auto_generate` is enabled (the default); booting
    /// `serve` locally without calling this method fails with a boot error unless
    /// `.auto_generate(false)` / `INERTIA_TYPES_AUTO_GENERATE=false` is set.
    #[must_use]
    fn with_auto_generated_types(self) -> Self;

    /// Generate and synchronize all TypeScript files for this application immediately.
    ///
    /// # Errors
    ///
    /// Fails if TypeScript emission or filesystem synchronization fails.
    fn sync_inertia_types(&self) -> laravel::Result<SyncOutcome>;
}

impl ApplicationExt for Application {
    fn with_auto_generated_types(self) -> Self {
        if let Some(wired) = self.config().get::<AutoGenerateWired>() {
            wired.0.store(true, Ordering::Release);
        }

        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        if should_auto_generate(self.config(), &args) {
            let output_dir = resolve_output_dir(self.config(), None);
            let types_config = self.config().section::<InertiaTypesConfig>().clone();
            match generate_output(self.config(), Some(self.routes())) {
                Ok(output) => {
                    let _ = std::thread::Builder::new()
                        .name("inertia-types-gen".to_owned())
                        .spawn(move || {
                            if let Err(err) =
                                sync_output_dir(&output_dir, &output, false, types_config.gitignore)
                            {
                                eprintln!("laravel-inertia-types: auto-generation failed: {err}");
                            }
                        });
                }
                Err(err) => {
                    eprintln!("laravel-inertia-types: auto-generation failed: {err}");
                }
            }
        }
        self
    }

    fn sync_inertia_types(&self) -> laravel::Result<SyncOutcome> {
        let app_config = self.config();
        let types_config = app_config.section::<InertiaTypesConfig>();
        let output_dir = resolve_output_dir(app_config, None);
        let output = generate_output(app_config, Some(self.routes()))?;
        sync_output_dir(&output_dir, &output, false, types_config.gitignore)
    }
}

/// Generate TypeScript definitions for Inertia pages, shared props, flash data, models, and enums.
#[derive(Debug, clap::Parser)]
#[command(
    name = "inertia:types",
    about = "Generate TypeScript definitions for Inertia pages, shared props, flash data, models, and enums"
)]
pub struct InertiaTypesCommand {
    /// Override the configured output directory path.
    #[arg(short, long, value_name = "DIR")]
    pub output: Option<PathBuf>,

    /// Verify that files on disk match generated output without writing (exits non-zero on diff).
    #[arg(long)]
    pub check: bool,

    /// Skip creating or maintaining `.gitignore` inside the generated output directory.
    #[arg(long)]
    pub no_gitignore: bool,
}

#[laravel::console::command]
impl InertiaTypesCommand {
    async fn handle(self, app: &Application, console: &mut Console) -> laravel::Result<u8> {
        let app_config = app.config();
        let config = app_config.section::<InertiaTypesConfig>().clone();
        let output_dir = resolve_output_dir(app_config, self.output);
        let output = generate_output(app_config, Some(app.routes()))?;

        let write_gitignore = config.gitignore && !self.no_gitignore;
        let outcome = sync_output_dir(&output_dir, &output, self.check, write_gitignore)?;

        match outcome {
            SyncOutcome::Written { written, removed } => {
                let mut summary = format!(
                    "Generated TypeScript definitions in {} ({} written",
                    output_dir.display(),
                    written.len()
                );
                if !removed.is_empty() {
                    let _ = write!(summary, ", {} removed", removed.len());
                }
                summary.push(')');
                console.info(summary);
                Ok(0)
            }
            SyncOutcome::Unchanged => {
                console.info(format!(
                    "TypeScript definitions are up to date in {}",
                    output_dir.display()
                ));
                Ok(0)
            }
            SyncOutcome::OutOfDate { diff } => {
                console.error(format!(
                    "TypeScript definitions are out of date in {}:\n{diff}",
                    output_dir.display()
                ));
                Ok(1)
            }
        }
    }
}

/// Result of syncing generated TypeScript output against disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncOutcome {
    /// One or more files were created, updated, or removed on disk.
    Written {
        /// Relative paths of files written or updated.
        written: Vec<PathBuf>,
        /// Relative paths of stale generated files removed.
        removed: Vec<PathBuf>,
    },
    /// Every file on disk already matched byte-for-byte (nothing rewritten).
    Unchanged,
    /// In `--check` mode, one or more files were missing, differed, or stale.
    OutOfDate {
        /// Human-readable summary/diff between disk and generated output.
        diff: String,
    },
}

fn generate_output(
    app_config: &Config,
    routes: Option<&RouteTable>,
) -> laravel::Result<GeneratedOutput> {
    let types_config = app_config.section::<InertiaTypesConfig>();
    let mut generator = TypeScriptGenerator::from_registry(types_config);
    if types_config.vite_env {
        let keys = collect_vite_env_keys(
            &app_config.app.base_path,
            &types_config.vite_env_files,
            &types_config.vite_env_prefix,
            types_config.vite_env_process,
        );
        generator.with_vite_env_keys(keys);
    }
    if types_config.routes
        && let Some(route_table) = routes
    {
        generator.add_route_table(route_table);
    }
    generator
        .emit_files()
        .map_err(|err| laravel::Error::msg(err.to_string()))
}

/// Compare `output` against `output_dir`, writing only changed files and pruning stale generated
/// `.ts`/`.d.ts` files (or reporting a diff in `check` mode without modifying disk).
///
/// When `gitignore` is `true` and `check` is `false`, ensures `output_dir/.gitignore` contains `*`.
///
/// # Errors
///
/// Fails if reading, writing, or deleting files fails.
pub fn sync_output_dir(
    output_dir: &Path,
    output: &GeneratedOutput,
    check: bool,
    gitignore: bool,
) -> laravel::Result<SyncOutcome> {
    let mut to_write: Vec<(PathBuf, &str)> = Vec::new();
    let mut diffs: Vec<String> = Vec::new();

    for (rel_path, expected) in &output.files {
        let full_path = output_dir.join(rel_path);
        let existing = match fs::read_to_string(&full_path) {
            Ok(content) => Some(content),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(laravel::Error::msg(format!(
                    "failed to read `{}`: {err}",
                    full_path.display()
                )));
            }
        };

        if existing.as_deref() == Some(expected.as_str()) {
            continue;
        }

        if check {
            match existing {
                None => diffs.push(format!("missing `{}`", rel_path.display())),
                Some(on_disk) => {
                    let file_diff = build_diff(&on_disk, expected);
                    diffs.push(format!("diff in `{}`:\n{file_diff}", rel_path.display()));
                }
            }
        } else {
            to_write.push((rel_path.clone(), expected.as_str()));
        }
    }

    let stale_files = collect_stale_ts_files(output_dir, &output.files)?;
    if check {
        for stale in &stale_files {
            diffs.push(format!("stale file `{}`", stale.display()));
        }
        if diffs.is_empty() {
            return Ok(SyncOutcome::Unchanged);
        }
        return Ok(SyncOutcome::OutOfDate {
            diff: diffs.join("\n"),
        });
    }

    if !to_write.is_empty() || gitignore {
        fs::create_dir_all(output_dir).map_err(|err| {
            laravel::Error::msg(format!(
                "failed to create output directory `{}`: {err}",
                output_dir.display()
            ))
        })?;
    }

    let mut written = Vec::with_capacity(to_write.len());
    for (rel_path, contents) in to_write {
        let full_path = output_dir.join(&rel_path);
        if let Some(parent) = full_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| {
                laravel::Error::msg(format!(
                    "failed to create parent directory `{}`: {err}",
                    parent.display()
                ))
            })?;
        }
        fs::write(&full_path, contents).map_err(|err| {
            laravel::Error::msg(format!("failed to write `{}`: {err}", full_path.display()))
        })?;
        written.push(rel_path);
    }

    let mut removed = Vec::with_capacity(stale_files.len());
    for rel_path in stale_files {
        let full_path = output_dir.join(&rel_path);
        fs::remove_file(&full_path).map_err(|err| {
            laravel::Error::msg(format!(
                "failed to remove stale file `{}`: {err}",
                full_path.display()
            ))
        })?;
        prune_empty_parents(full_path.parent(), output_dir);
        removed.push(rel_path);
    }

    if gitignore {
        let _ = ensure_dir_gitignore(output_dir)?;
    }

    if written.is_empty() && removed.is_empty() {
        Ok(SyncOutcome::Unchanged)
    } else {
        Ok(SyncOutcome::Written { written, removed })
    }
}

/// Ensure `output_dir/.gitignore` ignores all generated files inside `output_dir` via `*`.
///
/// Creates `.gitignore` with `*\n` if it does not exist, or appends `*` if not already present.
/// Returns `Ok(true)` if `.gitignore` was created or updated, or `Ok(false)` if already present
/// (leaving the file untouched on disk).
///
/// # Errors
///
/// Fails if creating `output_dir` or reading/writing `.gitignore` fails.
pub fn ensure_dir_gitignore(output_dir: &Path) -> laravel::Result<bool> {
    let gitignore_path = output_dir.join(".gitignore");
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
        None => "*\n".to_owned(),
        Some(content) => {
            if gitignore_has_wildcard(&content) {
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
            next.push('*');
            next.push_str(newline);
            next
        }
    };

    fs::create_dir_all(output_dir).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to create directory `{}`: {err}",
            output_dir.display()
        ))
    })?;

    fs::write(&gitignore_path, updated).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to write `{}`: {err}",
            gitignore_path.display()
        ))
    })?;

    Ok(true)
}

fn gitignore_has_wildcard(contents: &str) -> bool {
    contents.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == "*" || trimmed == "/*" || trimmed == "./*"
    })
}

fn collect_stale_ts_files(
    output_dir: &Path,
    expected: &std::collections::BTreeMap<PathBuf, String>,
) -> laravel::Result<Vec<PathBuf>> {
    if !output_dir.exists() {
        return Ok(Vec::new());
    }
    let mut existing_ts = BTreeSet::new();
    walk_ts_files(output_dir, output_dir, &mut existing_ts)?;
    Ok(existing_ts
        .into_iter()
        .filter(|rel| !expected.contains_key(rel))
        .collect())
}

fn walk_ts_files(root: &Path, dir: &Path, out: &mut BTreeSet<PathBuf>) -> laravel::Result<()> {
    let entries = fs::read_dir(dir).map_err(|err| {
        laravel::Error::msg(format!(
            "failed to read directory `{}`: {err}",
            dir.display()
        ))
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| {
            laravel::Error::msg(format!(
                "failed to read entry in `{}`: {err}",
                dir.display()
            ))
        })?;
        let path = entry.path();
        let file_name = entry.file_name();
        if file_name.to_str().is_some_and(|n| n.starts_with('.')) {
            continue;
        }
        let file_type = entry.file_type().map_err(|err| {
            laravel::Error::msg(format!("failed to stat `{}`: {err}", path.display()))
        })?;
        if file_type.is_dir() {
            walk_ts_files(root, &path, out)?;
        } else if file_type.is_file()
            && path.extension().and_then(OsStr::to_str) == Some("ts")
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.insert(rel.to_path_buf());
        }
    }
    Ok(())
}

fn prune_empty_parents(mut current: Option<&Path>, stop_at: &Path) {
    while let Some(dir) = current {
        if dir == stop_at || !dir.starts_with(stop_at) {
            break;
        }
        if fs::remove_dir(dir).is_err() {
            break;
        }
        current = dir.parent();
    }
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

fn resolve_output_dir(config: &Config, output_override: Option<PathBuf>) -> PathBuf {
    let configured = output_override
        .unwrap_or_else(|| config.section::<InertiaTypesConfig>().output_dir.clone());
    if configured.is_absolute()
        || config.app.base_path == Path::new(".")
        || config.app.base_path.as_os_str().is_empty()
    {
        configured
    } else {
        config.app.base_path.join(configured)
    }
}

fn should_auto_generate<I, S>(config: &Config, args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let Some(types_config) = config.get::<InertiaTypesConfig>() else {
        return false;
    };
    types_config.auto_generate && config.app.env.is_local() && is_serve_invocation(args)
}

fn validate_local_auto_generate_wired<I, S>(config: &Config, args: I) -> laravel::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    if !should_auto_generate(config, args) {
        return Ok(());
    }

    let wired = config
        .get::<AutoGenerateWired>()
        .is_some_and(|state| state.0.load(Ordering::Acquire));

    if wired {
        return Ok(());
    }

    Err(laravel::Error::msg(
        "laravel-inertia-types: `auto_generate` is enabled in `local`, but `with_auto_generated_types()` was not called on `Application`. \
         Chain `.create().with_auto_generated_types().run()` (importing `laravel_inertia_types::ApplicationExt`), \
         or disable auto-generation with `.auto_generate(false)` / `INERTIA_TYPES_AUTO_GENERATE=false`.",
    ))
}

/// Automatically emit TypeScript definitions (including routes) when starting `serve` in
/// `APP_ENV=local` (e.g. `laravel dev`), without writing during other console commands or
/// non-local environments.
#[cfg(test)]
pub(crate) fn auto_generate_if_local_serve<I, S>(app: &Application, args: I) -> laravel::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    if let Some(wired) = app.config().get::<AutoGenerateWired>() {
        wired.0.store(true, Ordering::Release);
    }

    if !should_auto_generate(app.config(), args) {
        return Ok(());
    }

    let types_config = app.config().section::<InertiaTypesConfig>();
    let output_dir = resolve_output_dir(app.config(), None);
    let output = generate_output(app.config(), Some(app.routes()))?;
    let _ = sync_output_dir(&output_dir, &output, false, types_config.gitignore)?;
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
        let out_dir = dir.path().join("auto/generated");

        // 1. Production env -> does not write
        let prod_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "production"),
                ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        auto_generate_if_local_serve(&prod_app, ["serve"]).unwrap();
        assert!(!out_dir.exists());

        // 2. Testing env -> does not write
        let test_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "testing"),
                ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        auto_generate_if_local_serve(&test_app, ["serve"]).unwrap();
        assert!(!out_dir.exists());

        // 3. Local env, disabled via env var -> does not write
        let disabled_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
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
        auto_generate_if_local_serve(&disabled_app, ["serve"]).unwrap();
        assert!(!out_dir.exists());

        // 4. Local env, running `inertia:types --check` -> does not write before check runs
        let local_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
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
        auto_generate_if_local_serve(&local_app, ["inertia:types", "--check"]).unwrap();
        assert!(!out_dir.exists());

        // 5. Local env, running `serve` (e.g. `laravel dev`) -> writes files and wildcard `.gitignore`!
        auto_generate_if_local_serve(&local_app, ["serve"]).unwrap();
        let dts_file = out_dir.join("inertia.d.ts");
        let index_file = out_dir.join("index.ts");
        assert!(dts_file.exists());
        assert!(index_file.exists());
        let written = fs::read_to_string(&dts_file).unwrap();
        assert!(written.contains("auto-generated by laravel-inertia-types"));
        let gitignore = out_dir.join(".gitignore");
        assert_eq!(fs::read_to_string(&gitignore).unwrap(), "*\n");

        // 6. Local env with `INERTIA_TYPES_GITIGNORE=false` -> writes types, skips `.gitignore`
        let no_gi_dir = dir.path().join("no_gi/generated");
        let no_gi_app = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT_DIR", no_gi_dir.to_str().unwrap()),
                ("INERTIA_TYPES_GITIGNORE", "false"),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        assert!(!no_gi_app.config().section::<InertiaTypesConfig>().gitignore);
        auto_generate_if_local_serve(&no_gi_app, ["serve"]).unwrap();
        assert!(no_gi_dir.join("inertia.d.ts").exists());
        assert!(!no_gi_dir.join(".gitignore").exists());
    }

    #[test]
    fn boot_validation_errors_locally_when_with_auto_generated_types_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let out_dir = dir.path().join("validation/generated");

        // Missing `.with_auto_generated_types()` in local `serve` or bare invocation -> Error
        let unwired_local = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();

        let serve_err = validate_local_auto_generate_wired(unwired_local.config(), ["serve"])
            .expect_err("expected boot error when with_auto_generated_types was not called");
        assert!(
            serve_err
                .to_string()
                .contains("with_auto_generated_types()"),
            "unexpected error: {serve_err}"
        );
        assert!(
            validate_local_auto_generate_wired(unwired_local.config(), Vec::<&str>::new()).is_err()
        );

        // Non-serve commands still pass without `.with_auto_generated_types()`
        validate_local_auto_generate_wired(unwired_local.config(), ["inertia:types"]).unwrap();
        validate_local_auto_generate_wired(unwired_local.config(), ["route:list"]).unwrap();
        validate_local_auto_generate_wired(unwired_local.config(), ["--help"]).unwrap();

        // Calling `.with_auto_generated_types()` marks this Application as wired -> Ok
        let wired_local = unwired_local.with_auto_generated_types();
        validate_local_auto_generate_wired(wired_local.config(), ["serve"]).unwrap();
        validate_local_auto_generate_wired(wired_local.config(), Vec::<&str>::new()).unwrap();

        // Disabling `auto_generate` -> Ok without calling `.with_auto_generated_types()`
        let disabled_local = Application::configure()
            .replace_env(Env::from_iter([
                ("APP_ENV", "local"),
                ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
                ("INERTIA_TYPES_AUTO_GENERATE", "false"),
            ]))
            .with_providers(|p| {
                p.add(InertiaTypesServiceProvider);
            })
            .create();
        validate_local_auto_generate_wired(disabled_local.config(), ["serve"]).unwrap();

        // Non-local envs -> Ok without calling `.with_auto_generated_types()`
        for env_name in ["testing", "staging", "production"] {
            let app = Application::configure()
                .replace_env(Env::from_iter([
                    ("APP_ENV", env_name),
                    ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
                ]))
                .with_providers(|p| {
                    p.add(InertiaTypesServiceProvider);
                })
                .create();
            validate_local_auto_generate_wired(app.config(), ["serve"]).unwrap();
        }
    }

    #[test]
    fn ensure_dir_gitignore_creates_amends_and_deduplicates() {
        let dir = tempfile::tempdir().unwrap();
        let gen_dir = dir.path().join("resources/js/types/generated");
        let gitignore_path = gen_dir.join(".gitignore");

        // Creates `.gitignore` with `*` when missing
        assert!(ensure_dir_gitignore(&gen_dir).unwrap());
        assert_eq!(fs::read_to_string(&gitignore_path).unwrap(), "*\n");

        // Idempotent when already present
        assert!(!ensure_dir_gitignore(&gen_dir).unwrap());

        // Amends existing `.gitignore` without trailing newline
        fs::write(&gitignore_path, "# custom\nfoo.ts").unwrap();
        assert!(ensure_dir_gitignore(&gen_dir).unwrap());
        assert_eq!(
            fs::read_to_string(&gitignore_path).unwrap(),
            "# custom\nfoo.ts\n*\n"
        );

        // Recognizes leading `/` and `./` wildcard forms without duplicating
        fs::write(&gitignore_path, "/*\n").unwrap();
        assert!(!ensure_dir_gitignore(&gen_dir).unwrap());
        fs::write(&gitignore_path, "./*\n").unwrap();
        assert!(!ensure_dir_gitignore(&gen_dir).unwrap());
    }
}
