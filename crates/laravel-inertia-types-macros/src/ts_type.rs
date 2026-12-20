use std::collections::{HashMap, HashSet};

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::visit_mut::{self, VisitMut};
use syn::{
    Data, DataEnum, DataStruct, DeriveInput, Field, Fields, GenericParam, Ident, Lifetime, Type,
};

use crate::attrs::{ContainerAttrs, FieldAttrs, VariantAttrs, is_option_type};
use crate::rename::RenameRule;

/// Mode controlling how `TsType` treats unit structs, flash-style `Option<T>` fields, and
/// request/form input structs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TsDeriveMode {
    /// Standard `#[derive(TsType)]`.
    Standard,
    /// `#[derive(InertiaProps)]` / `#[derive(InertiaShared)]` — unit structs emit `{}`.
    Props,
    /// `#[derive(InertiaPage)]` — unit structs emit `{}` and declaration category is `Page`.
    Page,
    /// `#[derive(InertiaFlash)]` — unit structs emit `{}` and `Option<T>` fields emit `field?: T`.
    Flash,
    /// `#[derive(InertiaInput)]` — request form/query input structs (`#[serde(default)]` optional,
    /// `#[validate(confirmed)]` emits `<field>_confirmation`, respects `skip_deserializing`).
    Input,
}

impl TsDeriveMode {
    const fn is_input(self) -> bool {
        matches!(self, Self::Input)
    }
}

pub(crate) fn expand(input: &DeriveInput, mode: TsDeriveMode) -> syn::Result<TokenStream> {
    let container = ContainerAttrs::parse(&input.attrs)?;
    let ident = &input.ident;
    let ts_name = container.ts_name(ident, mode.is_input());
    let category = match mode {
        TsDeriveMode::Page => quote!(::laravel_inertia_types::DeclCategory::Page),
        TsDeriveMode::Standard
        | TsDeriveMode::Props
        | TsDeriveMode::Flash
        | TsDeriveMode::Input => {
            quote!(::laravel_inertia_types::DeclCategory::Type)
        }
    };

    // Collect generic type params, lifetimes, and const params.
    let type_params: Vec<&Ident> = input
        .generics
        .params
        .iter()
        .filter_map(|p| match p {
            GenericParam::Type(tp) => Some(&tp.ident),
            _ => None,
        })
        .collect();
    let const_params: HashSet<String> = input
        .generics
        .params
        .iter()
        .filter_map(|p| match p {
            GenericParam::Const(cp) => Some(cp.ident.to_string()),
            _ => None,
        })
        .collect();
    let lifetimes: HashSet<String> = input
        .generics
        .params
        .iter()
        .filter_map(|p| match p {
            GenericParam::Lifetime(lt) => Some(lt.lifetime.ident.to_string()),
            _ => None,
        })
        .collect();

    let mut param_map: HashMap<String, Ident> = HashMap::new();
    let mut param_defs = Vec::new();
    let mut param_names = Vec::new();

    for (idx, tp) in type_params.iter().enumerate() {
        let placeholder = format_ident!("__TsParam_{idx}");
        let name_str = tp.to_string();
        param_defs.push(quote! {
            struct #placeholder;
            impl ::laravel_inertia_types::TsType for #placeholder {
                fn ts_ref(_ctx: &mut ::laravel_inertia_types::TsContext) -> ::std::string::String {
                    ::std::string::String::from(#name_str)
                }
            }
        });
        param_map.insert(name_str.clone(), placeholder);
        param_names.push(name_str);
    }

    let subst = TypeSubst {
        type_params: &param_map,
        const_params: &const_params,
        lifetimes: &lifetimes,
    };

    let mut used_type_params: HashSet<String> = HashSet::new();
    let mut const_enum_reg_stmt = TokenStream::new();
    let mut const_enum_inventory = TokenStream::new();

    if container.ts_const_enum {
        if !input.generics.params.is_empty() {
            return Err(syn::Error::new_spanned(
                &input.generics,
                "`#[ts(const_enum)]` / `#[ts(meta(...))]` does not support generic enums",
            ));
        }
        if container.tag.is_some() || container.content.is_some() || container.untagged {
            return Err(syn::Error::new_spanned(
                ident,
                "`#[ts(const_enum)]` / `#[ts(meta(...))]` requires plain string-serialized unit enums (not `tag`/`content`/`untagged`)",
            ));
        }
    }

    let body = match &input.data {
        Data::Struct(data) => {
            if container.ts_const_enum {
                return Err(syn::Error::new_spanned(
                    ident,
                    "`#[ts(const_enum)]` / `#[ts(meta(...))]` can only be used on unit enums",
                ));
            }
            build_struct_decl(data, &container, mode, &subst, &mut used_type_params)?
        }
        Data::Enum(data) => {
            if container.ts_const_enum {
                let (stmt, inv) = build_const_enum_registration(ident, data, &container, &ts_name)?;
                const_enum_reg_stmt = stmt;
                const_enum_inventory = inv;
            }
            build_enum_decl(data, &container, &subst, &mut used_type_params)?
        }
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                ident,
                "`#[derive(TsType)]` does not support Rust `union` types",
            ));
        }
    };

    // Add `T: TsType` bounds to generic parameters on the impl block.
    let mut impl_generics = input.generics.clone();
    {
        let where_clause = impl_generics.make_where_clause();
        for tp in &type_params {
            where_clause
                .predicates
                .push(syn::parse_quote!(#tp: ::laravel_inertia_types::TsType));
        }
    }
    let (ig, tg, wc) = impl_generics.split_for_impl();

    let namespace_tokens = match &container.ts_namespace {
        Some(ns) => quote!(::core::option::Option::Some(::std::string::String::from(#ns))),
        None => quote!(::core::option::Option::None),
    };
    let doc_tokens = match &container.doc {
        Some(doc) => quote!(::core::option::Option::Some(::std::string::String::from(#doc))),
        None => quote!(::core::option::Option::None),
    };
    let source_file = quote_spanned!(ident.span() => ::core::file!());
    let source_line = quote_spanned!(ident.span() => ::core::line!());
    let meta_tokens = quote! {
        ::laravel_inertia_types::TsDeclMeta {
            namespace: #namespace_tokens,
            doc: #doc_tokens,
            source: ::core::option::Option::Some(::laravel_inertia_types::SourceLocation {
                file: #source_file,
                line: #source_line,
            }),
        }
    };
    let qualified_lookup = match &container.ts_namespace {
        Some(ns) => format!("{ns}.{ts_name}"),
        None => ts_name.clone(),
    };

    let ts_ref_body = if type_params.is_empty() {
        quote! {
            #const_enum_reg_stmt
            ctx.register_decl_with_meta(
                ::core::any::TypeId::of::<__TsDeclKey>(),
                #ts_name,
                ::core::any::type_name::<Self>(),
                ::std::vec::Vec::new(),
                #category,
                #meta_tokens,
                |ctx| { #body },
            )
        }
    } else {
        let arg_exprs: Vec<TokenStream> = type_params
            .iter()
            .map(|tp| quote!(<#tp as ::laravel_inertia_types::TsType>::ts_ref(ctx)))
            .collect();
        quote! {
            let base = ctx.register_decl_with_meta(
                ::core::any::TypeId::of::<__TsDeclKey>(),
                #ts_name,
                ::core::any::type_name::<Self>(),
                ::std::vec![#(::std::string::String::from(#param_names)),*],
                #category,
                #meta_tokens,
                |ctx| { #body },
            );
            if ctx.replacement(#qualified_lookup).is_some() || ctx.replacement(#ts_name).is_some() {
                return base;
            }
            let args: ::std::vec::Vec<::std::string::String> = ::std::vec![#(#arg_exprs),*];
            ::std::format!("{base}<{}>", args.join(", "))
        }
    };

    let ts_ref_body = if mode.is_input() {
        quote! {
            ctx.with_input_scope(|ctx| { #ts_ref_body })
        }
    } else {
        ts_ref_body
    };

    Ok(quote! {
        const _: () = {
            struct __TsDeclKey;
            #(#param_defs)*

            impl #ig ::laravel_inertia_types::TsType for #ident #tg #wc {
                fn ts_ref(ctx: &mut ::laravel_inertia_types::TsContext) -> ::std::string::String {
                    #ts_ref_body
                }
            }
        };

        #const_enum_inventory
    })
}

fn build_const_enum_registration(
    ident: &Ident,
    data: &DataEnum,
    container: &ContainerAttrs,
    ts_name: &str,
) -> syn::Result<(TokenStream, TokenStream)> {
    let mut variant_exprs = Vec::new();
    for variant in &data.variants {
        let va = VariantAttrs::parse(&variant.attrs)?;
        if va.skip {
            continue;
        }
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new_spanned(
                variant,
                "`#[ts(const_enum)]` / `#[ts(meta(...))]` only supports unit enum variants",
            ));
        }
        let v_ident = &variant.ident;
        let v_key = v_ident.unraw().to_string();
        let v_value = va.variant_name(v_ident, container.rename_all);
        let v_doc = match &va.doc {
            Some(doc) => quote!(::core::option::Option::Some(::std::string::String::from(#doc))),
            None => quote!(::core::option::Option::None),
        };
        let mut meta_inserts = Vec::new();
        for method in &container.ts_meta_methods {
            let method_key = method.unraw().to_string();
            meta_inserts.push(quote! {
                __meta.insert(
                    ::std::string::String::from(#method_key),
                    ::laravel_inertia_types::__private::serde_json::to_value(Self::#v_ident.#method())
                        .expect("`#[ts(meta(...))]` method returned a non-JSON-serializable value"),
                );
            });
        }
        variant_exprs.push(quote! {{
            let mut __meta: ::std::collections::BTreeMap<::std::string::String, ::laravel_inertia_types::__private::serde_json::Value> =
                ::std::collections::BTreeMap::new();
            #(#meta_inserts)*
            ::laravel_inertia_types::ConstEnumVariant {
                key: ::std::string::String::from(#v_key),
                value: ::std::string::String::from(#v_value),
                doc: #v_doc,
                meta: __meta,
            }
        }});
    }

    let namespace_tokens = match &container.ts_namespace {
        Some(ns) => quote!(::core::option::Option::Some(::std::string::String::from(#ns))),
        None => quote!(::core::option::Option::None),
    };
    let doc_tokens = match &container.doc {
        Some(doc) => quote!(::core::option::Option::Some(::std::string::String::from(#doc))),
        None => quote!(::core::option::Option::None),
    };
    let source_file = quote_spanned!(ident.span() => ::core::file!());
    let source_line = quote_spanned!(ident.span() => ::core::line!());

    let reg_stmt = quote! {
        ctx.register_const_enum(::laravel_inertia_types::ConstEnumDecl {
            name: ::std::string::String::from(#ts_name),
            namespace: #namespace_tokens,
            rust_type: ::core::any::type_name::<Self>(),
            doc: #doc_tokens,
            source: ::core::option::Option::Some(::laravel_inertia_types::SourceLocation {
                file: #source_file,
                line: #source_line,
            }),
            variants: ::std::vec![#(#variant_exprs),*],
        });
    };

    let inventory_submit = quote! {
        ::laravel_inertia_types::__private::inventory::submit! {
            ::laravel_inertia_types::registry::EnumRegistration {
                rust_type: ::core::any::type_name::<#ident>,
                collect: <#ident as ::laravel_inertia_types::TsType>::ts_ref,
            }
        }
    };

    Ok((reg_stmt, inventory_submit))
}

fn build_struct_decl(
    data: &DataStruct,
    container: &ContainerAttrs,
    mode: TsDeriveMode,
    subst: &TypeSubst<'_>,
    _used: &mut HashSet<String>,
) -> syn::Result<TokenStream> {
    let for_input = mode.is_input();
    match &data.fields {
        Fields::Named(fields) => {
            if container.transparent {
                let mut active: Vec<(&Field, FieldAttrs)> = Vec::new();
                for f in &fields.named {
                    let fa = FieldAttrs::parse(&f.attrs)?;
                    if !fa.is_skipped_ts(for_input) {
                        active.push((f, fa));
                    }
                }
                if active.len() == 1 {
                    let (f, fa) = &active[0];
                    let rhs = field_value_ts_expr(f, fa, subst, false);
                    return Ok(quote! {
                        ::laravel_inertia_types::TsDeclKind::TypeAlias { rhs: #rhs }
                    });
                }
            }

            let rename_all = container.effective_rename_all(for_input);
            let rename_all_tokens = rename_all.runtime_tokens();
            let stmts = build_named_fields_stmts(
                &fields.named,
                rename_all,
                &rename_all_tokens,
                container.serde_default,
                mode,
                subst,
            )?;

            Ok(quote! {
                let mut __fields: ::std::vec::Vec<::laravel_inertia_types::TsField> = ::std::vec::Vec::new();
                let mut __flattened: ::std::vec::Vec<::std::string::String> = ::std::vec::Vec::new();
                #(#stmts)*
                if __flattened.is_empty() {
                    ::laravel_inertia_types::TsDeclKind::Interface { fields: __fields }
                } else {
                    let mut __parts: ::std::vec::Vec<::std::string::String> = __flattened
                        .into_iter()
                        .map(|t| ::laravel_inertia_types::__private::parenthesize_if_compound(&t))
                        .collect();
                    if !__fields.is_empty() {
                        __parts.push(::laravel_inertia_types::__private::format_inline_object(&__fields));
                    }
                    ::laravel_inertia_types::TsDeclKind::TypeAlias {
                        rhs: __parts.join(" & "),
                    }
                }
            })
        }
        Fields::Unnamed(fields) => {
            let mut active: Vec<(&Field, FieldAttrs)> = Vec::new();
            for f in &fields.unnamed {
                let fa = FieldAttrs::parse(&f.attrs)?;
                if !fa.is_skipped_ts(for_input) {
                    active.push((f, fa));
                }
            }
            if active.len() == 1 {
                let (f, fa) = &active[0];
                let rhs = field_value_ts_expr(f, fa, subst, false);
                Ok(quote! {
                    ::laravel_inertia_types::TsDeclKind::TypeAlias { rhs: #rhs }
                })
            } else if active.is_empty() {
                Ok(quote! {
                    ::laravel_inertia_types::TsDeclKind::TypeAlias {
                        rhs: ::std::string::String::from("[]"),
                    }
                })
            } else {
                let elem_exprs: Vec<TokenStream> = active
                    .iter()
                    .map(|(f, fa)| field_value_ts_expr(f, fa, subst, false))
                    .collect();
                Ok(quote! {
                    let __elems: ::std::vec::Vec<::std::string::String> = ::std::vec![#(#elem_exprs),*];
                    ::laravel_inertia_types::TsDeclKind::TypeAlias {
                        rhs: ::std::format!("[{}]", __elems.join(", ")),
                    }
                })
            }
        }
        Fields::Unit => match mode {
            TsDeriveMode::Props
            | TsDeriveMode::Page
            | TsDeriveMode::Flash
            | TsDeriveMode::Input => Ok(quote! {
                ::laravel_inertia_types::TsDeclKind::Interface {
                    fields: ::std::vec::Vec::new(),
                }
            }),
            TsDeriveMode::Standard => Ok(quote! {
                ::laravel_inertia_types::TsDeclKind::TypeAlias {
                    rhs: ::std::string::String::from("null"),
                }
            }),
        },
    }
}

fn build_named_fields_stmts<'a>(
    fields: impl IntoIterator<Item = &'a Field>,
    rename_all: RenameRule,
    rename_all_tokens: &TokenStream,
    container_default: bool,
    mode: TsDeriveMode,
    subst: &TypeSubst<'_>,
) -> syn::Result<Vec<TokenStream>> {
    let for_input = mode.is_input();
    let parsed_fields: Vec<(&Field, FieldAttrs)> = fields
        .into_iter()
        .map(|field| Ok((field, FieldAttrs::parse(&field.attrs)?)))
        .collect::<syn::Result<Vec<_>>>()?;

    let declared_names: HashSet<String> = parsed_fields
        .iter()
        .filter(|(_, fa)| !fa.is_skipped_ts(for_input))
        .map(|(field, fa)| {
            let raw_name = field
                .ident
                .as_ref()
                .expect("named field has ident")
                .unraw()
                .to_string();
            fa.explicit_ts_rename(for_input)
                .map(str::to_owned)
                .unwrap_or_else(|| rename_all.apply_field(&raw_name))
        })
        .collect();

    let mut stmts = Vec::new();
    for (field, fa) in &parsed_fields {
        if fa.is_skipped_ts(for_input) {
            continue;
        }
        let ident = field.ident.as_ref().expect("named field has ident");
        let raw_name = ident.unraw().to_string();
        let prop_name = fa
            .explicit_ts_rename(for_input)
            .map(str::to_owned)
            .unwrap_or_else(|| rename_all.apply_field(&raw_name));
        let ty = subst.substitute(&field.ty);

        let is_flash_option = mode == TsDeriveMode::Flash && is_option_type(&field.ty);
        let unwrap_option =
            !for_input && (fa.omit_if_none || fa.skip_if_option_none || is_flash_option);
        let force_optional =
            fa.ts_optional || (for_input && (fa.serde_default || container_default));

        let field_doc_tokens = match &fa.doc {
            Some(doc) => quote!(::core::option::Option::Some(::std::string::String::from(#doc))),
            None => quote!(::core::option::Option::None),
        };

        if let Some(custom_ts) = &fa.ts_type {
            let optional = force_optional || unwrap_option;
            stmts.push(quote! {
                __fields.push(::laravel_inertia_types::TsField {
                    name: ::std::string::String::from(#prop_name),
                    ty: ::std::string::String::from(#custom_ts),
                    optional: #optional,
                    doc: #field_doc_tokens,
                });
            });
            if for_input && fa.validate_confirmed {
                let confirm_name = format!("{prop_name}_confirmation");
                if !declared_names.contains(&confirm_name) {
                    stmts.push(quote! {
                        __fields.push(::laravel_inertia_types::TsField {
                            name: ::std::string::String::from(#confirm_name),
                            ty: ::std::string::String::from(#custom_ts),
                            optional: #optional,
                            doc: ::core::option::Option::None,
                        });
                    });
                }
            }
            continue;
        }

        let explicit_rename_tokens = match fa.explicit_ts_rename(for_input) {
            Some(r) => quote!(::core::option::Option::Some(#r)),
            None => quote!(::core::option::Option::None),
        };

        if fa.flatten {
            // `#[model]` adds `#[serde(flatten, serialize_with = "...")]` on relation fields.
            // Dispatch dynamically via `TsType::IS_RELATION` so relations expand into optional
            // `rel?` + `rel_count?` + `rel_exists?` fields while ordinary flattened structs become
            // TypeScript intersections.
            stmts.push(quote! {
                if <#ty as ::laravel_inertia_types::TsType>::IS_RELATION {
                    let mut __rel_fields = <#ty as ::laravel_inertia_types::TsType>::emit_fields(
                        #raw_name,
                        #explicit_rename_tokens,
                        #rename_all_tokens,
                        ctx,
                    );
                    if let ::core::option::Option::Some(__first) = __rel_fields.first_mut() {
                        __first.doc = #field_doc_tokens;
                    }
                    __fields.extend(__rel_fields);
                } else {
                    __flattened.push(<#ty as ::laravel_inertia_types::TsType>::ts_ref(ctx));
                }
            });
        } else if unwrap_option {
            stmts.push(quote! {
                __fields.push(::laravel_inertia_types::TsField {
                    name: ::std::string::String::from(#prop_name),
                    ty: <#ty as ::laravel_inertia_types::TsType>::ts_ref_unwrapped(ctx),
                    optional: true,
                    doc: #field_doc_tokens,
                });
            });
        } else if force_optional {
            stmts.push(quote! {
                let mut __emitted = <#ty as ::laravel_inertia_types::TsType>::emit_fields(
                    #raw_name,
                    #explicit_rename_tokens,
                    #rename_all_tokens,
                    ctx,
                );
                if let ::core::option::Option::Some(__first) = __emitted.first_mut() {
                    __first.doc = #field_doc_tokens;
                }
                for mut __f in __emitted {
                    __f.optional = true;
                    __fields.push(__f);
                }
            });
        } else {
            stmts.push(quote! {
                let mut __emitted = <#ty as ::laravel_inertia_types::TsType>::emit_fields(
                    #raw_name,
                    #explicit_rename_tokens,
                    #rename_all_tokens,
                    ctx,
                );
                if let ::core::option::Option::Some(__first) = __emitted.first_mut() {
                    __first.doc = #field_doc_tokens;
                }
                __fields.extend(__emitted);
            });
        }

        if for_input && fa.validate_confirmed && !fa.flatten {
            let confirm_name = format!("{prop_name}_confirmation");
            if !declared_names.contains(&confirm_name) {
                stmts.push(quote! {
                    __fields.push(::laravel_inertia_types::TsField {
                        name: ::std::string::String::from(#confirm_name),
                        ty: <#ty as ::laravel_inertia_types::TsType>::ts_ref(ctx),
                        optional: #force_optional || <#ty as ::laravel_inertia_types::TsType>::IS_OPTIONAL_FIELD,
                        doc: ::core::option::Option::None,
                    });
                });
            }
        }
    }
    Ok(stmts)
}

fn field_value_ts_expr(
    field: &Field,
    fa: &FieldAttrs,
    subst: &TypeSubst<'_>,
    unwrap: bool,
) -> TokenStream {
    if let Some(custom) = &fa.ts_type {
        quote!(::std::string::String::from(#custom))
    } else {
        let ty = subst.substitute(&field.ty);
        if unwrap {
            quote!(<#ty as ::laravel_inertia_types::TsType>::ts_ref_unwrapped(ctx))
        } else {
            quote!(<#ty as ::laravel_inertia_types::TsType>::ts_ref(ctx))
        }
    }
}

fn build_enum_decl(
    data: &DataEnum,
    container: &ContainerAttrs,
    subst: &TypeSubst<'_>,
    _used: &mut HashSet<String>,
) -> syn::Result<TokenStream> {
    let mut variant_exprs: Vec<TokenStream> = Vec::new();

    for variant in &data.variants {
        let va = VariantAttrs::parse(&variant.attrs)?;
        if va.skip {
            continue;
        }
        let vname = va.variant_name(&variant.ident, container.rename_all);
        let untagged = container.untagged || va.untagged;

        let expr = if untagged {
            build_untagged_variant(variant, &va, subst)?
        } else if let (Some(tag), Some(content)) = (&container.tag, &container.content) {
            build_adjacently_tagged_variant(variant, &va, &vname, tag, content, subst)?
        } else if let Some(tag) = &container.tag {
            build_internally_tagged_variant(variant, &va, &vname, tag, subst)?
        } else {
            build_externally_tagged_variant(variant, &va, &vname, subst)?
        };
        variant_exprs.push(expr);
    }

    if variant_exprs.is_empty() {
        Ok(quote! {
            ::laravel_inertia_types::TsDeclKind::TypeAlias {
                rhs: ::std::string::String::from("never"),
            }
        })
    } else {
        Ok(quote! {
            let __variants: ::std::vec::Vec<::std::string::String> = ::std::vec![#(#variant_exprs),*];
            ::laravel_inertia_types::TsDeclKind::TypeAlias {
                rhs: __variants.join(" | "),
            }
        })
    }
}

fn build_externally_tagged_variant(
    variant: &syn::Variant,
    va: &VariantAttrs,
    vname: &str,
    subst: &TypeSubst<'_>,
) -> syn::Result<TokenStream> {
    match &variant.fields {
        Fields::Unit => Ok(quote! {
            ::laravel_inertia_types::__private::format_ts_string_literal(#vname)
        }),
        Fields::Unnamed(fields) => {
            let payload = tuple_fields_ts_expr(fields, subst)?;
            Ok(quote! {{
                let __key = ::laravel_inertia_types::__private::format_ts_property_name(#vname);
                let __val = { #payload };
                ::std::format!("{{ {__key}: {__val} }}")
            }})
        }
        Fields::Named(fields) => {
            let payload = named_variant_object_ts_expr(fields, va.rename_all, subst)?;
            Ok(quote! {{
                let __key = ::laravel_inertia_types::__private::format_ts_property_name(#vname);
                let __val = { #payload };
                ::std::format!("{{ {__key}: {__val} }}")
            }})
        }
    }
}

fn build_internally_tagged_variant(
    variant: &syn::Variant,
    va: &VariantAttrs,
    vname: &str,
    tag: &str,
    subst: &TypeSubst<'_>,
) -> syn::Result<TokenStream> {
    match &variant.fields {
        Fields::Unit => Ok(quote! {{
            let __tag_key = ::laravel_inertia_types::__private::format_ts_property_name(#tag);
            let __tag_val = ::laravel_inertia_types::__private::format_ts_string_literal(#vname);
            ::std::format!("{{ {__tag_key}: {__tag_val} }}")
        }}),
        Fields::Unnamed(fields) => {
            let mut active = Vec::new();
            for f in &fields.unnamed {
                let fa = FieldAttrs::parse(&f.attrs)?;
                if !fa.is_skipped_ts(false) {
                    active.push((f, fa));
                }
            }
            if active.len() != 1 {
                return Err(syn::Error::new_spanned(
                    variant,
                    "internally tagged tuple variants are not supported by serde",
                ));
            }
            let (f, fa) = &active[0];
            let inner = field_value_ts_expr(f, fa, subst, false);
            Ok(quote! {{
                let __tag_key = ::laravel_inertia_types::__private::format_ts_property_name(#tag);
                let __tag_val = ::laravel_inertia_types::__private::format_ts_string_literal(#vname);
                let __inner = ::laravel_inertia_types::__private::parenthesize_if_compound(&{ #inner });
                ::std::format!("({{ {__tag_key}: {__tag_val} }} & {__inner})")
            }})
        }
        Fields::Named(fields) => {
            let rename_all_tokens = va.rename_all.runtime_tokens();
            let stmts = build_named_fields_stmts(
                &fields.named,
                va.rename_all,
                &rename_all_tokens,
                false,
                TsDeriveMode::Standard,
                subst,
            )?;
            Ok(quote! {{
                let mut __fields: ::std::vec::Vec<::laravel_inertia_types::TsField> = ::std::vec![
                    ::laravel_inertia_types::TsField::required(
                        #tag,
                        ::laravel_inertia_types::__private::format_ts_string_literal(#vname),
                    )
                ];
                let mut __flattened: ::std::vec::Vec<::std::string::String> = ::std::vec::Vec::new();
                #(#stmts)*
                let __obj = ::laravel_inertia_types::__private::format_inline_object(&__fields);
                if __flattened.is_empty() {
                    __obj
                } else {
                    let mut __parts = ::std::vec![__obj];
                    for __fl in __flattened {
                        __parts.push(::laravel_inertia_types::__private::parenthesize_if_compound(&__fl));
                    }
                    ::std::format!("({})", __parts.join(" & "))
                }
            }})
        }
    }
}

fn build_adjacently_tagged_variant(
    variant: &syn::Variant,
    va: &VariantAttrs,
    vname: &str,
    tag: &str,
    content: &str,
    subst: &TypeSubst<'_>,
) -> syn::Result<TokenStream> {
    match &variant.fields {
        Fields::Unit => Ok(quote! {{
            let __tag_key = ::laravel_inertia_types::__private::format_ts_property_name(#tag);
            let __tag_val = ::laravel_inertia_types::__private::format_ts_string_literal(#vname);
            ::std::format!("{{ {__tag_key}: {__tag_val} }}")
        }}),
        Fields::Unnamed(fields) => {
            let payload = tuple_fields_ts_expr(fields, subst)?;
            Ok(quote! {{
                let __tag_key = ::laravel_inertia_types::__private::format_ts_property_name(#tag);
                let __tag_val = ::laravel_inertia_types::__private::format_ts_string_literal(#vname);
                let __content_key = ::laravel_inertia_types::__private::format_ts_property_name(#content);
                let __val = { #payload };
                ::std::format!("{{ {__tag_key}: {__tag_val}; {__content_key}: {__val} }}")
            }})
        }
        Fields::Named(fields) => {
            let payload = named_variant_object_ts_expr(fields, va.rename_all, subst)?;
            Ok(quote! {{
                let __tag_key = ::laravel_inertia_types::__private::format_ts_property_name(#tag);
                let __tag_val = ::laravel_inertia_types::__private::format_ts_string_literal(#vname);
                let __content_key = ::laravel_inertia_types::__private::format_ts_property_name(#content);
                let __val = { #payload };
                ::std::format!("{{ {__tag_key}: {__tag_val}; {__content_key}: {__val} }}")
            }})
        }
    }
}

fn build_untagged_variant(
    variant: &syn::Variant,
    va: &VariantAttrs,
    subst: &TypeSubst<'_>,
) -> syn::Result<TokenStream> {
    match &variant.fields {
        Fields::Unit => Ok(quote!(::std::string::String::from("null"))),
        Fields::Unnamed(fields) => tuple_fields_ts_expr(fields, subst),
        Fields::Named(fields) => named_variant_object_ts_expr(fields, va.rename_all, subst),
    }
}

fn tuple_fields_ts_expr(
    fields: &syn::FieldsUnnamed,
    subst: &TypeSubst<'_>,
) -> syn::Result<TokenStream> {
    let mut active = Vec::new();
    for f in &fields.unnamed {
        let fa = FieldAttrs::parse(&f.attrs)?;
        if !fa.is_skipped_ts(false) {
            active.push((f, fa));
        }
    }
    if active.len() == 1 {
        let (f, fa) = &active[0];
        Ok(field_value_ts_expr(f, fa, subst, false))
    } else if active.is_empty() {
        Ok(quote!(::std::string::String::from("[]")))
    } else {
        let elems: Vec<TokenStream> = active
            .iter()
            .map(|(f, fa)| field_value_ts_expr(f, fa, subst, false))
            .collect();
        Ok(quote! {{
            let __elems: ::std::vec::Vec<::std::string::String> = ::std::vec![#(#elems),*];
            ::std::format!("[{}]", __elems.join(", "))
        }})
    }
}

fn named_variant_object_ts_expr(
    fields: &syn::FieldsNamed,
    rename_all: RenameRule,
    subst: &TypeSubst<'_>,
) -> syn::Result<TokenStream> {
    let rename_all_tokens = rename_all.runtime_tokens();
    let stmts = build_named_fields_stmts(
        &fields.named,
        rename_all,
        &rename_all_tokens,
        false,
        TsDeriveMode::Standard,
        subst,
    )?;
    Ok(quote! {{
        let mut __fields: ::std::vec::Vec<::laravel_inertia_types::TsField> = ::std::vec::Vec::new();
        let mut __flattened: ::std::vec::Vec<::std::string::String> = ::std::vec::Vec::new();
        #(#stmts)*
        if __flattened.is_empty() {
            ::laravel_inertia_types::__private::format_inline_object(&__fields)
        } else {
            let mut __parts: ::std::vec::Vec<::std::string::String> = __flattened
                .into_iter()
                .map(|t| ::laravel_inertia_types::__private::parenthesize_if_compound(&t))
                .collect();
            if !__fields.is_empty() {
                __parts.push(::laravel_inertia_types::__private::format_inline_object(&__fields));
            }
            ::std::format!("({})", __parts.join(" & "))
        }
    }})
}

struct TypeSubst<'a> {
    type_params: &'a HashMap<String, Ident>,
    const_params: &'a HashSet<String>,
    lifetimes: &'a HashSet<String>,
}

impl TypeSubst<'_> {
    fn substitute(&self, ty: &Type) -> Type {
        let mut cloned = ty.clone();
        let mut visitor = SubstVisitor {
            type_params: self.type_params,
            const_params: self.const_params,
            lifetimes: self.lifetimes,
        };
        visitor.visit_type_mut(&mut cloned);
        cloned
    }
}

struct SubstVisitor<'a> {
    type_params: &'a HashMap<String, Ident>,
    const_params: &'a HashSet<String>,
    lifetimes: &'a HashSet<String>,
}

impl VisitMut for SubstVisitor<'_> {
    fn visit_lifetime_mut(&mut self, lt: &mut Lifetime) {
        if self.lifetimes.contains(&lt.ident.to_string()) {
            lt.ident = Ident::new("static", lt.ident.span());
        }
    }

    fn visit_type_mut(&mut self, ty: &mut Type) {
        if let Type::Path(tp) = ty
            && tp.qself.is_none()
            && tp.path.leading_colon.is_none()
            && tp.path.segments.len() == 1
        {
            let seg = &tp.path.segments[0];
            if seg.arguments.is_empty()
                && let Some(replacement) = self.type_params.get(&seg.ident.to_string())
            {
                tp.path.segments[0].ident = replacement.clone();
                return;
            }
        }
        visit_mut::visit_type_mut(self, ty);
    }

    fn visit_expr_mut(&mut self, expr: &mut syn::Expr) {
        if let syn::Expr::Path(ep) = expr
            && ep.qself.is_none()
            && ep.path.leading_colon.is_none()
            && ep.path.segments.len() == 1
            && self
                .const_params
                .contains(&ep.path.segments[0].ident.to_string())
        {
            *expr = syn::parse_quote!(0usize);
            return;
        }
        visit_mut::visit_expr_mut(self, expr);
    }
}
