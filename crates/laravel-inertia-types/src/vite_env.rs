//! Typed Vite `ImportMetaEnv` generation (`vite-env.d.ts`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::emitter::GENERATED_HEADER;
use crate::ts_type::format_ts_property_name;

/// Scan `.env` files (and optionally process environment variables) for keys matching `prefix`
/// (typically `"VITE_"`), returning them in deterministic sorted order.
///
/// Missing `.env` files are silently skipped so both local development (`.env` present) and CI
/// (`.env.example` only) behave cleanly.
#[must_use]
pub fn collect_vite_env_keys(
    base_path: &Path,
    env_files: &[PathBuf],
    prefix: &str,
    include_process_env: bool,
) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();

    for file in env_files {
        let full_path = if file.is_absolute()
            || base_path == Path::new(".")
            || base_path.as_os_str().is_empty()
        {
            file.clone()
        } else {
            base_path.join(file)
        };
        if let Ok(contents) = fs::read_to_string(&full_path) {
            parse_dotenv_keys(&contents, prefix, &mut keys);
        }
    }

    if include_process_env {
        for (key, _) in std::env::vars() {
            if key.starts_with(prefix) && is_valid_env_key(&key) {
                keys.insert(key);
            }
        }
    }

    keys
}

/// Extract environment variable keys matching `prefix` from raw `.env` file contents.
pub fn parse_dotenv_keys(contents: &str, prefix: &str, out: &mut BTreeSet<String>) {
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line
            .strip_prefix("export ")
            .map(str::trim_start)
            .unwrap_or(line);
        let Some((raw_key, _)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if key.starts_with(prefix) && is_valid_env_key(key) {
            out.insert(key.to_owned());
        }
    }
}

fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Render an ambient `vite-env.d.ts` file augmenting `ImportMetaEnv` and `ImportMeta`.
#[must_use]
pub fn render_vite_env_dts(keys: &BTreeSet<String>) -> String {
    let mut out = String::new();
    out.push_str(GENERATED_HEADER);
    out.push('\n');
    out.push_str("\n/// <reference types=\"vite/client\" />\n");
    out.push_str("\ninterface ImportMetaEnv {\n");
    for key in keys {
        let prop = format_ts_property_name(key);
        let _ = writeln!(out, "    readonly {prop}: string;");
    }
    out.push_str("}\n");
    out.push_str("\ninterface ImportMeta {\n");
    out.push_str("    readonly env: ImportMetaEnv;\n");
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotenv_keys_and_renders_vite_env_dts() {
        let raw = r#"
# Commented line
# VITE_IGNORED=foo
APP_NAME=Demo
VITE_APP_NAME="${APP_NAME}"
export VITE_REVERB_APP_KEY=abc123
VITE_EMPTY=
NOT_A_PAIR
"#;
        let mut keys = BTreeSet::new();
        parse_dotenv_keys(raw, "VITE_", &mut keys);
        assert_eq!(
            keys.iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["VITE_APP_NAME", "VITE_EMPTY", "VITE_REVERB_APP_KEY"]
        );

        let dts = render_vite_env_dts(&keys);
        assert!(dts.contains("/// <reference types=\"vite/client\" />"));
        assert!(dts.contains("    readonly VITE_APP_NAME: string;\n"));
        assert!(dts.contains("    readonly VITE_EMPTY: string;\n"));
        assert!(dts.contains("    readonly VITE_REVERB_APP_KEY: string;\n"));
        assert!(dts.contains("interface ImportMeta {\n    readonly env: ImportMetaEnv;\n}"));
    }
}
