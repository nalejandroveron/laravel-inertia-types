#![allow(missing_docs)]

use laravel::inertia::{LiveChannel, LiveListener, Props};
use laravel::pagination::Paginator;
use laravel::time::ToSpan;
use laravel_inertia_types::prop::InsertProp;
use laravel_inertia_types::{
    Always, Deferred, Lazy, Live, Merge, OmitIfNone, Once, Optional, Scroll, TsContext, TsType,
    always, deep_merge, defer, lazy, live, merge, null, once, optional, scroll, scroll_with,
    try_lazy, value,
};
use serde_json::json;

fn inertia_request(uri: &str, headers: &[(&str, &str)]) -> inertia::Request {
    let mut header_map = laravel::axum::http::HeaderMap::new();
    header_map.insert(
        "X-Inertia",
        laravel::axum::http::HeaderValue::from_static("true"),
    );
    for (k, v) in headers {
        header_map.insert(
            laravel::axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
            laravel::axum::http::HeaderValue::from_str(v).unwrap(),
        );
    }
    let uri: laravel::axum::http::Uri = uri.parse().unwrap();
    inertia::Request::new(laravel::axum::http::Method::GET, &uri, header_map)
}

async fn resolve_page(props: Props, req: &inertia::Request) -> serde_json::Value {
    let config = inertia::Config::new();
    let handle = inertia::Inertia::new(config, req.clone());
    let response = handle.render("TestPage", props);
    let http_res = response.into_http().await;
    serde_json::from_str(http_res.body()).unwrap()
}

#[tokio::test]
async fn typed_props_initial_load_matches_inertia_protocol() {
    let mut props = Props::new();

    let eager: Lazy<String> = lazy(async || "hello".to_owned());
    let fallible: Lazy<i32> = lazy(async || Ok::<i32, std::io::Error>(42));
    let tried: Lazy<i32> = try_lazy(async || Ok::<i32, String>(7));
    let deferred_prop: Deferred<Vec<i32>> = defer(async || vec![1, 2, 3]).group("stats");
    let optional_prop: Optional<String> = optional(async || "secret".to_owned());
    let once_prop: Once<Vec<&'static str>> = once(async || vec!["a", "b"])
        .once_as("shared_list")
        .until(7.days());
    let always_prop: Always<bool> = always(true);
    let merged_prop: Merge<Vec<i32>> = merge(vec![10, 20]).match_on("id");
    let deep_merged_prop: Merge<serde_json::Value> = deep_merge(json!({"nested": 1}));
    let live_prop: Live<i32> = live(
        lazy(async || 99),
        [LiveListener::new(
            LiveChannel::private("orders.1"),
            ["OrderUpdated"],
        )],
    )
    .throttle(5.seconds());
    let scrolled: Scroll<Paginator<String>> = scroll(Paginator::new(
        vec!["a".to_owned(), "b".to_owned()],
        4,
        2,
        1,
    ));
    let null_prop: Lazy<Option<String>> = null();
    let val_prop: Lazy<i32> = value(123);

    props.insert("eager", eager);
    props.insert("fallible", fallible);
    props.insert("tried", tried);
    props.insert("deferred", deferred_prop);
    props.insert("optional", optional_prop);
    props.insert("once", once_prop);
    props.insert("always", always_prop);
    props.insert("merged", merged_prop);
    props.insert("deep_merged", deep_merged_prop);
    props.insert("live", live_prop);
    props.insert("scrolled", scrolled);
    props.insert("null_prop", null_prop);
    props.insert("val_prop", val_prop);

    OmitIfNone::some("present").insert_into_props(&mut props, "present_opt");
    OmitIfNone::<String>::none().insert_into_props(&mut props, "omitted_opt");

    let req = inertia_request("/test", &[]);
    let page = resolve_page(props, &req).await;

    let page_props = page["props"].as_object().unwrap();
    assert_eq!(page_props["eager"], json!("hello"));
    assert_eq!(page_props["fallible"], json!(42));
    assert_eq!(page_props["tried"], json!(7));
    assert!(!page_props.contains_key("deferred"));
    assert!(!page_props.contains_key("optional"));
    assert_eq!(page_props["once"], json!(["a", "b"]));
    assert_eq!(page_props["always"], json!(true));
    assert_eq!(page_props["merged"], json!([10, 20]));
    assert_eq!(page_props["deep_merged"], json!({"nested": 1}));
    assert_eq!(page_props["live"], json!(99));
    assert_eq!(page_props["scrolled"]["data"], json!(["a", "b"]));
    assert_eq!(page_props["null_prop"], json!(null));
    assert_eq!(page_props["val_prop"], json!(123));
    assert_eq!(page_props["present_opt"], json!("present"));
    assert!(!page_props.contains_key("omitted_opt"));

    // Metadata checks
    assert_eq!(page["deferredProps"]["stats"], json!(["deferred"]));
    assert_eq!(page["mergeProps"], json!(["merged", "scrolled.data"]));
    assert_eq!(page["deepMergeProps"], json!(["deep_merged"]));
    assert_eq!(page["matchPropsOn"], json!(["merged.id"]));
    assert!(page["onceProps"]["shared_list"].is_object());
    assert!(page["onceProps"]["shared_list"]["expiresAt"].is_number());
    assert_eq!(page["scrollProps"]["scrolled"]["currentPage"], json!(1));
    assert_eq!(page["scrollProps"]["scrolled"]["nextPage"], json!(2));
    assert_eq!(page["liveProps"]["live"]["throttle"], json!(5000));
}

#[tokio::test]
async fn typed_props_partial_reload_and_rescue_and_scroll_with() {
    let mut props = Props::new();

    props.insert("always", always("always_here"));
    props.insert("optional", optional(async || "loaded_on_demand"));
    props.insert(
        "rescued",
        try_lazy(async || Err::<String, std::io::Error>(std::io::Error::other("boom")))
            .deferred()
            .rescue(),
    );
    props.insert(
        "feed",
        scroll_with(async || Ok::<_, std::io::Error>(Paginator::new(vec![1, 2], 6, 2, 2)))
            .wrapper("items"),
    );

    let req = inertia_request(
        "/test",
        &[
            ("X-Inertia-Partial-Component", "TestPage"),
            ("X-Inertia-Partial-Data", "optional,rescued,feed"),
        ],
    );
    let page = resolve_page(props, &req).await;

    let page_props = page["props"].as_object().unwrap();
    assert_eq!(page_props["always"], json!("always_here"));
    assert_eq!(page_props["optional"], json!("loaded_on_demand"));
    assert!(!page_props.contains_key("rescued"));
    assert_eq!(page["rescuedProps"], json!(["rescued"]));
    assert_eq!(page_props["feed"]["data"], json!([1, 2]));
    assert_eq!(page["mergeProps"], json!(["feed.items"]));
}

#[test]
fn typed_prop_optionality_and_when_helper() {
    const {
        assert!(!<Lazy<String> as TsType>::IS_OPTIONAL_FIELD);
        assert!(!<Always<String> as TsType>::IS_OPTIONAL_FIELD);
        assert!(!<Once<String> as TsType>::IS_OPTIONAL_FIELD);
        assert!(!<Merge<Vec<i32>> as TsType>::IS_OPTIONAL_FIELD);
        assert!(!<Scroll<Paginator<i32>> as TsType>::IS_OPTIONAL_FIELD);
        assert!(!<Live<i32> as TsType>::IS_OPTIONAL_FIELD);
        assert!(<Deferred<String> as TsType>::IS_OPTIONAL_FIELD);
        assert!(<Optional<String> as TsType>::IS_OPTIONAL_FIELD);
        assert!(<OmitIfNone<String> as TsType>::IS_OPTIONAL_FIELD);
    }

    let mut ctx = TsContext::default();
    assert_eq!(
        <Deferred<Vec<String>> as TsType>::ts_ref(&mut ctx),
        "Array<string>"
    );
    assert_eq!(<OmitIfNone<i32> as TsType>::ts_ref(&mut ctx), "number");

    // Verify conditional modifiers compile and preserve type-state.
    let prop: Deferred<i32> = lazy(async || 1)
        .when(true, laravel_inertia_types::TypedProp::fresh)
        .into_optional()
        .when(false, laravel_inertia_types::TypedProp::prepend);
    let _raw = prop.into_inner();
}
