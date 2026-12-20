//! End-to-end TypeScript type generation for Inertia.js props, shared data, flash data,
//! form & query inputs, models, enums, and pagination in `laravel-rust` 0.4 applications.
//!
//! # Derive Macros
//!
//! - [`TsType`] — models (`#[model]`), join rows (`#[join_row]`), morph unions (`#[morph]`),
//!   enums, and DTOs.
//! - [`InertiaProps`] — reusable Inertia prop structs (`IntoProps` + `IntoProp` + `TsType`).
//! - [`InertiaPage`] — page component props registered into `InertiaPages` and `PageProps<K>`.
//! - [`InertiaShared`] — application shared props (`InertiaConfig.sharedPageProps`).
//! - [`InertiaFlash`] — typed flash payloads (`InertiaConfig.flashDataType`).
//! - [`InertiaInput`] — form (`#[laravel::input]`) and query (`#[laravel::query]`) structs
//!   for Inertia `useForm<T>()` and `router.get()` payloads.

pub mod config;
pub mod emitter;
mod impls;
pub mod prop;
pub mod provider;
pub mod registry;
pub mod traits;
pub mod ts_type;

pub use laravel_inertia_types_macros::{
    InertiaFlash, InertiaInput, InertiaPage, InertiaProps, InertiaShared, TsType,
};

pub use crate::config::{DEFAULT_OUTPUT_FILE, InertiaTypesConfig};
pub use crate::emitter::{GENERATED_HEADER, PageEntry, TypeScriptGenerator};
pub use crate::prop::{
    Always, BoxError, Deferred, IntoTypedProp, Lazy, Live, Merge, OmitIfNone, Once, Optional,
    Scroll, TypedLoaded, TypedLoadedPage, TypedProp, always, deep_merge, defer, lazy, live, merge,
    null, once, optional, scroll, scroll_with, try_lazy, value,
};
pub use crate::provider::{
    InertiaTypesCommand, InertiaTypesServiceProvider, SyncOutcome, ensure_gitignore,
    is_serve_invocation, sync_types_file,
};
pub use crate::traits::{
    InertiaExt, InertiaFlash, InertiaInput, InertiaPage, InertiaShared, PageExt, flash, render,
    shared,
};
pub use crate::ts_type::{
    DeclCategory, EmitError, LargeInt, RenameRule, TsContext, TsDecl, TsDeclKind, TsField, TsType,
};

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
