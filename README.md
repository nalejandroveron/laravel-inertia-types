# `laravel-inertia-types`

Full-stack TypeScript codegen for Inertia.js props, shared data, flash data, form & query inputs, models, runtime enums, Vite env vars, Wayfinder-style routes, and Reverb/Echo broadcasts in [`laravel-rust`](https://laravel.com/rust) 0.4 applications.

- **Zero external TS generator dependencies** — does not depend on `ts-rs`, `specta`, or `laravel-typescript-transformer`.
- **Compile-time protocol safety** — `TypedProp<T, OPTIONAL>` prevents assigning `defer(...)`, `optional(...)`, or `.deferred()` to a required field.
- **Typed form & query inputs** — `#[derive(InertiaInput)]` pairs directly with `#[laravel::input]` and `#[laravel::query]` (handling `Sometimes<T>`, `UploadedFile`, `Password`, `#[default]`/`#[serde(default)]`, and `#[validate(confirmed)]`) so Inertia `useForm<T>()` and `router.get()` payloads are type-checked end to end.
- **Byte-for-byte `laravel-rust` 0.4 fidelity** — matches runtime JSON serialization for `#[model]` relations (including `_count`, `_exists`, `#[join_row]` pivots, `#[morph]` unions, and `#[serde(rename_all)]`), `Paginator<T>`, `SimplePaginator<T>`, `CursorPaginator<T>`, `Json<T>`, `Vector`, `Html`, `Decimal`, `Uuid`/`Ulid`, and Jiff time types.
- **Inertia v3 ready** — generates `InertiaPages`, `PageProps<K>` (including shared props), `OwnPageProps<K>`, and `declare module '@inertiajs/core'` augmentation for `sharedPageProps`, `flashDataType`, and `errorValueType`.
- **JSDoc + `@see` source links & namespaces** — preserves Rust `///` doc comments, emits `@see path:line` jump-to-source annotations, and supports `#[ts(namespace = "...")]` (inline or multi-file).
- **Runtime `as const` enums & metadata** — `#[ts(const_enum)]` and `#[ts(meta(label, color))]` emit runtime objects, values arrays, and metadata lookup tables in `enums.ts`.
- **Typed Vite env (`vite-env.d.ts`)** — scans `.env.example` / `.env` for `VITE_*` keys and augments `ImportMetaEnv`.
- **Wayfinder-style typed routes** — generates callable TS route helpers (`.url()`, `.form()` with `_method` spoofing, `query`/`mergeQuery`, `setUrlDefaults()`, strongly-typed `InertiaInput` queries via `#[ts(route = "...")]`, and `.withComponent()` for Inertia v3 instant visits).
- **Reverb / Echo broadcasts** — `#[derive(InertiaBroadcast)]` reads `#[event(broadcast(...))]` to emit typed `BroadcastChannels`, `BroadcastEvents`, `BroadcastEventPayloads`, and global Echo `Events` augmentation.

## Installation

Add `laravel-inertia-types` alongside `laravel-rust` 0.4 (requires Rust 1.99+, edition 2024):

```toml
[dependencies]
laravel-rust = { version = "0.4", features = ["database-sqlite"] } # or postgres/mysql, or no DB driver
laravel-inertia-types = "0.3.1"
```

> Model, relation, `Json<T>`, and `CursorPaginator<T>` support activates automatically whenever your application enables a `laravel-rust` database driver feature—no extra feature flag is needed on `laravel-inertia-types`.

## Quick Start

### 1. Register the service provider

Register `InertiaTypesServiceProvider` in your application bootstrap (`src/app.rs`):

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
                .vite_env(true);
        })
}
```

### 2. Enable auto-generation in `src/main.rs`

Chain `.with_auto_generated_types()` in `src/main.rs` so `laravel dev` / `serve` in `APP_ENV=local` automatically regenerates your TypeScript files (including routes):

```rust
use std::process::ExitCode;

use laravel_inertia_types::ApplicationExt;

fn main() -> ExitCode {
    app::configure().with_auto_generated_types().run()
}
```

> Calling `.with_auto_generated_types()` is required when `auto_generate` is enabled in `APP_ENV=local` (the default); booting `serve` locally without it returns a startup error unless `.auto_generate(false)` / `INERTIA_TYPES_AUTO_GENERATE=false` is set.

### 3. Generated Output Layout

All generated files live inside a single generator-owned directory (default `resources/js/types/generated`) with a wildcard `.gitignore` (`*`) and a barrel `index.ts`:

```text
resources/js/types/generated/
├── .gitignore          # `*` — ignores every generated file & subdirectory automatically
├── index.ts            # barrel re-exporting inertia types, enums, routes, and broadcasts
├── inertia.d.ts        # pages, shared, flash, models, inputs, @inertiajs/core augmentation
├── namespaces/*.d.ts   # (when `multi_file(true)`) per-namespace declarations
├── enums.ts            # (when using `#[ts(const_enum)]` / `#[ts(meta(...))]`)
├── vite-env.d.ts       # (when `vite_env(true)`) `ImportMetaEnv` augmentation
├── routes/             # (when `routes(true)`) Wayfinder-style route functions & `.form()`
└── broadcast.ts        # (when using `#[derive(InertiaBroadcast)]` / `.broadcast_channel(...)`)
```

### 4. Annotate models, enums, and DTOs with `#[derive(TsType)]`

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

/// Lifecycle state of a blog post.
#[derive(Clone, Copy, serde::Serialize, TsType)]
#[serde(rename_all = "snake_case")]
#[ts(const_enum, meta(label, color))]
pub enum PostStatus {
    /// Not yet published.
    Draft,
    /// Visible to readers.
    Published,
}

impl PostStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Published => "Published",
        }
    }

    pub fn color(self) -> &'static str {
        match self {
            Self::Draft => "gray",
            Self::Published => "green",
        }
    }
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

### 5. Define typed pages, shared props, flash data, form inputs, and broadcasts

```rust
use laravel::event::Event;
use laravel::http::Request;
use laravel::inertia::{self, Page, Props};
use laravel::pagination::Paginator;
use laravel_inertia_types::{
    Deferred, InertiaBroadcast, InertiaFlash, InertiaInput, InertiaPage, InertiaShared,
    OmitIfNone, PageExt, Scroll, defer, scroll,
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
#[ts(route = "posts::index")]
pub struct PostsIndexProps {
    pub posts: Scroll<Paginator<Post>>,
    pub stats: Deferred<Vec<i64>>,
    pub banner: OmitIfNone<String>,
    #[inertia(omit_if_none)]
    pub notice: Option<String>,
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

#[derive(Event, InertiaBroadcast)]
#[event(broadcast(private = "posts.{post_id}", name = "post.published"))]
pub struct PostPublished {
    pub post_id: i64,
    pub title: String,
}
```

If `#[page("...")]` is omitted on `#[derive(InertiaPage)]`, the component name defaults to the struct name with a trailing `Props` or `Page` suffix removed (e.g., `DashboardProps` → `"Dashboard"`).

### 6. Development (`laravel dev`) & Production Builds

**During `laravel dev` (automatic):**

When `APP_ENV=local` and `auto_generate` is enabled (the default), `app::configure().with_auto_generated_types().run()` in `src/main.rs` automatically regenerates all of your TypeScript files (including `routes/`) in a background thread every time `laravel dev` rebuilds and restarts `serve`.

- **Fail-fast local guard:** If `auto_generate` is enabled in `APP_ENV=local` and you start `serve` without calling `.with_auto_generated_types()`, `InertiaTypesServiceProvider::boot` fails with an error so the missing call is caught immediately. If you prefer manual CLI-only generation, set `.auto_generate(false)` or `INERTIA_TYPES_AUTO_GENERATE=false`.
- Unchanged files are **not** rewritten to disk, so Vite HMR stays quiet when Rust edits don't change your types.
- Stale `.ts` / `.d.ts` files inside `output_dir` are pruned automatically.
- `output_dir/.gitignore` is automatically created with `*` so every generated file and subdirectory is gitignored. Disable anytime with `.gitignore(false)`, `INERTIA_TYPES_GITIGNORE=false`, or `--no-gitignore`.
- Other CLI commands (such as `inertia:types --check`, `route:list`, or `migrate`) and non-local environments (`testing`, `staging`, `production`) never auto-write or error on boot.

**Manual CLI & production builds / CI:**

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

For production builds:
- **Default (gitignored `generated/`):** run `cargo run -- inertia:types` before `vite build` in your build script or Dockerfile.
- **If you prefer to commit generated files:** set `.gitignore(false)` (or `INERTIA_TYPES_GITIGNORE=false`) and run `cargo run -- inertia:types --check` in CI before `tsc --noEmit` and `vite build`.

### 7. Consume in TypeScript / React / Vue / Svelte

```ts
import { router, useForm, usePage } from '@inertiajs/react';
import {
    BroadcastChannels,
    BroadcastEvents,
    PostStatus,
    PostStatusMeta,
    routes,
    type OwnPageProps,
    type PageProps,
    type PostsQuery,
    type RegisterInput,
} from '@/types/generated';

export default function PostsIndex({ app_name, posts, stats, banner }: PageProps<'Posts/Index'>) {
    // `PageProps<K>` includes `SharedProps` automatically; use `OwnPageProps<K>` for page-only props.
    // `usePage().props`, `usePage().flash`, and `errorValueType` augment `@inertiajs/core` automatically.
    const { flash } = usePage<PageProps<'Posts/Index'>>();

    // Runtime const enums & metadata tables
    const label = PostStatusMeta[PostStatus.Published].label; // 'Published'

    // Wayfinder-style route helpers with strongly-typed query params & `.withComponent()`
    const nextPage = routes.posts.index.withComponent({ query: { q: 'rust', page: 2 } });
    const updateForm = routes.posts.update.form(42); // { action: '/posts/42?_method=PATCH', method: 'post' }

    // Typed Reverb / Echo channels & events (plus global `Events` augmentation)
    const channel = BroadcastChannels.posts(42); // { kind: 'private', name: 'posts.42' }
    const eventName = BroadcastEvents.PostPublished; // 'post.published'

    // Typed Vite env vars (when `vite_env(true)`)
    const viteAppName = import.meta.env.VITE_APP_NAME;
}
```

## Typed Form & Query Inputs (`#[derive(InertiaInput)]`)

Place `#[derive(InertiaInput)]` directly **below** `#[laravel::input]` or `#[laravel::query]` to register request payloads for automatic TypeScript generation—even when no `InertiaPage` references them:

```rust
use laravel::hash::Password;
use laravel::http::{Redirect, UploadedFile};
use laravel::validation::{Sometimes, Valid};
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
#[ts(route = "posts::index")]
pub struct PostsQuery {
    #[default]
    pub q: String,
    #[default = 1]
    pub page: u32,
}
```

- **Auto-registered via `inventory`:** Concrete input structs are emitted automatically by `inertia:types`. Generic input structs (e.g. `RangeInput<T>`) are emitted whenever referenced.
- **Inertia `useForm` & `RequestPayload` compatible (`export type`):** `InertiaInput` structs — and any object structs transitively referenced by them — emit as `export type Name = { ... };` so they carry TypeScript's implicit index signature and satisfy `useForm<T>()`, `router.get()`, `router.post()`, and `<Form<T>>` with zero casts.
- **Optional inputs & confirmations:** `Sometimes<T>`, `#[default]` / `#[serde(default)]`, and `#[validate(confirmed)]` (`<field>_confirmation`) are handled automatically.
- **Strongly-typed route queries:** Annotating a query struct with `#[ts(route = "posts::index")]` binds `RouteQueryOptions<PostsQuery>` directly onto the generated route helper.

## Namespaces & Multi-File Output

Prevent name collisions across modules using `#[ts(namespace = "...")]` (including nested namespaces like `"Admin.Billing"`):

```rust
#[derive(TsType)]
#[ts(namespace = "Orders")]
pub enum Status {
    Draft,
    Paid,
}

#[derive(TsType)]
#[ts(namespace = "Billing")]
pub enum Status {
    Open,
    Settled,
}
```

- **Default (`multi_file = false`):** Emits inline `export namespace Orders { ... }` blocks inside `inertia.d.ts`.
- **Multi-file (`multi_file = true`):** Splits each top-level namespace into `namespaces/<name>.d.ts` with automatic cross-file `import type` statements while keeping consumer types (`Orders.Status`, `Billing.Status`) 100% identical.

## Runtime `as const` Enums & Metadata (`enums.ts`)

Annotate any unit enum with `#[ts(const_enum)]` (and optionally `#[ts(meta(method1, method2))]`) to emit runtime objects, values arrays, and metadata lookup tables in `enums.ts`:

```ts
// Generated in `enums.ts` and re-exported from `index.ts`:
export const PostStatus = {
    /** Not yet published. */
    Draft: 'draft',
    /** Visible to readers. */
    Published: 'published',
} as const;

export type PostStatus = (typeof PostStatus)[keyof typeof PostStatus];

export const PostStatusValues = ['draft', 'published'] as const;

export const PostStatusMeta = {
    draft: { color: 'gray', label: 'Draft' },
    published: { color: 'green', label: 'Published' },
} as const;
```

## Typed Vite Environment Variables (`vite-env.d.ts`)

Enable `.vite_env(true)` (or `INERTIA_TYPES_VITE_ENV=true`) to scan `.env.example` and `.env` for `VITE_*` keys and emit an ambient `vite-env.d.ts` (referenced automatically from `index.ts`):

```ts
/// <reference types="vite/client" />

interface ImportMetaEnv {
    readonly VITE_APP_NAME: string;
    readonly VITE_REVERB_APP_KEY: string;
}

interface ImportMeta {
    readonly env: ImportMetaEnv;
}
```

## Wayfinder-Style Typed Routes (`routes/`)

Enable `.routes(true)` (or `INERTIA_TYPES_ROUTES=true`) to generate callable TypeScript route helpers from `Application::routes()`:

- Supports scalar, `{ id }` / `{ slug }` model-bound objects, tuple, and named parameter arguments (`routes.posts.show(42)` or `routes.posts.show(post)`).
- Provides `.url()`, per-HTTP-method helpers (`.get()`, `.post()`, etc.), `.form()` with automatic `_method` spoofing for `PUT`/`PATCH`/`DELETE`, `query` / `mergeQuery` bracket-notation serialization, and `setUrlDefaults()` / `resetUrlDefaults()`.
- Link a `#[derive(InertiaInput)]` query struct or `#[derive(InertiaPage)]` component to a handler with `#[ts(route = "posts::index")]` for strongly-typed `RouteQueryOptions<PostsQuery>` and Inertia v3 `.withComponent()` instant visits.
- `app::configure().with_auto_generated_types().run()` in `src/main.rs` automatically includes `routes/` on every `laravel dev` server startup.

## Broadcast Channels & Events (`broadcast.ts`)

Place `#[derive(InertiaBroadcast)]` alongside `#[derive(Event)]` + `#[event(broadcast(...))]` (and optionally register ad-hoc channels via `.broadcast_channel(BroadcastChannelKind::Private, "users.{id}")`):

- Channel template parameter types are inferred directly from the Rust struct's fields (including private fields).
- Emits `BroadcastChannels`, `BroadcastEvents`, `BroadcastEventPayloads`, and `declare global { interface Events { ... } }` for `@laravel/echo-react` / `@laravel/echo-vue`.

## Built-in Type Mappings

`TsType` is implemented out of the box for Rust `std` types and `laravel-rust` 0.4 types:

| Rust / `laravel-rust` Type | Emitted TypeScript | Configurable Replacement Key |
| --- | --- | --- |
| `bool` | `boolean` | — |
| `i8..i32`, `u8..u32`, `isize`, `usize`, `f32`, `f64`, `NonZeroI8..Isize`, `NonZeroU8..Usize` | `number` | — |
| `i64`, `u64`, `i128`, `u128`, `NonZeroI64`, `NonZeroU64`, `NonZeroI128`, `NonZeroU128` | `number` (or `bigint` with `LargeInt::BigInt`) | — |
| `char`, `str`, `String`, `Cow<str>` | `string` | — |
| `Option<T>` | `T \| null` | — |
| `Vec<T>`, `VecDeque<T>`, `[T]`, `[T; N]`, `HashSet<T>`, `BTreeSet<T>`, `IndexSet<T>` | `Array<T>` | — |
| `HashMap<K, V>`, `BTreeMap<K, V>`, `IndexMap<K, V>` | `Record<K, V>` | — |
| `Box<T>`, `Arc<T>`, `Rc<T>`, `&T`, `&mut T` | `T` | — |
| Tuples `(T0, ...)` (up to 12 elements) / `()` | `[T0, ...]` / `null` | — |
| `serde_json::Value` / `serde_json::Map<String, Value>` | `unknown` / `Record<string, unknown>` | `"Value"` |
| `IpAddr`, `Ipv4Addr`, `Ipv6Addr`, `Path`, `PathBuf` | `string` | `"IpAddr"`, `"Ipv4Addr"`, `"Ipv6Addr"`, `"Path"`, `"PathBuf"` |
| `Timestamp`, `ZonedDateTime`, `civil::DateTime`, `civil::Date`, `civil::Time`, `Span`, `SignedDuration` | `string` | `"Timestamp"`, `"ZonedDateTime"` / `"Zoned"`, `"DateTime"`, `"Date"`, `"Time"`, `"Span"`, `"SignedDuration"` |
| `Decimal`, `Uuid`, `Ulid`, `Html`, `Password` | `string` | `"Decimal"`, `"Uuid"`, `"Ulid"`, `"Html"`, `"Password"` |
| `UploadedFile` | `File` | `"UploadedFile"` |
| `Sometimes<T>` | `field?: T` | — |
| `Json<T>` | `T` | — |
| `Vector` | `Array<number>` | `"Vector"` |
| `MorphType<E>` / `MorphKey<E>` | `string` / `{ type: string; id: K }` | `"MorphType"` |
| `Paginator<T>`, `SimplePaginator<T>`, `CursorPaginator<T>` | Generic interfaces (emitted only when referenced) | — |
| `HasOne<T>`, `BelongsTo<T>`, `MorphOne<T>`, `HasOneThrough<T>` | `rel?: T`, `rel_count?: number`, `rel_exists?: boolean` | — |
| `MorphTo<T>` | `rel?: T` | — |
| `HasMany<T>`, `MorphMany<T>`, `HasManyThrough<T>` | `rel?: Array<T>`, `rel_count?: number`, `rel_exists?: boolean` | — |
| `BelongsToMany<T, J>`, `MorphToMany<T, J>`, `MorphedByMany<T, J>` | `rel?: Array<T & { join: J }>`, `rel_count?: number`, `rel_exists?: boolean` | — |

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

## Attributes & Escape Hatches

- **Serde attributes respected:** `#[serde(rename = "...", rename_all = "...", skip, skip_serializing, skip_serializing_if = "Option::is_none", flatten, tag = "...", content = "...", untagged, transparent)]` (plus `skip_deserializing`, `default`, `rename(deserialize = "...")`, and `rename_all(deserialize = "...")` on `#[derive(InertiaInput)]`).
- **Validation & query attributes (`#[derive(InertiaInput)]`):** `#[default]`, `#[default = ...]`, and `#[validate(confirmed)]`.
- **TypeScript attributes (`#[ts(...)]`):**
  - `#[ts(rename = "...")]` on structs, enums, variants, or fields
  - `#[ts(namespace = "Orders")]` / `#[ts(namespace = "Admin.Orders")]` on structs or enums
  - `#[ts(const_enum)]` and `#[ts(meta(label, color))]` on unit enums
  - `#[ts(route = "posts::index")]` on `#[derive(InertiaInput)]` or `#[derive(InertiaPage)]`
  - `#[ts(type = "'light' | 'dark'")]`, `#[ts(optional)]`, `#[ts(skip)]` on fields
- **Broadcast attributes (`#[derive(InertiaBroadcast)]`):**
  - Reads `#[event(broadcast(public = "...", private = "...", presence = "...", name = "..."))]` directly (or `#[broadcast(...)]`).
- **Inertia prop attributes:**
  - `#[inertia(omit_if_none)]` on `Option<T>` fields to omit the key from `Props` when `None` and emit `field?: T` instead of `field: T | null`

## Configuration & Environment Variables

`InertiaTypesConfig` can be configured in code via `with_config` or through environment variables:

| Option | Env Variable | Default |
| --- | --- | --- |
| `output_dir` | `INERTIA_TYPES_OUTPUT_DIR` | `resources/js/types/generated` |
| `large_int` | `INERTIA_TYPES_LARGE_INT` (`number` \| `bigint`) | `number` |
| `all_errors` | `INERTIA_TYPES_ALL_ERRORS` (`true` \| `false`) | `false` |
| `jsdoc` | `INERTIA_TYPES_JSDOC` (`true` \| `false`) | `true` |
| `multi_file` | `INERTIA_TYPES_MULTI_FILE` (`true` \| `false`) | `false` |
| `vite_env` | `INERTIA_TYPES_VITE_ENV` (`true` \| `false`) | `false` |
| `vite_env_prefix` | `INERTIA_TYPES_VITE_ENV_PREFIX` | `VITE_` |
| `vite_env_files` | — | `[".env.example", ".env"]` |
| `vite_env_process` | `INERTIA_TYPES_VITE_ENV_PROCESS` (`true` \| `false`) | `false` |
| `routes` | `INERTIA_TYPES_ROUTES` (`true` \| `false`) | `false` |
| `broadcast_channel(kind, pattern)` | — | `[]` |
| `auto_generate` | `INERTIA_TYPES_AUTO_GENERATE` (`true` \| `false`) | `true` |
| `gitignore` | `INERTIA_TYPES_GITIGNORE` (`true` \| `false`) | `true` |
| `replace(name, ts)` | — | `{}` |

## License

MIT
