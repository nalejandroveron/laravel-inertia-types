# Reverb / Echo Broadcasts (`broadcast.ts`)

`#[derive(InertiaBroadcast)]` reads `#[event(broadcast(...))]` (or standalone `#[broadcast(...)]`) on your Laravel events to generate typed channel builders, event names, payload types, and global Laravel Echo augmentation in `broadcast.ts`.

## Deriving `InertiaBroadcast`

Place `#[derive(InertiaBroadcast)]` alongside `#[derive(Event)]` and `#[event(broadcast(...))]`:

```rust
use laravel::event::Event;
use laravel_inertia_types::InertiaBroadcast;

/// Fired whenever a blog post transitions to published.
#[derive(Event, InertiaBroadcast)]
#[event(broadcast(private = "posts.{post_id}", name = "post.published"))]
pub struct PostPublished {
    pub post_id: i64,
    pub title: String,
    // Private fields can still be referenced in channel templates (e.g. `{author_id}`)
    // without being included in the serialized TypeScript payload:
    author_id: i64,
}
```

Supported broadcast options:
- **Channel kinds**: `public = "..."`, `private = "..."`, `presence = "..."` (multiple channels can be listed on a single event).
- **Wire event name**: `name = "..."` or `as = "..."` (defaults to the Rust struct name).
- **Automatic field & payload fidelity**:
  - Channel placeholder types (`{post_id}`) are inferred directly from the matching Rust field type (including private fields), falling back to `string | number` if no matching field exists.
  - Non-`pub` fields are automatically omitted from the generated payload type to match `laravel-rust`'s `#[event(broadcast(...))]` serialization.
  - Other `laravel-rust` broadcast modifiers (`immediately`, `on_queue = "..."`, `connection = "..."`, etc.) are tolerated and ignored.

## Ad-Hoc Broadcast Channels

Register channels that are not tied to a specific `#[derive(InertiaBroadcast)]` event directly on `InertiaTypesConfig`:

```rust
use laravel_inertia_types::{BroadcastChannelKind, InertiaTypesConfig};

config
    .section_mut::<InertiaTypesConfig>()
    .broadcast_channel(BroadcastChannelKind::Private, "users.{id}")
    .broadcast_channel(BroadcastChannelKind::Presence, "rooms.{room_id}");
```

If an ad-hoc channel matches a channel declared on an `InertiaBroadcast` event, they are deduplicated and the event's more specific Rust parameter types take precedence.

## Generated `broadcast.ts` Output

`broadcast.ts` (re-exported automatically from `index.ts`) emits:

- `BroadcastChannelKind` (`'public' | 'private' | 'presence'`) and `BroadcastChannelDefinition<TKind>`
- `BroadcastChannels` — typed channel builder functions returning `{ kind, name }`
- `BroadcastEvents` & `BroadcastEventName` — wire event name constants with JSDoc / `@see` links
- `BroadcastEventPayloads` — mapping from wire event name to its TypeScript payload type
- `declare global { interface Events { ... } }` — global augmentation picked up automatically by `@laravel/echo-react` / `@laravel/echo-vue`

```ts
export const BroadcastChannels = {
    posts: (post_id: number): BroadcastChannelDefinition<'private'> => ({
        kind: 'private',
        name: `posts.${post_id}`,
    }),
} as const;

export const BroadcastEvents = {
    PostPublished: 'post.published',
} as const;

export type BroadcastEventName = (typeof BroadcastEvents)[keyof typeof BroadcastEvents];

export interface BroadcastEventPayloads {
    'post.published': PostPublished;
}

declare global {
    interface Events {
        'post.published': PostPublished;
    }
}
```

## Consuming in TypeScript

```ts
import { BroadcastChannels, BroadcastEvents, type BroadcastEventPayloads } from '@/types/generated';

const channel = BroadcastChannels.posts(42);
// { kind: 'private', name: 'posts.42' }

const eventName = BroadcastEvents.PostPublished;
// 'post.published'

type Payload = BroadcastEventPayloads['post.published'];
```

---

[Back to README](../README.md)
