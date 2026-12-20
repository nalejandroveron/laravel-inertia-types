//! `inventory`-based compile-time registration of Inertia pages, shared props, flash data,
//! and form/query inputs.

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
