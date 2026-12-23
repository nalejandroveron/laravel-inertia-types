# Pages, Shared Props, Flash & Typed Wrappers

`laravel-inertia-types` turns your Inertia page props, shared props, flash payloads, and reusable prop structs into compile-time checked Rust types and generated TypeScript definitions (`InertiaPages`, `PageProps<K>`, `OwnPageProps<K>`, and `@inertiajs/core` module augmentation).

## Defining Pages (`#[derive(InertiaPage)]`)

Derive `InertiaPage` on a struct to implement `TsType`, `IntoProps`, `IntoProp`, and `InertiaPage`, and automatically register the page into `InertiaPages`:

```rust
use laravel::inertia::Page;
use laravel::pagination::Paginator;
use laravel_inertia_types::{Deferred, InertiaPage, OmitIfNone, Scroll, defer, scroll};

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

pub async fn index(posts: Paginator<Post>) -> Page {
    laravel_inertia_types::render(PostsIndexProps {
        posts: scroll(posts),
        stats: defer(|| async { vec![10, 20, 30] }),
        banner: OmitIfNone::some("Welcome!".into()),
        notice: None,
    })
}
```

- **Component name**: Set explicitly via `#[page("Posts/Index")]` (or `#[page(component = "Posts/Index")]`). If omitted, it defaults to the struct name with a trailing `Props` or `Page` suffix stripped (e.g., `DashboardProps` → `"Dashboard"`).
- **Rendering helpers**: Call `laravel_inertia_types::render(props)` or `inertia.render_page(props)` (via `InertiaExt`) to render using the compile-time `COMPONENT` name without repeating string literals.
- **Instant visits (Inertia v3)**: Add `#[ts(route = "posts::index")]` (repeatable) to attach `.component` and `.withComponent()` to the matching generated route helper (see [Wayfinder-Style Typed Routes](routes.md)).
- **Concrete structs only**: `#[derive(InertiaPage)]` requires a non-generic struct so it can auto-register via `inventory`.

## Shared Props (`#[derive(InertiaShared)]`)

Derive `InertiaShared` on your application's shared props struct and pass it to `laravel_inertia_types::shared(...)` inside `HandleInertiaRequests::share`:

```rust
use laravel::inertia::Props;
use laravel_inertia_types::{InertiaShared, shared};

#[derive(InertiaShared)]
pub struct SharedProps {
    pub app_name: String,
    pub auth_user: Option<User>,
}

// Inside HandleInertiaRequests::share:
let props: Props = shared(SharedProps {
    app_name: "My App".into(),
    auth_user,
})?;
```

When a shared props struct is registered:
- `PageProps<K>` automatically intersects `SharedProps & InertiaPages[K]` (while `OwnPageProps<K>` stays page-only).
- `@inertiajs/core`'s `InertiaConfig` is augmented with `sharedPageProps: SharedProps`.

## Typed Flash Data (`#[derive(InertiaFlash)]`)

Derive `InertiaFlash` on your flash payload struct to type-check both Rust calls and `usePage().flash` in TypeScript:

```rust
use laravel::inertia::Page;
use laravel_inertia_types::{InertiaFlash, PageExt, flash};

#[derive(InertiaFlash, Default)]
pub struct FlashData {
    pub toast: Option<String>,
    pub error: Option<String>,
}

// Flash to the current request session:
flash(FlashData {
    toast: Some("Post saved.".into()),
    ..Default::default()
})?;

// Or attach directly onto a Page response:
let page: Page = laravel_inertia_types::render(props).flash_typed(FlashData {
    toast: Some("Post created.".into()),
    ..Default::default()
});
```

- `Option<T>` fields on `#[derive(InertiaFlash)]` are automatically omitted when `None` (both at runtime and in TypeScript as `field?: T`).
- `@inertiajs/core`'s `InertiaConfig` is augmented with `flashDataType: FlashData`.

## Reusable Prop Structs (`#[derive(InertiaProps)]`)

Use `#[derive(InertiaProps)]` for nested or shared prop groups that are not standalone pages. It implements `TsType`, `IntoProps`, `IntoProp`, and `IntoTypedProp<false>`, and works both as a nested field and with `#[serde(flatten)]`:

```rust
use laravel_inertia_types::{InertiaPage, InertiaProps};

#[derive(InertiaProps)]
pub struct PaginationMeta {
    pub total: usize,
    pub per_page: usize,
}

#[derive(InertiaPage)]
#[page("Reports/Show")]
pub struct ShowReportProps {
    pub title: String,
    #[serde(flatten)]
    pub meta: PaginationMeta,
}
```

## Typed Inertia Prop Wrappers (`TypedProp`)

`TypedProp<T, const OPTIONAL: bool = false>` wraps `laravel::inertia::Prop` and encodes at compile time whether a prop is omitted on initial load:

- Required props (`OPTIONAL = false`) emit `field: T`.
- Optional/deferred props (`OPTIONAL = true`) emit `field?: T`.
- Type-state transitions (`.deferred()`, `.group(...)`, `.optional()`, `.into_optional()`) change `OPTIONAL` to `true`, so the Rust compiler rejects assigning `defer(...)`, `optional(...)`, or `.deferred()` to a required field.

### Aliases & Constructors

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
| `OmitIfNone<T>` | `true` | `field?: T` | `OmitIfNone::some`, `OmitIfNone::none`, `OmitIfNone::new` |

Async constructors (`lazy`, `defer`, `optional`, `once`, `scroll_with`) automatically unwrap both plain `T` and fallible `Result<T, E>` callbacks via `TypedLoaded` / `TypedLoadedPage`.

### Chainable Modifiers

All `laravel::inertia::Prop` modifiers are available directly on `TypedProp<T, OPTIONAL>`:

- **Type-state transitions (`OPTIONAL -> true`)**: `.deferred()`, `.group(name)`, `.optional()`, `.into_optional()` (widens a required prop into an optional slot for conditional branches)
- **Error recovery & reload behavior**: `.rescue()`, `.always()`
- **Merging & infinite scroll**: `.merge()`, `.deep_merge()`, `.append()`, `.prepend()`, `.append_at(path)`, `.prepend_at(path)`, `.match_on(key)`, `.wrapper(key)`
- **Client caching (`once`)**: `.once()`, `.once_as(key)`, `.until(ttl)`, `.fresh()`, `.fresh_if(cond)`
- **Live updates**: `.live(listeners)`, `.throttle(duration)`
- **Conditional chaining**: `.when(cond, |p| ...)`

### Omitting `None` Keys (`OmitIfNone<T>` vs `#[inertia(omit_if_none)]`)

By default, an `Option<T>` field on a page or prop struct serializes `None` as JSON `null` (`field: T | null`). To omit the key completely when `None` (emitting `field?: T` in TypeScript), either:

1. Wrap the field type in `OmitIfNone<T>`, or
2. Annotate an `Option<T>` field with `#[inertia(omit_if_none)]` (or `#[serde(skip_serializing_if = "Option::is_none")]`).

## Generated TypeScript & `@inertiajs/core` Augmentation

`inertia.d.ts` emits `InertiaPages`, `OwnPageProps<K>`, `PageProps<K>`, and augments `@inertiajs/core` automatically whenever shared props, flash data, or `all_errors(true)` are configured:

```ts
export interface InertiaPages {
    'Posts/Index': PostsIndexProps;
}

export type OwnPageProps<K extends keyof InertiaPages> = InertiaPages[K];

export type PageProps<K extends keyof InertiaPages> = SharedProps & InertiaPages[K];

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: SharedProps;
        flashDataType: FlashData;
        // Emitted when `InertiaTypesConfig::all_errors(true)` is enabled:
        errorValueType: string[];
    }
}
```

### Consuming in Frontend Components

```ts
import { usePage } from '@inertiajs/react';
import type { OwnPageProps, PageProps } from '@/types/generated';

export default function PostsIndex({ app_name, posts, stats, banner }: PageProps<'Posts/Index'>) {
    // `usePage().props`, `usePage().flash`, and `usePage().props.errors` are typed automatically.
    const { flash } = usePage<PageProps<'Posts/Index'>>();
    // Use `OwnPageProps<'Posts/Index'>` when you only want the page's own fields.
}
```

---

[Back to README](../README.md)
