//! Procedural derive macros for `laravel-inertia-types`.

mod attrs;
mod broadcast;
mod inertia;
mod rename;
mod ts_type;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

/// Derive `laravel_inertia_types::TsType` for structs and enums.
///
/// Works on ordinary DTOs, generic types, enums (`#[derive(laravel::Enum)]`, `#[morph]`, and
/// externally/internally/adjacently/untagged serde enums), `#[join_row]`, and directly below
/// `#[model]`.
#[proc_macro_derive(TsType, attributes(serde, ts, inertia))]
pub fn derive_ts_type(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match ts_type::expand(&input, ts_type::TsDeriveMode::Standard) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive `laravel::inertia::IntoProps`, `laravel::inertia::IntoProp`, and `TsType` for a struct
/// of Inertia props (including plain `Serialize` fields, `TypedProp`, `OmitIfNone`, and nested
/// `InertiaProps` structs).
#[proc_macro_derive(InertiaProps, attributes(serde, ts, inertia))]
pub fn derive_inertia_props(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match inertia::expand_props(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive `InertiaPage`, `IntoProps`, `IntoProp`, and `TsType`, and register the page component
/// with `inventory`.
///
/// Specify the Inertia component name with `#[page("Posts/Show")]`. If omitted, defaults to the
/// struct name with a trailing `Props` or `Page` suffix stripped.
#[proc_macro_derive(InertiaPage, attributes(page, serde, ts, inertia))]
pub fn derive_inertia_page(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match inertia::expand_page(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive `InertiaShared`, `IntoProps`, `IntoProp`, and `TsType`, and register the struct as the
/// application's shared Inertia props (`InertiaConfig.sharedPageProps`).
#[proc_macro_derive(InertiaShared, attributes(serde, ts, inertia))]
pub fn derive_inertia_shared(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match inertia::expand_shared(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive `InertiaFlash` and `TsType`, and register the struct as the application's typed flash
/// data (`InertiaConfig.flashDataType`).
#[proc_macro_derive(InertiaFlash, attributes(serde, ts, inertia))]
pub fn derive_inertia_flash(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match inertia::expand_flash(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive `InertiaInput` and `TsType` for request form and query input structs, registering the
/// interface with `inventory` so `inertia:types` emits it automatically for Inertia `useForm<T>`.
///
/// Works directly below `#[laravel::input]` and `#[laravel::query]`:
/// - `Sometimes<T>` and `#[serde(default)]` / `#[default]` fields emit as optional (`field?: T`).
/// - `#[validate(confirmed)]` automatically emits a matching `<field>_confirmation` property.
/// - `UploadedFile` emits `File` and `Password` emits `string`.
#[proc_macro_derive(InertiaInput, attributes(serde, ts, inertia, validate, default))]
pub fn derive_inertia_input(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match inertia::expand_input(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive `InertiaBroadcast` and `TsType` for Reverb/Echo broadcast events, registering the event
/// and its channel templates with `inventory` so `inertia:types` emits `broadcast.ts`.
///
/// Reads `#[event(broadcast(public = "...", private = "...", presence = "...", as = "..."))]`
/// directly (or `#[broadcast(...)]` when implementing `laravel::broadcast::Broadcast` manually).
#[proc_macro_derive(InertiaBroadcast, attributes(event, broadcast, serde, ts, inertia))]
pub fn derive_inertia_broadcast(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match broadcast::expand_broadcast(&input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}
