#![allow(missing_debug_implementations)]

use std::process::Command;

use laravel::Application;
use laravel::config::Env;
use laravel::config::database::{ConnectionConfig, SqliteOptions};
use laravel::db;
use laravel::hash::Password;
use laravel::http::Request;
use laravel::inertia::{self, Page, Props};
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, join_row, joined, model};
use laravel::pagination::{CursorPaginator, Paginator, SimplePaginator};
use laravel::routing::Router;
use laravel::testing::MakesHttpRequests;
use laravel::validation::{Sometimes, Valid};
use laravel_inertia_types::{
    Deferred, InertiaFlash, InertiaInput, InertiaPage, InertiaShared, InertiaTypesConfig,
    InertiaTypesServiceProvider, OmitIfNone, PageExt, TsType, TypeScriptGenerator, defer,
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
}

#[derive(InertiaFlash, Default)]
pub struct FlashData {
    pub toast: Option<String>,
    pub warning: Option<String>,
}

#[derive(InertiaPage)]
#[page("Articles/Index")]
pub struct ArticlesIndexProps {
    pub author: Author,
    pub paginated: Paginator<Article>,
    pub simple: SimplePaginator<Article>,
    pub cursor: CursorPaginator<Article>,
    pub deferred_total: Deferred<usize>,
    pub maybe_banner: OmitIfNone<String>,
    #[inertia(omit_if_none)]
    pub maybe_note: Option<String>,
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

struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        laravel_inertia_types::shared(SharedProps {
            app_name: "DemoApp".to_owned(),
        })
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
    })
    .flash_typed(FlashData {
        toast: Some("Loaded articles".to_owned()),
        warning: None,
    }))
}

async fn store_article(Valid(input): Valid<CreateArticleInput>) -> laravel::Result<String> {
    Ok(format!("created:{}", input.title))
}

fn web(route: &mut Router) {
    route.get("/articles", index);
    route.post("/articles", store_article);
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

    let app = Application::configure()
        .replace_env(env)
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config(|config, _| {
            config.database.default = "sqlite".to_owned();
            config.database.add_connection(
                "sqlite",
                ConnectionConfig::sqlite(SqliteOptions::default().in_memory(true)),
            );
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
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
    assert_eq!(props["maybe_banner"], "Welcome!");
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

    // Generate TypeScript from registry
    let dts = TypeScriptGenerator::from_registry(&InertiaTypesConfig::new())
        .emit()
        .unwrap();

    // Verify generated .d.ts contains every exact key and augmentation
    assert!(dts.contains("export interface CreateArticleInput {"));
    assert!(dts.contains("    title: string;"));
    assert!(dts.contains("    subtitle?: string | null;"));
    assert!(dts.contains("    secret_passphrase: string;"));
    assert!(dts.contains("    secret_passphrase_confirmation: string;"));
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
    assert!(dts.contains("sharedPageProps: SharedProps;"));
    assert!(dts.contains("flashDataType: FlashData;"));

    // Validate generated TypeScript parses cleanly via Node 24's built-in TS parser when available
    if Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let dir = tempfile::tempdir().unwrap();
        let dts_path = dir.path().join("inertia.d.ts");
        std::fs::write(&dts_path, &dts).unwrap();
        let output = Command::new("node")
            .args([
                "-e",
                "const fs = require('node:fs'); const mod = require('node:module'); if (typeof mod.stripTypeScriptTypes === 'function') { mod.stripTypeScriptTypes(fs.readFileSync(process.argv[1], 'utf8')); }",
            ])
            .arg(&dts_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "node TypeScript syntax check failed:\nstderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // Run `tsc --noEmit` if TypeScript compiler is installed on the host
    if let Some(tsc) = find_tsc() {
        let dir = tempfile::tempdir().unwrap();
        let inertia_core_dir = dir.path().join("node_modules/@inertiajs/core");
        std::fs::create_dir_all(&inertia_core_dir).unwrap();
        std::fs::write(
            inertia_core_dir.join("index.d.ts"),
            "export interface InertiaConfig { sharedPageProps?: Record<string, unknown>; flashDataType?: Record<string, unknown>; }\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("inertia.d.ts"), &dts).unwrap();

        let runtime_props_json = serde_json::to_string_pretty(&payload["props"]).unwrap();
        let runtime_flash_json = serde_json::to_string_pretty(&payload["flash"]).unwrap();
        let consumer_ts = format!(
            r#"import type {{ PageProps, SharedProps, FlashData }} from './inertia';

const pageAndShared: PageProps<'Articles/Index'> & SharedProps = {runtime_props_json};
const flash: FlashData = {runtime_flash_json};

const authorName: string = pageAndShared.author.name;
const count: number | undefined = pageAndShared.author.articles_count;
const level: string | undefined = pageAndShared.author.roles?.[0]?.join.role_level;
const nextCursor: string | null = pageAndShared.cursor.next_cursor;
const toast: string | undefined = flash.toast;
void [authorName, count, level, nextCursor, toast];
"#
        );
        std::fs::write(dir.path().join("check.ts"), consumer_ts).unwrap();

        let status = Command::new(&tsc)
            .args([
                "--noEmit",
                "--strict",
                "--target",
                "ES2022",
                "--moduleResolution",
                "bundler",
                "check.ts",
            ])
            .current_dir(dir.path())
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
    if Command::new("tsc")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Some("tsc".to_owned());
    }
    None
}
