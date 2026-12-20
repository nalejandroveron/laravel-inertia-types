//! Core Inertia page, shared props, flash data, and input traits and helpers.

use laravel::inertia::{Inertia, IntoProps, Page, Props};

use crate::broadcast::BroadcastEventDecl;
use crate::ts_type::{TsContext, TsType};

/// Implemented by `#[derive(InertiaPage)]` for typed Inertia page prop structs.
pub trait InertiaPage: IntoProps + TsType {
    /// The Inertia component name rendered for this page (e.g. `"Posts/Show"`).
    const COMPONENT: &'static str;
}

/// Implemented by `#[derive(InertiaShared)]` for the application's shared Inertia props.
pub trait InertiaShared: IntoProps + TsType {}

/// Implemented by `#[derive(InertiaInput)]` for typed Inertia form and query input structs
/// (such as `#[laravel::input]` and `#[laravel::query]` structs).
///
/// ```no_run
/// use laravel::hash::Password;
/// use laravel::validation::Sometimes;
/// use laravel_inertia_types::InertiaInput;
///
/// #[laravel::input]
/// #[derive(InertiaInput)]
/// #[validate(anyone)]
/// pub struct UpdateProfileInput {
///     #[validate(required)]
///     pub name: String,
///     #[validate(confirmed)]
///     pub password: Sometimes<Password>,
/// }
/// ```
pub trait InertiaInput: TsType {}

/// Implemented by `#[derive(InertiaBroadcast)]` for Reverb/Echo broadcast event structs.
pub trait InertiaBroadcast: TsType {
    /// Collect the event's payload TypeScript type and broadcast channel/event metadata.
    fn broadcast_decl(ctx: &mut TsContext) -> BroadcastEventDecl;
}

/// Implemented by `#[derive(InertiaFlash)]` for the application's typed Inertia flash data.
pub trait InertiaFlash: TsType + Sized {
    /// Flash all present fields to the current Inertia request via [`laravel::inertia::flash`].
    ///
    /// # Errors
    ///
    /// Fails if Inertia middleware is not active on the current request or if a field fails to
    /// serialize as JSON.
    #[track_caller]
    fn flash(self) -> laravel::Result<()>;

    /// Attach all present flash fields directly onto a [`laravel::inertia::Page`] response.
    fn apply_to_page(self, page: Page) -> Page;

    /// Convert all present flash fields into `(key, serde_json::Value)` pairs.
    ///
    /// # Errors
    ///
    /// Fails if any field fails to serialize to JSON.
    fn into_flash_entries(self) -> laravel::Result<Vec<(&'static str, serde_json::Value)>>;
}

/// Render a typed [`InertiaPage`] using its compile-time [`InertiaPage::COMPONENT`] name.
///
/// ```no_run
/// use laravel::inertia::Page;
/// use laravel_inertia_types::InertiaPage;
///
/// #[derive(InertiaPage)]
/// #[page("Posts/Show")]
/// pub struct ShowPostProps {
///     pub title: String,
/// }
///
/// pub async fn show() -> Page {
///     laravel_inertia_types::render(ShowPostProps {
///         title: "Hello".into(),
///     })
/// }
/// ```
#[track_caller]
pub fn render<P: InertiaPage>(props: P) -> Page {
    laravel::inertia::render(P::COMPONENT, props)
}

/// Convert a typed [`InertiaShared`] struct into [`laravel::inertia::Props`] for use in
/// `HandleInertiaRequests::share`.
///
/// # Errors
///
/// Fails if any flattened prop fails to serialize as a JSON object.
pub fn shared<S: InertiaShared>(props: S) -> laravel::Result<Props> {
    props.into_props().map_err(laravel::Error::from)
}

/// Flash a typed [`InertiaFlash`] struct to the current request.
///
/// # Errors
///
/// Fails if Inertia middleware is not active on the current request or serialization fails.
#[track_caller]
pub fn flash<F: InertiaFlash>(data: F) -> laravel::Result<()> {
    data.flash()
}

/// Extension methods on [`laravel::inertia::Inertia`] for rendering typed pages.
pub trait InertiaExt {
    /// Render a typed [`InertiaPage`] on this [`Inertia`] handle.
    fn render_page<P: InertiaPage>(&self, props: P) -> Page;
}

impl InertiaExt for Inertia {
    fn render_page<P: InertiaPage>(&self, props: P) -> Page {
        self.render(P::COMPONENT, props)
    }
}

/// Extension methods on [`laravel::inertia::Page`] for attaching typed flash data.
pub trait PageExt {
    /// Attach typed [`InertiaFlash`] fields onto this [`Page`].
    #[must_use]
    fn flash_typed<F: InertiaFlash>(self, data: F) -> Self;
}

impl PageExt for Page {
    fn flash_typed<F: InertiaFlash>(self, data: F) -> Self {
        data.apply_to_page(self)
    }
}
