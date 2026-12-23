# Runtime `as const` Enums & Metadata (`enums.ts`)

Annotate any unit enum with `#[ts(const_enum)]`—and optionally `#[ts(meta(method1, method2))]`—to emit runtime objects, ordered value arrays, and metadata lookup tables in `enums.ts` (automatically re-exported from `index.ts`).

## Annotating Unit Enums

```rust
use laravel_inertia_types::TsType;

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
```

- `#[ts(meta(...))]` automatically enables `#[ts(const_enum)]`; each listed identifier must be a zero-argument method on the enum returning a `serde::Serialize` value.
- `#[ts(const_enum)]` unit enums auto-register via `inventory`, so they are emitted in `enums.ts` even if not directly referenced by a page struct.
- Respects `#[serde(rename_all = "...")]`, per-variant `#[serde(rename = "...")]` / `#[ts(rename = "...")]`, `#[serde(skip)]` / `#[ts(skip)]`, and `///` doc comments on the enum and its variants.

## Generated `enums.ts` Output

```ts
// Generated in `enums.ts` and re-exported from `index.ts`:

/** Lifecycle state of a blog post. */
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

Root-level const enums export both the runtime object and its union type from `enums.ts` (and `inertia.d.ts` imports the type from `./enums` when referenced) so `index.ts` has no duplicate exports.

## Consuming in TypeScript

```ts
import {
    PostStatus,
    PostStatusMeta,
    PostStatusValues,
    type PostStatus as PostStatusType,
} from '@/types/generated';

const status: PostStatusType = PostStatus.Published;
const badgeLabel = PostStatusMeta[status].label; // 'Published'
const badgeColor = PostStatusMeta[status].color; // 'green'

// Iterate over all serialized wire values for select dropdowns or filters:
const options = PostStatusValues.map((value) => ({
    value,
    label: PostStatusMeta[value].label,
}));
```

---

[Back to README](../README.md)
