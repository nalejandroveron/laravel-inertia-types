# Typed Form & Query Inputs (`#[derive(InertiaInput)]`)

Place `#[derive(InertiaInput)]` directly **below** `#[laravel::input]` or `#[laravel::query]` to register request payloads for automatic TypeScript generation—even when no `InertiaPage` references them.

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
#[ts(route = "posts::index")]
pub struct PostsQuery {
    #[default]
    pub q: String,
    #[default = 1]
    pub page: u32,
}
```

## How Input Codegen Works

- **Auto-registered via `inventory`**: Every concrete `#[derive(InertiaInput)]` struct is emitted automatically by `inertia:types` without needing to be referenced by a page. Generic input structs (e.g. `RangeInput<T>`) are emitted whenever referenced.
- **Inertia `useForm` & `RequestPayload` compatible (`export type`)**: `InertiaInput` structs—and any object structs transitively referenced by them—emit as `export type Name = { ... };` rather than `export interface`. TypeScript gives `type` aliases an implicit index signature, so they satisfy `useForm<T>()`, `router.get()`, `router.post()`, and `<Form<T>>` with zero type casts.
- **Input-specific field semantics**:
  - `Sometimes<T>` emits an optional property (`field?: T`).
  - `#[default]`, `#[default = ...]`, and `#[serde(default)]` emit optional properties (`field?: T`).
  - `#[validate(confirmed)]` automatically emits a sibling `<field>_confirmation` field matching the field's type and optionality.
  - `UploadedFile` maps to `File`; `Password` maps to `string`.
- **Deserialize-side serde attributes**: Unlike `#[derive(TsType)]` (which follows serialization), `#[derive(InertiaInput)]` follows deserialization—honoring `#[serde(skip_deserializing)]`, `#[serde(rename(deserialize = "..."))]`, `#[serde(rename_all(deserialize = "..."))]`, and `#[serde(default)]`.

## Linking Query Structs to Typed Routes

Annotate a `#[laravel::query]` struct with `#[ts(route = "posts::index")]` (repeatable for multiple handlers) to bind `RouteQueryOptions<PostsQuery>` directly onto the matching Wayfinder route helper:

```rust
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

Route patterns match either an exact handler path or a `::`-bounded suffix (e.g. `"posts::index"` matches `"my_app::http::handlers::posts::index"`). See [Wayfinder-Style Typed Routes](routes.md) for details.

## Generated TypeScript & Frontend Usage

For the Rust structs above, `inertia.d.ts` emits:

```ts
export type RegisterInput = {
    email: string;
    password: string;
    password_confirmation: string;
    bio?: string | null;
    avatar: File | null;
};

export type PostsQuery = {
    q?: string;
    page?: number;
};
```

Consume them directly with Inertia's `useForm` and typed route helpers with zero casts:

```ts
import { router, useForm } from '@inertiajs/react';
import { routes, type RegisterInput } from '@/types/generated';

const form = useForm<RegisterInput>({
    email: '',
    password: '',
    password_confirmation: '',
    avatar: null,
});

// Query params are type-checked against `PostsQuery`:
router.get(routes.posts.index.url({ query: { q: 'rust', page: 2 } }));
```

---

[Back to README](../README.md)
