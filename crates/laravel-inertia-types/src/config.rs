//! Configuration for TypeScript generation (`InertiaTypesConfig`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use laravel::config::Env;

use crate::broadcast::{BroadcastChannelDecl, BroadcastChannelKind};
use crate::translations::DEFAULT_LANG_DIR;
use crate::ts_type::LargeInt;

/// Default output directory for generated Inertia TypeScript definitions and modules.
pub const DEFAULT_OUTPUT_DIR: &str = "resources/js/types/generated";

/// Configuration section for `laravel-inertia-types`.
///
/// Registered by [`InertiaTypesServiceProvider`](crate::InertiaTypesServiceProvider) and
/// customizable via `Application::configure().with_config(...)` or environment variables:
///
/// - `INERTIA_TYPES_OUTPUT_DIR`: output directory path (default: `resources/js/types/generated`)
/// - `INERTIA_TYPES_LARGE_INT`: `"number"` (default) or `"bigint"`
/// - `INERTIA_TYPES_ALL_ERRORS`: `"true"` or `"false"` (default) — emit `errorValueType: string[]`
///   in `@inertiajs/core`'s `InertiaConfig` augmentation (matching `inertia::Config::all_errors(true)`)
/// - `INERTIA_TYPES_JSDOC`: `"true"` (default) or `"false"` — emit JSDoc comments and `@see`
///   source links on generated declarations and fields
/// - `INERTIA_TYPES_MULTI_FILE`: `"true"` or `"false"` (default) — emit namespaced declarations
///   into separate files under `namespaces/` instead of inline in `inertia.d.ts`
/// - `INERTIA_TYPES_VITE_ENV`: `"true"` or `"false"` (default) — generate `vite-env.d.ts`
///   augmenting `ImportMetaEnv` for `VITE_*` variables
/// - `INERTIA_TYPES_VITE_ENV_PREFIX`: env variable prefix to expose (default: `"VITE_"`)
/// - `INERTIA_TYPES_VITE_ENV_PROCESS`: `"true"` or `"false"` (default) — also include matching
///   variables from the current process environment (in addition to `.env.example` / `.env`)
/// - `INERTIA_TYPES_ROUTES`: `"true"` or `"false"` (default) — generate Wayfinder-style route
///   functions and `.form()` helpers under `routes/`
/// - `INERTIA_TYPES_TRANSLATIONS`: `"true"` or `"false"` (default) — generate typed
///   `translations.ts` helpers and per-locale `translations/<locale>.ts` modules from `lang/*.json`
/// - `INERTIA_TYPES_LANG_DIR`: path (relative to `app.base_path`) containing `laravel-rust`
///   translation JSON files (default: `"lang"`)
/// - `INERTIA_TYPES_AUTO_GENERATE`: `"true"` (default) or `"false"` — automatically regenerate
///   types via [`ApplicationExt::with_auto_generated_types`](crate::ApplicationExt::with_auto_generated_types)
///   when `APP_ENV=local` (e.g. during `laravel dev`)
/// - `INERTIA_TYPES_GITIGNORE`: `"true"` (default) or `"false"` — maintain a wildcard `.gitignore`
///   (`*`) inside the output directory so generated files are ignored by git
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InertiaTypesConfig {
    /// Destination directory for generated TypeScript files.
    pub output_dir: PathBuf,
    /// How 64/128-bit integers (`i64`, `u64`, `i128`, `u128`) are emitted.
    pub large_int: LargeInt,
    /// Whether Inertia is configured with `all_errors(true)` (`errorValueType: string[]`).
    pub all_errors: bool,
    /// Whether to emit JSDoc comments and `@see` source location tags. Defaults to `true`.
    pub jsdoc: bool,
    /// Whether to emit namespaced declarations into separate `.d.ts` files under `namespaces/`.
    /// Defaults to `false`.
    pub multi_file: bool,
    /// Whether to generate `vite-env.d.ts` augmenting `ImportMetaEnv` for Vite env vars.
    /// Defaults to `false`.
    pub vite_env: bool,
    /// Prefix for Vite environment variables included in `vite-env.d.ts`. Defaults to `"VITE_"`.
    pub vite_env_prefix: String,
    /// `.env` files (relative to `app.base_path`) scanned for Vite env keys.
    /// Defaults to `[".env.example", ".env"]`.
    pub vite_env_files: Vec<PathBuf>,
    /// Whether to also include matching keys from `std::env::vars()` when generating
    /// `vite-env.d.ts`. Defaults to `false` so CI `--check` stays deterministic.
    pub vite_env_process: bool,
    /// Whether to generate Wayfinder-style typed route functions and `.form()` helpers under
    /// `routes/`. Defaults to `false`.
    pub routes: bool,
    /// Whether to generate typed `laravel-rust` 0.5 translation helpers (`translations.ts`) and
    /// per-locale lazy modules (`translations/<locale>.ts`) from `lang/*.json`. Defaults to
    /// `false`.
    pub translations: bool,
    /// Directory (relative to `app.base_path`) containing `laravel-rust` JSON translation files
    /// (e.g. `lang/es.json`). Defaults to `"lang"`.
    pub lang_dir: PathBuf,
    /// Additional ad-hoc broadcast channels (beyond those discovered from
    /// `#[derive(InertiaBroadcast)]`) to emit in `broadcast.ts`.
    pub broadcast_channels: Vec<BroadcastChannelDecl>,
    /// Custom TypeScript type replacements keyed by Rust/TS type name (e.g. `"Timestamp"` -> `"string"`).
    pub replacements: BTreeMap<String, String>,
    /// Whether to automatically regenerate generated files via
    /// [`ApplicationExt::with_auto_generated_types`](crate::ApplicationExt::with_auto_generated_types)
    /// when starting the dev server in `APP_ENV=local` (e.g. `laravel dev`). Defaults to `true`.
    pub auto_generate: bool,
    /// Whether to create/maintain a `.gitignore` (`*`) inside `output_dir`. Defaults to `true`.
    pub gitignore: bool,
}

impl Default for InertiaTypesConfig {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from(DEFAULT_OUTPUT_DIR),
            large_int: LargeInt::Number,
            all_errors: false,
            jsdoc: true,
            multi_file: false,
            vite_env: false,
            vite_env_prefix: "VITE_".to_owned(),
            vite_env_files: vec![PathBuf::from(".env.example"), PathBuf::from(".env")],
            vite_env_process: false,
            routes: false,
            translations: false,
            lang_dir: PathBuf::from(DEFAULT_LANG_DIR),
            broadcast_channels: Vec::new(),
            replacements: BTreeMap::new(),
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

        if let Some(output) = env.get::<String>("INERTIA_TYPES_OUTPUT_DIR")
            && !output.trim().is_empty()
        {
            config.output_dir = PathBuf::from(output);
        }

        if let Some(large_int) = env.get::<String>("INERTIA_TYPES_LARGE_INT") {
            match large_int.trim().to_ascii_lowercase().as_str() {
                "bigint" => config.large_int = LargeInt::BigInt,
                "number" => config.large_int = LargeInt::Number,
                _ => {}
            }
        }

        if let Some(all_errors) = env.get::<bool>("INERTIA_TYPES_ALL_ERRORS") {
            config.all_errors = all_errors;
        }

        if let Some(jsdoc) = env.get::<bool>("INERTIA_TYPES_JSDOC") {
            config.jsdoc = jsdoc;
        }

        if let Some(multi_file) = env.get::<bool>("INERTIA_TYPES_MULTI_FILE") {
            config.multi_file = multi_file;
        }

        if let Some(vite_env) = env.get::<bool>("INERTIA_TYPES_VITE_ENV") {
            config.vite_env = vite_env;
        }

        if let Some(prefix) = env.get::<String>("INERTIA_TYPES_VITE_ENV_PREFIX")
            && !prefix.trim().is_empty()
        {
            config.vite_env_prefix = prefix;
        }

        if let Some(vite_env_process) = env.get::<bool>("INERTIA_TYPES_VITE_ENV_PROCESS") {
            config.vite_env_process = vite_env_process;
        }

        if let Some(routes) = env.get::<bool>("INERTIA_TYPES_ROUTES") {
            config.routes = routes;
        }

        if let Some(translations) = env.get::<bool>("INERTIA_TYPES_TRANSLATIONS") {
            config.translations = translations;
        }

        if let Some(lang_dir) = env.get::<String>("INERTIA_TYPES_LANG_DIR")
            && !lang_dir.trim().is_empty()
        {
            config.lang_dir = PathBuf::from(lang_dir);
        }

        if let Some(auto_generate) = env.get::<bool>("INERTIA_TYPES_AUTO_GENERATE") {
            config.auto_generate = auto_generate;
        }

        if let Some(gitignore) = env.get::<bool>("INERTIA_TYPES_GITIGNORE") {
            config.gitignore = gitignore;
        }

        config
    }

    /// Set the output directory for generated TypeScript files.
    pub fn output_dir(&mut self, path: impl Into<PathBuf>) -> &mut Self {
        self.output_dir = path.into();
        self
    }

    /// Set the TypeScript representation for 64/128-bit integers.
    pub fn large_int(&mut self, large_int: LargeInt) -> &mut Self {
        self.large_int = large_int;
        self
    }

    /// Enable or disable `errorValueType: string[]` in the `@inertiajs/core` augmentation
    /// (matching `inertia::Config::all_errors(true)`).
    pub fn all_errors(&mut self, enabled: bool) -> &mut Self {
        self.all_errors = enabled;
        self
    }

    /// Enable or disable JSDoc comments and `@see` source annotations in generated files.
    pub fn jsdoc(&mut self, enabled: bool) -> &mut Self {
        self.jsdoc = enabled;
        self
    }

    /// Enable or disable emitting namespaced declarations into separate `.d.ts` files under
    /// `namespaces/`.
    pub fn multi_file(&mut self, enabled: bool) -> &mut Self {
        self.multi_file = enabled;
        self
    }

    /// Enable or disable generating `vite-env.d.ts` for `VITE_*` environment variables.
    pub fn vite_env(&mut self, enabled: bool) -> &mut Self {
        self.vite_env = enabled;
        self
    }

    /// Set the prefix scanned for `vite-env.d.ts` (default: `"VITE_"`).
    pub fn vite_env_prefix(&mut self, prefix: impl Into<String>) -> &mut Self {
        self.vite_env_prefix = prefix.into();
        self
    }

    /// Override the `.env` files scanned for `vite-env.d.ts` (relative to `app.base_path`).
    pub fn vite_env_files<I, P>(&mut self, files: I) -> &mut Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        self.vite_env_files = files.into_iter().map(Into::into).collect();
        self
    }

    /// Control whether `std::env::vars()` is also scanned when generating `vite-env.d.ts`.
    pub fn vite_env_process(&mut self, enabled: bool) -> &mut Self {
        self.vite_env_process = enabled;
        self
    }

    /// Enable or disable Wayfinder-style typed route generation under `routes/`.
    pub fn routes(&mut self, enabled: bool) -> &mut Self {
        self.routes = enabled;
        self
    }

    /// Enable or disable typed `laravel-rust` 0.5 translation codegen (`translations.ts` and
    /// `translations/<locale>.ts`).
    pub fn translations(&mut self, enabled: bool) -> &mut Self {
        self.translations = enabled;
        self
    }

    /// Override the directory (relative to `app.base_path`) scanned for `lang/*.json` translation
    /// files (default: `"lang"`).
    pub fn lang_dir(&mut self, path: impl Into<PathBuf>) -> &mut Self {
        self.lang_dir = path.into();
        self
    }

    /// Register an ad-hoc broadcast channel pattern (e.g. `private`, `"users.{id}"`) to include in
    /// `broadcast.ts` alongside `#[derive(InertiaBroadcast)]` events.
    pub fn broadcast_channel(
        &mut self,
        kind: BroadcastChannelKind,
        pattern: impl Into<String>,
    ) -> &mut Self {
        self.broadcast_channels
            .push(BroadcastChannelDecl::from_pattern(kind, pattern));
        self
    }

    /// Replace references to `type_name` with the TypeScript expression `ts_type`.
    ///
    /// Works for both built-in scalars (`"Timestamp"`, `"Decimal"`, `"Uuid"`, `"Ulid"`,
    /// `"MorphType"`, etc.) and user-defined types (qualified or unqualified).
    pub fn replace(
        &mut self,
        type_name: impl Into<String>,
        ts_type: impl Into<String>,
    ) -> &mut Self {
        self.replacements.insert(type_name.into(), ts_type.into());
        self
    }

    /// Enable or disable automatic type generation via
    /// [`ApplicationExt::with_auto_generated_types`](crate::ApplicationExt::with_auto_generated_types)
    /// when `APP_ENV=local` (e.g. `laravel dev`).
    pub fn auto_generate(&mut self, enabled: bool) -> &mut Self {
        self.auto_generate = enabled;
        self
    }

    /// Enable or disable creating/maintaining a `.gitignore` (`*`) inside `output_dir`.
    pub fn gitignore(&mut self, enabled: bool) -> &mut Self {
        self.gitignore = enabled;
        self
    }
}
