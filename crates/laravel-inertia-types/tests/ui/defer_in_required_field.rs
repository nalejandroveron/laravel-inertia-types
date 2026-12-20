use laravel_inertia_types::{InertiaProps, Lazy, defer};

#[derive(InertiaProps)]
struct BadDeferredPage {
    stats: Lazy<Vec<i32>>,
}

fn main() {
    let _ = BadDeferredPage {
        stats: defer(async || vec![1, 2, 3]),
    };
}
