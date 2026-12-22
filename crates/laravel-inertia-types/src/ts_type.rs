//! Core [`TsType`] trait and TypeScript AST/context types.

use std::any::{TypeId, type_name};
use std::collections::{BTreeMap, HashSet};
use std::fmt;

/// How 64-bit and 128-bit Rust integers (`i64`, `u64`, `i128`, `u128`) are emitted in TypeScript.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LargeInt {
    /// Emit as `number` (default, matches standard `JSON.parse`).
    #[default]
    Number,
    /// Emit as `bigint` (matches Inertia's `preserve_big_integers` mode).
    BigInt,
}

impl LargeInt {
    /// The TypeScript primitive keyword for large integers.
    #[must_use]
    pub const fn as_ts(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::BigInt => "bigint",
        }
    }
}

/// Serde `rename_all` casing rules, matching `serde` and `laravel::model::SerdeRename`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RenameRule {
    /// No renaming.
    #[default]
    None,
    /// `lowercase`
    LowerCase,
    /// `UPPERCASE`
    UpperCase,
    /// `PascalCase`
    PascalCase,
    /// `camelCase`
    CamelCase,
    /// `snake_case`
    SnakeCase,
    /// `SCREAMING_SNAKE_CASE`
    ScreamingSnakeCase,
    /// `kebab-case`
    KebabCase,
    /// `SCREAMING-KEBAB-CASE`
    ScreamingKebabCase,
}

impl RenameRule {
    /// Parse a serde `rename_all` attribute value.
    #[must_use]
    pub fn parse(rule: &str) -> Option<Self> {
        match rule {
            "lowercase" => Some(Self::LowerCase),
            "UPPERCASE" => Some(Self::UpperCase),
            "PascalCase" => Some(Self::PascalCase),
            "camelCase" => Some(Self::CamelCase),
            "snake_case" => Some(Self::SnakeCase),
            "SCREAMING_SNAKE_CASE" => Some(Self::ScreamingSnakeCase),
            "kebab-case" => Some(Self::KebabCase),
            "SCREAMING-KEBAB-CASE" => Some(Self::ScreamingKebabCase),
            _ => None,
        }
    }

    /// Apply this rule to a snake_case struct field name (matching `serde_derive` and
    /// `laravel::model::SerdeRename`).
    #[must_use]
    pub fn apply_field(self, field: &str) -> String {
        match self {
            Self::None | Self::SnakeCase | Self::LowerCase => field.to_owned(),
            Self::UpperCase | Self::ScreamingSnakeCase => field.to_ascii_uppercase(),
            Self::PascalCase => {
                let mut out = String::with_capacity(field.len());
                let mut cap = true;
                for ch in field.chars() {
                    if ch == '_' {
                        cap = true;
                    } else if cap {
                        out.push(ch.to_ascii_uppercase());
                        cap = false;
                    } else {
                        out.push(ch);
                    }
                }
                out
            }
            Self::CamelCase => {
                let mut out = String::with_capacity(field.len());
                let mut cap = false;
                for ch in field.chars() {
                    if ch == '_' {
                        cap = true;
                    } else if cap {
                        out.push(ch.to_ascii_uppercase());
                        cap = false;
                    } else {
                        out.push(ch);
                    }
                }
                out
            }
            Self::KebabCase => field.replace('_', "-"),
            Self::ScreamingKebabCase => field.to_ascii_uppercase().replace('_', "-"),
        }
    }

    /// Apply this rule to a PascalCase enum variant name (matching `serde_derive`).
    #[must_use]
    pub fn apply_variant(self, variant: &str) -> String {
        match self {
            Self::None | Self::PascalCase => variant.to_owned(),
            Self::LowerCase => variant.to_ascii_lowercase(),
            Self::UpperCase => variant.to_ascii_uppercase(),
            Self::CamelCase => {
                let mut chars = variant.chars();
                match chars.next() {
                    Some(first) => {
                        let mut out = String::with_capacity(variant.len());
                        out.push(first.to_ascii_lowercase());
                        out.push_str(chars.as_str());
                        out
                    }
                    None => String::new(),
                }
            }
            Self::SnakeCase => pascal_to_separated(variant, '_', false),
            Self::ScreamingSnakeCase => pascal_to_separated(variant, '_', true),
            Self::KebabCase => pascal_to_separated(variant, '-', false),
            Self::ScreamingKebabCase => pascal_to_separated(variant, '-', true),
        }
    }
}

fn pascal_to_separated(variant: &str, sep: char, upper: bool) -> String {
    let mut out = String::with_capacity(variant.len() + 4);
    for (i, ch) in variant.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(sep);
        }
        if upper {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

/// Rust source location of a derived type, used for JSDoc `@see` annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceLocation {
    /// Source file path (from `file!()`).
    pub file: &'static str,
    /// 1-based line number (from `line!()`).
    pub line: u32,
}

/// Optional metadata attached to a named TypeScript declaration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TsDeclMeta {
    /// Optional dot-separated TypeScript namespace (e.g. `"Posts"` or `"Admin.Posts"`).
    pub namespace: Option<String>,
    /// Optional cleaned doc comment extracted from Rust `///` attributes.
    pub doc: Option<String>,
    /// Optional Rust source location for `@see` JSDoc tags.
    pub source: Option<SourceLocation>,
}

/// A single property of a TypeScript interface or object type literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsField {
    /// Property key (as serialized in JSON).
    pub name: String,
    /// TypeScript type expression.
    pub ty: String,
    /// Whether the property is optional (`name?: ty`).
    pub optional: bool,
    /// Optional cleaned doc comment extracted from Rust `///` attributes.
    pub doc: Option<String>,
}

impl TsField {
    /// Create a required property (`name: ty`).
    #[must_use]
    pub fn required(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: ty.into(),
            optional: false,
            doc: None,
        }
    }

    /// Create an optional property (`name?: ty`).
    #[must_use]
    pub fn optional(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: ty.into(),
            optional: true,
            doc: None,
        }
    }

    /// Attach an optional doc comment to this field.
    #[must_use]
    pub fn with_doc(mut self, doc: Option<String>) -> Self {
        self.doc = doc;
        self
    }
}

/// The body of a named TypeScript declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TsDeclKind {
    /// `export interface Name<T> { ... }`
    Interface {
        /// Fields of the interface.
        fields: Vec<TsField>,
    },
    /// `export type Name<T> = { ... };` (used for `InertiaInput` and its transitive object
    /// dependencies so they carry an implicit index signature and satisfy Inertia's
    /// `RequestPayload` constraint).
    ObjectType {
        /// Fields of the object type alias.
        fields: Vec<TsField>,
    },
    /// `export type Name<T> = <rhs>;`
    TypeAlias {
        /// Right-hand side TypeScript type expression.
        rhs: String,
    },
}

/// Which output section a declaration belongs to for deterministic formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeclCategory {
    /// Built-in helper interfaces (e.g. `Paginator<T>`, `PaginatorLink`).
    Builtin,
    /// Models, enums, DTOs, nested prop structs, shared props, flash data.
    Type,
    /// Page prop interfaces registered via `#[derive(InertiaPage)]`.
    Page,
}

/// A named TypeScript declaration collected during traversal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsDecl {
    /// Unqualified TypeScript identifier (e.g. `"User"`, `"Paginator"`).
    pub name: String,
    /// Optional dot-separated TypeScript namespace (e.g. `"Posts"` or `"Admin.Posts"`).
    pub namespace: Option<String>,
    /// Generic type parameter names (e.g. `["T"]`).
    pub type_params: Vec<String>,
    /// Declaration body.
    pub kind: TsDeclKind,
    /// Ordering category.
    pub category: DeclCategory,
    /// Source Rust type name (for diagnostics on duplicate TS names).
    pub rust_type: &'static str,
    /// Optional cleaned doc comment extracted from Rust `///` attributes.
    pub doc: Option<String>,
    /// Optional Rust source location for `@see` JSDoc tags.
    pub source: Option<SourceLocation>,
}

impl TsDecl {
    /// Return the fully qualified TypeScript type name (`"Namespace.Name"` or `"Name"`).
    #[must_use]
    pub fn qualified_name(&self) -> String {
        match &self.namespace {
            Some(ns) => format!("{ns}.{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Errors that can occur while collecting or emitting TypeScript declarations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EmitError {
    /// Two distinct Rust types map to the same TypeScript declaration name.
    #[error(
        "duplicate TypeScript type name `{ts_name}`: defined by both `{first_rust_type}` and `{second_rust_type}`; use `#[ts(rename = \"...\")]` on one of them"
    )]
    DuplicateTypeName {
        /// Colliding TypeScript type name.
        ts_name: String,
        /// First Rust type that claimed the name.
        first_rust_type: &'static str,
        /// Second Rust type that attempted to claim the name.
        second_rust_type: &'static str,
    },

    /// Two distinct page prop structs registered the same Inertia component name.
    #[error(
        "duplicate Inertia page component `{component}`: registered by both `{first_rust_type}` and `{second_rust_type}`"
    )]
    DuplicatePageComponent {
        /// Colliding Inertia component name (e.g. `"Posts/Show"`).
        component: String,
        /// First Rust type that registered the component.
        first_rust_type: &'static str,
        /// Second Rust type that registered the component.
        second_rust_type: &'static str,
    },

    /// More than one struct derived `#[derive(InertiaShared)]`.
    #[error(
        "multiple `InertiaShared` types registered: `{first_rust_type}` and `{second_rust_type}`; an application may only register one shared props type"
    )]
    DuplicateSharedProps {
        /// First shared props type.
        first_rust_type: &'static str,
        /// Second shared props type.
        second_rust_type: &'static str,
    },

    /// More than one struct derived `#[derive(InertiaFlash)]`.
    #[error(
        "multiple `InertiaFlash` types registered: `{first_rust_type}` and `{second_rust_type}`; an application may only register one flash data type"
    )]
    DuplicateFlashData {
        /// First flash data type.
        first_rust_type: &'static str,
        /// Second flash data type.
        second_rust_type: &'static str,
    },
}

/// A single variant of a `#[ts(const_enum)]` unit enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstEnumVariant {
    /// Rust variant identifier used as the JS object property key (e.g. `"PendingReview"`).
    pub key: String,
    /// Serialized string value (e.g. `"pending_review"`).
    pub value: String,
    /// Optional cleaned doc comment on the variant.
    pub doc: Option<String>,
    /// Optional metadata entries produced by `#[ts(meta(...))]` methods.
    pub meta: BTreeMap<String, serde_json::Value>,
}

/// Metadata for a runtime `as const` TypeScript enum object emitted into `enums.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstEnumDecl {
    /// Unqualified TypeScript enum name (e.g. `"OrderStatus"`).
    pub name: String,
    /// Optional dot-separated TypeScript namespace (e.g. `"Orders"`).
    pub namespace: Option<String>,
    /// Source Rust type name (for duplicate diagnostics).
    pub rust_type: &'static str,
    /// Optional cleaned doc comment on the enum.
    pub doc: Option<String>,
    /// Optional Rust source location for `@see` JSDoc tags.
    pub source: Option<SourceLocation>,
    /// Non-skipped unit variants in declaration order.
    pub variants: Vec<ConstEnumVariant>,
}

impl ConstEnumDecl {
    /// Return the fully qualified TypeScript name (`"Namespace.Name"` or `"Name"`).
    #[must_use]
    pub fn qualified_name(&self) -> String {
        match &self.namespace {
            Some(ns) => format!("{ns}.{}", self.name),
            None => self.name.clone(),
        }
    }

    /// Return the runtime export identifier used in `enums.ts`.
    ///
    /// Root enums keep their exact name (e.g. `OrderStatus`), while namespaced enums concatenate
    /// namespace segments and the enum name (e.g. `OrdersStatus`) so `enums.ts` uses 100% erasable
    /// TypeScript syntax and never collides with `export namespace Orders`.
    #[must_use]
    pub fn runtime_export_name(&self) -> String {
        match &self.namespace {
            Some(ns) => {
                let mut out = String::new();
                for seg in ns.split('.') {
                    out.push_str(seg);
                }
                out.push_str(&self.name);
                out
            }
            None => self.name.clone(),
        }
    }
}

/// State threaded through [`TsType::ts_ref`] while collecting transitive type declarations.
#[derive(Debug)]
pub struct TsContext {
    large_int: LargeInt,
    replacements: BTreeMap<String, String>,
    visited: HashSet<TypeId>,
    name_owners: BTreeMap<String, (TypeId, &'static str)>,
    declarations: BTreeMap<String, TsDecl>,
    const_enums: BTreeMap<String, ConstEnumDecl>,
    decl_stack: Vec<String>,
    decl_deps: BTreeMap<String, Vec<String>>,
    input_roots: HashSet<String>,
    input_scope_depth: usize,
    errors: Vec<EmitError>,
}

impl Default for TsContext {
    fn default() -> Self {
        Self::new(LargeInt::Number, BTreeMap::new())
    }
}

impl TsContext {
    /// Create a new context with the given integer mode and type replacements.
    #[must_use]
    pub fn new(large_int: LargeInt, replacements: BTreeMap<String, String>) -> Self {
        Self {
            large_int,
            replacements,
            visited: HashSet::new(),
            name_owners: BTreeMap::new(),
            declarations: BTreeMap::new(),
            const_enums: BTreeMap::new(),
            decl_stack: Vec::new(),
            decl_deps: BTreeMap::new(),
            input_roots: HashSet::new(),
            input_scope_depth: 0,
            errors: Vec::new(),
        }
    }

    /// Execute `f` inside an Inertia input collection scope.
    ///
    /// Any named declaration registered (or re-referenced) while inside an input scope — along
    /// with all declarations transitively reachable from it — is emitted as `export type Name = { ... };`
    /// rather than `export interface Name { ... }` so it satisfies Inertia's `RequestPayload`
    /// (`Record<string, FormDataConvertible>`) constraint.
    pub fn with_input_scope<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.input_scope_depth += 1;
        let result = f(self);
        self.input_scope_depth -= 1;
        result
    }

    /// Configured TypeScript representation for 64/128-bit integers.
    #[must_use]
    pub const fn large_int(&self) -> LargeInt {
        self.large_int
    }

    /// Look up a configured replacement for `name`.
    #[must_use]
    pub fn replacement(&self, name: &str) -> Option<&str> {
        self.replacements.get(name).map(String::as_str)
    }

    /// Return a configured replacement for `name` (or any of `aliases`), or `default`.
    #[must_use]
    pub fn scalar_or_replaced(&self, name: &str, default: &str) -> String {
        self.replacements
            .get(name)
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    }

    /// Register a named declaration (cycle-safe and duplicate-checked).
    ///
    /// If `name` has a replacement configured, returns the replacement without registering a
    /// declaration. Otherwise marks `decl_key` as visited *before* invoking `build`, so recursive
    /// types terminate cleanly.
    pub fn register_decl<F>(
        &mut self,
        decl_key: TypeId,
        name: &str,
        rust_type: &'static str,
        type_params: Vec<String>,
        category: DeclCategory,
        build: F,
    ) -> String
    where
        F: FnOnce(&mut Self) -> TsDeclKind,
    {
        self.register_decl_with_meta(
            decl_key,
            name,
            rust_type,
            type_params,
            category,
            TsDeclMeta::default(),
            build,
        )
    }

    /// Register a named declaration with optional namespace, doc comment, and source location
    /// metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn register_decl_with_meta<F>(
        &mut self,
        decl_key: TypeId,
        name: &str,
        rust_type: &'static str,
        type_params: Vec<String>,
        category: DeclCategory,
        meta: TsDeclMeta,
        build: F,
    ) -> String
    where
        F: FnOnce(&mut Self) -> TsDeclKind,
    {
        let qualified = match &meta.namespace {
            Some(ns) => format!("{ns}.{name}"),
            None => name.to_owned(),
        };

        if let Some(replaced) = self
            .replacements
            .get(&qualified)
            .or_else(|| self.replacements.get(name))
        {
            return replaced.clone();
        }

        if let Some(parent) = self.decl_stack.last() {
            self.decl_deps
                .entry(parent.clone())
                .or_default()
                .push(qualified.clone());
        }

        if self.input_scope_depth > 0 {
            self.input_roots.insert(qualified.clone());
        }

        if let Some((owner_id, owner_rust_type)) = self.name_owners.get(&qualified) {
            if *owner_id != decl_key {
                self.errors.push(EmitError::DuplicateTypeName {
                    ts_name: qualified.clone(),
                    first_rust_type: owner_rust_type,
                    second_rust_type: rust_type,
                });
                return qualified;
            }
        } else {
            self.name_owners
                .insert(qualified.clone(), (decl_key, rust_type));
        }

        if !self.visited.insert(decl_key) {
            return qualified;
        }

        self.decl_stack.push(qualified.clone());
        let kind = build(self);
        self.decl_stack.pop();

        self.declarations.insert(
            qualified.clone(),
            TsDecl {
                name: name.to_owned(),
                namespace: meta.namespace,
                type_params,
                kind,
                category,
                rust_type,
                doc: meta.doc,
                source: meta.source,
            },
        );
        qualified
    }

    /// Register a runtime `as const` enum declaration (from `#[ts(const_enum)]` / `#[ts(meta(...))]`).
    pub fn register_const_enum(&mut self, decl: ConstEnumDecl) {
        let key = decl.qualified_name();
        self.const_enums.entry(key).or_insert(decl);
    }
}

/// Collected TypeScript declarations, dependency graph, and runtime const enums returned by
/// [`TsContext::finish_all`].
#[derive(Debug, Clone, Default)]
pub struct TsCollected {
    /// Named TypeScript declarations.
    pub decls: Vec<TsDecl>,
    /// Dependency graph keyed by qualified declaration name.
    pub decl_deps: BTreeMap<String, Vec<String>>,
    /// Runtime `as const` enum declarations.
    pub const_enums: Vec<ConstEnumDecl>,
}

impl TsContext {
    /// Record an error directly into the context.
    pub fn push_error(&mut self, error: EmitError) {
        self.errors.push(error);
    }

    /// Consume the context, returning collected declarations or the first error.
    ///
    /// # Errors
    ///
    /// Returns an [`EmitError`] if duplicate type names or other conflicts were detected.
    pub fn finish(self) -> Result<Vec<TsDecl>, EmitError> {
        Ok(self.finish_all()?.decls)
    }

    /// Consume the context, returning declarations, dependency graph, and runtime const enums.
    ///
    /// # Errors
    ///
    /// Returns an [`EmitError`] if duplicate type names or other conflicts were detected.
    pub fn finish_all(mut self) -> Result<TsCollected, EmitError> {
        if let Some(error) = self.errors.into_iter().next() {
            return Err(error);
        }

        let mut reachable_from_input: HashSet<String> = HashSet::new();
        let mut queue: Vec<String> = self.input_roots.into_iter().collect();
        while let Some(name) = queue.pop() {
            if !reachable_from_input.insert(name.clone()) {
                continue;
            }
            if let Some(deps) = self.decl_deps.get(&name) {
                for dep in deps {
                    if !reachable_from_input.contains(dep) {
                        queue.push(dep.clone());
                    }
                }
            }
        }

        for (name, decl) in &mut self.declarations {
            if reachable_from_input.contains(name)
                && let TsDeclKind::Interface { fields } = &mut decl.kind
            {
                let fields = std::mem::take(fields);
                decl.kind = TsDeclKind::ObjectType { fields };
            }
        }

        Ok(TsCollected {
            decls: self.declarations.into_values().collect(),
            decl_deps: self.decl_deps,
            const_enums: self.const_enums.into_values().collect(),
        })
    }
}

impl TsContext {
    /// Helper to register a built-in named declaration for a concrete or generic type marker.
    pub fn register_builtin<Marker: 'static, F>(
        &mut self,
        name: &str,
        type_params: &[&str],
        build: F,
    ) -> String
    where
        F: FnOnce(&mut Self) -> TsDeclKind,
    {
        self.register_decl(
            TypeId::of::<Marker>(),
            name,
            type_name::<Marker>(),
            type_params.iter().map(|s| (*s).to_owned()).collect(),
            DeclCategory::Builtin,
            build,
        )
    }
}

/// Core trait for Rust types that can be represented in TypeScript.
///
/// Implemented for Rust standard library types, `laravel-rust` 0.5 types (time, `Decimal`,
/// `Uuid`, `Ulid`, `Json<T>`, paginators, model relations), and `TypedProp` wrappers.
/// User types should derive this via `#[derive(TsType)]`, `#[derive(InertiaProps)]`,
/// `#[derive(InertiaPage)]`, `#[derive(InertiaShared)]`, or `#[derive(InertiaFlash)]`.
pub trait TsType {
    /// Whether a struct field of this type is optional (`field?: T`) by default
    /// (for example `Deferred<T>`, `Optional<T>`, and `OmitIfNone<T>`).
    const IS_OPTIONAL_FIELD: bool = false;

    /// Whether this type is a `laravel::model` relation that expands to multiple flattened
    /// optional keys (the relation itself plus optional `_count`/`_exists` aggregate keys).
    const IS_RELATION: bool = false;

    /// Return the TypeScript type expression for this type and register any transitively
    /// referenced named declarations in `ctx`.
    fn ts_ref(ctx: &mut TsContext) -> String;

    /// Return the inner TypeScript type expression when `Option::None` is omitted
    /// (`#[serde(skip_serializing_if = "Option::is_none")]` or `#[inertia(omit_if_none)]`).
    ///
    /// Overridden by `Option<T>` to return `T::ts_ref(ctx)` instead of `T | null`.
    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        Self::ts_ref(ctx)
    }

    /// Emit the TypeScript property or properties for a named struct field of this type.
    ///
    /// `raw_name` is the Rust identifier name (without `r#`), `explicit_rename` is from
    /// `#[ts(rename = "...")]` or `#[serde(rename = "...")]`, and `rename_all` is the
    /// container's `#[serde(rename_all = "...")]` rule.
    fn emit_fields(
        raw_name: &str,
        explicit_rename: Option<&str>,
        rename_all: RenameRule,
        ctx: &mut TsContext,
    ) -> Vec<TsField> {
        let name = explicit_rename
            .map(str::to_owned)
            .unwrap_or_else(|| rename_all.apply_field(raw_name));
        vec![TsField {
            name,
            ty: Self::ts_ref(ctx),
            optional: Self::IS_OPTIONAL_FIELD,
            doc: None,
        }]
    }
}

/// Format a TypeScript property name, quoting it if it is not a valid JS identifier.
#[must_use]
pub fn format_ts_property_name(name: &str) -> String {
    if is_valid_ts_identifier(name) {
        name.to_owned()
    } else {
        format_ts_string_literal(name)
    }
}

/// Format a string as a single-quoted TypeScript string literal, escaping special characters.
#[must_use]
pub fn format_ts_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                use fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn is_valid_ts_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$')
}

/// Format a list of [`TsField`] values as an inline TypeScript object type literal
/// (`{ a: string; b?: number }` or `Record<string, never>` when empty).
#[must_use]
pub fn format_inline_object(fields: &[TsField]) -> String {
    if fields.is_empty() {
        return "{}".to_owned();
    }
    let parts: Vec<String> = fields
        .iter()
        .map(|f| {
            let key = format_ts_property_name(&f.name);
            let opt = if f.optional { "?" } else { "" };
            format!("{key}{opt}: {}", f.ty)
        })
        .collect();
    format!("{{ {} }}", parts.join("; "))
}

/// Wrap `ty` in parentheses if it contains top-level union/intersection operators that would bind
/// looser than `&` or `[]`.
#[must_use]
pub fn parenthesize_if_compound(ty: &str) -> String {
    let mut depth = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in ty.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_single {
            if ch == '\\' {
                escaped = true;
            } else if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        match ch {
            '\'' => in_single = true,
            '"' => in_double = true,
            '(' | '{' | '[' | '<' => depth += 1,
            ')' | '}' | ']' | '>' => depth = depth.saturating_sub(1),
            '|' | '&' if depth == 0 => return format!("({ty})"),
            _ => {}
        }
    }
    ty.to_owned()
}
