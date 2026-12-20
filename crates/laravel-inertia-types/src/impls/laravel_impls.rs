use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::numeric::Decimal;
use laravel::pagination::{Paginator, SimplePaginator};
use laravel::str::{Ulid, Uuid};
use laravel::time::{SignedDuration, Span, Timestamp, ZonedDateTime, civil};
use laravel::validation::Sometimes;
use laravel::view::Html;

use crate::ts_type::{TsContext, TsDeclKind, TsField, TsType};

// --- Time & Scalars ---

impl TsType for Timestamp {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Timestamp", "string")
    }
}

impl TsType for ZonedDateTime {
    fn ts_ref(ctx: &mut TsContext) -> String {
        if let Some(r) = ctx.replacement("ZonedDateTime") {
            return r.to_owned();
        }
        ctx.scalar_or_replaced("Zoned", "string")
    }
}

impl TsType for civil::DateTime {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("DateTime", "string")
    }
}

impl TsType for civil::Date {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Date", "string")
    }
}

impl TsType for civil::Time {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Time", "string")
    }
}

impl TsType for Span {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Span", "string")
    }
}

impl TsType for SignedDuration {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("SignedDuration", "string")
    }
}

impl TsType for Decimal {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Decimal", "string")
    }
}

impl TsType for Uuid {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Uuid", "string")
    }
}

impl TsType for Ulid {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Ulid", "string")
    }
}

// --- Request & Form Input Types ---

impl<T: TsType> TsType for Sometimes<T> {
    const IS_OPTIONAL_FIELD: bool = true;

    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl TsType for UploadedFile {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("UploadedFile", "File")
    }
}

impl TsType for Password {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Password", "string")
    }
}

impl TsType for Html {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Html", "string")
    }
}

// --- Pagination (always available) ---

struct PaginatorLinkMarker;
struct PaginatorMarker;
struct SimplePaginatorMarker;

fn register_paginator_link(ctx: &mut TsContext) -> String {
    ctx.register_builtin::<PaginatorLinkMarker, _>("PaginatorLink", &[], |_ctx| {
        TsDeclKind::Interface {
            fields: vec![
                TsField::required("url", "string | null"),
                TsField::required("label", "string"),
                TsField::optional("page", "number | null"),
                TsField::required("active", "boolean"),
            ],
        }
    })
}

impl<T: TsType> TsType for Paginator<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let name = ctx.register_builtin::<PaginatorMarker, _>("Paginator", &["T"], |ctx| {
            let link_ref = register_paginator_link(ctx);
            TsDeclKind::Interface {
                fields: vec![
                    TsField::required("current_page", "number"),
                    TsField::required("data", "Array<T>"),
                    TsField::required("first_page_url", "string"),
                    TsField::required("from", "number | null"),
                    TsField::required("last_page", "number"),
                    TsField::required("last_page_url", "string"),
                    TsField::required("links", format!("Array<{link_ref}>")),
                    TsField::required("next_page_url", "string | null"),
                    TsField::required("path", "string"),
                    TsField::required("per_page", "number"),
                    TsField::required("prev_page_url", "string | null"),
                    TsField::required("to", "number | null"),
                    TsField::required("total", "number"),
                ],
            }
        });
        let item = T::ts_ref(ctx);
        format!("{name}<{item}>")
    }
}

impl<T: TsType> TsType for SimplePaginator<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let name =
            ctx.register_builtin::<SimplePaginatorMarker, _>("SimplePaginator", &["T"], |_ctx| {
                TsDeclKind::Interface {
                    fields: vec![
                        TsField::required("current_page", "number"),
                        TsField::required("current_page_url", "string"),
                        TsField::required("data", "Array<T>"),
                        TsField::required("first_page_url", "string"),
                        TsField::required("from", "number | null"),
                        TsField::required("next_page_url", "string | null"),
                        TsField::required("path", "string"),
                        TsField::required("per_page", "number"),
                        TsField::required("prev_page_url", "string | null"),
                        TsField::required("to", "number | null"),
                    ],
                }
            });
        let item = T::ts_ref(ctx);
        format!("{name}<{item}>")
    }
}

// --- Database, Model Relations, Json<T>, and CursorPaginator<T> ---
// Automatically activated whenever the application enables a `laravel-rust` database driver
// feature (`database-sqlite`, `database-postgres`, or `database-mysql`), without requiring
// any database feature on `laravel-inertia-types` itself.
laravel::__database! {
    use laravel::db::{Json, Vector};
    use laravel::model::{
        BelongsTo, BelongsToMany, HasMany, HasManyThrough, HasOne, HasOneThrough, JoinItem, Joined, Morph, MorphKey,
        MorphMany, MorphOne, MorphTo, MorphToMany, MorphType, MorphedByMany,
    };
    use laravel::pagination::CursorPaginator;

    use crate::ts_type::{RenameRule, parenthesize_if_compound};

    impl<E> TsType for MorphType<E> {
        fn ts_ref(ctx: &mut TsContext) -> String {
            ctx.scalar_or_replaced("MorphType", "string")
        }
    }

    impl<E: Morph> TsType for MorphKey<E>
    where
        E::Key: TsType,
    {
        fn ts_ref(ctx: &mut TsContext) -> String {
            let morph_ty = MorphType::<E>::ts_ref(ctx);
            let id_ty = <E::Key as TsType>::ts_ref(ctx);
            format!("{{ type: {morph_ty}; id: {id_ty} }}")
        }
    }

    impl<T: TsType> TsType for Json<T> {
        fn ts_ref(ctx: &mut TsContext) -> String {
            T::ts_ref(ctx)
        }

        fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
            T::ts_ref_unwrapped(ctx)
        }
    }

    impl TsType for Vector {
        fn ts_ref(ctx: &mut TsContext) -> String {
            ctx.scalar_or_replaced("Vector", "Array<number>")
        }
    }

    struct CursorPaginatorMarker;

    impl<T: TsType> TsType for CursorPaginator<T> {
        fn ts_ref(ctx: &mut TsContext) -> String {
            let name = ctx.register_builtin::<CursorPaginatorMarker, _>("CursorPaginator", &["T"], |_ctx| {
                TsDeclKind::Interface {
                    fields: vec![
                        TsField::required("data", "Array<T>"),
                        TsField::required("path", "string"),
                        TsField::required("per_page", "number"),
                        TsField::required("next_cursor", "string | null"),
                        TsField::required("next_page_url", "string | null"),
                        TsField::required("prev_cursor", "string | null"),
                        TsField::required("prev_page_url", "string | null"),
                    ],
                }
            });
            let item = T::ts_ref(ctx);
            format!("{name}<{item}>")
        }
    }

    impl<N: TsType, J: TsType> TsType for Joined<N, J> {
        fn ts_ref(ctx: &mut TsContext) -> String {
            let model = parenthesize_if_compound(&N::ts_ref(ctx));
            let join = J::ts_ref(ctx);
            format!("{model} & {{ join: {join} }}")
        }
    }

    fn emit_relation_fields(
        raw_name: &str,
        explicit_rename: Option<&str>,
        rename_all: RenameRule,
        ty: String,
        with_aggregates: bool,
    ) -> Vec<TsField> {
        let relation_key = explicit_rename
            .map(str::to_owned)
            .unwrap_or_else(|| rename_all.apply_field(raw_name));
        let mut fields = vec![TsField::optional(relation_key, ty)];
        if with_aggregates {
            let count_key = rename_all.apply_field(&format!("{raw_name}_count"));
            let exists_key = rename_all.apply_field(&format!("{raw_name}_exists"));
            fields.push(TsField::optional(count_key, "number"));
            fields.push(TsField::optional(exists_key, "boolean"));
        }
        fields
    }

    macro_rules! impl_single_relation {
        ($($rel:ident),+ $(,)?) => {
            $(
                impl<T: TsType> TsType for $rel<T> {
                    const IS_OPTIONAL_FIELD: bool = true;
                    const IS_RELATION: bool = true;

                    fn ts_ref(ctx: &mut TsContext) -> String {
                        T::ts_ref(ctx)
                    }

                    fn emit_fields(
                        raw_name: &str,
                        explicit_rename: Option<&str>,
                        rename_all: RenameRule,
                        ctx: &mut TsContext,
                    ) -> Vec<TsField> {
                        let ty = Self::ts_ref(ctx);
                        emit_relation_fields(raw_name, explicit_rename, rename_all, ty, true)
                    }
                }
            )+
        };
    }

    impl_single_relation!(HasOne, BelongsTo, MorphOne, HasOneThrough);

    impl<T: TsType> TsType for MorphTo<T> {
        const IS_OPTIONAL_FIELD: bool = true;
        const IS_RELATION: bool = true;

        fn ts_ref(ctx: &mut TsContext) -> String {
            T::ts_ref(ctx)
        }

        fn emit_fields(
            raw_name: &str,
            explicit_rename: Option<&str>,
            rename_all: RenameRule,
            ctx: &mut TsContext,
        ) -> Vec<TsField> {
            let ty = Self::ts_ref(ctx);
            emit_relation_fields(raw_name, explicit_rename, rename_all, ty, false)
        }
    }

    macro_rules! impl_many_relation {
        ($($rel:ident),+ $(,)?) => {
            $(
                impl<T: TsType> TsType for $rel<T> {
                    const IS_OPTIONAL_FIELD: bool = true;
                    const IS_RELATION: bool = true;

                    fn ts_ref(ctx: &mut TsContext) -> String {
                        format!("Array<{}>", T::ts_ref(ctx))
                    }

                    fn emit_fields(
                        raw_name: &str,
                        explicit_rename: Option<&str>,
                        rename_all: RenameRule,
                        ctx: &mut TsContext,
                    ) -> Vec<TsField> {
                        let ty = Self::ts_ref(ctx);
                        emit_relation_fields(raw_name, explicit_rename, rename_all, ty, true)
                    }
                }
            )+
        };
    }

    impl_many_relation!(HasMany, MorphMany, HasManyThrough);

    macro_rules! impl_many_to_many_relation {
        ($($rel:ident),+ $(,)?) => {
            $(
                impl<T, J> TsType for $rel<T, J>
                where
                    J: JoinItem<T>,
                    <J as JoinItem<T>>::Item: TsType,
                {
                    const IS_OPTIONAL_FIELD: bool = true;
                    const IS_RELATION: bool = true;

                    fn ts_ref(ctx: &mut TsContext) -> String {
                        format!("Array<{}>", <<J as JoinItem<T>>::Item as TsType>::ts_ref(ctx))
                    }

                    fn emit_fields(
                        raw_name: &str,
                        explicit_rename: Option<&str>,
                        rename_all: RenameRule,
                        ctx: &mut TsContext,
                    ) -> Vec<TsField> {
                        let ty = Self::ts_ref(ctx);
                        emit_relation_fields(raw_name, explicit_rename, rename_all, ty, true)
                    }
                }
            )+
        };
    }

    impl_many_to_many_relation!(BelongsToMany, MorphToMany, MorphedByMany);
}
