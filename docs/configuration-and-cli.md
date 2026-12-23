# Configuration, Auto-Generation & CLI

All generated files live inside a single generator-owned directory (default `resources/js/types/generated`), synchronized automatically during `laravel dev` or on demand via `inertia:types`.

## Generated Output Layout

```text
resources/js/types/generated/
├── .gitignore          # `*` — ignores every generated file & subdirectory automatically
├── index.ts            # barrel re-exporting inertia types, enums, routes, broadcasts, and translations
├── inertia.d.ts        # pages, shared, flash, models, inputs, @inertiajs/core augmentation
├── namespaces/*.d.ts   # (when `multi_file(true)`) per-namespace declarations
├── enums.ts            # (when using `#[ts(const_enum)]` / `#[ts(meta(...))]`)
├── vite-env.d.ts       # (when `vite_env(true)`) `ImportMetaEnv` augmentation
├── routes/             # (when `routes(true)`) Wayfinder-style route functions & `.form()`
├── broadcast.ts        # (when using `#[derive(InertiaBroadcast)]` / `.broadcast_channel(...)`)
├── translations.ts     # (when `translations(true)`) typed keys, placeholders, `createTranslator`, `loadTranslator`
└── translations/*.ts   # (when `translations(true)`) per-locale lazy-loadable message chunks
```

## Local Development (`laravel dev`)

Register `InertiaTypesServiceProvider` in `src/app.rs` and chain `.with_auto_generated_types()` in `src/main.rs`:

```rust
use std::process::ExitCode;

use laravel_inertia_types::ApplicationExt;

fn main() -> ExitCode {
    app::configure().with_auto_generated_types().run()
}
```

When `APP_ENV=local` and `auto_generate` is enabled (the default), every `laravel dev` / `serve` startup regenerates all TypeScript files (including `routes/`) in a background thread:

- **Fail-fast local guard**: Starting `serve` in `APP_ENV=local` with `auto_generate` enabled without calling `.with_auto_generated_types()` fails on boot with an explicit error so the missing call is caught immediately. Set `.auto_generate(false)` or `INERTIA_TYPES_AUTO_GENERATE=false` if you prefer CLI-only generation.
- **Vite HMR friendly**: Files whose contents did not change are never rewritten to disk.
- **Stale file pruning**: Removed pages, namespaces, or route modules are cleaned up automatically inside `output_dir`.
- **Automatic `.gitignore`**: `output_dir/.gitignore` is created and maintained with `*` so generated files stay untracked. Disable anytime with `.gitignore(false)`, `INERTIA_TYPES_GITIGNORE=false`, or `--no-gitignore`.
- **Safe outside local `serve`**: Other CLI commands (`inertia:types --check`, `route:list`, `migrate`, etc.) and non-local environments (`testing`, `staging`, `production`) never auto-write or error on boot.

## CLI (`inertia:types`) & CI Workflows

```bash
# Write to the configured output_dir (only writes changed files and prunes stale ones)
cargo run -- inertia:types

# Override output directory
cargo run -- inertia:types --output frontend/src/types/generated

# CI verification (exits non-zero with a diff if missing, changed, or stale files exist)
cargo run -- inertia:types --check

# Skip creating/maintaining `.gitignore` inside output_dir
cargo run -- inertia:types --no-gitignore
```

For production builds and CI:
- **Default (gitignored `generated/`)**: Run `cargo run -- inertia:types` before `vite build` in your build script or Dockerfile.
- **Committed generated files**: Set `.gitignore(false)` (or `INERTIA_TYPES_GITIGNORE=false`) and run `cargo run -- inertia:types --check` in CI before `tsc --noEmit` and `vite build`.

### Programmatic Generation

You can also trigger generation directly from Rust code or tests using:
- `laravel_inertia_types::sync_inertia_types(&app)` — generates and syncs `output_dir` immediately, returning `SyncOutcome` (`Written`, `Unchanged`, or `OutOfDate`).
- `TypeScriptGenerator::from_registry(&config)` (or `TypeScriptGenerator::new(...)`) — build in-memory `GeneratedOutput` with `.emit_files()` or a single `inertia.d.ts` string with `.emit()`.

## Configuration Reference (`InertiaTypesConfig`)

Configure `InertiaTypesConfig` in `Application::configure().with_config(...)` or via environment variables:

| Option | Env Variable | Default | Description |
| --- | --- | --- | --- |
| `output_dir(path)` | `INERTIA_TYPES_OUTPUT_DIR` | `resources/js/types/generated` | Destination directory for generated TypeScript files |
| `large_int(mode)` | `INERTIA_TYPES_LARGE_INT` (`number` \| `bigint`) | `number` | TypeScript type for `i64`/`u64`/`i128`/`u128` |
| `all_errors(bool)` | `INERTIA_TYPES_ALL_ERRORS` (`true` \| `false`) | `false` | Emit `errorValueType: string[]` in `@inertiajs/core` augmentation |
| `jsdoc(bool)` | `INERTIA_TYPES_JSDOC` (`true` \| `false`) | `true` | Emit JSDoc `///` comments and `@see file:line` links |
| `multi_file(bool)` | `INERTIA_TYPES_MULTI_FILE` (`true` \| `false`) | `false` | Emit namespaced types into `namespaces/*.d.ts` |
| `vite_env(bool)` | `INERTIA_TYPES_VITE_ENV` (`true` \| `false`) | `false` | Generate `vite-env.d.ts` augmenting `ImportMetaEnv` |
| `vite_env_prefix(str)` | `INERTIA_TYPES_VITE_ENV_PREFIX` | `VITE_` | Prefix scanned for Vite env variables |
| `vite_env_files(iter)` | — | `[".env.example", ".env"]` | `.env` files (relative to `app.base_path`) to scan |
| `vite_env_process(bool)` | `INERTIA_TYPES_VITE_ENV_PROCESS` (`true` \| `false`) | `false` | Also scan `std::env::vars()` for Vite env keys |
| `routes(bool)` | `INERTIA_TYPES_ROUTES` (`true` \| `false`) | `false` | Generate Wayfinder-style route helpers under `routes/` |
| `translations(bool)` | `INERTIA_TYPES_TRANSLATIONS` (`true` \| `false`) | `false` | Generate `translations.ts` and per-locale `translations/*.ts` modules from `lang/*.json` |
| `lang_dir(path)` | `INERTIA_TYPES_LANG_DIR` | `lang` | Directory (relative to `app.base_path`) containing `laravel-rust` JSON translation files |
| `broadcast_channel(kind, pattern)` | — | `[]` | Register additional ad-hoc broadcast channels in `broadcast.ts` |
| `replace(name, ts)` | — | `{}` | Override a built-in scalar or custom type with a TS expression |
| `auto_generate(bool)` | `INERTIA_TYPES_AUTO_GENERATE` (`true` \| `false`) | `true` | Auto-sync types on local `serve` via `.with_auto_generated_types()` |
| `gitignore(bool)` | `INERTIA_TYPES_GITIGNORE` (`true` \| `false`) | `true` | Create/maintain a wildcard `.gitignore` (`*`) inside `output_dir` |

---

[Back to README](../README.md)
