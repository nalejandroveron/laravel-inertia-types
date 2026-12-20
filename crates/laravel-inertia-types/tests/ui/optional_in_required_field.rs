use laravel_inertia_types::{InertiaProps, Lazy, optional};

#[derive(InertiaProps)]
struct BadOptionalPage {
    secret: Lazy<String>,
}

fn main() {
    let _ = BadOptionalPage {
        secret: optional(async || String::from("nope")),
    };
}
