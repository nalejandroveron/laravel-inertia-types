# `laravel-inertia-types`

Full-stack TypeScript codegen for Inertia.js props, shared data, flash data, form & query inputs, models, runtime enums, Vite env vars, Wayfinder-style routes, Reverb/Echo broadcasts, and `laravel-rust` 0.5 translations in [`laravel-rust`](https://laravel.com/rust) 0.5 applications.

- **Zero external TS generator dependencies**: does not depend on `ts-rs`, `specta`, or `laravel-typescript-transformer`.
- **Compile-time protocol safety**: `TypedProp<T, OPTIONAL>` prevents assigning `defer(...)`, `optional(...)`, or `.deferred()` to a required field.
- **Typed form & query inputs**: `#[derive(InertiaInput)]` pairs directly with `#[laravel::input]` and `#[laravel::query]` (`Sometimes<T>`, `UploadedFile`, `Password`, `#[default]`, `#[validate(confirmed)]`) for zero-cast `useForm<T>()` and `router.get()` payloads.
- **Byte-for-byte `laravel-rust` 0.5 fidelity**: matches runtime JSON serialization for `#[model]` relations (`_count`, `_exists`, `#[join_row]` pivots, `#[morph]` unions), paginators, `Json<T>`, `Vector`, `Decimal`, `Uuid`/`Ulid`, and Jiff time types.
- **Inertia v3 & full-stack ecosystem ready**: augments `@inertiajs/core` (`sharedPageProps`, `flashDataType`, `errorValueType`), emits runtime `as const` enums & metadata (`enums.ts`), Vite `ImportMetaEnv` (`vite-env.d.ts`), Wayfinder-style routes (`routes/`), Reverb/Echo broadcasts (`broadcast.ts`), and typed `laravel-rust` 0.5 translations (`translations.ts` + `TranslationsPayload`).

## Installation

Add `laravel-inertia-types` alongside `laravel-rust` 0.5 (requires Rust 1.99+, edition 2024):

```toml
[dependencies]
laravel-rust = { version = "0.5", features = ["database-sqlite"] } # or postgres/mysql, or no DB driver
laravel-inertia-types = "0.3.1"
```

Model, relation, `Json<T>`, and `CursorPaginator<T>` support activates automatically whenever your application enables a `laravel-rust` database driver feature—no extra feature flag is needed on `laravel-inertia-types`.

## Quick Start

### 1. Register `InertiaTypesServiceProvider` in `src/app.rs`

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_inertia_types::{InertiaTypesConfig, InertiaTypesServiceProvider, LargeInt};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config(|config, _| {
            config
                .section_mut::<InertiaTypesConfig>()
                .output_dir("resources/js/types/generated")
                .large_int(LargeInt::Number)
                .routes(true)
                .translations(true)
                .vite_env(true);
        })
}
```

### 2. Wire `.with_auto_generated_types()` in `src/main.rs`

Chain `.with_auto_generated_types()` so `laravel dev` / `serve` in `APP_ENV=local` automatically regenerates your TypeScript files (including `routes/`):

```rust
use std::process::ExitCode;

use laravel_inertia_types::ApplicationExt;

fn main() -> ExitCode {
    app::configure().with_auto_generated_types().run()
}
```

> Required when `auto_generate` is enabled in `APP_ENV=local` (the default); booting `serve` locally without it returns a startup error unless `.auto_generate(false)` / `INERTIA_TYPES_AUTO_GENERATE=false` is set.

### 3. Derive types on models, pages, shared props, inputs & broadcasts

```rust
use laravel::model::{BelongsTo, model};
use laravel::pagination::Paginator;
use laravel_inertia_types::{
    Deferred, InertiaFlash, InertiaInput, InertiaPage, InertiaShared, Scroll, TsType,
};

#[model]
#[derive(TsType)]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(InertiaShared)]
pub struct SharedProps {
    pub app_name: String,
    pub auth_user: Option<User>,
}

#[derive(InertiaFlash, Default)]
pub struct FlashData {
    pub toast: Option<String>,
}

#[derive(InertiaPage)]
#[page("Posts/Index")]
#[ts(route = "posts::index")]
pub struct PostsIndexProps {
    pub posts: Scroll<Paginator<Post>>,
    pub stats: Deferred<Vec<i64>>,
}

#[laravel::query]
#[derive(InertiaInput)]
#[ts(route = "posts::index")]
pub struct PostsQuery {
    #[default]
    pub q: String,
    #[default = 1]
    pub page: u32,
}
```

### 4. Generate via CLI or consume directly in TypeScript

Run `laravel dev` to sync automatically, or export / verify from the CLI:

```bash
cargo run -- inertia:types          # Write changed files & prune stale ones
cargo run -- inertia:types --check  # Fail in CI if generated files are out of date
```

```ts
import { usePage } from '@inertiajs/react';
import { routes, type PageProps } from '@/types/generated';

export default function PostsIndex({ app_name, posts, stats }: PageProps<'Posts/Index'>) {
    const { flash } = usePage<PageProps<'Posts/Index'>>();
    const nextPage = routes.posts.index.withComponent({ query: { q: 'rust', page: 2 } });
}
```

## Documentation

| Guide | What It Covers |
| --- | --- |
| [Pages, Shared Props, Flash & Typed Wrappers](docs/pages-and-props.md) | `#[derive(InertiaPage)]`, `InertiaShared`, `InertiaFlash`, `InertiaProps`, `TypedProp` (`Deferred`, `Optional`, `Scroll`, `Once`, `Merge`, `Live`), `OmitIfNone`, and `@inertiajs/core` augmentation |
| [Models, DTOs, Type Mappings & Namespaces](docs/types-and-models.md) | `#[derive(TsType)]`, `#[model]` relations & pivots, `#[morph]`, built-in type mappings & `.replace(...)`, `#[serde]` / `#[ts]` attributes, JSDoc/`@see`, and single/multi-file namespaces |
| [Typed Form & Query Inputs](docs/inputs.md) | `#[derive(InertiaInput)]` with `#[laravel::input]` & `#[laravel::query]`, `Sometimes<T>`, `UploadedFile`, `#[default]`, `#[validate(confirmed)]`, and `useForm<T>()` compatibility |
| [Runtime `as const` Enums & Metadata](docs/const-enums.md) | `#[ts(const_enum)]` and `#[ts(meta(...))]` runtime objects, values arrays, and metadata lookup tables in `enums.ts` |
| [Wayfinder-Style Typed Routes](docs/routes.md) | Callable route helpers, `.url()`, `.form()` with `_method` spoofing, model-bound params, `query`/`mergeQuery`, `setUrlDefaults()`, typed queries, and Inertia v3 `.withComponent()` |
| [Reverb / Echo Broadcasts](docs/broadcasting.md) | `#[derive(InertiaBroadcast)]`, `#[event(broadcast(...))]`, ad-hoc channels, `BroadcastChannels`, `BroadcastEvents`, `BroadcastEventPayloads`, and global Echo `Events` augmentation |
| [Translations](docs/translations.md) | `laravel-rust` 0.5 `lang/*.json` codegen (`Locales`, strict `TranslationKey` / `:placeholder` params, `createTranslator`, lazy `loadTranslator`) and Rust `TranslationsPayload::current()` for Inertia shared props |
| [Typed Vite Environment Variables](docs/vite-env.md) | Scanning `.env.example` / `.env` for `VITE_*` keys and generating `vite-env.d.ts` (`ImportMetaEnv` augmentation) |
| [Configuration, Auto-Generation & CLI](docs/configuration-and-cli.md) | Generated output layout, `laravel dev` auto-sync, `.gitignore` management, `inertia:types` flags, CI workflows, and full `InertiaTypesConfig` / env var reference |

## License

MIT
