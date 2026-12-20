# `laravel-inertia-types`

End-to-end TypeScript type generation for Inertia.js props, shared data, flash data, models, enums, and pagination in [`laravel-rust`](https://laravel.com/rust) 0.4 applications.

- **Zero external TS generator dependencies** — does not depend on `ts-rs`, `specta`, or `laravel-typescript-transformer`.
- **Compile-time protocol safety** — `TypedProp<T, OPTIONAL>` prevents assigning `defer(...)`, `optional(...)`, or `.deferred()` to a required field.
- **Byte-for-byte `laravel-rust` 0.4 fidelity** — matches runtime JSON serialization for `#[model]` relations (including `_count`, `_exists`, `#[join_row]` pivots, `#[morph]` unions, and `#[serde(rename_all)]`), `Paginator<T>`, `SimplePaginator<T>`, `CursorPaginator<T>`, `Json<T>`, `Decimal`, `Uuid`/`Ulid`, and Jiff time types.
- **Inertia v3 ready** — generates `InertiaPages`, `PageProps<K>`, and `declare module '@inertiajs/core'` augmentation for `sharedPageProps` and `flashDataType`.

## Installation

Add `laravel-inertia-types` alongside `laravel-rust` 0.4 (requires Rust 1.99+, edition 2024):

```toml
[dependencies]
laravel-rust = { version = "0.4", features = ["database-sqlite"] } # or postgres/mysql, or no DB driver
laravel-inertia-types = "0.1.0"
```

> Model, relation, `Json<T>`, and `CursorPaginator<T>` support activates automatically whenever your application enables a `laravel-rust` database driver feature—no extra feature flag is needed on `laravel-inertia-types`.

## Quick Start

### 1. Register the service provider

Register `InertiaTypesServiceProvider` in your application bootstrap:

```rust
use laravel::Application;
use laravel_inertia_types::{InertiaTypesConfig, InertiaTypesServiceProvider, LargeInt};

let app = Application::configure()
    .with_providers(|providers| {
        providers.add(InertiaTypesServiceProvider);
    })
    .with_config(|config, _| {
        config
            .section_mut::<InertiaTypesConfig>()
            .output_file("resources/js/types/inertia.d.ts")
            .large_int(LargeInt::Number)
            .formatter(["npx", "oxfmt"]);
    })
    .create();
```

### 2. Annotate models, enums, and DTOs with `#[derive(TsType)]`

Place `#[derive(TsType)]` directly **below** `#[model]`, `#[join_row]`, or `#[morph]`:

```rust
use laravel::model::{BelongsTo, BelongsToMany, HasMany, join_row, model};
use laravel::time::Timestamp;
use laravel_inertia_types::TsType;

#[join_row(table = "role_user")]
#[derive(TsType)]
pub struct Membership {
    pub expires_at: Option<Timestamp>,
}

#[model]
#[derive(TsType)]
pub struct Role {
    pub id: i64,
    pub name: String,
}

#[model]
#[derive(TsType)]
pub struct User {
    pub id: i64,
    pub name: String,
    #[serde(skip)]
    pub password: String,
    #[has_many]
    pub posts: HasMany<Post>,
    #[belongs_to_many]
    pub roles: BelongsToMany<Role, Membership>,
}

#[model]
#[derive(TsType)]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    #[belongs_to]
    pub user: BelongsTo<User>,
}
```

### 3. Define typed pages, shared props, flash data, and form inputs

```rust
use laravel::http::Request;
use laravel::inertia::{self, Page, Props};
use laravel::pagination::Paginator;
use laravel_inertia_types::{
    Deferred, InertiaFlash, InertiaPage, InertiaShared, OmitIfNone, PageExt, Scroll, defer, scroll,
};

#[derive(InertiaShared)]
pub struct SharedProps {
    pub app_name: String,
    pub auth_user: Option<User>,
}

#[derive(InertiaFlash, Default)]
pub struct FlashData {
    pub toast: Option<String>,
    pub error: Option<String>,
}

#[derive(InertiaPage)]
#[page("Posts/Index")]
pub struct PostsIndexProps {
    pub posts: Scroll<Paginator<Post>>,
    pub stats: Deferred<Vec<i64>>,
    pub banner: OmitIfNone<String>,
    #[inertia(omit_if_none)]
    pub notice: Option<String>,
}

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        laravel_inertia_types::shared(SharedProps {
            app_name: laravel::config().app.name.clone(),
            auth_user: None,
        })
    }
}

pub async fn index() -> laravel::Result<Page> {
    let posts = Post::query().with(Post::user).paginate(15).await?;

    Ok(laravel_inertia_types::render(PostsIndexProps {
        posts: scroll(posts),
        stats: defer(async || vec![1, 2, 3]),
        banner: OmitIfNone::some("Welcome".into()),
        notice: None,
    })
    .flash_typed(FlashData {
        toast: Some("Loaded!".into()),
        ..Default::default()
    }))
}
```

If `#[page("...")]` is omitted on `#[derive(InertiaPage)]`, the component name defaults to the struct name with a trailing `Props` or `Page` suffix removed (e.g., `DashboardProps` → `"Dashboard"`).

**Typed form & query inputs (`#[derive(InertiaInput)]`):**

Place `#[derive(InertiaInput)]` directly below `#[laravel::input]` or `#[laravel::query]` to register request form and query structs for Inertia `useForm<T>()` and `router.get()` calls:

```rust
use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::validation::Sometimes;
use laravel_inertia_types::InertiaInput;

#[laravel::input]
#[derive(InertiaInput)]
#[validate(anyone)]
pub struct RegisterInput {
    #[validate(required, email)]
    pub email: String,
    #[validate(required, min_length(8), confirmed)]
    pub password: Password,
    pub bio: Sometimes<Option<String>>,
    pub avatar: Option<UploadedFile>,
}

#[laravel::query]
#[derive(InertiaInput)]
pub struct PostsQuery {
    #[default]
    pub q: String,
    #[default = 1]
    pub page: u32,
}
```

- `Sometimes<T>` and `#[default]` / `#[serde(default)]` fields emit as optional (`bio?: string | null`, `q?: string`, `page?: number`).
- `#[validate(confirmed)]` automatically emits a matching `<field>_confirmation` property (`password_confirmation: string`).
- `UploadedFile` emits `File` (overridable via `.replace("UploadedFile", ...)`), and `Password` emits `string`.

### 4. Development (`laravel dev`) & Production Builds

**During `laravel dev` (automatic):**

When `APP_ENV=local` and `auto_generate` is enabled (the default), `InertiaTypesServiceProvider::boot` automatically regenerates `inertia.d.ts` every time `laravel dev` rebuilds and restarts the server (`serve`).

- Unchanged output is **not** rewritten to disk, so Vite HMR stays quiet when Rust edits don't change your types.
- Other CLI commands (such as `inertia:types --check`, `route:list`, or `migrate`) and non-local environments (`testing`, `staging`, `production`) never auto-write on boot.
- Disable auto-generation anytime with `.auto_generate(false)` or `INERTIA_TYPES_AUTO_GENERATE=false`.

**Manual CLI & production builds / CI:**

```bash
# Write to the configured output_file (only writes if contents changed)
cargo run -- inertia:types

# Override output path
cargo run -- inertia:types --output frontend/src/types/inertia.d.ts

# CI verification (exits non-zero with a diff if out of date, without writing)
cargo run -- inertia:types --check

# Skip running the configured post-write formatter (e.g. in Docker/prod builds)
cargo run -- inertia:types --no-format
```

For production builds:
- **If you commit `inertia.d.ts`:** run `cargo run -- inertia:types --check` in CI before `tsc --noEmit` and `vite build`.
- **If you gitignore `inertia.d.ts`:** run `cargo run -- inertia:types --no-format` before `vite build` in your build script or Dockerfile.

### 5. Consume in TypeScript / React / Vue / Svelte

```ts
import { useForm, usePage } from '@inertiajs/react';
import type { PageProps, RegisterInput } from '@/types/inertia';

export default function PostsIndex({ posts, stats, banner }: PageProps<'Posts/Index'>) {
    // `usePage().props` and `usePage().flash` are typed automatically via `@inertiajs/core` augmentation
    const { props, flash } = usePage<PageProps<'Posts/Index'>>();
    // posts: Paginator<Post>
    // stats: Array<number> | undefined
    // banner: string | undefined
    // props.app_name: string
    // flash.toast: string | undefined

    // Forms typed directly from `#[derive(InertiaInput)]`
    const form = useForm<RegisterInput>({
        email: '',
        password: '',
        password_confirmation: '',
        avatar: null,
    });
}
```

## Typed Inertia Prop Wrappers

`TypedProp<T, const OPTIONAL: bool = false>` wraps `laravel::inertia::Prop` and encodes whether a prop is omitted on initial load:

| Alias | `OPTIONAL` | TypeScript Field | Constructor(s) |
| --- | --- | --- | --- |
| `Lazy<T>` | `false` | `field: T` | `lazy`, `try_lazy`, `value`, `null` |
| `Always<T>` | `false` | `field: T` | `always` |
| `Once<T>` | `false` | `field: T` | `once` |
| `Merge<T>` | `false` | `field: T` | `merge`, `deep_merge` |
| `Scroll<P>` | `false` | `field: P` | `scroll`, `scroll_with` |
| `Live<T>` | `false` | `field: T` | `live` |
| `Deferred<T>` | `true` | `field?: T` | `defer`, `.deferred()`, `.group(...)` |
| `Optional<T>` | `true` | `field?: T` | `optional`, `.optional()` |
| `OmitIfNone<T>` | `true` | `field?: T` | `OmitIfNone::some`, `OmitIfNone::none` |

Callbacks passed to `lazy`, `defer`, `optional`, `once`, and `scroll_with` may return either `T` or `Result<T, E>` (e.g. `laravel::Result<T>`), automatically unwrapping to `T` with no manual type annotations.

All `laravel::inertia::Prop` modifiers are available directly on `TypedProp`: `.deferred()`, `.group()`, `.optional()`, `.into_optional()`, `.rescue()`, `.always()`, `.merge()`, `.deep_merge()`, `.append()`, `.prepend()`, `.append_at()`, `.prepend_at()`, `.match_on()`, `.once()`, `.once_as()`, `.until()`, `.fresh()`, `.fresh_if()`, `.live()`, `.throttle()`, `.wrapper()`, and `.when()`.

## Attributes & Escape Hatches

- **Serde attributes respected:** `#[serde(rename = "...", rename_all = "...", skip, skip_serializing, skip_serializing_if = "Option::is_none", flatten, tag = "...", content = "...", untagged, transparent)]`.
- **TypeScript overrides:**
  - `#[ts(rename = "...")]` on structs, enums, variants, or fields
  - `#[ts(type = "'light' | 'dark'")]` for custom serializers or foreign types
  - `#[ts(optional)]` to force `field?: T`
  - `#[ts(skip)]` to exclude a field or variant from TypeScript output
- **Inertia prop attributes:**
  - `#[inertia(omit_if_none)]` on `Option<T>` fields to omit the key from `Props` when `None` and emit `field?: T` instead of `field: T | null`
- **Nested prop structs:** derive `#[derive(InertiaProps)]` on reusable sub-structs and embed them directly in pages or shared props.

## Configuration & Environment Variables

`InertiaTypesConfig` can be configured in code via `with_config` or through environment variables:

| Option | Env Variable | Default |
| --- | --- | --- |
| `output_file` | `INERTIA_TYPES_OUTPUT` | `resources/js/types/inertia.d.ts` |
| `large_int` | `INERTIA_TYPES_LARGE_INT` (`number` \| `bigint`) | `number` |
| `formatter` | `INERTIA_TYPES_FORMATTER` (e.g. `npx oxfmt`) | `None` |
| `auto_generate` | `INERTIA_TYPES_AUTO_GENERATE` (`true` \| `false`) | `true` |
| `replace(name, ts)` | — | `{}` |

Use `.replace("Timestamp", "Date")` or `.replace("Decimal", "number")` to override any built-in scalar or user type globally.

## License

MIT
