use laravel_inertia_types::{Deferred, InertiaProps, defer};

#[derive(InertiaProps)]
struct WrongInnerTypePage {
    label: Deferred<String>,
}

fn main() {
    let _ = WrongInnerTypePage {
        label: defer(async || 42i32),
    };
}
