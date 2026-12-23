# Wayfinder-Style Typed Routes (`routes/`)

Enable `.routes(true)` (or `INERTIA_TYPES_ROUTES=true`) to generate callable TypeScript route helpers and `.form()` definitions directly from `Application::routes()`.

## Enabling Route Generation

```rust
use laravel_inertia_types::{InertiaTypesConfig, InertiaTypesServiceProvider};

config
    .section_mut::<InertiaTypesConfig>()
    .routes(true);
```

When `.with_auto_generated_types()` is wired in `src/main.rs`, `routes/` is regenerated automatically alongside `inertia.d.ts` on every `laravel dev` startup.

## Module Tree & Naming

`laravel-inertia-types` inspects `Application::routes()` and mirrors your Rust handler module structure under `routes/`, stripping the crate name and conventional HTTP prefixes (`http`, `handlers`, `controllers`, `actions`, `routes`):

- `my_app::http::handlers::posts::index` → `routes/posts.ts` (`routes.posts.index`)
- `my_app::http::handlers::admin::users::show` → `routes/admin/users.ts` (`routes.admin.users.show`)
- Internal framework routes (`laravel::*`, `laravel_*`), closures (`{{closure}}`), redirects, and fallbacks are filtered out automatically.
- `routes/wayfinder.ts` provides the tiny shared runtime (`queryParams`, `setUrlDefaults`, `resetUrlDefaults`, `RouteDefinition`, `RouteFormDefinition`, `RouteQueryOptions`).
- `index.ts` re-exports the whole tree as `export * as routes from './routes';`.

## Route Helper API

Each generated route helper is callable and exposes URL, HTTP method, and HTML form builders:

```ts
import { routes } from '@/types/generated';

// Direct call -> { url: '/posts/42', method: 'get' }
routes.posts.show(42);

// URL string only -> '/posts/42'
routes.posts.show.url(42);

// Per-HTTP-method helpers
routes.posts.show.get(42);
routes.posts.show.head(42);

// HTML / Inertia <Form> helpers with automatic `_method` spoofing for PUT/PATCH/DELETE
routes.posts.store.form();     // { action: '/posts', method: 'post' }
routes.posts.update.form(42);  // { action: '/posts/42?_method=PATCH', method: 'post' }
routes.posts.destroy.form(42); // { action: '/posts/42?_method=DELETE', method: 'post' }
```

### Parameter Argument Styles

Route parameters (including URI parameters, custom `{post:slug}` bindings, optional segments `{page?}`, and `.domain("{tenant}.example.com")` parameters) accept multiple argument styles:

- **Scalar** (single-param routes): `routes.posts.show(42)`
- **Model-bound object**: `routes.posts.show(post)` (reads `post.id` for `{post}`, or `post.slug` for `{post:slug}`)
- **Positional tuple**: `routes.posts.comments.show([post, comment])`
- **Named object**: `routes.posts.comments.show({ post: 42, comment: 7 })`

### Query Strings (`query` & `mergeQuery`)

Pass `RouteQueryOptions` as the final argument to serialize query parameters (including nested objects, arrays with `key[]`, and booleans as `1`/`0`):

```ts
// Fresh query string
routes.posts.index.url({ query: { q: 'rust', page: 2 } });
// '/posts?q=rust&page=2'

// Merge with current `window.location.search` (passing `null`/`undefined` removes a key)
routes.posts.index.url({ mergeQuery: { page: 3, tag: null } });
```

### URL Defaults

Set global defaults for shared route or domain parameters (such as `{tenant}` or `{locale}`) from `routes/wayfinder`:

```ts
import { resetUrlDefaults, setUrlDefaults } from '@/types/generated/routes/wayfinder';

setUrlDefaults({ tenant: 'acme' });
routes.dashboard.index.url(); // uses `tenant = 'acme'` automatically

resetUrlDefaults();
```

## Strongly-Typed Queries & Inertia v3 Instant Visits (`#[ts(route = "...")]`)

Link a `#[derive(InertiaInput)]` query struct or a `#[derive(InertiaPage)]` component to one or more route handlers using `#[ts(route = "...")]` (matches an exact handler path or a `::`-bounded suffix such as `"posts::index"`):

```rust
use laravel_inertia_types::{InertiaInput, InertiaPage};

#[laravel::query]
#[derive(InertiaInput)]
#[ts(route = "posts::index")]
pub struct PostsQuery {
    #[default]
    pub q: String,
    #[default = 1]
    pub page: u32,
}

#[derive(InertiaPage)]
#[page("Posts/Index")]
#[ts(route = "posts::index")]
pub struct PostsIndexProps {
    pub posts: Vec<Post>,
}
```

Linking unlocks:
- **Typed `RouteQueryOptions<PostsQuery>`** on `routes.posts.index(...)`, `.url(...)`, `.get(...)`, and `.form(...)`.
- **`.component` & `.withComponent()`** on the route helper for Inertia v3 instant visits:

```ts
// Strongly-typed query + Inertia v3 component metadata:
// { url: '/posts?q=rust&page=2', method: 'get', component: 'Posts/Index' }
const visit = routes.posts.index.withComponent({ query: { q: 'rust', page: 2 } });
```

---

[Back to README](../README.md)
