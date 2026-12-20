//! `inventory`-based compile-time registration of Inertia pages, shared props, flash data,
//! and form/query inputs.

use crate::broadcast::BroadcastEventDecl;
use crate::ts_type::TsContext;

/// Registration record submitted by `#[derive(InertiaPage)]`.
#[derive(Debug)]
pub struct PageRegistration {
    /// Inertia component name (e.g. `"Posts/Show"`).
    pub component: &'static str,
    /// Fully qualified Rust type name (via `std::any::type_name`).
    pub rust_type: fn() -> &'static str,
    /// Collects the page's TypeScript declaration and returns its TypeScript type reference.
    pub collect: fn(&mut TsContext) -> String,
}

inventory::collect!(PageRegistration);

/// Registration record submitted by `#[derive(InertiaShared)]`.
#[derive(Debug)]
pub struct SharedRegistration {
    /// Fully qualified Rust type name (via `std::any::type_name`).
    pub rust_type: fn() -> &'static str,
    /// Collects the shared props TypeScript declaration and returns its TypeScript type reference.
    pub collect: fn(&mut TsContext) -> String,
}

inventory::collect!(SharedRegistration);

/// Registration record submitted by `#[derive(InertiaFlash)]`.
#[derive(Debug)]
pub struct FlashRegistration {
    /// Fully qualified Rust type name (via `std::any::type_name`).
    pub rust_type: fn() -> &'static str,
    /// Collects the flash data TypeScript declaration and returns its TypeScript type reference.
    pub collect: fn(&mut TsContext) -> String,
}

inventory::collect!(FlashRegistration);

/// Registration record submitted by `#[derive(InertiaInput)]`.
#[derive(Debug)]
pub struct InputRegistration {
    /// Fully qualified Rust type name (via `std::any::type_name`).
    pub rust_type: fn() -> &'static str,
    /// Collects the input struct's TypeScript declaration and returns its TypeScript type reference.
    pub collect: fn(&mut TsContext) -> String,
}

inventory::collect!(InputRegistration);

/// Registration record submitted by `#[derive(TsType)]` when annotated with `#[ts(const_enum)]`
/// or `#[ts(meta(...))]`.
#[derive(Debug)]
pub struct EnumRegistration {
    /// Fully qualified Rust type name (via `std::any::type_name`).
    pub rust_type: fn() -> &'static str,
    /// Collects the enum's TypeScript union and runtime `as const` declaration.
    pub collect: fn(&mut TsContext) -> String,
}

inventory::collect!(EnumRegistration);

/// Registration record linking a `#[derive(InertiaInput)]` query struct to a route handler via
/// `#[ts(route = "posts::index")]`.
#[derive(Debug)]
pub struct RouteQueryRegistration {
    /// Route handler suffix or exact path (e.g. `"orders::index"`).
    pub route_pattern: &'static str,
    /// Fully qualified Rust type name of the query struct.
    pub rust_type: fn() -> &'static str,
    /// Collects the query struct's TypeScript declaration and returns its TypeScript type reference.
    pub collect: fn(&mut TsContext) -> String,
}

inventory::collect!(RouteQueryRegistration);

/// Registration record linking a `#[derive(InertiaPage)]` component to a route handler via
/// `#[ts(route = "posts::index")]`.
#[derive(Debug)]
pub struct RoutePageRegistration {
    /// Route handler suffix or exact path (e.g. `"articles::index"`).
    pub route_pattern: &'static str,
    /// Inertia component name (e.g. `"Articles/Index"`).
    pub component: &'static str,
    /// Fully qualified Rust type name of the page props struct.
    pub rust_type: fn() -> &'static str,
}

inventory::collect!(RoutePageRegistration);

/// Registration record submitted by `#[derive(InertiaBroadcast)]`.
#[derive(Debug)]
pub struct BroadcastRegistration {
    /// Fully qualified Rust type name of the broadcast event struct.
    pub rust_type: fn() -> &'static str,
    /// Collects the broadcast event's payload TypeScript declaration and channel metadata.
    pub collect: fn(&mut TsContext) -> BroadcastEventDecl,
}

inventory::collect!(BroadcastRegistration);

/// Iterate over all registered Inertia pages in the binary.
pub fn registered_pages() -> impl Iterator<Item = &'static PageRegistration> {
    inventory::iter::<PageRegistration>.into_iter()
}

/// Iterate over all registered shared props types in the binary.
pub fn registered_shared() -> impl Iterator<Item = &'static SharedRegistration> {
    inventory::iter::<SharedRegistration>.into_iter()
}

/// Iterate over all registered flash data types in the binary.
pub fn registered_flash() -> impl Iterator<Item = &'static FlashRegistration> {
    inventory::iter::<FlashRegistration>.into_iter()
}

/// Iterate over all registered Inertia input structs in the binary.
pub fn registered_inputs() -> impl Iterator<Item = &'static InputRegistration> {
    inventory::iter::<InputRegistration>.into_iter()
}

/// Iterate over all registered `#[ts(const_enum)]` / `#[ts(meta(...))]` enums in the binary.
pub fn registered_enums() -> impl Iterator<Item = &'static EnumRegistration> {
    inventory::iter::<EnumRegistration>.into_iter()
}

/// Iterate over all registered route-to-query type links in the binary.
pub fn registered_route_queries() -> impl Iterator<Item = &'static RouteQueryRegistration> {
    inventory::iter::<RouteQueryRegistration>.into_iter()
}

/// Iterate over all registered route-to-page component links in the binary.
pub fn registered_route_pages() -> impl Iterator<Item = &'static RoutePageRegistration> {
    inventory::iter::<RoutePageRegistration>.into_iter()
}

/// Iterate over all registered `#[derive(InertiaBroadcast)]` events in the binary.
pub fn registered_broadcasts() -> impl Iterator<Item = &'static BroadcastRegistration> {
    inventory::iter::<BroadcastRegistration>.into_iter()
}
