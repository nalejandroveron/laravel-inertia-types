use proc_macro2::TokenStream;
use quote::quote;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RenameRule {
    #[default]
    None,
    LowerCase,
    UpperCase,
    PascalCase,
    CamelCase,
    SnakeCase,
    ScreamingSnakeCase,
    KebabCase,
    ScreamingKebabCase,
}

impl RenameRule {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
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

    pub(crate) fn runtime_tokens(self) -> TokenStream {
        let variant = match self {
            Self::None => quote!(None),
            Self::LowerCase => quote!(LowerCase),
            Self::UpperCase => quote!(UpperCase),
            Self::PascalCase => quote!(PascalCase),
            Self::CamelCase => quote!(CamelCase),
            Self::SnakeCase => quote!(SnakeCase),
            Self::ScreamingSnakeCase => quote!(ScreamingSnakeCase),
            Self::KebabCase => quote!(KebabCase),
            Self::ScreamingKebabCase => quote!(ScreamingKebabCase),
        };
        quote!(::laravel_inertia_types::RenameRule::#variant)
    }

    pub(crate) fn apply_field(self, field: &str) -> String {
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

    pub(crate) fn apply_variant(self, variant: &str) -> String {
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
