use std::collections::HashMap;

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::{Attribute, Data, DeriveInput, Fields, LitStr, Meta, Token, Type, Visibility};

use crate::attrs::{ContainerAttrs, FieldAttrs};
use crate::ts_type::{self, TsDeriveMode};

#[derive(Debug, Clone, Copy)]
enum ChannelKindAttr {
    Public,
    Private,
    Presence,
}

#[derive(Debug)]
struct BroadcastAttrs {
    channels: Vec<(ChannelKindAttr, String)>,
    event_as: Option<String>,
}

pub(crate) fn expand_broadcast(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`#[derive(InertiaBroadcast)]` does not support generic structs",
        ));
    }

    let ident = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "`#[derive(InertiaBroadcast)]` requires a struct",
        ));
    };

    let container = ContainerAttrs::parse(&input.attrs)?;
    let b_attrs = parse_broadcast_attrs(&input.attrs)?;

    // Build map of field name -> Rust type (including private fields, because `#[event(broadcast(..))]`
    // allows channel placeholders to reference private fields).
    let mut field_types: HashMap<String, &Type> = HashMap::new();
    match &data.fields {
        Fields::Named(fields) => {
            for f in &fields.named {
                let raw_name = f.ident.as_ref().expect("named field").unraw().to_string();
                field_types.insert(raw_name, &f.ty);
            }
        }
        Fields::Unit => {}
        Fields::Unnamed(_) => {
            return Err(syn::Error::new_spanned(
                ident,
                "`#[derive(InertiaBroadcast)]` requires a struct with named fields or a unit struct",
            ));
        }
    }

    // For `TsType` payload generation, `#[event(broadcast(..))]` serializes only `pub` fields
    // (unless overridden by `#[ts(...)]` or `#[serde(...)]`). Build a filtered copy of the input
    // that marks non-`pub` fields with `#[ts(skip)]` so `ts_type::expand` produces exact payload fidelity.
    let mut payload_input = input.clone();
    if let Data::Struct(ref mut s) = payload_input.data
        && let Fields::Named(ref mut named) = s.fields
    {
        for field in &mut named.named {
            if !matches!(field.vis, Visibility::Public(_)) {
                let already_skipped = FieldAttrs::parse(&field.attrs)
                    .map(|fa| fa.is_skipped_ts(false))
                    .unwrap_or(false);
                if !already_skipped {
                    field.attrs.push(syn::parse_quote!(#[ts(skip)]));
                }
            }
        }
    }

    let ts_impl = ts_type::expand(&payload_input, TsDeriveMode::Props)?;

    let key_name = ident.unraw().to_string();
    let event_name = b_attrs.event_as.unwrap_or_else(|| key_name.clone());

    let mut channel_exprs = Vec::new();
    for (kind, pattern) in &b_attrs.channels {
        let kind_tokens = match kind {
            ChannelKindAttr::Public => {
                quote!(::laravel_inertia_types::BroadcastChannelKind::Public)
            }
            ChannelKindAttr::Private => {
                quote!(::laravel_inertia_types::BroadcastChannelKind::Private)
            }
            ChannelKindAttr::Presence => {
                quote!(::laravel_inertia_types::BroadcastChannelKind::Presence)
            }
        };

        let mut param_exprs = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for seg in pattern.split('.') {
            if let Some(param) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}'))
                && !param.is_empty()
                && seen.insert(param.to_owned())
            {
                let ty_expr = match field_types.get(param) {
                    Some(ty) => quote!(<#ty as ::laravel_inertia_types::TsType>::ts_ref(ctx)),
                    None => quote!(::std::string::String::from("string | number")),
                };
                param_exprs.push(quote! {
                    ::laravel_inertia_types::BroadcastChannelParam {
                        name: ::std::string::String::from(#param),
                        ts_type: #ty_expr,
                    }
                });
            }
        }

        channel_exprs.push(quote! {
            ::laravel_inertia_types::BroadcastChannelDecl {
                kind: #kind_tokens,
                pattern: ::std::string::String::from(#pattern),
                params: ::std::vec![#(#param_exprs),*],
            }
        });
    }

    let doc_tokens = match &container.doc {
        Some(doc) => quote!(::core::option::Option::Some(::std::string::String::from(#doc))),
        None => quote!(::core::option::Option::None),
    };
    let source_file = quote_spanned!(ident.span() => ::core::file!());
    let source_line = quote_spanned!(ident.span() => ::core::line!());

    Ok(quote! {
        #ts_impl

        impl ::laravel_inertia_types::InertiaBroadcast for #ident {
            fn broadcast_decl(ctx: &mut ::laravel_inertia_types::TsContext) -> ::laravel_inertia_types::BroadcastEventDecl {
                let payload_ts_type = <Self as ::laravel_inertia_types::TsType>::ts_ref(ctx);
                ::laravel_inertia_types::BroadcastEventDecl {
                    event_name: ::std::string::String::from(#event_name),
                    key_name: ::std::string::String::from(#key_name),
                    payload_ts_type,
                    rust_type: ::core::any::type_name::<Self>(),
                    channels: ::std::vec![#(#channel_exprs),*],
                    doc: #doc_tokens,
                    source: ::core::option::Option::Some(::laravel_inertia_types::SourceLocation {
                        file: #source_file,
                        line: #source_line,
                    }),
                }
            }
        }

        ::laravel_inertia_types::__private::inventory::submit! {
            ::laravel_inertia_types::registry::BroadcastRegistration {
                rust_type: ::core::any::type_name::<#ident>,
                collect: <#ident as ::laravel_inertia_types::InertiaBroadcast>::broadcast_decl,
            }
        }
    })
}

fn parse_broadcast_attrs(attrs: &[Attribute]) -> syn::Result<BroadcastAttrs> {
    let mut out = BroadcastAttrs {
        channels: Vec::new(),
        event_as: None,
    };

    for attr in attrs {
        if attr.path().is_ident("event") {
            let items = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            for meta in items {
                if let Meta::List(list) = meta
                    && list.path.is_ident("broadcast")
                {
                    list.parse_args_with(|input: ParseStream<'_>| {
                        parse_broadcast_args(input, &mut out)
                    })?;
                }
            }
        } else if attr.path().is_ident("broadcast") {
            attr.parse_args_with(|input: ParseStream<'_>| parse_broadcast_args(input, &mut out))?;
        }
    }

    Ok(out)
}

fn parse_broadcast_args(input: ParseStream<'_>, out: &mut BroadcastAttrs) -> syn::Result<()> {
    while !input.is_empty() {
        let ident = syn::Ident::parse_any(input)?;
        match ident.to_string().as_str() {
            "public" => {
                let _eq: Token![=] = input.parse()?;
                let lit: LitStr = input.parse()?;
                out.channels.push((ChannelKindAttr::Public, lit.value()));
            }
            "private" => {
                let _eq: Token![=] = input.parse()?;
                let lit: LitStr = input.parse()?;
                out.channels.push((ChannelKindAttr::Private, lit.value()));
            }
            "presence" => {
                let _eq: Token![=] = input.parse()?;
                let lit: LitStr = input.parse()?;
                out.channels.push((ChannelKindAttr::Presence, lit.value()));
            }
            "name" | "as" => {
                let _eq: Token![=] = input.parse()?;
                let lit: LitStr = input.parse()?;
                out.event_as = Some(lit.value());
            }
            // Ignore `laravel-rust` modifiers like `immediately`, `on_queue = "..."`, `connection = "..."`
            _ => {
                if input.peek(Token![=]) {
                    let _eq: Token![=] = input.parse()?;
                    let _expr: syn::Expr = input.parse()?;
                } else if input.peek(syn::token::Paren) {
                    let content;
                    syn::parenthesized!(content in input);
                    let _tokens: TokenStream = content.parse()?;
                }
            }
        }
        if !input.is_empty() {
            let _comma: Token![,] = input.parse()?;
        }
    }
    Ok(())
}
