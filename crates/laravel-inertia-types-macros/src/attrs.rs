use proc_macro2::TokenTree;
use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprLit, Lit, LitStr, Meta, Token, Type, TypePath};

use crate::rename::RenameRule;

#[derive(Debug, Default)]
pub(crate) struct ContainerAttrs {
    pub(crate) serde_rename: Option<String>,
    pub(crate) serde_rename_deserialize: Option<String>,
    pub(crate) ts_rename: Option<String>,
    pub(crate) ts_namespace: Option<String>,
    pub(crate) ts_const_enum: bool,
    pub(crate) ts_meta_methods: Vec<syn::Ident>,
    pub(crate) ts_routes: Vec<String>,
    pub(crate) rename_all: RenameRule,
    pub(crate) rename_all_deserialize: Option<RenameRule>,
    pub(crate) serde_default: bool,
    pub(crate) tag: Option<String>,
    pub(crate) content: Option<String>,
    pub(crate) untagged: bool,
    pub(crate) transparent: bool,
    pub(crate) page_component: Option<String>,
    pub(crate) doc: Option<String>,
}

impl ContainerAttrs {
    pub(crate) fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut out = Self {
            doc: extract_doc_comment(attrs),
            ..Self::default()
        };
        for attr in attrs {
            if attr.path().is_ident("serde") {
                parse_serde_container(attr, &mut out)?;
            } else if attr.path().is_ident("ts") {
                parse_ts_container(attr, &mut out)?;
            } else if attr.path().is_ident("page") {
                out.page_component = Some(parse_page_attr(attr)?);
            }
        }
        if out.untagged && (out.tag.is_some() || out.content.is_some()) {
            return Err(syn::Error::new_spanned(
                &attrs[0],
                "`#[serde(untagged)]` cannot be combined with `tag` or `content`",
            ));
        }
        if out.content.is_some() && out.tag.is_none() {
            return Err(syn::Error::new_spanned(
                &attrs[0],
                "`#[serde(content = \"...\")]` requires `#[serde(tag = \"...\")]`",
            ));
        }
        Ok(out)
    }

    pub(crate) fn ts_name(&self, ident: &syn::Ident, for_input: bool) -> String {
        self.ts_rename
            .clone()
            .or_else(|| {
                if for_input {
                    self.serde_rename_deserialize.clone()
                } else {
                    None
                }
            })
            .or_else(|| self.serde_rename.clone())
            .unwrap_or_else(|| ident.to_string())
    }

    pub(crate) fn effective_rename_all(&self, for_input: bool) -> RenameRule {
        if for_input {
            self.rename_all_deserialize.unwrap_or(self.rename_all)
        } else {
            self.rename_all
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct FieldAttrs {
    pub(crate) serde_rename: Option<String>,
    pub(crate) serde_rename_deserialize: Option<String>,
    pub(crate) ts_rename: Option<String>,
    pub(crate) serde_skip_both: bool,
    pub(crate) serde_skip_serializing: bool,
    pub(crate) serde_skip_deserializing: bool,
    pub(crate) serde_default: bool,
    pub(crate) ts_skip: bool,
    pub(crate) skip_if_option_none: bool,
    pub(crate) flatten: bool,
    pub(crate) ts_type: Option<String>,
    pub(crate) ts_optional: bool,
    pub(crate) omit_if_none: bool,
    pub(crate) validate_confirmed: bool,
    pub(crate) doc: Option<String>,
}

impl FieldAttrs {
    pub(crate) fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut out = Self {
            doc: extract_doc_comment(attrs),
            ..Self::default()
        };
        for attr in attrs {
            if attr.path().is_ident("serde") {
                parse_serde_field(attr, &mut out)?;
            } else if attr.path().is_ident("ts") {
                parse_ts_field(attr, &mut out)?;
            } else if attr.path().is_ident("inertia") {
                parse_inertia_field(attr, &mut out)?;
            } else if attr.path().is_ident("default") {
                out.serde_default = true;
            } else if attr.path().is_ident("validate") && has_bare_confirmed_rule(attr) {
                out.validate_confirmed = true;
            }
        }
        Ok(out)
    }

    pub(crate) fn is_skipped_ts(&self, for_input: bool) -> bool {
        self.ts_skip
            || self.serde_skip_both
            || if for_input {
                self.serde_skip_deserializing
            } else {
                self.serde_skip_serializing
            }
    }

    pub(crate) fn is_skipped_runtime(&self) -> bool {
        self.serde_skip_both || self.serde_skip_serializing
    }

    pub(crate) fn explicit_ts_rename(&self, for_input: bool) -> Option<&str> {
        let de = for_input
            .then_some(self.serde_rename_deserialize.as_deref())
            .flatten();
        self.ts_rename
            .as_deref()
            .or(de)
            .or(self.serde_rename.as_deref())
    }

    pub(crate) fn runtime_key(&self, raw_name: &str, rename_all: RenameRule) -> String {
        self.serde_rename
            .clone()
            .unwrap_or_else(|| rename_all.apply_field(raw_name))
    }
}

#[derive(Debug, Default)]
pub(crate) struct VariantAttrs {
    pub(crate) serde_rename: Option<String>,
    pub(crate) ts_rename: Option<String>,
    pub(crate) rename_all: RenameRule,
    pub(crate) skip: bool,
    pub(crate) untagged: bool,
    pub(crate) doc: Option<String>,
}

impl VariantAttrs {
    pub(crate) fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut out = Self {
            doc: extract_doc_comment(attrs),
            ..Self::default()
        };
        for attr in attrs {
            if attr.path().is_ident("serde") {
                parse_serde_variant(attr, &mut out)?;
            } else if attr.path().is_ident("ts") {
                parse_ts_variant(attr, &mut out)?;
            }
        }
        Ok(out)
    }

    pub(crate) fn variant_name(
        &self,
        ident: &syn::Ident,
        container_rename_all: RenameRule,
    ) -> String {
        self.ts_rename
            .clone()
            .or_else(|| self.serde_rename.clone())
            .unwrap_or_else(|| container_rename_all.apply_variant(&ident.to_string()))
    }
}

fn parse_serde_container(attr: &Attribute, out: &mut ContainerAttrs) -> syn::Result<()> {
    let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    for meta in items {
        match meta {
            Meta::NameValue(nv) if nv.path.is_ident("rename") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.serde_rename = Some(s);
                }
            }
            Meta::List(list) if list.path.is_ident("rename") => {
                let (ser, de) = extract_ser_de_nested(&list)?;
                if ser.is_some() {
                    out.serde_rename = ser;
                }
                if de.is_some() {
                    out.serde_rename_deserialize = de;
                }
            }
            Meta::NameValue(nv) if nv.path.is_ident("rename_all") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.rename_all = RenameRule::parse(&s).ok_or_else(|| {
                        syn::Error::new_spanned(
                            &nv.value,
                            format!("unknown serde `rename_all` rule `{s}`"),
                        )
                    })?;
                }
            }
            Meta::List(list) if list.path.is_ident("rename_all") => {
                let (ser, de) = extract_ser_de_nested(&list)?;
                if let Some(s) = ser {
                    out.rename_all = RenameRule::parse(&s).ok_or_else(|| {
                        syn::Error::new_spanned(
                            &list,
                            format!("unknown serde `rename_all` rule `{s}`"),
                        )
                    })?;
                }
                if let Some(s) = de {
                    out.rename_all_deserialize = Some(RenameRule::parse(&s).ok_or_else(|| {
                        syn::Error::new_spanned(
                            &list,
                            format!("unknown serde `rename_all` rule `{s}`"),
                        )
                    })?);
                }
            }
            Meta::Path(p) if p.is_ident("default") => {
                out.serde_default = true;
            }
            Meta::NameValue(nv) if nv.path.is_ident("default") => {
                out.serde_default = true;
            }
            Meta::NameValue(nv) if nv.path.is_ident("tag") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.tag = Some(s);
                }
            }
            Meta::NameValue(nv) if nv.path.is_ident("content") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.content = Some(s);
                }
            }
            Meta::Path(p) if p.is_ident("untagged") => {
                out.untagged = true;
            }
            Meta::Path(p) if p.is_ident("transparent") => {
                out.transparent = true;
            }
            // Ignore other serde container attributes (crate, deny_unknown_fields, bound, etc.)
            _ => {}
        }
    }
    Ok(())
}

fn parse_ts_container(attr: &Attribute, out: &mut ContainerAttrs) -> syn::Result<()> {
    let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    for meta in items {
        match meta {
            Meta::NameValue(nv) if nv.path.is_ident("rename") => {
                let s = require_str(&nv.value, "rename")?;
                out.ts_rename = Some(s);
            }
            Meta::NameValue(nv) if nv.path.is_ident("namespace") => {
                let s = require_str(&nv.value, "namespace")?;
                validate_ts_namespace(&s, &nv.value)?;
                out.ts_namespace = Some(s);
            }
            Meta::Path(p) if p.is_ident("const_enum") => {
                out.ts_const_enum = true;
            }
            Meta::List(list) if list.path.is_ident("meta") => {
                let methods =
                    list.parse_args_with(Punctuated::<syn::Ident, Token![,]>::parse_terminated)?;
                if methods.is_empty() {
                    return Err(syn::Error::new_spanned(
                        list,
                        "`#[ts(meta(...))]` requires at least one zero-arg method name (e.g. `#[ts(meta(label, color))]`)",
                    ));
                }
                out.ts_const_enum = true;
                out.ts_meta_methods.extend(methods);
            }
            Meta::NameValue(nv) if nv.path.is_ident("route") => {
                let s = require_str(&nv.value, "route")?;
                if s.trim().is_empty() {
                    return Err(syn::Error::new_spanned(
                        &nv.value,
                        "`#[ts(route = \"...\")]` must not be empty",
                    ));
                }
                out.ts_routes.push(s);
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "unsupported `#[ts(...)]` container attribute; expected `rename = \"...\"`, `namespace = \"...\"`, `route = \"...\"`, `const_enum`, or `meta(...)`",
                ));
            }
        }
    }
    Ok(())
}

fn validate_ts_namespace(ns: &str, tokens: &Expr) -> syn::Result<()> {
    if ns.is_empty() {
        return Err(syn::Error::new_spanned(
            tokens,
            "`#[ts(namespace = \"...\")]` must not be empty",
        ));
    }
    for segment in ns.split('.') {
        let mut chars = segment.chars();
        let valid = match chars.next() {
            Some(first) if first.is_ascii_alphabetic() || first == '_' || first == '$' => {
                chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$')
            }
            _ => false,
        };
        if !valid {
            return Err(syn::Error::new_spanned(
                tokens,
                format!(
                    "invalid TypeScript namespace `{ns}`: segment `{segment}` must be a valid TypeScript identifier"
                ),
            ));
        }
    }
    Ok(())
}

pub(crate) fn extract_doc_comment(attrs: &[Attribute]) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let Meta::NameValue(nv) = &attr.meta
            && let Some(raw) = extract_str(&nv.value)
        {
            for line in raw.lines() {
                let trimmed = line.strip_prefix(' ').unwrap_or(line);
                lines.push(trimmed.trim_end().to_owned());
            }
        }
    }
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

fn parse_page_attr(attr: &Attribute) -> syn::Result<String> {
    attr.parse_args_with(|input: ParseStream<'_>| {
        if input.peek(LitStr) {
            let lit: LitStr = input.parse()?;
            Ok(lit.value())
        } else {
            let ident: syn::Ident = input.parse()?;
            if ident != "component" {
                return Err(syn::Error::new_spanned(
                    ident,
                    "expected `#[page(\"Posts/Show\")]` or `#[page(component = \"Posts/Show\")]`",
                ));
            }
            let _eq: Token![=] = input.parse()?;
            let lit: LitStr = input.parse()?;
            Ok(lit.value())
        }
    })
}

fn parse_serde_field(attr: &Attribute, out: &mut FieldAttrs) -> syn::Result<()> {
    let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    for meta in items {
        match meta {
            Meta::NameValue(nv) if nv.path.is_ident("rename") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.serde_rename = Some(s);
                }
            }
            Meta::List(list) if list.path.is_ident("rename") => {
                let (ser, de) = extract_ser_de_nested(&list)?;
                if ser.is_some() {
                    out.serde_rename = ser;
                }
                if de.is_some() {
                    out.serde_rename_deserialize = de;
                }
            }
            Meta::Path(p) if p.is_ident("skip") => {
                out.serde_skip_both = true;
            }
            Meta::Path(p) if p.is_ident("skip_serializing") => {
                out.serde_skip_serializing = true;
            }
            Meta::Path(p) if p.is_ident("skip_deserializing") => {
                out.serde_skip_deserializing = true;
            }
            Meta::Path(p) if p.is_ident("default") => {
                out.serde_default = true;
            }
            Meta::NameValue(nv) if nv.path.is_ident("default") => {
                out.serde_default = true;
            }
            Meta::NameValue(nv) if nv.path.is_ident("skip_serializing_if") => {
                if let Some(s) = extract_str(&nv.value)
                    && is_option_is_none(&s)
                {
                    out.skip_if_option_none = true;
                }
            }
            Meta::Path(p) if p.is_ident("flatten") => {
                out.flatten = true;
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_ts_field(attr: &Attribute, out: &mut FieldAttrs) -> syn::Result<()> {
    use syn::ext::IdentExt as _;

    attr.parse_args_with(|input: ParseStream<'_>| {
        while !input.is_empty() {
            let ident = syn::Ident::parse_any(input)?;
            match ident.to_string().as_str() {
                "type" => {
                    let _eq: Token![=] = input.parse()?;
                    let lit: LitStr = input.parse()?;
                    out.ts_type = Some(lit.value());
                }
                "rename" => {
                    let _eq: Token![=] = input.parse()?;
                    let lit: LitStr = input.parse()?;
                    out.ts_rename = Some(lit.value());
                }
                "skip" => {
                    out.ts_skip = true;
                }
                "optional" => {
                    out.ts_optional = true;
                }
                other => {
                    return Err(syn::Error::new_spanned(
                        ident,
                        format!(
                            "unsupported `#[ts({other})]` field attribute; expected `type = \"...\"`, `rename = \"...\"`, `skip`, or `optional`"
                        ),
                    ));
                }
            }
            if !input.is_empty() {
                let _comma: Token![,] = input.parse()?;
            }
        }
        Ok(())
    })
}

fn parse_inertia_field(attr: &Attribute, out: &mut FieldAttrs) -> syn::Result<()> {
    let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    for meta in items {
        match meta {
            Meta::Path(p) if p.is_ident("omit_if_none") => {
                out.omit_if_none = true;
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "unsupported `#[inertia(...)]` field attribute; expected `omit_if_none`",
                ));
            }
        }
    }
    Ok(())
}

fn parse_serde_variant(attr: &Attribute, out: &mut VariantAttrs) -> syn::Result<()> {
    let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    for meta in items {
        match meta {
            Meta::NameValue(nv) if nv.path.is_ident("rename") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.serde_rename = Some(s);
                }
            }
            Meta::List(list) if list.path.is_ident("rename") => {
                let (ser, _de) = extract_ser_de_nested(&list)?;
                if ser.is_some() {
                    out.serde_rename = ser;
                }
            }
            Meta::NameValue(nv) if nv.path.is_ident("rename_all") => {
                if let Some(s) = extract_str(&nv.value) {
                    out.rename_all = RenameRule::parse(&s).ok_or_else(|| {
                        syn::Error::new_spanned(
                            &nv.value,
                            format!("unknown serde `rename_all` rule `{s}`"),
                        )
                    })?;
                }
            }
            Meta::Path(p) if p.is_ident("skip") || p.is_ident("skip_serializing") => {
                out.skip = true;
            }
            Meta::Path(p) if p.is_ident("untagged") => {
                out.untagged = true;
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_ts_variant(attr: &Attribute, out: &mut VariantAttrs) -> syn::Result<()> {
    let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    for meta in items {
        match meta {
            Meta::NameValue(nv) if nv.path.is_ident("rename") => {
                out.ts_rename = Some(require_str(&nv.value, "rename")?);
            }
            Meta::Path(p) if p.is_ident("skip") => {
                out.skip = true;
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "unsupported `#[ts(...)]` variant attribute; expected `rename = \"...\"` or `skip`",
                ));
            }
        }
    }
    Ok(())
}

/// Returns `true` if `#[validate(...)]` contains a bare top-level `confirmed` rule.
fn has_bare_confirmed_rule(attr: &Attribute) -> bool {
    let Meta::List(list) = &attr.meta else {
        return false;
    };
    let mut segment: Vec<TokenTree> = Vec::new();
    for tt in list.tokens.clone() {
        if let TokenTree::Punct(p) = &tt
            && p.as_char() == ','
        {
            if is_confirmed_segment(&segment) {
                return true;
            }
            segment.clear();
        } else {
            segment.push(tt);
        }
    }
    is_confirmed_segment(&segment)
}

fn is_confirmed_segment(tokens: &[TokenTree]) -> bool {
    matches!(tokens, [TokenTree::Ident(id)] if id == "confirmed")
}

fn extract_ser_de_nested(list: &syn::MetaList) -> syn::Result<(Option<String>, Option<String>)> {
    let items = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut ser = None;
    let mut de = None;
    for meta in items {
        if let Meta::NameValue(nv) = meta {
            if nv.path.is_ident("serialize") {
                ser = extract_str(&nv.value);
            } else if nv.path.is_ident("deserialize") {
                de = extract_str(&nv.value);
            }
        }
    }
    Ok((ser, de))
}

fn extract_str(expr: &Expr) -> Option<String> {
    if let Expr::Lit(ExprLit {
        lit: Lit::Str(lit), ..
    }) = expr
    {
        Some(lit.value())
    } else {
        None
    }
}

fn require_str(expr: &Expr, key: &str) -> syn::Result<String> {
    extract_str(expr)
        .ok_or_else(|| syn::Error::new_spanned(expr, format!("`{key}` expects a string literal")))
}

fn is_option_is_none(path: &str) -> bool {
    let trimmed = path.trim();
    trimmed == "Option::is_none"
        || trimmed.ends_with("::Option::is_none")
        || trimmed == "option::Option::is_none"
}

/// Heuristic check for whether a syntactic type is `Option<...>`.
pub(crate) fn is_option_type(ty: &Type) -> bool {
    let Type::Path(TypePath { qself: None, path }) = ty else {
        return false;
    };
    path.segments.last().is_some_and(|seg| {
        seg.ident == "Option" && matches!(seg.arguments, syn::PathArguments::AngleBracketed(_))
    })
}
