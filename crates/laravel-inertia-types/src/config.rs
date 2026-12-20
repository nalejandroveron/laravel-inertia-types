//! Configuration for TypeScript generation (`InertiaTypesConfig`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use laravel::config::Env;

use crate::ts_type::LargeInt;

/// Default output file path for generated Inertia TypeScript definitions.
pub const DEFAULT_OUTPUT_FILE: &str = "resources/js/types/inertia.d.ts";

/// Configuration section for `laravel-inertia-types`.
///
/// Registered by [`InertiaTypesServiceProvider`](crate::InertiaTypesServiceProvider) and
/// customizable via `Application::configure().with_config(...)` or environment variables:
///
/// - `INERTIA_TYPES_OUTPUT`: output `.d.ts` path (default: `resources/js/types/inertia.d.ts`)
/// - `INERTIA_TYPES_LARGE_INT`: `"number"` (default) or `"bigint"`
/// - `INERTIA_TYPES_FORMATTER`: shell-style command executed on the generated file (e.g. `"npx oxfmt"`)
/// - `INERTIA_TYPES_AUTO_GENERATE`: `"true"` (default) or `"false"` — automatically regenerate types
///   on boot when `APP_ENV=local` (e.g. during `laravel dev`)
/// - `INERTIA_TYPES_GITIGNORE`: `"true"` (default) or `"false"` — create or amend a `.gitignore`
///   next to the output file so the generated `.d.ts` file is ignored by git
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InertiaTypesConfig {
    /// Destination path for the generated `.d.ts` file.
    pub output_file: PathBuf,
    /// How 64/128-bit integers (`i64`, `u64`, `i128`, `u128`) are emitted.
    pub large_int: LargeInt,
    /// Custom TypeScript type replacements keyed by Rust/TS type name (e.g. `"Timestamp"` -> `"string"`).
    pub replacements: BTreeMap<String, String>,
    /// Optional post-write formatter command (program + initial arguments; the output file path is
    /// appended as the final argument).
    pub formatter: Option<Vec<String>>,
    /// Whether to automatically regenerate the `.d.ts` file when booting the dev server in
    /// `APP_ENV=local` (e.g. `laravel dev`). Defaults to `true`.
    pub auto_generate: bool,
    /// Whether to create or amend a `.gitignore` in the output file's directory containing the
    /// generated file name. Defaults to `true`.
    pub gitignore: bool,
}

impl Default for InertiaTypesConfig {
    fn default() -> Self {
        Self {
            output_file: PathBuf::from(DEFAULT_OUTPUT_FILE),
            large_int: LargeInt::Number,
            replacements: BTreeMap::new(),
            formatter: None,
            auto_generate: true,
            gitignore: true,
        }
    }
}

impl InertiaTypesConfig {
    /// Create a new configuration with default settings.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build configuration from environment variables, falling back to defaults.
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        let mut config = Self::default();

        if let Some(output) = env.get::<String>("INERTIA_TYPES_OUTPUT")
            && !output.trim().is_empty()
        {
            config.output_file = PathBuf::from(output);
        }

        if let Some(large_int) = env.get::<String>("INERTIA_TYPES_LARGE_INT") {
            match large_int.trim().to_ascii_lowercase().as_str() {
                "bigint" => config.large_int = LargeInt::BigInt,
                "number" => config.large_int = LargeInt::Number,
                _ => {}
            }
        }

        if let Some(raw_formatter) = env.get::<String>("INERTIA_TYPES_FORMATTER")
            && let Some(parts) = shlex::split(&raw_formatter)
            && !parts.is_empty()
        {
            config.formatter = Some(parts);
        }

        if let Some(auto_generate) = env.get::<bool>("INERTIA_TYPES_AUTO_GENERATE") {
            config.auto_generate = auto_generate;
        }

        if let Some(gitignore) = env.get::<bool>("INERTIA_TYPES_GITIGNORE") {
            config.gitignore = gitignore;
        }

        config
    }

    /// Set the output `.d.ts` file path.
    pub fn output_file(&mut self, path: impl Into<PathBuf>) -> &mut Self {
        self.output_file = path.into();
        self
    }

    /// Set the TypeScript representation for 64/128-bit integers.
    pub fn large_int(&mut self, large_int: LargeInt) -> &mut Self {
        self.large_int = large_int;
        self
    }

    /// Replace references to `type_name` with the TypeScript expression `ts_type`.
    ///
    /// Works for both built-in scalars (`"Timestamp"`, `"Decimal"`, `"Uuid"`, `"Ulid"`,
    /// `"MorphType"`, etc.) and user-defined types.
    pub fn replace(
        &mut self,
        type_name: impl Into<String>,
        ts_type: impl Into<String>,
    ) -> &mut Self {
        self.replacements.insert(type_name.into(), ts_type.into());
        self
    }

    /// Configure an optional post-write formatter command (e.g. `["npx", "oxfmt"]`).
    pub fn formatter<I, S>(&mut self, command: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let parts: Vec<String> = command.into_iter().map(Into::into).collect();
        self.formatter = if parts.is_empty() { None } else { Some(parts) };
        self
    }

    /// Disable any configured formatter.
    pub fn without_formatter(&mut self) -> &mut Self {
        self.formatter = None;
        self
    }

    /// Enable or disable automatic type generation on boot when `APP_ENV=local` (e.g. `laravel dev`).
    pub fn auto_generate(&mut self, enabled: bool) -> &mut Self {
        self.auto_generate = enabled;
        self
    }

    /// Enable or disable creating/amending a `.gitignore` file next to the generated `.d.ts` file.
    pub fn gitignore(&mut self, enabled: bool) -> &mut Self {
        self.gitignore = enabled;
        self
    }
}
