//! Typed wrappers around [`laravel::inertia::Prop`] with compile-time optionality tracking.

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;

use laravel::inertia::{IntoProp, LiveListener, Prop, Props, ProvidesScrollMetadata};
use laravel::time::ZonedDateTimeArithmetic;
use serde::Serialize;

use crate::ts_type::{TsContext, TsType};

/// Boxed error type accepted by fallible prop callbacks, matching `inertia-laravel-rust`.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// A type-safe wrapper around [`laravel::inertia::Prop`].
///
/// The type parameter `T` records the serialized TypeScript type of the prop, while the const
/// generic `OPTIONAL` tracks whether the prop is omitted on initial page loads (`true` for
/// [`Deferred`] and [`Optional`] props, emitting `field?: T`) or present on initial load
/// (`false`, emitting `field: T`).
///
/// Type-state transitions such as [`.deferred()`](Self::deferred), [`.group()`](Self::group),
/// [`.optional()`](Self::optional), and [`.into_optional()`](Self::into_optional) return
/// `TypedProp<T, true>`, so the Rust compiler rejects assigning a deferred or optional prop to a
/// required field.
#[must_use]
pub struct TypedProp<T, const OPTIONAL: bool = false> {
    inner: Prop,
    _marker: PhantomData<fn() -> T>,
}

/// A lazily evaluated prop that is resolved on initial load (`field: T`).
pub type Lazy<T> = TypedProp<T, false>;

/// A prop sent with every response, even partial reloads that did not ask for it (`field: T`).
pub type Always<T> = TypedProp<T, false>;

/// A prop resolved once and remembered by the client across visits (`field: T`).
pub type Once<T> = TypedProp<T, false>;

/// A prop merged into its client-side value rather than replacing it (`field: T`).
pub type Merge<T> = TypedProp<T, false>;

/// An infinite scroll prop wrapping a paginated response (`field: P`).
pub type Scroll<P> = TypedProp<P, false>;

/// A live prop refreshed via broadcast events (`field: T`).
pub type Live<T> = TypedProp<T, false>;

/// A deferred prop omitted from the initial render and fetched immediately after (`field?: T`).
pub type Deferred<T> = TypedProp<T, true>;

/// An optional prop only sent when a partial reload explicitly requests it (`field?: T`).
pub type Optional<T> = TypedProp<T, true>;

impl<T, const OPTIONAL: bool> fmt::Debug for TypedProp<T, OPTIONAL> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypedProp")
            .field("optional", &OPTIONAL)
            .field("inner", &self.inner)
            .finish()
    }
}

impl<T, const OPTIONAL: bool> TypedProp<T, OPTIONAL> {
    /// Wrap a raw [`Prop`] with an explicit Rust/TypeScript type and optionality.
    ///
    /// Prefer the typed constructors ([`lazy`], [`defer`], [`optional`], [`always`], etc.)
    /// instead of calling this directly.
    #[doc(hidden)]
    pub const fn from_raw(inner: Prop) -> Self {
        Self {
            inner,
            _marker: PhantomData,
        }
    }

    /// Unwrap into the underlying [`laravel::inertia::Prop`].
    pub fn into_inner(self) -> Prop {
        self.inner
    }

    // --- Type-state transitions (OPTIONAL -> true) ---

    /// Leave the prop out of the first render; the client fetches it right after in the `default`
    /// group. Transitions the type-state to `OPTIONAL = true` (`Deferred<T>`).
    pub fn deferred(self) -> TypedProp<T, true> {
        TypedProp::from_raw(self.inner.deferred())
    }

    /// Defer the prop, fetching it alongside other props in `group`.
    /// Transitions the type-state to `OPTIONAL = true` (`Deferred<T>`).
    pub fn group(self, group: impl Into<String>) -> TypedProp<T, true> {
        TypedProp::from_raw(self.inner.group(group))
    }

    /// Only send the prop when a partial reload asks for it.
    /// Transitions the type-state to `OPTIONAL = true` (`Optional<T>`).
    pub fn optional(self) -> TypedProp<T, true> {
        TypedProp::from_raw(self.inner.optional())
    }

    /// Widen a required prop (`OPTIONAL = false`) into an optional field slot (`OPTIONAL = true`)
    /// without changing its runtime loading behavior.
    ///
    /// Useful when a conditional branch returns an eager prop in one arm and a deferred/optional
    /// prop in another.
    pub fn into_optional(self) -> TypedProp<T, true> {
        TypedProp::from_raw(self.inner)
    }

    // --- Modifiers preserving T and OPTIONAL ---

    /// Report a failure to resolve the prop in `rescuedProps` instead of failing the whole
    /// response.
    pub fn rescue(self) -> Self {
        Self::from_raw(self.inner.rescue())
    }

    /// Send the prop with every response, even partial reloads that did not ask for it.
    pub fn always(self) -> Self {
        Self::from_raw(self.inner.always())
    }

    /// Merge the prop into its client-side value rather than replacing it.
    pub fn merge(self) -> Self {
        Self::from_raw(self.inner.merge())
    }

    /// Deep merge the prop into its client-side value.
    pub fn deep_merge(self) -> Self {
        Self::from_raw(self.inner.deep_merge())
    }

    /// Append the prop to its client-side value (the default when merging).
    pub fn append(self) -> Self {
        Self::from_raw(self.inner.append())
    }

    /// Prepend the prop to its client-side value.
    pub fn prepend(self) -> Self {
        Self::from_raw(self.inner.prepend())
    }

    /// Append the value at the given nested path, such as `"data"`.
    pub fn append_at(self, path: impl Into<String>) -> Self {
        Self::from_raw(self.inner.append_at(path))
    }

    /// Prepend the value at the given nested path.
    pub fn prepend_at(self, path: impl Into<String>) -> Self {
        Self::from_raw(self.inner.prepend_at(path))
    }

    /// Match items on `key` while merging, updating them in place instead of duplicating them.
    pub fn match_on(self, key: impl Into<String>) -> Self {
        Self::from_raw(self.inner.match_on(key))
    }

    /// Resolve the prop once; the client remembers it on later visits.
    pub fn once(self) -> Self {
        Self::from_raw(self.inner.once())
    }

    /// Remember the once prop under `key`, so pages can share it under different prop names.
    pub fn once_as(self, key: impl Into<String>) -> Self {
        Self::from_raw(self.inner.once_as(key))
    }

    /// Have the client forget the once prop after `ttl` (e.g. `7.days()` or `std::time::Duration`).
    pub fn until(self, ttl: impl Into<ZonedDateTimeArithmetic>) -> Self {
        Self::from_raw(self.inner.until(ttl))
    }

    /// Send the once prop even if the client already has it.
    pub fn fresh(self) -> Self {
        Self::from_raw(self.inner.fresh())
    }

    /// Send the once prop even if the client already has it when `condition` holds.
    pub fn fresh_if(self, condition: bool) -> Self {
        Self::from_raw(self.inner.fresh_if(condition))
    }

    /// Refresh the prop with a partial reload whenever the client receives one of `listeners`.
    pub fn live(self, listeners: impl IntoIterator<Item = LiveListener>) -> Self {
        Self::from_raw(self.inner.live(listeners))
    }

    /// Refresh the live prop at most once per `throttle` duration.
    pub fn throttle(self, throttle: impl Into<ZonedDateTimeArithmetic>) -> Self {
        Self::from_raw(self.inner.throttle(throttle))
    }

    /// Set the key holding the items of an infinite scroll prop (`"data"` by default).
    pub fn wrapper(self, wrapper: impl Into<String>) -> Self {
        Self::from_raw(self.inner.wrapper(wrapper))
    }

    /// Apply `f` to the prop when `condition` holds.
    pub fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T, const OPTIONAL: bool> IntoProp for TypedProp<T, OPTIONAL> {
    fn into_prop(self) -> Prop {
        self.inner
    }
}

impl<T: TsType, const OPTIONAL: bool> TsType for TypedProp<T, OPTIONAL> {
    const IS_OPTIONAL_FIELD: bool = OPTIONAL;

    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

/// Conditional prop wrapper that omits the key from Inertia [`Props`] when `None`
/// (emitting `field?: T` in TypeScript rather than `field: T | null`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OmitIfNone<T>(pub Option<T>);

impl<T> OmitIfNone<T> {
    /// Wrap an `Option<T>`.
    #[must_use]
    pub const fn new(value: Option<T>) -> Self {
        Self(value)
    }

    /// Wrap a present value (`Some(value)`).
    #[must_use]
    pub const fn some(value: T) -> Self {
        Self(Some(value))
    }

    /// Construct an omitted value (`None`).
    #[must_use]
    pub const fn none() -> Self {
        Self(None)
    }

    /// Unwrap into the inner `Option<T>`.
    #[must_use]
    pub fn into_inner(self) -> Option<T> {
        self.0
    }

    /// Borrow the inner `Option<&T>`.
    #[must_use]
    pub const fn as_ref(&self) -> Option<&T> {
        self.0.as_ref()
    }

    /// Returns `true` if a value is present.
    #[must_use]
    pub const fn is_some(&self) -> bool {
        self.0.is_some()
    }

    /// Returns `true` if the prop will be omitted.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

impl<T> From<Option<T>> for OmitIfNone<T> {
    fn from(value: Option<T>) -> Self {
        Self(value)
    }
}

impl<T: TsType> TsType for OmitIfNone<T> {
    const IS_OPTIONAL_FIELD: bool = true;

    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }
}

/// Internal helper trait used by `#[derive(InertiaProps)]` to insert fields into [`Props`],
/// supporting plain `IntoProp` values as well as [`OmitIfNone`].
#[doc(hidden)]
pub trait InsertProp {
    fn insert_into_props(self, props: &mut Props, key: &'static str);
}

impl<T: IntoProp> InsertProp for T {
    fn insert_into_props(self, props: &mut Props, key: &'static str) {
        props.insert(key, self);
    }
}

impl<T: IntoProp> InsertProp for OmitIfNone<T> {
    fn insert_into_props(self, props: &mut Props, key: &'static str) {
        if let Some(value) = self.0 {
            props.insert(key, value);
        }
    }
}

// --- Callback output unwrapping traits ---

/// Marker for a callback returning a plain `T: Serialize`.
#[doc(hidden)]
#[derive(Debug)]
pub enum Plain {}

/// Marker for a callback returning a fallible `Result<T, E>`.
#[doc(hidden)]
#[derive(Debug)]
pub enum Fallible {}

/// Output of an async prop callback: either a `T: Serialize` or a `Result<T, E>`.
///
/// Automatically unwraps `Result<T, E>` to `Self::Value = T` so callers need zero manual type
/// annotations when writing `lazy(async || load_posts().await)`.
#[diagnostic::on_unimplemented(
    message = "a typed prop callback returns `{Self}`, which isn't a prop value",
    label = "this callback",
    note = "return a `Serialize` value, or a `Result` of one whose error converts into `Box<dyn Error + Send + Sync>`"
)]
pub trait TypedLoaded<M> {
    /// The unwrapped serialized value type represented in TypeScript.
    type Value: Serialize;

    #[doc(hidden)]
    fn into_prop_value(self) -> Result<Self::Value, BoxError>;
}

impl<T: Serialize> TypedLoaded<Plain> for T {
    type Value = T;

    fn into_prop_value(self) -> Result<Self::Value, BoxError> {
        Ok(self)
    }
}

impl<T: Serialize, E: Into<BoxError>> TypedLoaded<Fallible> for Result<T, E> {
    type Value = T;

    fn into_prop_value(self) -> Result<Self::Value, BoxError> {
        self.map_err(Into::into)
    }
}

/// Output of a [`scroll_with`] callback: either a `P: ProvidesScrollMetadata + Serialize` or a
/// `Result<P, E>`.
#[diagnostic::on_unimplemented(
    message = "a typed scroll callback returns `{Self}`, which isn't a scrollable page",
    label = "this callback",
    note = "return a `Serialize` value implementing `ProvidesScrollMetadata`, or a `Result` of one whose error converts into `Box<dyn Error + Send + Sync>`"
)]
pub trait TypedLoadedPage<M> {
    /// The unwrapped page type represented in TypeScript.
    type Page: ProvidesScrollMetadata + Serialize;

    #[doc(hidden)]
    fn into_scroll_page(self) -> Result<Self::Page, BoxError>;
}

impl<P: ProvidesScrollMetadata + Serialize> TypedLoadedPage<Plain> for P {
    type Page = P;

    fn into_scroll_page(self) -> Result<Self::Page, BoxError> {
        Ok(self)
    }
}

impl<P: ProvidesScrollMetadata + Serialize, E: Into<BoxError>> TypedLoadedPage<Fallible>
    for Result<P, E>
{
    type Page = P;

    fn into_scroll_page(self) -> Result<Self::Page, BoxError> {
        self.map_err(Into::into)
    }
}

/// Conversion into a [`TypedProp`], accepting either a plain `Serialize` value or an existing
/// [`TypedProp`] (preserving its `T` and `OPTIONAL`).
pub trait IntoTypedProp<const OPTIONAL: bool> {
    /// The TypeScript value type of the prop.
    type Value;

    /// Convert into a [`TypedProp`].
    fn into_typed_prop(self) -> TypedProp<Self::Value, OPTIONAL>;
}

impl<T: Serialize> IntoTypedProp<false> for T {
    type Value = T;

    fn into_typed_prop(self) -> TypedProp<T, false> {
        value(self)
    }
}

impl<T, const OPTIONAL: bool> IntoTypedProp<OPTIONAL> for TypedProp<T, OPTIONAL> {
    type Value = T;

    fn into_typed_prop(self) -> TypedProp<T, OPTIONAL> {
        self
    }
}

// --- Typed constructors mirroring `laravel::inertia` ---

/// Wrap an eagerly serialized value in a [`TypedProp<T, false>`].
pub fn value<T: Serialize>(value: T) -> TypedProp<T, false> {
    TypedProp::from_raw(Prop::value(value))
}

/// A typed prop whose value is JSON `null` (`Option<T>` in TypeScript: `T | null`).
pub fn null<T>() -> TypedProp<Option<T>, false> {
    TypedProp::from_raw(laravel::inertia::null())
}

/// A typed prop computed by an async callback returning `T` or `Result<T, E>`.
pub fn lazy<F, Fut, Out, M>(callback: F) -> Lazy<Out::Value>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Out> + Send + 'static,
    Out: TypedLoaded<M>,
{
    TypedProp::from_raw(laravel::inertia::try_lazy(move || async move {
        callback().await.into_prop_value()
    }))
}

/// A typed prop computed by a fallible async callback returning `Result<T, E>`.
pub fn try_lazy<F, Fut, T, E>(callback: F) -> Lazy<T>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, E>> + Send + 'static,
    T: Serialize,
    E: Into<BoxError>,
{
    TypedProp::from_raw(laravel::inertia::try_lazy(callback))
}

/// A typed deferred prop omitted from the initial render (`Deferred<T>` -> `field?: T`).
pub fn defer<F, Fut, Out, M>(callback: F) -> Deferred<Out::Value>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Out> + Send + 'static,
    Out: TypedLoaded<M>,
{
    lazy(callback).deferred()
}

/// A typed optional prop only resolved when explicitly requested by a partial reload
/// (`Optional<T>` -> `field?: T`).
pub fn optional<F, Fut, Out, M>(callback: F) -> Optional<Out::Value>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Out> + Send + 'static,
    Out: TypedLoaded<M>,
{
    lazy(callback).optional()
}

/// A typed once prop resolved once and remembered by the client across visits (`Once<T>`).
pub fn once<F, Fut, Out, M>(callback: F) -> Once<Out::Value>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Out> + Send + 'static,
    Out: TypedLoaded<M>,
{
    lazy(callback).once()
}

/// A typed prop sent with every response, even partial reloads that did not ask for it.
pub fn always<P: IntoTypedProp<OPTIONAL>, const OPTIONAL: bool>(
    prop: P,
) -> TypedProp<P::Value, OPTIONAL> {
    prop.into_typed_prop().always()
}

/// A typed prop appended to its client-side value instead of replacing it.
pub fn merge<P: IntoTypedProp<OPTIONAL>, const OPTIONAL: bool>(
    prop: P,
) -> TypedProp<P::Value, OPTIONAL> {
    prop.into_typed_prop().merge()
}

/// A typed prop deep merged with its client-side value.
pub fn deep_merge<P: IntoTypedProp<OPTIONAL>, const OPTIONAL: bool>(
    prop: P,
) -> TypedProp<P::Value, OPTIONAL> {
    prop.into_typed_prop().deep_merge()
}

/// A typed infinite scroll prop from a page implementing [`ProvidesScrollMetadata`].
pub fn scroll<P>(page: P) -> Scroll<P>
where
    P: ProvidesScrollMetadata + Serialize,
{
    TypedProp::from_raw(laravel::inertia::scroll(page))
}

/// A typed infinite scroll prop from an async callback returning `P` or `Result<P, E>`.
pub fn scroll_with<F, Fut, Out, M>(callback: F) -> Scroll<Out::Page>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Out> + Send + 'static,
    Out: TypedLoadedPage<M>,
{
    TypedProp::from_raw(laravel::inertia::scroll_with(move || async move {
        callback().await.into_scroll_page()
    }))
}

/// A typed live prop refreshed whenever the client receives one of `listeners`.
pub fn live<P: IntoTypedProp<OPTIONAL>, const OPTIONAL: bool>(
    prop: P,
    listeners: impl IntoIterator<Item = LiveListener>,
) -> TypedProp<P::Value, OPTIONAL> {
    prop.into_typed_prop().live(listeners)
}
