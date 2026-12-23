# Models, DTOs, Type Mappings & Namespaces

`#[derive(TsType)]` generates TypeScript declarations matching `laravel-rust` 0.5's runtime JSON serialization for `#[model]` structs, `#[join_row]` pivots, `#[morph]` unions, enums, and plain DTOs—with zero external TypeScript codegen dependencies.

## Models, Relations, Join Rows & Morph Unions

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

> Model, relation, `Json<T>`, and `CursorPaginator<T>` support activates automatically whenever your application enables a `laravel-rust` database driver feature (`database-sqlite`, `database-postgres`, or `database-mysql`)—no extra feature flag is needed on `laravel-inertia-types`.

Relations emit optional properties matching `laravel-rust`'s eager-loading and aggregate conventions (including `#[serde(rename_all)]` on `_count` and `_exists` keys):

- `HasOne<T>`, `BelongsTo<T>`, `MorphOne<T>`, `HasOneThrough<T>` → `rel?: T`, `rel_count?: number`, `rel_exists?: boolean`
- `MorphTo<T>` → `rel?: T`
- `HasMany<T>`, `MorphMany<T>`, `HasManyThrough<T>` → `rel?: Array<T>`, `rel_count?: number`, `rel_exists?: boolean`
- `BelongsToMany<T, J>`, `MorphToMany<T, J>`, `MorphedByMany<T, J>` → `rel?: Array<T & { join: J }>`, `rel_count?: number`, `rel_exists?: boolean`

## Built-in Type Mappings

`TsType` is implemented out of the box for Rust `std` types, `serde_json`, and `laravel-rust` 0.5 types. Types with a replacement key can be overridden globally via `InertiaTypesConfig::replace(key, ts_expr)`.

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

### Custom Type Replacements

Override any built-in replacement key or user-defined type name in `InertiaTypesConfig`:

```rust
config
    .section_mut::<InertiaTypesConfig>()
    .replace("Timestamp", "IsoTimestamp")
    .replace("Decimal", "string");
```

## Attributes & Escape Hatches

### Serde Attributes

`#[derive(TsType)]` respects standard `#[serde(...)]` attributes:

- **Container**: `rename = "..."`, `rename_all = "..."`, `tag = "..."`, `content = "..."`, `untagged`, `transparent`
- **Field**: `rename = "..."`, `skip`, `skip_serializing`, `skip_serializing_if = "Option::is_none"` (emits `field?: T`), `flatten`
- **Variant**: `rename = "..."`, `rename_all = "..."`, `skip`, `skip_serializing`, `untagged`

(`#[derive(InertiaInput)]` additionally respects `skip_deserializing`, `default`, `rename(deserialize = "...")`, and `rename_all(deserialize = "...")`; see [Typed Form & Query Inputs](inputs.md).)

### `#[ts(...)]` Attributes

| Scope | Attribute | Effect |
| --- | --- | --- |
| Container | `#[ts(rename = "...")]` | Override the emitted TypeScript type name |
| Container | `#[ts(namespace = "Orders")]` / `"Admin.Orders"` | Place the declaration inside a TypeScript namespace |
| Container (unit enum) | `#[ts(const_enum)]` / `#[ts(meta(...))]` | Emit runtime `as const` objects & metadata in `enums.ts` (see [Runtime `as const` Enums](const-enums.md)) |
| Container (`InertiaInput` / `InertiaPage`) | `#[ts(route = "posts::index")]` | Bind query type or Inertia page component to a generated route (see [Wayfinder-Style Typed Routes](routes.md)) |
| Field | `#[ts(type = "'light' \| 'dark'")]` | Override the emitted TypeScript type expression |
| Field | `#[ts(rename = "...")]` | Override the emitted property name |
| Field | `#[ts(optional)]` | Mark the property optional (`field?: ...`) |
| Field | `#[ts(skip)]` | Omit the field from the generated TypeScript declaration |
| Variant | `#[ts(rename = "...")]` | Override the emitted variant name |
| Variant | `#[ts(skip)]` | Omit the variant from the generated union |

### JSDoc & `@see` Source Links

Rust `///` doc comments on structs, enums, variants, and fields are preserved as JSDoc comments in generated files, alongside `@see path/to/file.rs:line` jump-to-source annotations. Disable with `.jsdoc(false)` or `INERTIA_TYPES_JSDOC=false`.

## Namespaces & Multi-File Output

Prevent name collisions across modules using `#[ts(namespace = "...")]` (including nested dot-separated namespaces such as `"Admin.Billing"`):

```rust
use laravel_inertia_types::TsType;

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

- **Default (`multi_file = false`)**: Emits inline `export namespace Orders { ... }` blocks inside `inertia.d.ts`.
- **Multi-file (`multi_file = true` / `INERTIA_TYPES_MULTI_FILE=true`)**: Splits each top-level namespace into `namespaces/<name>.d.ts` with automatic cross-file `import type` statements while keeping consumer types (`Orders.Status`, `Billing.Status`) identical.

---

[Back to README](../README.md)
