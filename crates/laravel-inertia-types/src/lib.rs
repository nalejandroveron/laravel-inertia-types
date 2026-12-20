//! End-to-end TypeScript codegen for Inertia.js props, shared data, flash data, form & query
//! inputs, models, runtime enums, Vite env vars, Wayfinder-style routes, and Reverb/Echo
//! broadcasts in `laravel-rust` 0.4 applications.
//!
//! # Derive Macros
//!
//! - [`TsType`] — models (`#[model]`), join rows (`#[join_row]`), morph unions (`#[morph]`),
//!   enums (including `#[ts(const_enum)]` / `#[ts(meta(...))]`), namespaced types, and DTOs.
//! - [`InertiaProps`] — reusable Inertia prop structs (`IntoProps` + `IntoProp` + `TsType`).
//! - [`InertiaPage`] — page component props registered into `InertiaPages`, `PageProps<K>`, and
//!   `OwnPageProps<K>` (optionally linked to routes via `#[ts(route = "...")]`).
//! - [`InertiaShared`] — application shared props (`InertiaConfig.sharedPageProps`).
//! - [`InertiaFlash`] — typed flash payloads (`InertiaConfig.flashDataType`).
//! - [`InertiaInput`] — form (`#[laravel::input]`) and query (`#[laravel::query]`) structs
//!   for Inertia `useForm<T>()`, `router.get()`, and strongly-typed route queries.
//! - [`InertiaBroadcast`] — Reverb/Echo broadcast events reading `#[event(broadcast(...))]`
//!   to emit `BroadcastChannels`, `BroadcastEvents`, `BroadcastEventPayloads`, and global Echo `Events`.

pub mod broadcast;
pub mod config;
pub mod emitter;
mod impls;
pub mod prop;
pub mod provider;
pub mod registry;
pub mod routes;
pub mod traits;
pub mod ts_type;
pub mod vite_env;

pub use laravel_inertia_types_macros::{
    InertiaBroadcast, InertiaFlash, InertiaInput, InertiaPage, InertiaProps, InertiaShared, TsType,
};

pub use crate::broadcast::{
    BroadcastChannelDecl, BroadcastChannelKind, BroadcastChannelParam, BroadcastEventDecl,
    extract_channel_params, render_broadcast_file,
};
pub use crate::config::{DEFAULT_OUTPUT_DIR, InertiaTypesConfig};
pub use crate::emitter::{GENERATED_HEADER, GeneratedOutput, PageEntry, TypeScriptGenerator};
pub use crate::prop::{
    Always, BoxError, Deferred, IntoTypedProp, Lazy, Live, Merge, OmitIfNone, Once, Optional,
    Scroll, TypedLoaded, TypedLoadedPage, TypedProp, always, deep_merge, defer, lazy, live, merge,
    null, once, optional, scroll, scroll_with, try_lazy, value,
};
pub use crate::provider::{
    ApplicationExt, InertiaTypesCommand, InertiaTypesServiceProvider, SyncOutcome,
    ensure_dir_gitignore, is_serve_invocation, sync_output_dir,
};
pub use crate::routes::{
    RouteDescriptor, descriptors_from_route_table, emit_routes, handler_matches_route_pattern,
};
pub use crate::traits::{
    InertiaBroadcast, InertiaExt, InertiaFlash, InertiaInput, InertiaPage, InertiaShared, PageExt,
    flash, render, shared,
};
pub use crate::ts_type::{
    ConstEnumDecl, ConstEnumVariant, DeclCategory, EmitError, LargeInt, RenameRule, SourceLocation,
    TsCollected, TsContext, TsDecl, TsDeclKind, TsDeclMeta, TsField, TsType,
};
pub use crate::vite_env::{collect_vite_env_keys, parse_dotenv_keys, render_vite_env_dts};

#[doc(hidden)]
pub mod __private {
    pub use inertia::PropError;
    pub use inventory;
    pub use serde_json;

    pub use crate::prop::InsertProp;
    pub use crate::ts_type::{
        format_inline_object, format_ts_property_name, format_ts_string_literal,
        parenthesize_if_compound,
    };
}
