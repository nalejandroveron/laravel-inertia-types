use laravel_inertia_types::{InertiaProps, Lazy, lazy};

#[derive(InertiaProps)]
struct BadChainedDeferredPage {
    count: Lazy<u32>,
}

fn main() {
    let _ = BadChainedDeferredPage {
        count: lazy(async || 1u32).deferred(),
    };
}
