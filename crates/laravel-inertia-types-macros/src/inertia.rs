use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Data, DeriveInput, Fields};

use crate::attrs::{ContainerAttrs, FieldAttrs, is_option_type};
use crate::ts_type::{self, TsDeriveMode};

pub(crate) fn expand_props(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ts_impl = ts_type::expand(input, TsDeriveMode::Props)?;
    let props_impls = expand_into_props_impls(input)?;
    Ok(quote! {
        #ts_impl
        #props_impls
    })
}

pub(crate) fn expand_page(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`#[derive(InertiaPage)]` does not support generic structs; declare a concrete page props struct",
        ));
    }
    let container = ContainerAttrs::parse(&input.attrs)?;
    let ident = &input.ident;
    let component = container
        .page_component
        .unwrap_or_else(|| default_component_name(&ident.to_string()));
    let route_links: Vec<TokenStream> = container
        .ts_routes
        .iter()
        .map(|pattern| {
            quote! {
                ::laravel_inertia_types::__private::inventory::submit! {
                    ::laravel_inertia_types::registry::RoutePageRegistration {
                        route_pattern: #pattern,
                        component: #component,
                        rust_type: ::core::any::type_name::<#ident>,
                    }
                }
            }
        })
        .collect();

    let ts_impl = ts_type::expand(input, TsDeriveMode::Page)?;
    let props_impls = expand_into_props_impls(input)?;

    Ok(quote! {
        #ts_impl
        #props_impls

        impl ::laravel_inertia_types::InertiaPage for #ident {
            const COMPONENT: &'static str = #component;
        }

        ::laravel_inertia_types::__private::inventory::submit! {
            ::laravel_inertia_types::registry::PageRegistration {
                component: #component,
                rust_type: ::core::any::type_name::<#ident>,
                collect: <#ident as ::laravel_inertia_types::TsType>::ts_ref,
            }
        }

        #(#route_links)*
    })
}

pub(crate) fn expand_shared(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`#[derive(InertiaShared)]` does not support generic structs",
        ));
    }
    let ident = &input.ident;
    let ts_impl = ts_type::expand(input, TsDeriveMode::Props)?;
    let props_impls = expand_into_props_impls(input)?;

    Ok(quote! {
        #ts_impl
        #props_impls

        impl ::laravel_inertia_types::InertiaShared for #ident {}

        ::laravel_inertia_types::__private::inventory::submit! {
            ::laravel_inertia_types::registry::SharedRegistration {
                rust_type: ::core::any::type_name::<#ident>,
                collect: <#ident as ::laravel_inertia_types::TsType>::ts_ref,
            }
        }
    })
}

pub(crate) fn expand_flash(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "`#[derive(InertiaFlash)]` does not support generic structs",
        ));
    }
    let container = ContainerAttrs::parse(&input.attrs)?;
    let ident = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "`#[derive(InertiaFlash)]` requires a struct",
        ));
    };

    let ts_impl = ts_type::expand(input, TsDeriveMode::Flash)?;

    let mut flash_stmts = Vec::new();
    let mut page_stmts = Vec::new();
    let mut entry_stmts = Vec::new();

    match &data.fields {
        Fields::Named(fields) => {
            for field in &fields.named {
                let fa = FieldAttrs::parse(&field.attrs)?;
                if fa.is_skipped_runtime() {
                    continue;
                }
                let f_ident = field.ident.as_ref().expect("named field");
                let raw_name = f_ident.unraw().to_string();
                let key = fa.runtime_key(&raw_name, container.rename_all);
                let omit_if_none =
                    fa.omit_if_none || fa.skip_if_option_none || is_option_type(&field.ty);

                if omit_if_none {
                    flash_stmts.push(quote! {
                        if let ::core::option::Option::Some(__val) = self.#f_ident {
                            ::laravel::inertia::flash(#key, __val)?;
                        }
                    });
                    page_stmts.push(quote! {
                        if let ::core::option::Option::Some(__val) = self.#f_ident {
                            __page = __page.flash(#key, __val);
                        }
                    });
                    entry_stmts.push(quote! {
                        if let ::core::option::Option::Some(__val) = self.#f_ident {
                            let __json = ::laravel_inertia_types::__private::serde_json::to_value(__val)?;
                            __entries.push((#key, __json));
                        }
                    });
                } else {
                    flash_stmts.push(quote! {
                        ::laravel::inertia::flash(#key, self.#f_ident)?;
                    });
                    page_stmts.push(quote! {
                        __page = __page.flash(#key, self.#f_ident);
                    });
                    entry_stmts.push(quote! {
                        let __json = ::laravel_inertia_types::__private::serde_json::to_value(self.#f_ident)?;
                        __entries.push((#key, __json));
                    });
                }
            }
        }
        Fields::Unit => {}
        Fields::Unnamed(_) => {
            return Err(syn::Error::new_spanned(
                ident,
                "`#[derive(InertiaFlash)]` requires a struct with named fields or a unit struct",
            ));
        }
    }

    Ok(quote! {
        #ts_impl

        impl ::laravel_inertia_types::InertiaFlash for #ident {
            fn flash(self) -> ::laravel::Result<()> {
                #(#flash_stmts)*
                ::core::result::Result::Ok(())
            }

            fn apply_to_page(self, mut __page: ::laravel::inertia::Page) -> ::laravel::inertia::Page {
                #(#page_stmts)*
                __page
            }

            fn into_flash_entries(self) -> ::laravel::Result<::std::vec::Vec<(&'static str, ::laravel_inertia_types::__private::serde_json::Value)>> {
                let mut __entries = ::std::vec::Vec::new();
                #(#entry_stmts)*
                ::core::result::Result::Ok(__entries)
            }
        }

        ::laravel_inertia_types::__private::inventory::submit! {
            ::laravel_inertia_types::registry::FlashRegistration {
                rust_type: ::core::any::type_name::<#ident>,
                collect: <#ident as ::laravel_inertia_types::TsType>::ts_ref,
            }
        }
    })
}

pub(crate) fn expand_input(input: &DeriveInput) -> syn::Result<TokenStream> {
    let ident = &input.ident;
    let Data::Struct(_) = &input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "`#[derive(InertiaInput)]` requires a struct",
        ));
    };

    let container = ContainerAttrs::parse(&input.attrs)?;
    let ts_impl = ts_type::expand(input, TsDeriveMode::Input)?;

    let mut impl_generics = input.generics.clone();
    {
        let type_params: Vec<syn::Ident> = input
            .generics
            .params
            .iter()
            .filter_map(|p| match p {
                syn::GenericParam::Type(tp) => Some(tp.ident.clone()),
                _ => None,
            })
            .collect();
        let where_clause = impl_generics.make_where_clause();
        for tp in &type_params {
            where_clause
                .predicates
                .push(syn::parse_quote!(#tp: ::laravel_inertia_types::TsType));
        }
    }
    let (ig, tg, wc) = impl_generics.split_for_impl();

    let registration = if input.generics.params.is_empty() {
        let route_links: Vec<TokenStream> = container
            .ts_routes
            .iter()
            .map(|pattern| {
                quote! {
                    ::laravel_inertia_types::__private::inventory::submit! {
                        ::laravel_inertia_types::registry::RouteQueryRegistration {
                            route_pattern: #pattern,
                            rust_type: ::core::any::type_name::<#ident>,
                            collect: <#ident as ::laravel_inertia_types::TsType>::ts_ref,
                        }
                    }
                }
            })
            .collect();
        quote! {
            ::laravel_inertia_types::__private::inventory::submit! {
                ::laravel_inertia_types::registry::InputRegistration {
                    rust_type: ::core::any::type_name::<#ident>,
                    collect: <#ident as ::laravel_inertia_types::TsType>::ts_ref,
                }
            }
            #(#route_links)*
        }
    } else {
        TokenStream::new()
    };

    Ok(quote! {
        #ts_impl

        impl #ig ::laravel_inertia_types::InertiaInput for #ident #tg #wc {}

        #registration
    })
}

fn expand_into_props_impls(input: &DeriveInput) -> syn::Result<TokenStream> {
    let container = ContainerAttrs::parse(&input.attrs)?;
    let ident = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "`#[derive(InertiaProps)]` requires a struct",
        ));
    };

    let (ig, tg, wc) = input.generics.split_for_impl();

    let mut insert_stmts = Vec::new();
    let mut has_flatten = false;

    match &data.fields {
        Fields::Named(fields) => {
            for field in &fields.named {
                let fa = FieldAttrs::parse(&field.attrs)?;
                if fa.is_skipped_runtime() {
                    continue;
                }
                let f_ident = field.ident.as_ref().expect("named field");
                let raw_name = f_ident.unraw().to_string();
                let key = fa.runtime_key(&raw_name, container.rename_all);

                if fa.flatten {
                    has_flatten = true;
                    insert_stmts.push(quote! {
                        for (__k, __v) in ::laravel::inertia::IntoProps::into_props(self.#f_ident)? {
                            __props.insert(__k, __v);
                        }
                    });
                } else if fa.omit_if_none || fa.skip_if_option_none {
                    insert_stmts.push(quote! {
                        if let ::core::option::Option::Some(__v) = self.#f_ident {
                            __props.insert(#key, __v);
                        }
                    });
                } else {
                    insert_stmts.push(quote! {
                        ::laravel_inertia_types::__private::InsertProp::insert_into_props(
                            self.#f_ident,
                            &mut __props,
                            #key,
                        );
                    });
                }
            }
        }
        Fields::Unit => {}
        Fields::Unnamed(_) => {
            return Err(syn::Error::new_spanned(
                ident,
                "`#[derive(InertiaProps)]` requires a struct with named fields or a unit struct",
            ));
        }
    }

    let into_prop_body = if has_flatten {
        quote! {
            match ::laravel::inertia::IntoProps::into_props(self) {
                ::core::result::Result::Ok(__props) => ::laravel::inertia::IntoProp::into_prop(__props),
                ::core::result::Result::Err(__err) => {
                    ::laravel::inertia::try_lazy(move || async move {
                        ::core::result::Result::<(), ::laravel_inertia_types::BoxError>::Err(
                            ::std::boxed::Box::new(__err),
                        )
                    })
                }
            }
        }
    } else {
        quote! {
            let mut __props = ::laravel::inertia::Props::new();
            #(#insert_stmts)*
            ::laravel::inertia::IntoProp::into_prop(__props)
        }
    };

    Ok(quote! {
        impl #ig ::laravel::inertia::IntoProps for #ident #tg #wc {
            fn into_props(self) -> ::core::result::Result<::laravel::inertia::Props, ::laravel_inertia_types::__private::PropError> {
                let mut __props = ::laravel::inertia::Props::new();
                #(#insert_stmts)*
                ::core::result::Result::Ok(__props)
            }
        }

        impl #ig ::laravel::inertia::IntoProp for #ident #tg #wc {
            fn into_prop(self) -> ::laravel::inertia::Prop {
                #into_prop_body
            }
        }

        impl #ig ::laravel_inertia_types::IntoTypedProp<false> for #ident #tg #wc {
            type Value = Self;

            fn into_typed_prop(self) -> ::laravel_inertia_types::TypedProp<Self, false> {
                ::laravel_inertia_types::TypedProp::from_raw(
                    ::laravel::inertia::IntoProp::into_prop(self),
                )
            }
        }
    })
}

fn default_component_name(name: &str) -> String {
    if let Some(stripped) = name.strip_suffix("Props")
        && !stripped.is_empty()
    {
        return stripped.to_owned();
    }
    if let Some(stripped) = name.strip_suffix("Page")
        && !stripped.is_empty()
    {
        return stripped.to_owned();
    }
    name.to_owned()
}
