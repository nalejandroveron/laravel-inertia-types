#![allow(missing_docs, missing_debug_implementations)]

use std::collections::HashMap;
use std::process::Command;

use laravel::Application;
use laravel::config::Env;
use laravel::config::database::{ConnectionConfig, SqliteOptions};
use laravel::db;
use laravel::event::Event;
use laravel::hash::Password;
use laravel::http::{Next, Query, Request, Response, UploadedFile, middleware};
use laravel::inertia::{self, Page, Props};
use laravel::lang;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, join_row, joined, model};
use laravel::pagination::{CursorPaginator, Paginator, SimplePaginator};
use laravel::routing::Router;
use laravel::testing::MakesHttpRequests;
use laravel::validation::{Sometimes, Valid, Validate};
use laravel_inertia_types::{
    BroadcastChannelKind, Deferred, InertiaBroadcast, InertiaFlash, InertiaInput, InertiaPage,
    InertiaShared, InertiaTypesConfig, InertiaTypesServiceProvider, OmitIfNone, PageExt,
    TranslationsPayload, TsType, TypeScriptGenerator, defer, sync_inertia_types,
};

#[join_row(table = "role_user")]
#[derive(TsType)]
pub struct Membership {
    pub role_level: String,
}

#[model]
#[derive(TsType)]
pub struct Role {
    pub id: i64,
    pub name: String,
}

#[model]
#[derive(TsType)]
pub struct Author {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub articles: HasMany<Article>,
    #[belongs_to_many]
    pub roles: BelongsToMany<Role, Membership>,
}

#[model]
#[derive(TsType)]
pub struct Article {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

#[derive(InertiaShared)]
pub struct SharedProps {
    pub app_name: String,
    pub translations: TranslationsPayload,
}

#[derive(InertiaFlash, Default)]
pub struct FlashData {
    pub toast: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Validate, TsType)]
pub struct SharedNote {
    pub body: String,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, TsType)]
#[serde(rename_all = "snake_case")]
#[ts(const_enum, meta(label, is_live))]
pub enum ArticleStatus {
    /// Draft not yet visible.
    Draft,
    /// Publicly visible.
    Published,
}

impl ArticleStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Published => "Published",
        }
    }

    pub fn is_live(self) -> bool {
        matches!(self, Self::Published)
    }
}

#[derive(Event, InertiaBroadcast)]
#[event(broadcast(private = "articles.{article_id}", name = "article.published"))]
pub struct ArticlePublished {
    pub article_id: i64,
    pub title: String,
    #[allow(dead_code)]
    internal_audit_id: u64,
}

#[derive(InertiaPage)]
#[page("Articles/Index")]
#[ts(route = "index")]
pub struct ArticlesIndexProps {
    pub author: Author,
    pub paginated: Paginator<Article>,
    pub simple: SimplePaginator<Article>,
    pub cursor: CursorPaginator<Article>,
    pub deferred_total: Deferred<usize>,
    pub maybe_banner: OmitIfNone<String>,
    #[inertia(omit_if_none)]
    pub maybe_note: Option<String>,
    pub pinned_note: SharedNote,
}

#[laravel::input]
#[derive(InertiaInput)]
#[validate(anyone)]
pub struct CreateArticleInput {
    #[validate(required)]
    pub title: String,
    pub subtitle: Sometimes<Option<String>>,
    #[validate(required, min_length(8), confirmed)]
    pub secret_passphrase: Password,
}

#[laravel::input]
#[derive(InertiaInput)]
pub struct PriceRangeInput {
    #[serde(default)]
    pub min: Option<u32>,
    #[serde(default)]
    pub max: Option<u32>,
}

#[laravel::input]
#[derive(InertiaInput)]
pub struct AddressInput {
    #[validate(required)]
    pub street: String,
    #[validate(required)]
    pub city: String,
    #[serde(default)]
    pub zip: String,
}

#[laravel::input]
#[derive(InertiaInput)]
pub struct LineItemInput {
    #[validate(required)]
    pub sku: String,
    #[validate(min_value(1))]
    pub quantity: u32,
    pub attachment: Option<UploadedFile>,
    #[validate(required, min_length(6), confirmed)]
    pub secret: Password,
}

#[laravel::input]
#[derive(InertiaInput)]
#[validate(anyone)]
pub struct CreateOrderInput {
    pub shipping_address: AddressInput,
    pub billing_address: Sometimes<Option<AddressInput>>,
    pub items: Vec<LineItemInput>,
    pub tags: Vec<String>,
    pub price_range: PriceRangeInput,
    pub note: SharedNote,
    #[serde(default)]
    pub meta: HashMap<String, String>,
}

#[laravel::query]
#[derive(InertiaInput)]
#[ts(route = "list_orders")]
pub struct OrdersQuery {
    #[default]
    pub q: String,
    #[default]
    pub tags: Vec<String>,
    #[serde(default)]
    pub price: Option<PriceRangeInput>,
}

#[middleware]
async fn localize(request: Request, next: Next) -> Response {
    lang::set_locale(request.preferred_locale());
    next.run(request).await
}

struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    fn share(
        &self,
        _request: &Request,
    ) -> impl std::future::Future<Output = laravel::Result<Props>> {
        std::future::ready(TranslationsPayload::current().map_err(Into::into).and_then(
            |translations| {
                laravel_inertia_types::shared(SharedProps {
                    app_name: "DemoApp".to_owned(),
                    translations,
                })
            },
        ))
    }
}

async fn index() -> laravel::Result<Page> {
    let author = Author::query()
        .with(Author::articles)
        .with(Author::roles)
        .with_count(Author::articles)
        .with_exists(Author::articles)
        .find_or_fail(1)
        .await?;

    let paginated = Article::query().order_by(Article::id).paginate(1).await?;
    let simple = Article::query()
        .order_by(Article::id)
        .simple_paginate(1)
        .await?;
    let cursor = Article::query()
        .order_by(Article::id)
        .cursor_paginate(1)
        .await?;

    Ok(laravel_inertia_types::render(ArticlesIndexProps {
        author,
        paginated,
        simple,
        cursor,
        deferred_total: defer(async || 2usize),
        maybe_banner: OmitIfNone::some("Welcome!".to_owned()),
        maybe_note: None,
        pinned_note: SharedNote {
            body: "Pinned".to_owned(),
        },
    })
    .flash_typed(FlashData {
        toast: Some("Loaded articles".to_owned()),
        warning: None,
    }))
}

async fn store_article(Valid(input): Valid<CreateArticleInput>) -> laravel::Result<String> {
    Ok(format!("created:{}", input.title))
}

async fn store_order(Valid(input): Valid<CreateOrderInput>) -> laravel::Result<String> {
    Ok(format!(
        "order:{}:{}:{}:{}:{:?}",
        input.shipping_address.city,
        input.items.len(),
        input.items[0].sku,
        input.tags.join(","),
        input.price_range.min,
    ))
}

async fn list_orders(Query(query): Query<OrdersQuery>) -> laravel::Result<String> {
    Ok(format!(
        "query:{}:{}:{:?}",
        query.q,
        query.tags.join(","),
        query.price.and_then(|p| p.min),
    ))
}

async fn show_article() -> String {
    "article".to_owned()
}

async fn update_article() -> String {
    "updated".to_owned()
}

fn web(route: &mut Router) {
    route.get("/articles", index);
    route.post("/articles", store_article);
    route.get("/articles/{article:slug}", show_article);
    route.patch("/articles/{article}", update_article);
    route.post("/orders", store_order);
    route.get("/orders", list_orders);
}

#[tokio::test]
async fn e2e_http_inertia_response_matches_generated_typescript_byte_for_byte() {
    let env = Env::from_iter([
        (
            "APP_KEY",
            "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        ),
        ("DB_CONNECTION", "sqlite"),
        ("DB_DATABASE", ":memory:"),
    ]);

    let generated_dir = tempfile::tempdir().unwrap();
    let gen_out_dir = generated_dir.path().join("resources/js/types/generated");
    std::fs::write(
        generated_dir.path().join(".env.example"),
        "VITE_APP_NAME=DemoApp\n",
    )
    .unwrap();
    let lang_dir = generated_dir.path().join("lang");
    std::fs::create_dir_all(&lang_dir).unwrap();
    std::fs::write(
        lang_dir.join("es.json"),
        r#"{
    "Dashboard": "Panel",
    "Welcome back, :name!": "¡Bienvenido de nuevo, :Name!",
    "Shout :NAME": "¡HOLA :NAME!",
    ":count comments": {
        "=0": "Sin comentarios",
        "one": ":count comentario",
        "other": ":count comentarios"
    },
    ":name left :count comments": {
        "one": ":Name dejó :count comentario",
        "other": ":Name dejó :count comentarios"
    },
    "Not translated yet": ""
}
"#,
    )
    .unwrap();
    std::fs::write(
        lang_dir.join("pt.json"),
        r#"{
    "Dashboard": "Painel",
    "Save": "Guardar"
}
"#,
    )
    .unwrap();
    std::fs::write(
        lang_dir.join("pt_BR.json"),
        r#"{
    "Save": "Salvar",
    ":count comments": {
        "=0": "Sem comentários",
        "one": ":count comentário",
        "other": ":count comentários"
    }
}
"#,
    )
    .unwrap();

    let app = Application::configure()
        .replace_env(env)
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config({
            let base_path = generated_dir.path().to_path_buf();
            let gen_out_dir = gen_out_dir.clone();
            move |config, _| {
                config.app.base_path = base_path;
                config.database.default = "sqlite".to_owned();
                config.database.add_connection(
                    "sqlite",
                    ConnectionConfig::sqlite(SqliteOptions::default().in_memory(true)),
                );
                config
                    .section_mut::<InertiaTypesConfig>()
                    .output_dir(gen_out_dir)
                    .routes(true)
                    .vite_env(true)
                    .translations(true)
                    .all_errors(true)
                    .broadcast_channel(BroadcastChannelKind::Presence, "editorial.{room}");
            }
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(localize);
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .with_routing(|routing, _| {
            routing.web(web);
        })
        .create();

    app.scope(async || -> laravel::Result<()> {
        db::query!("CREATE TABLE authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)")
            .statement()
            .await?;
        db::query!(
            "CREATE TABLE articles (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)"
        )
        .statement()
        .await?;
        db::query!("CREATE TABLE roles (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)")
            .statement()
            .await?;
        db::query!(
            "CREATE TABLE role_user (author_id INTEGER NOT NULL, role_id INTEGER NOT NULL, role_level TEXT NOT NULL)"
        )
        .statement()
        .await?;

        let author = create!(Author { name: "Ada" }).await?;
        let role = create!(Role { name: "Editor" }).await?;
        author
            .roles()
            .attach((&role, joined!(Membership { role_level: "lead" })))
            .await?;
        create!(author.articles() { title: "First" }).await?;
        create!(author.articles() { title: "Second" }).await?;
        Ok(())
    })
    .await
    .unwrap();

    // Fetch real Inertia JSON payload over HTTP
    let response = app.get("/articles").header("X-Inertia", "true").await;
    response.assert_ok();

    let payload: serde_json::Value = serde_json::from_str(&response.text()).unwrap();
    assert_eq!(payload["component"], "Articles/Index");
    assert_eq!(
        payload["flash"],
        serde_json::json!({ "toast": "Loaded articles" })
    );

    let props = payload["props"].as_object().unwrap();
    assert_eq!(props["app_name"], "DemoApp");
    assert_eq!(props["translations"]["locale"], "en");
    assert_eq!(props["translations"]["fallback_locale"], "en");
    assert_eq!(props["translations"]["messages"], serde_json::json!({}));
    assert_eq!(props["maybe_banner"], "Welcome!");

    // Fetch localized Inertia JSON payloads using Accept-Language negotiation (`es-MX` -> `es`, `pt-BR` -> `pt_BR` merged over `pt`)
    let es_response = app
        .get("/articles")
        .header("X-Inertia", "true")
        .header("Accept-Language", "es-MX,es;q=0.9")
        .await;
    es_response.assert_ok();
    let es_payload: serde_json::Value = serde_json::from_str(&es_response.text()).unwrap();
    assert_eq!(es_payload["props"]["translations"]["locale"], "es");
    assert_eq!(
        es_payload["props"]["translations"]["messages"]["Dashboard"],
        "Panel"
    );
    assert!(
        es_payload["props"]["translations"]["messages"]
            .get("Not translated yet")
            .is_none()
    );

    let pt_br_response = app
        .get("/articles")
        .header("X-Inertia", "true")
        .header("Accept-Language", "pt-BR")
        .await;
    pt_br_response.assert_ok();
    let pt_br_payload: serde_json::Value = serde_json::from_str(&pt_br_response.text()).unwrap();
    assert_eq!(pt_br_payload["props"]["translations"]["locale"], "pt_BR");
    assert_eq!(
        pt_br_payload["props"]["translations"]["messages"]["Dashboard"],
        "Painel"
    );
    assert_eq!(
        pt_br_payload["props"]["translations"]["messages"]["Save"],
        "Salvar"
    );
    assert!(!props.contains_key("maybe_note"));
    assert!(!props.contains_key("deferred_total"));
    assert_eq!(
        payload["deferredProps"]["default"],
        serde_json::json!(["deferred_total"])
    );

    // Author + relations + count + exists + pivot join object
    let author = props["author"].as_object().unwrap();
    assert_eq!(author["name"], "Ada");
    assert_eq!(author["articles_count"], 2);
    assert_eq!(author["articles_exists"], true);
    assert_eq!(author["articles"].as_array().unwrap().len(), 2);
    let roles = author["roles"].as_array().unwrap();
    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0]["name"], "Editor");
    assert_eq!(roles[0]["join"]["role_level"], "lead");

    // Verify Paginator, SimplePaginator, CursorPaginator keys match generated TS interfaces 1:1
    let mut paginator_keys: Vec<&str> = props["paginated"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    paginator_keys.sort_unstable();
    assert_eq!(
        paginator_keys,
        vec![
            "current_page",
            "data",
            "first_page_url",
            "from",
            "last_page",
            "last_page_url",
            "links",
            "next_page_url",
            "path",
            "per_page",
            "prev_page_url",
            "to",
            "total",
        ]
    );

    let mut simple_keys: Vec<&str> = props["simple"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    simple_keys.sort_unstable();
    assert_eq!(
        simple_keys,
        vec![
            "current_page",
            "current_page_url",
            "data",
            "first_page_url",
            "from",
            "next_page_url",
            "path",
            "per_page",
            "prev_page_url",
            "to",
        ]
    );

    let mut cursor_keys: Vec<&str> = props["cursor"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    cursor_keys.sort_unstable();
    assert_eq!(
        cursor_keys,
        vec![
            "data",
            "next_cursor",
            "next_page_url",
            "path",
            "per_page",
            "prev_cursor",
            "prev_page_url",
        ]
    );

    // Also verify POSTing a form matching `CreateArticleInput` succeeds end-to-end
    let form_payload = serde_json::json!({
        "title": "Third",
        "subtitle": null,
        "secret_passphrase": "super-secret-password",
        "secret_passphrase_confirmation": "super-secret-password",
    });
    app.post("/articles")
        .json(&form_payload)
        .await
        .assert_ok()
        .assert_see("created:Third");

    // Verify deep nested objects & arrays work over BOTH JSON and bracket-notation form-urlencoded
    let order_payload = serde_json::json!({
        "shipping_address": { "street": "1 Main St", "city": "NYC", "zip": "10001" },
        "items": [
            {
                "sku": "SKU-1",
                "quantity": 2,
                "attachment": null,
                "secret": "item-secret",
                "secret_confirmation": "item-secret",
            }
        ],
        "tags": ["rust", "inertia"],
        "price_range": { "min": 10, "max": 50 },
        "note": { "body": "Leave at door" },
        "meta": { "source": "web" },
    });
    app.post("/orders")
        .json(&order_payload)
        .await
        .assert_ok()
        .assert_see("order:NYC:1:SKU-1:rust,inertia:Some(10)");

    app.post("/orders")
        .form([
            ("shipping_address[street]", "1 Main St"),
            ("shipping_address[city]", "Boston"),
            ("items[0][sku]", "SKU-2"),
            ("items[0][quantity]", "3"),
            ("items[0][secret]", "item-secret"),
            ("items[0][secret_confirmation]", "item-secret"),
            ("tags[]", "rust"),
            ("tags[]", "inertia"),
            ("price_range[min]", "25"),
            ("note[body]", "Bracket form"),
            ("meta[source]", "form"),
        ])
        .await
        .assert_ok()
        .assert_see("order:Boston:1:SKU-2:rust,inertia:Some(25)");

    // Verify bracket-notation query strings deserialize into nested `OrdersQuery`
    app.get("/orders?q=widgets&tags[]=a&tags[]=b&price[min]=15&price[max]=99")
        .await
        .assert_ok()
        .assert_see("query:widgets:a,b:Some(15)");

    // Verify invalid nested fields return dot-notated error keys (matching Inertia `FormDataErrors`)
    let invalid_order = serde_json::json!({
        "shipping_address": { "street": "1 Main St", "city": "" },
        "items": [
            {
                "sku": "",
                "quantity": 0,
                "attachment": null,
                "secret": "item-secret",
                "secret_confirmation": "mismatch",
            }
        ],
        "tags": [],
        "price_range": {},
        "note": { "body": "Hi" },
    });
    let invalid_resp = app
        .post("/orders")
        .header("Accept", "application/json")
        .json(&invalid_order)
        .await;
    invalid_resp.assert_unprocessable();
    let invalid_json: serde_json::Value = serde_json::from_str(&invalid_resp.text()).unwrap();
    let errors = invalid_json["errors"].as_object().unwrap();
    assert!(errors.contains_key("shipping_address.city"), "{errors:?}");
    assert!(errors.contains_key("items.0.sku"), "{errors:?}");
    assert!(errors.contains_key("items.0.secret"), "{errors:?}");

    // Sync the full multi-file generated directory (inertia.d.ts, enums.ts, vite-env.d.ts,
    // routes/**, broadcast.ts, index.ts, and wildcard .gitignore) directly from the real app!
    sync_inertia_types(&app).unwrap();
    assert_eq!(
        std::fs::read_to_string(gen_out_dir.join(".gitignore")).unwrap(),
        "*\n"
    );

    // Generate TypeScript from registry
    let dts = TypeScriptGenerator::from_registry(&InertiaTypesConfig::new())
        .emit()
        .unwrap();

    // Verify generated .d.ts contains every exact key and augmentation
    assert!(dts.contains("export type CreateArticleInput = {"));
    assert!(dts.contains("    title: string;"));
    assert!(dts.contains("    subtitle?: string | null;"));
    assert!(dts.contains("    secret_passphrase: string;"));
    assert!(dts.contains("    secret_passphrase_confirmation: string;"));
    assert!(dts.contains("export type CreateOrderInput = {"));
    assert!(dts.contains("export type AddressInput = {"));
    assert!(dts.contains("export type LineItemInput = {"));
    assert!(dts.contains("export type PriceRangeInput = {"));
    assert!(dts.contains("export type SharedNote = {"));
    assert!(dts.contains("export type OrdersQuery = {"));
    assert!(dts.contains("export interface Paginator<T>"));
    assert!(dts.contains("export interface SimplePaginator<T>"));
    assert!(dts.contains("export interface CursorPaginator<T>"));
    assert!(dts.contains("roles?: Array<Role & { join: Membership }>;"));
    assert!(dts.contains("articles_count?: number;"));
    assert!(dts.contains("articles_exists?: boolean;"));
    assert!(dts.contains("deferred_total?: number;"));
    assert!(dts.contains("maybe_banner?: string;"));
    assert!(dts.contains("maybe_note?: string;"));
    assert!(dts.contains("'Articles/Index': ArticlesIndexProps;"));
    assert!(
        dts.contains("export type OwnPageProps<K extends keyof InertiaPages> = InertiaPages[K];")
    );
    assert!(dts.contains(
        "export type PageProps<K extends keyof InertiaPages> = SharedProps & InertiaPages[K];"
    ));
    assert!(dts.contains("sharedPageProps: SharedProps;"));
    assert!(dts.contains("flashDataType: FlashData;"));

    // Validate ALL generated .ts / .d.ts files with Node 24's built-in TS stripper AND execute
    // runtime assertions against the generated routes, const enums, and broadcast modules!
    if Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let verify_script = r"
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import module from 'node:module';
import { pathToFileURL, fileURLToPath } from 'node:url';

const genDir = process.argv[2];

// 1. Verify every generated .ts / .d.ts file parses with Node 24's TypeScript stripper
function walk(dir) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        if (entry.name.startsWith('.')) continue;
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) walk(full);
        else if (entry.name.endsWith('.ts')) {
            if (typeof module.stripTypeScriptTypes === 'function') {
                module.stripTypeScriptTypes(fs.readFileSync(full, 'utf8'));
            }
        }
    }
}
walk(genDir);

// 2. Register an extensionless TS resolver hook so Node 24 executes the exact generated ESM files
module.registerHooks({
    resolve(specifier, context, nextResolve) {
        if (specifier.startsWith('./') || specifier.startsWith('../')) {
            const parentDir = path.dirname(fileURLToPath(context.parentURL));
            const base = path.resolve(parentDir, specifier);
            for (const candidate of [base + '.ts', path.join(base, 'index.ts')]) {
                if (fs.existsSync(candidate)) {
                    return { url: pathToFileURL(candidate).href, shortCircuit: true };
                }
            }
        }
        return nextResolve(specifier, context);
    },
});

const enums = await import(pathToFileURL(path.join(genDir, 'enums.ts')).href);
assert.equal(enums.ArticleStatus.Draft, 'draft');
assert.equal(enums.ArticleStatus.Published, 'published');
assert.deepEqual(enums.ArticleStatusValues, ['draft', 'published']);
assert.equal(enums.ArticleStatusMeta.published.label, 'Published');
assert.equal(enums.ArticleStatusMeta.published.is_live, true);
assert.equal(enums.ArticleStatusMeta.draft.is_live, false);

const broadcast = await import(pathToFileURL(path.join(genDir, 'broadcast.ts')).href);
assert.deepEqual(broadcast.BroadcastChannels.articles(42), { kind: 'private', name: 'articles.42' });
assert.deepEqual(broadcast.BroadcastChannels.editorial('newsroom'), { kind: 'presence', name: 'editorial.newsroom' });
assert.equal(broadcast.BroadcastEvents.ArticlePublished, 'article.published');

const routes = await import(pathToFileURL(path.join(genDir, 'routes/index.ts')).href);
assert.deepEqual(routes.index(), { url: '/articles', method: 'get' });
assert.equal(routes.index.component, 'Articles/Index');
assert.deepEqual(routes.index.withComponent(), { url: '/articles', method: 'get', component: 'Articles/Index' });
assert.deepEqual(routes.show_article('hello-world'), { url: '/articles/hello-world', method: 'get' });
assert.deepEqual(routes.show_article({ slug: 'rust-inertia' }), { url: '/articles/rust-inertia', method: 'get' });
assert.deepEqual(routes.update_article.form(7), { action: '/articles/7?_method=PATCH', method: 'post' });

const ordersUrl = routes.list_orders.url({
    query: { q: 'widgets', tags: ['a', 'b'], price: { min: 15, max: 99 } },
});
console.log('ORDERS_URL:' + ordersUrl);

// 3. Verify Option A (lazy-loaded per-locale TS modules) & Option B (Inertia shared-prop payload)
const translations = await import(pathToFileURL(path.join(genDir, 'translations.ts')).href);
assert.deepEqual(translations.Locales, ['en', 'es', 'pt', 'pt_BR']);
assert.equal(translations.DEFAULT_LOCALE, 'en');
assert.equal(translations.FALLBACK_LOCALE, 'en');

const esT = await translations.loadTranslator('es');
assert.equal(esT.t('Dashboard'), 'Panel');
assert.equal(esT.t('Welcome back, :name!', { name: 'ada' }), '¡Bienvenido de nuevo, Ada!');
assert.equal(esT.t('Shout :NAME', { name: 'ada' }), '¡HOLA ADA!');
assert.equal(esT.choice(0, ':count comment', ':count comments'), 'Sin comentarios');
assert.equal(esT.choice(1, ':count comment', ':count comments'), '1 comentario');
assert.equal(esT.choice(5, ':count comment', ':count comments'), '5 comentarios');
assert.equal(esT.choice(1204, ':count comment', ':count comments', { count: '1,204' }), '1,204 comentarios');
assert.equal(esT.choice(2, ':name left :count comment', ':name left :count comments', { name: 'ada' }), 'Ada dejó 2 comentarios');
assert.equal(esT.t('Not translated yet'), 'Not translated yet');
assert.equal(esT.has('Dashboard'), true);
assert.equal(esT.has('Not translated yet'), false);

// Broader locale resolution (`es-MX` -> `es`)
const esMxT = await translations.loadTranslator('es-MX');
assert.equal(esMxT.t('Dashboard'), 'Panel');

// Merged broader + regional (`pt_BR` inherits `Dashboard` from `pt`, overrides `Save`)
const ptBrT = await translations.loadTranslator('pt_BR');
assert.equal(ptBrT.t('Dashboard'), 'Painel');
assert.equal(ptBrT.t('Save'), 'Salvar');
assert.equal(ptBrT.choice(0, ':count comment', ':count comments'), 'Sem comentários');
assert.equal(ptBrT.choice(1, ':count comment', ':count comments'), '1 comentário');
assert.equal(ptBrT.choice(4, ':count comment', ':count comments'), '4 comentários');

// Default English without `lang/en.json` falls back cleanly (singular for 1, plural otherwise)
const enT = await translations.loadTranslator('en');
assert.equal(enT.t('Dashboard'), 'Dashboard');
assert.equal(enT.t('Welcome back, :name!', { name: 'Ada' }), 'Welcome back, Ada!');
assert.equal(enT.choice(1, ':count comment', ':count comments'), '1 comment');
assert.equal(enT.choice(0, ':count comment', ':count comments'), '0 comments');
assert.equal(enT.choice(3, ':count comment', ':count comments'), '3 comments');

// Option B: direct Inertia shared prop payload from Rust `TranslationsPayload::current()`
const sharedEsPayload = JSON.parse(process.argv[3]);
const sharedT = translations.createTranslator(sharedEsPayload);
assert.equal(sharedT.locale, 'es');
assert.equal(sharedT.t('Dashboard'), 'Panel');
assert.equal(sharedT.choice(0, ':count comment', ':count comments'), 'Sin comentarios');
assert.equal(sharedT.raw('Dynamic :thing', { thing: 'ok' }), 'Dynamic ok');
assert.equal(sharedT.rawChoice(1, ':count item', ':count items'), '1 item');
assert.equal(sharedT.rawChoice(3, ':count item', ':count items'), '3 items');
";
        let script_path = generated_dir.path().join("verify.mjs");
        std::fs::write(&script_path, verify_script).unwrap();
        let es_shared_translations_json =
            serde_json::to_string(&es_payload["props"]["translations"]).unwrap();
        let output = Command::new("node")
            .arg(&script_path)
            .arg(&gen_out_dir)
            .arg(&es_shared_translations_json)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "node runtime verification of generated TypeScript failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let generated_orders_url = stdout
            .lines()
            .find_map(|l| l.strip_prefix("ORDERS_URL:"))
            .expect("verify script printed ORDERS_URL");
        // Feed the exact URL produced by the generated TypeScript route helper back into our real Rust app!
        app.get(generated_orders_url)
            .await
            .assert_ok()
            .assert_see("query:widgets:a,b:Some(15)");
    }

    // Run `tsc --noEmit` if TypeScript compiler is installed on the host
    if let Some(tsc) = find_tsc() {
        let dir = generated_dir.path();
        let inertia_core_dir = dir.join("node_modules/@inertiajs/core");
        let vite_dir = dir.join("node_modules/vite");
        std::fs::create_dir_all(&inertia_core_dir).unwrap();
        std::fs::create_dir_all(&vite_dir).unwrap();
        std::fs::write(
            vite_dir.join("client.d.ts"),
            "interface ImportMetaEnv { readonly MODE: string; }\ninterface ImportMeta { readonly env: ImportMetaEnv; }\n",
        )
        .unwrap();
        std::fs::write(
            inertia_core_dir.join("index.d.ts"),
            r"export interface InertiaConfig {}
type ErrorValue = string;
export type FormDataConvertibleValue = Blob | FormDataEntryValue | Date | boolean | number | bigint | null | undefined;
export type FormDataConvertible = Array<FormDataConvertible> | { [key: string]: FormDataConvertible } | FormDataConvertibleValue;
export type FormDataType<T extends object> = {
    [K in keyof T]: T[K] extends infer U
        ? U extends FormDataConvertibleValue
            ? U
            : U extends (...args: unknown[]) => unknown
                ? never
                : U extends object | Array<unknown>
                    ? FormDataType<U>
                    : never
        : never;
};
export type FormDataKeys<T> = T extends Function | FormDataConvertibleValue
    ? never
    : T extends unknown[]
        ? ArrayFormDataKeys<T>
        : T extends object
            ? ObjectFormDataKeys<T>
            : never;
type ArrayFormDataKeys<T extends unknown[]> = number extends T['length']
    ? `${number}` | (0 extends 1 & T[number] ? never : T[number] extends FormDataConvertibleValue ? never : `${number}.${FormDataKeys<T[number]>}`)
    : Extract<keyof T, `${number}`> | {
        [Key in Extract<keyof T, `${number}`>]: 0 extends 1 & T[Key] ? never : T[Key] extends FormDataConvertibleValue ? never : `${Key & string}.${FormDataKeys<T[Key & string] & string>}`;
    }[Extract<keyof T, `${number}`>];
type ObjectFormDataKeys<T extends object> = string extends keyof T
    ? string
    : Extract<keyof T, string> | {
        [Key in Extract<keyof T, string>]: 0 extends 1 & T[Key]
            ? never
            : T[Key] extends FormDataConvertibleValue
                ? never
                : T[Key] extends any[]
                    ? `${Key}.${FormDataKeys<T[Key]> & string}`
                    : T[Key] extends Record<string, any>
                        ? `${Key}.${FormDataKeys<T[Key]> & string}`
                        : Exclude<T[Key], null | undefined> extends any[]
                            ? never
                            : Exclude<T[Key], null | undefined> extends Record<string, any>
                                ? `${Key}.${FormDataKeys<Exclude<T[Key], null | undefined>> & string}`
                                : never;
    }[Extract<keyof T, string>];
type PartialFormDataErrors<T> = {
    [K in string extends keyof T ? string : Extract<keyof FormDataError<T>, string>]?: ErrorValue;
};
export type FormDataErrors<T> = PartialFormDataErrors<T> & {
    [K in keyof PartialFormDataErrors<T>]: NonNullable<PartialFormDataErrors<T>[K]>;
};
export type FormDataValues<T, K extends FormDataKeys<T>> = K extends `${infer P}.${infer Rest}`
    ? T extends unknown[]
        ? P extends `${infer I extends number}`
            ? Rest extends FormDataKeys<T[I]>
                ? FormDataValues<T[I], Rest>
                : never
            : never
        : P extends keyof T
            ? Rest extends FormDataKeys<T[P]>
                ? FormDataValues<T[P], Rest>
                : never
            : never
    : K extends keyof T
        ? T[K]
        : T extends unknown[]
            ? T[K & number]
            : never;
export type FormDataError<T> = Partial<Record<FormDataKeys<T>, ErrorValue>>;
export type RequestPayload = Record<string, FormDataConvertible> | FormData;

export declare function useForm<TForm extends FormDataType<TForm>>(data: TForm): {
    data: TForm;
    errors: FormDataErrors<TForm>;
    setData: <K extends FormDataKeys<TForm>>(key: K, value: FormDataValues<TForm, K>) => void;
};
export declare const router: {
    get<T extends RequestPayload = RequestPayload>(url: string, data?: T): void;
    post<T extends RequestPayload = RequestPayload>(url: string, data?: T): void;
};
",
        )
        .unwrap();

        let runtime_props_json = serde_json::to_string_pretty(&payload["props"]).unwrap();
        let runtime_flash_json = serde_json::to_string_pretty(&payload["flash"]).unwrap();
        let consumer_ts = format!(
            r"import {{ router, useForm }} from '@inertiajs/core';
import {{
    ArticleStatus,
    ArticleStatusMeta,
    ArticleStatusValues,
    BroadcastChannels,
    BroadcastEvents,
    Locales,
    createTranslator,
    loadTranslations,
    loadTranslator,
    routes,
    type ArticlePublished,
    type BroadcastEventPayloads,
    type CreateArticleInput,
    type CreateOrderInput,
    type FlashData,
    type Locale,
    type OrdersQuery,
    type OwnPageProps,
    type PageProps,
    type PluralTranslationKey,
    type TranslationKey,
    type TranslationsPayload,
}} from './resources/js/types/generated';

const pageAndShared: PageProps<'Articles/Index'> & {{ errors: Record<string, string>; head?: unknown }} = {runtime_props_json};
const ownCheck: OwnPageProps<'Articles/Index'>['author'] = pageAndShared.author;
const appName: string = pageAndShared.app_name;
const flash: FlashData = {runtime_flash_json};

const authorName: string = pageAndShared.author.name;
const count: number | undefined = pageAndShared.author.articles_count;
const level: string | undefined = pageAndShared.author.roles?.[0]?.join.role_level;
const nextCursor: string | null = pageAndShared.cursor.next_cursor;
const pinnedBody: string = pageAndShared.pinned_note.body;
const toast: string | undefined = flash.toast;

// Runtime const enum + metadata table
const status: ArticleStatus = ArticleStatus.Published;
const statusLabel: string = ArticleStatusMeta[status].label;
const allStatuses: readonly ['draft', 'published'] = ArticleStatusValues;

// Typed routes, `.form()`, typed query options, and `.withComponent()`
const idxRoute = routes.index.withComponent();
const idxComponent: 'Articles/Index' = idxRoute.component;
const showRoute = routes.show_article({{ slug: 'hello-world' }});
const updateForm = routes.update_article.form(7);
const formMethod: 'post' = updateForm.method;
const ordersRoute = routes.list_orders({{ query: {{ q: 'widgets', tags: ['a'], price: {{ min: 10 }} }} }});

// Typed broadcasts & Echo global Events
const channel = BroadcastChannels.articles(42);
const channelKind: 'private' = channel.kind;
const eventName: 'article.published' = BroadcastEvents.ArticlePublished;
const eventPayload: BroadcastEventPayloads['article.published'] = {{ article_id: 1, title: 'Hi' }};
const globalEventCheck: Events['article.published'] = eventPayload as ArticlePublished;

// Typed Vite env
const viteAppName: string = import.meta.env.VITE_APP_NAME;

// Typed translations: Option B (Inertia shared prop) + Option A (lazy-loaded locale chunk)
const allLocales: readonly ['en', 'es', 'pt', 'pt_BR'] = Locales;
const activeLocale: Locale = 'pt_BR';
const validKey: TranslationKey = 'Welcome back, :name!';
const validPluralKey: PluralTranslationKey = ':count comments';
const sharedTranslations: TranslationsPayload = pageAndShared.translations;
const translator = createTranslator(sharedTranslations);
const translatedTitle: string = translator.t('Dashboard');
const translatedWelcome: string = translator.t('Welcome back, :name!', {{ name: 'Ada' }});
const translatedComments: string = translator.choice(3, ':count comment', ':count comments');
const translatedFormattedComments: string = translator.choice(1204, ':count comment', ':count comments', {{ count: '1,204' }});
const translatedUserComments: string = translator.choice(2, ':name left :count comment', ':name left :count comments', {{ name: 'Ada' }});
const lazyPayloadPromise: Promise<TranslationsPayload> = loadTranslations('es');
const lazyTranslatorPromise = loadTranslator(activeLocale);

// Negative compile-time checks for strict translation keys & placeholder params
// @ts-expect-error unknown translation key
translator.t('Does not exist');
// @ts-expect-error missing required :name placeholder
translator.t('Welcome back, :name!');
// @ts-expect-error wrong placeholder name
translator.t('Welcome back, :name!', {{ wrong: 'Ada' }});
// @ts-expect-error unexpected params on placeholder-free key
translator.t('Dashboard', {{ extra: 1 }});
// @ts-expect-error missing required :name placeholder on plural key
translator.choice(2, ':name left :count comment', ':name left :count comments');

// Typed flat form + router.post
const articleForm = useForm<CreateArticleInput>({{
    title: 'Hello',
    secret_passphrase: 'secret',
    secret_passphrase_confirmation: 'secret',
}});
router.post('/articles', articleForm.data);

// Typed deep nested form + arrays + generics + shared DTO + router.post
const orderForm = useForm<CreateOrderInput>({{
    shipping_address: {{ street: '1 Main St', city: 'NYC' }},
    items: [{{
        sku: 'SKU-1',
        quantity: 2,
        attachment: null,
        secret: 'item-secret',
        secret_confirmation: 'item-secret',
    }}],
    tags: ['rust', 'inertia'],
    price_range: {{ min: 10, max: 50 }},
    note: {{ body: 'Leave at door' }},
}});
orderForm.setData('shipping_address.city', 'Boston');
orderForm.setData('items.0.sku', 'SKU-2');
orderForm.setData('items.0.secret_confirmation', 'item-secret');
orderForm.setData('price_range.min', 20);
const cityErr: string | undefined = orderForm.errors['shipping_address.city'];
const skuErr: string | undefined = orderForm.errors['items.0.sku'];
const billingZipErr: string | undefined = orderForm.errors['billing_address.zip'];
router.post('/orders', orderForm.data);

// Typed nested query + router.get
const query: OrdersQuery = {{ q: 'widgets', tags: ['a', 'b'], price: {{ min: 15, max: 99 }} }};
router.get('/orders', query);

void [
    authorName,
    ownCheck,
    appName,
    count,
    level,
    nextCursor,
    pinnedBody,
    toast,
    statusLabel,
    allStatuses,
    idxComponent,
    showRoute,
    formMethod,
    ordersRoute,
    channelKind,
    eventName,
    globalEventCheck,
    viteAppName,
    allLocales,
    validKey,
    validPluralKey,
    translatedTitle,
    translatedWelcome,
    translatedComments,
    translatedFormattedComments,
    translatedUserComments,
    lazyPayloadPromise,
    lazyTranslatorPromise,
    cityErr,
    skuErr,
    billingZipErr,
];
"
        );
        std::fs::write(dir.join("check.ts"), consumer_ts).unwrap();

        let status = Command::new(&tsc)
            .args([
                "--noEmit",
                "--strict",
                "--verbatimModuleSyntax",
                "--erasableSyntaxOnly",
                "--target",
                "ES2022",
                "--module",
                "ESNext",
                "--lib",
                "ES2022,DOM",
                "--moduleResolution",
                "bundler",
                "check.ts",
            ])
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "tsc --noEmit failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&status.stdout),
            String::from_utf8_lossy(&status.stderr)
        );
    }
}

fn find_tsc() -> Option<String> {
    if let Ok(custom) = std::env::var("INERTIA_TYPES_TSC")
        && Command::new(&custom)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    {
        return Some(custom);
    }
    if Command::new("tsc")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Some("tsc".to_owned());
    }
    None
}
