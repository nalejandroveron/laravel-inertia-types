use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize, NonZeroU8,
    NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};

use crate::ts_type::{TsContext, TsType};

impl TsType for () {
    fn ts_ref(_ctx: &mut TsContext) -> String {
        "null".to_owned()
    }
}

impl TsType for bool {
    fn ts_ref(_ctx: &mut TsContext) -> String {
        "boolean".to_owned()
    }
}

macro_rules! impl_number {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl TsType for $ty {
                fn ts_ref(_ctx: &mut TsContext) -> String {
                    "number".to_owned()
                }
            }
        )+
    };
}

impl_number!(
    i8,
    i16,
    i32,
    u8,
    u16,
    u32,
    isize,
    usize,
    f32,
    f64,
    NonZeroI8,
    NonZeroI16,
    NonZeroI32,
    NonZeroIsize,
    NonZeroU8,
    NonZeroU16,
    NonZeroU32,
    NonZeroUsize,
);

macro_rules! impl_large_int {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl TsType for $ty {
                fn ts_ref(ctx: &mut TsContext) -> String {
                    ctx.large_int().as_ts().to_owned()
                }
            }
        )+
    };
}

impl_large_int!(
    i64,
    u64,
    i128,
    u128,
    NonZeroI64,
    NonZeroU64,
    NonZeroI128,
    NonZeroU128
);

impl TsType for char {
    fn ts_ref(_ctx: &mut TsContext) -> String {
        "string".to_owned()
    }
}

impl TsType for str {
    fn ts_ref(_ctx: &mut TsContext) -> String {
        "string".to_owned()
    }
}

impl TsType for String {
    fn ts_ref(_ctx: &mut TsContext) -> String {
        "string".to_owned()
    }
}

impl<T: TsType + ?Sized> TsType for &T {
    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl<T: TsType + ?Sized> TsType for &mut T {
    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl<T: ToOwned + TsType + ?Sized> TsType for Cow<'_, T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl<T: TsType + ?Sized> TsType for Box<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl<T: TsType + ?Sized> TsType for Arc<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl<T: TsType + ?Sized> TsType for Rc<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref_unwrapped(ctx)
    }
}

impl<T: TsType> TsType for Option<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let inner = T::ts_ref(ctx);
        if inner == "null" {
            inner
        } else {
            format!("{inner} | null")
        }
    }

    fn ts_ref_unwrapped(ctx: &mut TsContext) -> String {
        T::ts_ref(ctx)
    }
}

impl<T: TsType> TsType for Vec<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<T: TsType> TsType for VecDeque<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<T: TsType> TsType for [T] {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<T: TsType, const N: usize> TsType for [T; N] {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<T: TsType, S> TsType for HashSet<T, S> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<T: TsType> TsType for BTreeSet<T> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<T: TsType, S> TsType for IndexSet<T, S> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        format!("Array<{}>", T::ts_ref(ctx))
    }
}

impl<K: TsType, V: TsType, S> TsType for HashMap<K, V, S> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let k = record_key(K::ts_ref(ctx));
        let v = V::ts_ref(ctx);
        format!("Record<{k}, {v}>")
    }
}

impl<K: TsType, V: TsType> TsType for BTreeMap<K, V> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let k = record_key(K::ts_ref(ctx));
        let v = V::ts_ref(ctx);
        format!("Record<{k}, {v}>")
    }
}

impl<K: TsType, V: TsType, S> TsType for IndexMap<K, V, S> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let k = record_key(K::ts_ref(ctx));
        let v = V::ts_ref(ctx);
        format!("Record<{k}, {v}>")
    }
}

fn record_key(key: String) -> String {
    // JSON object keys are always strings, though TypeScript accepts `string`, `number`,
    // `symbol`, and string/number literal unions as `Record` keys.
    if key == "bigint" || key == "boolean" || key == "null" || key == "unknown" {
        "string".to_owned()
    } else {
        key
    }
}

impl TsType for serde_json::Value {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Value", "unknown")
    }
}

impl TsType for serde_json::Map<String, serde_json::Value> {
    fn ts_ref(ctx: &mut TsContext) -> String {
        let v = serde_json::Value::ts_ref(ctx);
        format!("Record<string, {v}>")
    }
}

impl TsType for std::net::IpAddr {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("IpAddr", "string")
    }
}

impl TsType for std::net::Ipv4Addr {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Ipv4Addr", "string")
    }
}

impl TsType for std::net::Ipv6Addr {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Ipv6Addr", "string")
    }
}

impl TsType for Path {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("Path", "string")
    }
}

impl TsType for PathBuf {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.scalar_or_replaced("PathBuf", "string")
    }
}

macro_rules! impl_tuples {
    ($(($($name:ident),+)),+ $(,)?) => {
        $(
            impl<$($name: TsType),+> TsType for ($($name,)+) {
                fn ts_ref(ctx: &mut TsContext) -> String {
                    let parts = [$($name::ts_ref(ctx)),+];
                    format!("[{}]", parts.join(", "))
                }
            }
        )+
    };
}

impl_tuples!(
    (T0),
    (T0, T1),
    (T0, T1, T2),
    (T0, T1, T2, T3),
    (T0, T1, T2, T3, T4),
    (T0, T1, T2, T3, T4, T5),
    (T0, T1, T2, T3, T4, T5, T6),
    (T0, T1, T2, T3, T4, T5, T6, T7),
    (T0, T1, T2, T3, T4, T5, T6, T7, T8),
    (T0, T1, T2, T3, T4, T5, T6, T7, T8, T9),
    (T0, T1, T2, T3, T4, T5, T6, T7, T8, T9, T10),
    (T0, T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11),
);
