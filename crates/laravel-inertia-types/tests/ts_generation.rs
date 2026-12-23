#![allow(
    missing_docs,
    dead_code,
    missing_debug_implementations,
    clippy::large_enum_variant
)]

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::num::{NonZeroI64, NonZeroU32};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use laravel::db::{Json, Vector};
use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::model::{
    BelongsTo, BelongsToMany, HasMany, HasManyThrough, HasOne, HasOneThrough, MorphKey, MorphMany,
    MorphOne, MorphTo, MorphToMany, MorphType, MorphedByMany, join_row, model, morph,
};
use laravel::numeric::Decimal;
use laravel::pagination::{CursorPaginator, Paginator, SimplePaginator};
use laravel::str::{Ulid, Uuid};
use laravel::time::{SignedDuration, Span, Timestamp, ZonedDateTime, civil};
use laravel::validation::Sometimes;
use laravel::view::Html;
use laravel_inertia_types::{
    Always, Deferred, EmitError, InertiaFlash, InertiaInput, InertiaPage, InertiaProps,
    InertiaShared, InertiaTypesConfig, LargeInt, Lazy, Live, Merge, OmitIfNone, Once, Optional,
    Scroll, TsContext, TsType, TypeScriptGenerator,
};
use serde::Serialize;

// --- Models, JoinRow, Morph ---

#[model]
#[derive(TsType)]
pub struct User {
    pub id: i64,
    pub name: String,
    #[serde(skip)]
    pub password_hash: String,
    #[has_one]
    pub profile: HasOne<Option<Profile>>,
    #[has_many]
    pub posts: HasMany<Post>,
    #[belongs_to_many]
    pub roles: BelongsToMany<Role, Membership>,
    #[belongs_to_many]
    pub plain_tags: BelongsToMany<Tag>,
}

#[model]
#[derive(TsType)]
pub struct Profile {
    pub id: i64,
    pub user_id: i64,
    pub bio: Option<String>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[join_row(table = "role_user")]
#[derive(TsType)]
pub struct Membership {
    pub level: String,
    pub expires_at: Option<Timestamp>,
}

#[model]
#[derive(TsType)]
pub struct Role {
    pub id: i64,
    pub name: String,
}

#[model]
#[derive(TsType)]
pub struct Tag {
    pub id: i64,
    pub label: String,
    #[morphed_by_many(Tagging::taggable)]
    pub posts: MorphedByMany<Post>,
}

#[morph]
#[derive(TsType)]
pub enum Taggable {
    Post(Post),
    Video(Video),
}

#[join_row(table = "taggables")]
#[derive(TsType)]
pub struct Tagging {
    pub taggable: MorphKey<Taggable>,
    pub weight: i32,
}

#[model]
#[derive(TsType)]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub metadata: Json<PostMeta>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[morph_many(Comment::commentable)]
    pub comments: MorphMany<Comment>,
    #[morph_one(Image::imageable)]
    pub cover: MorphOne<Option<Image>>,
    #[morph_to_many(Tagging::taggable)]
    pub tags: MorphToMany<Tag, Tagging>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, TsType)]
pub struct PostMeta {
    pub reading_minutes: u32,
    pub featured: bool,
}

#[model]
#[derive(TsType)]
pub struct Video {
    pub id: i64,
    pub url: String,
}

#[morph]
#[derive(TsType)]
pub enum Commentable {
    Post(Post),
    Video(Video),
}

#[model]
#[derive(TsType)]
pub struct Comment {
    pub id: i64,
    pub body: String,
    pub commentable_type: MorphType<Commentable>,
    pub commentable_id: i64,
    #[morph_to]
    pub commentable: MorphTo<Commentable>,
}

#[morph]
#[derive(TsType)]
pub enum Imageable {
    Post(Post),
}

#[model]
#[derive(TsType)]
pub struct Image {
    pub id: i64,
    pub path: String,
    pub imageable_type: Option<MorphType<Imageable>>,
    pub imageable_id: Option<i64>,
    #[morph_to]
    pub imageable: MorphTo<Option<Imageable>>,
}

// Self-referential recursive model & camelCase rename_all model
#[model]
#[serde(rename_all = "camelCase")]
#[derive(TsType)]
pub struct Category {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub display_name: String,
    #[belongs_to(foreign_key = "parent_id")]
    pub parent_category: BelongsTo<Option<Category>>,
    #[has_many(foreign_key = "parent_id")]
    pub child_categories: HasMany<Category>,
}

// Through relations
#[model]
#[derive(TsType)]
pub struct Project {
    pub id: i64,
    #[has_many]
    pub environments: HasMany<Environment>,
    #[has_one]
    pub primary_env: HasOne<Option<Environment>>,
    #[has_many_through(Project::environments, Environment::deployments)]
    pub deployments: HasManyThrough<Deployment>,
    #[has_one_through(Project::primary_env, Environment::deployments, latest_of_many)]
    pub latest_deployment: HasOneThrough<Option<Deployment>>,
}

#[model]
#[derive(TsType)]
pub struct Environment {
    pub id: i64,
    pub project_id: i64,
    #[has_many]
    pub deployments: HasMany<Deployment>,
}

#[model]
#[derive(TsType)]
pub struct Deployment {
    pub id: i64,
    pub environment_id: i64,
    pub commit_hash: String,
}

// --- Enums ---

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, laravel::Enum, TsType)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    PendingReview,
    InProgress,
    #[serde(rename = "done")]
    Completed,
}

#[derive(TsType)]
pub enum ExternalEvent {
    Ping,
    Text(String),
    Coords(f64, f64),
    Detailed { id: i32, reason: String },
}

#[derive(TsType)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InternalEvent {
    Connected,
    Meta(PostMeta),
    Error { code: u16, message: String },
}

#[derive(TsType)]
#[serde(tag = "type", content = "payload")]
pub enum AdjacentEvent {
    Empty,
    Count(u32),
    Named { label: String },
}

#[derive(TsType)]
#[serde(untagged)]
pub enum UntaggedVal {
    Nothing,
    Number(f64),
    Text(String),
    Obj { flag: bool },
}

// --- Generics, Serde & Escape Hatches ---

#[derive(TsType)]
pub struct ApiEnvelope<T, M> {
    pub data: Vec<T>,
    pub meta: M,
}

#[derive(TsType)]
pub struct NewtypeEmail(pub String);

#[derive(TsType)]
pub struct TupleCoords(pub f64, pub f64);

#[derive(TsType)]
pub struct BaseFields {
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(TsType)]
#[serde(rename_all = "camelCase")]
pub struct EscapeHatchDto {
    #[serde(flatten)]
    pub base: BaseFields,
    #[serde(rename = "custom_key")]
    pub renamed_serde: String,
    #[ts(rename = "tsKey")]
    pub renamed_ts: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maybe_tag: Option<String>,
    #[ts(optional)]
    pub extra_opt: String,
    #[ts(type = "'light' | 'dark'")]
    pub theme: NonTsForeignType,
    #[ts(skip)]
    pub hidden_in_ts: NonTsForeignType,
    #[serde(skip)]
    pub skipped_in_serde: NonTsForeignType,
}

#[allow(dead_code)]
pub struct NonTsForeignType;

// --- Std & Laravel scalar showcase ---

#[derive(TsType)]
pub struct AllBuiltins {
    pub flag: bool,
    pub small: i32,
    pub big_i64: i64,
    pub big_u64: u64,
    pub big_i128: i128,
    pub big_u128: u128,
    pub float_f64: f64,
    pub owned: String,
    pub cow: Cow<'static, str>,
    pub boxed: Box<String>,
    pub arced: Arc<i32>,
    pub rced: Rc<bool>,
    pub fixed: [u8; 4],
    pub tuple: (String, i32, bool),
    pub hmap: HashMap<String, i32>,
    pub bmap: BTreeMap<String, bool>,
    pub imap: IndexMap<String, f32>,
    pub hset: HashSet<String>,
    pub bset: BTreeSet<u32>,
    pub iset: IndexSet<String>,
    pub deque: VecDeque<i32>,
    pub nz_small: NonZeroU32,
    pub nz_big: NonZeroI64,
    pub path: PathBuf,
    pub html: Html,
    pub embedding: Vector,
    pub raw_json: serde_json::Value,
    pub ts: Timestamp,
    pub zoned: ZonedDateTime,
    pub dt: civil::DateTime,
    pub date: civil::Date,
    pub time: civil::Time,
    pub span: Span,
    pub duration: SignedDuration,
    pub price: Decimal,
    pub uuid: Uuid,
    pub ulid: Ulid,
}

// --- Nested InertiaProps + All TypedProp wrappers ---

#[derive(InertiaProps)]
pub struct NestedFilters {
    pub search: Option<String>,
    #[inertia(omit_if_none)]
    pub tag: Option<String>,
}

#[derive(InertiaProps)]
pub struct AllWrappersProps {
    pub plain: String,
    pub lazy_val: Lazy<i32>,
    pub always_val: Always<bool>,
    pub once_val: Once<Vec<String>>,
    pub merge_val: Merge<Vec<Tag>>,
    pub scroll_val: Scroll<Paginator<Post>>,
    pub live_val: Live<OrderStatus>,
    pub deferred_val: Deferred<Vec<Comment>>,
    pub optional_val: Optional<PostMeta>,
    pub omit_val: OmitIfNone<String>,
    #[inertia(omit_if_none)]
    pub attr_omit: Option<Decimal>,
    pub nested: NestedFilters,
}

#[test]
fn emits_models_relations_cycles_and_camel_case_aggregates() {
    let mut generator = TypeScriptGenerator::default();
    generator
        .add_type::<User>()
        .add_type::<Category>()
        .add_type::<Project>()
        .add_type::<Comment>()
        .add_type::<Image>();
    let ts = generator.emit().expect("emit succeeds");

    // User: __connection & password_hash skipped, relations + _count + _exists emitted
    assert!(ts.contains("export interface User {\n"));
    assert!(!ts.contains("__connection"));
    assert!(!ts.contains("password_hash"));
    assert!(ts.contains("    profile?: Profile | null;\n"));
    assert!(ts.contains("    profile_count?: number;\n"));
    assert!(ts.contains("    profile_exists?: boolean;\n"));
    assert!(ts.contains("    posts?: Array<Post>;\n"));
    assert!(ts.contains("    posts_count?: number;\n"));
    assert!(ts.contains("    posts_exists?: boolean;\n"));
    assert!(ts.contains("    roles?: Array<Role & { join: Membership }>;\n"));
    assert!(ts.contains("    plain_tags?: Array<Tag>;\n"));

    // Post: Json<PostMeta> unwraps to PostMeta, MorphToMany with JoinRow
    assert!(ts.contains("    metadata: PostMeta;\n"));
    assert!(ts.contains("    cover?: Image | null;\n"));
    assert!(ts.contains("    tags?: Array<Tag & { join: Tagging }>;\n"));

    // Tagging: MorphKey<Taggable>
    assert!(ts.contains("export interface Tagging {\n    taggable: { type: string; id: number };\n    weight: number;\n}"));

    // Morph enums emit untagged unions
    assert!(ts.contains("export type Commentable = Post | Video;"));
    assert!(ts.contains("export type Imageable = Post;"));

    // MorphTo emits NO _count or _exists
    assert!(ts.contains("    commentable_type: string;\n"));
    assert!(ts.contains("    commentable?: Commentable;\n"));
    assert!(!ts.contains("commentable_count"));
    assert!(!ts.contains("commentable_exists"));

    // MorphTo<Option<Imageable>>
    assert!(ts.contains("    imageable?: Imageable | null;\n"));

    // Self-referential Category with #[serde(rename_all = "camelCase")]
    assert!(ts.contains("export interface Category {\n"));
    assert!(ts.contains("    displayName: string;\n"));
    assert!(ts.contains("    parentCategory?: Category | null;\n"));
    assert!(ts.contains("    parentCategoryCount?: number;\n"));
    assert!(ts.contains("    parentCategoryExists?: boolean;\n"));
    assert!(ts.contains("    childCategories?: Array<Category>;\n"));
    assert!(ts.contains("    childCategoriesCount?: number;\n"));
    assert!(ts.contains("    childCategoriesExists?: boolean;\n"));

    // Through relations on Project
    assert!(ts.contains("    deployments?: Array<Deployment>;\n"));
    assert!(ts.contains("    deployments_count?: number;\n"));
    assert!(ts.contains("    latest_deployment?: Deployment | null;\n"));
    assert!(ts.contains("    latest_deployment_count?: number;\n"));
}

#[test]
fn emits_all_enum_representations() {
    let mut generator = TypeScriptGenerator::default();
    generator
        .add_type::<OrderStatus>()
        .add_type::<ExternalEvent>()
        .add_type::<InternalEvent>()
        .add_type::<AdjacentEvent>()
        .add_type::<UntaggedVal>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("export type OrderStatus = 'pending_review' | 'in_progress' | 'done';"));
    assert!(ts.contains(
        "export type ExternalEvent = 'Ping' | { Text: string } | { Coords: [number, number] } | { Detailed: { id: number; reason: string } };"
    ));
    assert!(ts.contains(
        "export type InternalEvent = { kind: 'connected' } | ({ kind: 'meta' } & PostMeta) | { kind: 'error'; code: number; message: string };"
    ));
    assert!(ts.contains(
        "export type AdjacentEvent = { type: 'Empty' } | { type: 'Count'; payload: number } | { type: 'Named'; payload: { label: string } };"
    ));
    assert!(ts.contains("export type UntaggedVal = null | number | string | { flag: boolean };"));
}

#[test]
fn emits_generics_once_and_instantiates_references() {
    #[derive(TsType)]
    struct Holder {
        users: ApiEnvelope<Role, PostMeta>,
        tags: ApiEnvelope<Tag, String>,
    }

    let mut generator = TypeScriptGenerator::default();
    generator.add_type::<Holder>();
    let ts = generator.emit().unwrap();

    // Generic declaration emitted exactly once
    assert_eq!(ts.matches("export interface ApiEnvelope<T, M>").count(), 1);
    assert!(
        ts.contains("export interface ApiEnvelope<T, M> {\n    data: Array<T>;\n    meta: M;\n}")
    );
    assert!(ts.contains("    users: ApiEnvelope<Role, PostMeta>;"));
    assert!(ts.contains("    tags: ApiEnvelope<Tag, string>;"));
    // Transitive dependencies included
    assert!(ts.contains("export interface Role {"));
    assert!(ts.contains("export interface Tag {"));
    assert!(ts.contains("export interface PostMeta {"));
}

#[test]
fn emits_escape_hatches_flatten_newtype_and_tuple() {
    let mut generator = TypeScriptGenerator::default();
    generator
        .add_type::<EscapeHatchDto>()
        .add_type::<NewtypeEmail>()
        .add_type::<TupleCoords>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("export type NewtypeEmail = string;"));
    assert!(ts.contains("export type TupleCoords = [number, number];"));
    assert!(ts.contains(
        "export type EscapeHatchDto = BaseFields & { custom_key: string; tsKey: string; maybeTag?: string; extraOpt?: string; theme: 'light' | 'dark' };"
    ));
    assert!(!ts.contains("hidden_in_ts"));
    assert!(!ts.contains("skipped_in_serde"));
}

#[test]
fn respects_large_int_and_replacements() {
    let mut default_gen = TypeScriptGenerator::default();
    default_gen.add_type::<AllBuiltins>();
    let default_ts = default_gen.emit().unwrap();
    assert!(default_ts.contains("    big_i64: number;"));
    assert!(default_ts.contains("    big_u64: number;"));
    assert!(default_ts.contains("    big_i128: number;"));
    assert!(default_ts.contains("    big_u128: number;"));
    assert!(default_ts.contains("    ts: string;"));
    assert!(default_ts.contains("    zoned: string;"));
    assert!(default_ts.contains("    price: string;"));
    assert!(default_ts.contains("    uuid: string;"));
    assert!(default_ts.contains("    ulid: string;"));
    assert!(default_ts.contains("    iset: Array<string>;"));
    assert!(default_ts.contains("    deque: Array<number>;"));
    assert!(default_ts.contains("    nz_small: number;"));
    assert!(default_ts.contains("    nz_big: number;"));
    assert!(default_ts.contains("    path: string;"));
    assert!(default_ts.contains("    html: string;"));
    assert!(default_ts.contains("    embedding: Array<number>;"));
    assert!(default_ts.contains("    raw_json: unknown;"));

    let mut cfg = InertiaTypesConfig::new();
    cfg.large_int(LargeInt::BigInt)
        .replace("Timestamp", "IsoTimestamp")
        .replace("Decimal", "number")
        .replace("Uuid", "UUID");
    let mut custom_gen = TypeScriptGenerator::from_config(&cfg);
    custom_gen.add_type::<AllBuiltins>();
    let custom_ts = custom_gen.emit().unwrap();

    assert!(custom_ts.contains("    small: number;"));
    assert!(custom_ts.contains("    nz_small: number;"));
    assert!(custom_ts.contains("    nz_big: bigint;"));
    assert!(custom_ts.contains("    big_i64: bigint;"));
    assert!(custom_ts.contains("    big_u64: bigint;"));
    assert!(custom_ts.contains("    big_i128: bigint;"));
    assert!(custom_ts.contains("    big_u128: bigint;"));
    assert!(custom_ts.contains("    ts: IsoTimestamp;"));
    assert!(custom_ts.contains("    price: number;"));
    assert!(custom_ts.contains("    uuid: UUID;"));
}

#[test]
fn emits_only_referenced_paginators() {
    #[derive(TsType)]
    struct OnlySimple {
        items: SimplePaginator<Role>,
    }

    #[derive(TsType)]
    struct WithCursor {
        items: CursorPaginator<Role>,
    }

    let mut generator = TypeScriptGenerator::default();
    generator.add_type::<OnlySimple>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("export interface SimplePaginator<T>"));
    assert!(!ts.contains("export interface Paginator<T>"));
    assert!(!ts.contains("export interface PaginatorLink"));
    assert!(!ts.contains("export interface CursorPaginator<T>"));

    let mut gen2 = TypeScriptGenerator::default();
    gen2.add_type::<WithCursor>();
    let ts2 = gen2.emit().unwrap();
    assert!(ts2.contains("export interface CursorPaginator<T>"));
    assert!(!ts2.contains("export interface SimplePaginator<T>"));
}

#[test]
fn emits_all_inertia_prop_wrappers_with_exact_optionality() {
    let mut generator = TypeScriptGenerator::default();
    generator.add_type::<AllWrappersProps>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("    plain: string;\n"));
    assert!(ts.contains("    lazy_val: number;\n"));
    assert!(ts.contains("    always_val: boolean;\n"));
    assert!(ts.contains("    once_val: Array<string>;\n"));
    assert!(ts.contains("    merge_val: Array<Tag>;\n"));
    assert!(ts.contains("    scroll_val: Paginator<Post>;\n"));
    assert!(ts.contains("    live_val: OrderStatus;\n"));
    assert!(ts.contains("    deferred_val?: Array<Comment>;\n"));
    assert!(ts.contains("    optional_val?: PostMeta;\n"));
    assert!(ts.contains("    omit_val?: string;\n"));
    assert!(ts.contains("    attr_omit?: string;\n"));
    assert!(ts.contains("    nested: NestedFilters;\n"));
    assert!(ts.contains(
        "export interface NestedFilters {\n    search: string | null;\n    tag?: string;\n}"
    ));
}

#[test]
fn detects_duplicate_ts_type_names_and_page_components_and_shared_flash() {
    mod first {
        use laravel_inertia_types::TsType;
        #[derive(TsType)]
        pub struct Conflict {
            pub a: i32,
        }
    }
    mod second {
        use laravel_inertia_types::TsType;
        #[derive(TsType)]
        pub struct Conflict {
            pub b: String,
        }
    }

    let mut generator = TypeScriptGenerator::default();
    generator
        .add_type::<first::Conflict>()
        .add_type::<second::Conflict>();
    let err = generator.emit().unwrap_err();
    assert!(matches!(err, EmitError::DuplicateTypeName { ts_name, .. } if ts_name == "Conflict"));

    // Duplicate page component
    let mut gen_pages = TypeScriptGenerator::default();
    gen_pages.add_page_raw("Posts/Show", "a::Show", <Role as TsType>::ts_ref);
    gen_pages.add_page_raw("Posts/Show", "b::Show", <Tag as TsType>::ts_ref);
    let err = gen_pages.emit().unwrap_err();
    assert!(
        matches!(err, EmitError::DuplicatePageComponent { component, .. } if component == "Posts/Show")
    );

    // Duplicate shared props
    let mut gen_shared = TypeScriptGenerator::default();
    gen_shared.set_shared_raw("a::Shared", <Role as TsType>::ts_ref);
    gen_shared.set_shared_raw("b::Shared", <Tag as TsType>::ts_ref);
    let err = gen_shared.emit().unwrap_err();
    assert!(matches!(err, EmitError::DuplicateSharedProps { .. }));

    // Duplicate flash data
    let mut gen_flash = TypeScriptGenerator::default();
    gen_flash.set_flash_raw("a::Flash", <Role as TsType>::ts_ref);
    gen_flash.set_flash_raw("b::Flash", <Tag as TsType>::ts_ref);
    let err = gen_flash.emit().unwrap_err();
    assert!(matches!(err, EmitError::DuplicateFlashData { .. }));
}

#[test]
fn page_component_default_and_explicit_names_and_module_augmentation() {
    #[derive(InertiaPage)]
    #[page("Posts/Show")]
    #[allow(dead_code)]
    struct ShowPostProps {
        title: String,
    }

    #[derive(InertiaPage)]
    #[allow(dead_code)]
    struct DashboardProps {
        count: i32,
    }

    #[derive(InertiaPage)]
    #[allow(dead_code)]
    struct SettingsPage;

    #[derive(InertiaShared)]
    #[allow(dead_code)]
    struct SharedData {
        app_name: String,
    }

    #[derive(InertiaFlash)]
    #[allow(dead_code)]
    struct FlashPayload {
        toast: Option<String>,
        error: Option<String>,
    }

    assert_eq!(
        <ShowPostProps as laravel_inertia_types::InertiaPage>::COMPONENT,
        "Posts/Show"
    );
    assert_eq!(
        <DashboardProps as laravel_inertia_types::InertiaPage>::COMPONENT,
        "Dashboard"
    );
    assert_eq!(
        <SettingsPage as laravel_inertia_types::InertiaPage>::COMPONENT,
        "Settings"
    );

    let mut generator = TypeScriptGenerator::default();
    generator
        .add_page::<ShowPostProps>()
        .add_page::<DashboardProps>()
        .add_page::<SettingsPage>()
        .set_shared::<SharedData>()
        .set_flash::<FlashPayload>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("import '@inertiajs/core';"));
    assert!(ts.contains("export interface SettingsPage {}"));
    assert!(
        ts.contains("export interface FlashPayload {\n    toast?: string;\n    error?: string;\n}")
    );
    assert!(ts.contains(
        "export interface InertiaPages {\n    'Dashboard': DashboardProps;\n    'Posts/Show': ShowPostProps;\n    'Settings': SettingsPage;\n}"
    ));
    assert!(
        ts.contains("export type OwnPageProps<K extends keyof InertiaPages> = InertiaPages[K];")
    );
    assert!(ts.contains(
        "export type PageProps<K extends keyof InertiaPages> = SharedData & InertiaPages[K];"
    ));
    assert!(ts.contains(
        "declare module '@inertiajs/core' {\n    export interface InertiaConfig {\n        sharedPageProps: SharedData;\n        flashDataType: FlashPayload;\n    }\n}"
    ));

    // Verify TsContext::default smoke check
    let mut ctx = TsContext::default();
    assert_eq!(
        <MorphType<Commentable> as TsType>::ts_ref(&mut ctx),
        "string"
    );
}

#[test]
fn emits_inertia_input_forms_and_queries() {
    #[laravel::input]
    #[derive(InertiaInput)]
    #[validate(anyone)]
    struct RegisterForm {
        #[validate(required, email)]
        email: String,
        #[validate(required, min_length(8), confirmed)]
        password: Password,
        #[validate(max_length(255))]
        nickname: Sometimes<String>,
        bio: Sometimes<Option<String>>,
        avatar: Option<UploadedFile>,
        #[serde(default)]
        remember: bool,
        #[serde(skip_deserializing)]
        internal_only: String,
    }

    #[laravel::query]
    #[derive(InertiaInput)]
    struct SearchQuery {
        #[default]
        q: String,
        #[default = 1]
        page: u32,
        status: Option<OrderStatus>,
    }

    let mut generator = TypeScriptGenerator::default();
    generator
        .add_input::<RegisterForm>()
        .add_input::<SearchQuery>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("export type RegisterForm = {\n"));
    assert!(ts.contains("    email: string;\n"));
    assert!(ts.contains("    password: string;\n"));
    assert!(ts.contains("    password_confirmation: string;\n"));
    assert!(ts.contains("    nickname?: string;\n"));
    assert!(ts.contains("    bio?: string | null;\n"));
    assert!(ts.contains("    avatar: File | null;\n"));
    assert!(ts.contains("    remember?: boolean;\n"));
    assert!(!ts.contains("internal_only"));

    assert!(ts.contains("export type SearchQuery = {\n"));
    assert!(ts.contains("    q?: string;\n"));
    assert!(ts.contains("    page?: number;\n"));
    assert!(ts.contains("    status: OrderStatus | null;\n"));
    assert!(ts.contains("export type OrderStatus = 'pending_review' | 'in_progress' | 'done';"));
}

#[test]
fn emits_deep_nested_inputs_generics_and_shared_dtos_as_object_types() {
    #[derive(Serialize, TsType)]
    struct PageOnlyDto {
        label: String,
    }

    #[derive(Serialize, serde::Deserialize, laravel::validation::Validate, TsType)]
    struct DeepMeta {
        origin: String,
    }

    #[derive(Serialize, serde::Deserialize, laravel::validation::Validate, TsType)]
    struct SharedMeta {
        tag: String,
        deep: DeepMeta,
    }

    #[derive(InertiaProps)]
    struct PageUsingSharedMeta {
        page_only: PageOnlyDto,
        shared: SharedMeta,
    }

    #[derive(serde::Deserialize, InertiaInput)]
    struct RangeFilter<T> {
        #[serde(default)]
        min: Option<T>,
        #[serde(default)]
        max: Option<T>,
    }

    #[derive(serde::Deserialize, InertiaInput)]
    struct FlattenExtraInput {
        #[serde(default)]
        coupon: Option<String>,
    }

    #[laravel::input]
    #[derive(InertiaInput)]
    struct AddressInput {
        street: String,
        city: String,
        #[serde(default)]
        zip: String,
        apt: Sometimes<Option<String>>,
    }

    #[laravel::input]
    #[derive(InertiaInput)]
    struct LineItemInput {
        sku: String,
        quantity: u32,
        attachment: Option<UploadedFile>,
        #[validate(confirmed)]
        secret: Password,
    }

    #[laravel::input]
    #[derive(InertiaInput)]
    #[validate(anyone)]
    struct DeepOrderForm {
        shipping_address: AddressInput,
        billing_address: Sometimes<Option<AddressInput>>,
        items: Vec<LineItemInput>,
        tag_groups: Vec<Vec<String>>,
        by_code: HashMap<String, LineItemInput>,
        shared_meta: SharedMeta,
    }

    #[derive(serde::Deserialize, InertiaInput)]
    struct FlattenedOrderForm {
        title: String,
        price_range: RangeFilter<u32>,
        #[serde(flatten)]
        extra: FlattenExtraInput,
    }

    // Visit PageUsingSharedMeta FIRST so `SharedMeta` and `DeepMeta` are already in `visited`
    // before `DeepOrderForm` references them.
    let mut generator = TypeScriptGenerator::default();
    generator
        .add_type::<PageUsingSharedMeta>()
        .add_input::<DeepOrderForm>()
        .add_input::<FlattenedOrderForm>();
    let ts = generator.emit().unwrap();

    // Non-input types remain `export interface`
    assert!(ts.contains("export interface PageUsingSharedMeta {\n"));
    assert!(ts.contains("export interface PageOnlyDto {\n"));

    // Top-level inputs, nested inputs, generic inputs, flattened bases, and transitively
    // referenced DTOs (even when visited earlier by a page) are emitted as `export type = { ... };`
    assert!(ts.contains("export type DeepOrderForm = {\n"));
    assert!(ts.contains("export type AddressInput = {\n"));
    assert!(ts.contains("    zip?: string;\n"));
    assert!(ts.contains("    apt?: string | null;\n"));
    assert!(ts.contains("export type LineItemInput = {\n"));
    assert!(ts.contains("    attachment: File | null;\n"));
    assert!(ts.contains("    secret: string;\n"));
    assert!(ts.contains("    secret_confirmation: string;\n"));
    assert!(
        ts.contains("export type RangeFilter<T> = {\n    min?: T | null;\n    max?: T | null;\n};")
    );
    assert!(ts.contains("export type SharedMeta = {\n"));
    assert!(ts.contains("export type DeepMeta = {\n"));
    assert!(ts.contains("export type FlattenExtraInput = {\n    coupon?: string | null;\n};"));
    assert!(ts.contains(
        "export type FlattenedOrderForm = FlattenExtraInput & { title: string; price_range: RangeFilter<number> };"
    ));

    // Deep fields emit nested object, array, matrix, and map shapes
    assert!(ts.contains("    shipping_address: AddressInput;\n"));
    assert!(ts.contains("    billing_address?: AddressInput | null;\n"));
    assert!(ts.contains("    items: Array<LineItemInput>;\n"));
    assert!(ts.contains("    tag_groups: Array<Array<string>>;\n"));
    assert!(ts.contains("    by_code: Record<string, LineItemInput>;\n"));
    assert!(ts.contains("    shared_meta: SharedMeta;\n"));
}

#[test]
fn emits_all_errors_augmentation_and_page_props_without_shared() {
    #[derive(InertiaPage)]
    #[page("Simple/View")]
    struct SimpleViewProps {
        ok: bool,
    }

    let mut generator = TypeScriptGenerator::default();
    generator.all_errors(true).add_page::<SimpleViewProps>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains("import '@inertiajs/core';"));
    assert!(
        ts.contains("export type OwnPageProps<K extends keyof InertiaPages> = InertiaPages[K];")
    );
    assert!(ts.contains("export type PageProps<K extends keyof InertiaPages> = InertiaPages[K];"));
    assert!(ts.contains(
        "declare module '@inertiajs/core' {\n    export interface InertiaConfig {\n        errorValueType: string[];\n    }\n}"
    ));
}

#[test]
fn emits_jsdoc_and_source_see_annotations_and_supports_disabling() {
    /// A documented post summary.
    ///
    /// Handles `*/` safely.
    #[derive(TsType)]
    struct DocumentedItem {
        /// Unique identifier.
        id: i64,
        /// Multi-line
        /// description here.
        title: String,
    }

    let mut generator = TypeScriptGenerator::default();
    generator.add_type::<DocumentedItem>();
    let ts = generator.emit().unwrap();

    assert!(ts.contains(" * A documented post summary.\n"));
    assert!(ts.contains(" * Handles `*\\/` safely.\n"));
    assert!(ts.contains(" * @see "));
    assert!(ts.contains("ts_generation.rs:"));
    assert!(ts.contains("    /** Unique identifier. */\n    id: number;"));
    assert!(ts.contains(
        "    /**\n     * Multi-line\n     * description here.\n     */\n    title: string;"
    ));

    let mut no_doc = TypeScriptGenerator::default();
    no_doc.jsdoc(false).add_type::<DocumentedItem>();
    let plain = no_doc.emit().unwrap();
    assert!(!plain.contains("/**"));
    assert!(!plain.contains("@see"));
}

#[test]
fn supports_namespaces_in_single_file_and_multi_file_modes() {
    mod ns_fixture {
        pub mod orders {
            use laravel_inertia_types::TsType;

            #[derive(TsType)]
            #[ts(namespace = "Orders")]
            pub enum Status {
                Draft,
                Paid,
            }

            #[derive(TsType)]
            #[ts(namespace = "Orders")]
            pub struct Summary {
                pub id: i64,
                pub status: Status,
            }
        }

        pub mod billing {
            use super::orders;
            use crate::Role;
            use laravel_inertia_types::TsType;

            #[derive(TsType)]
            #[ts(namespace = "Billing")]
            pub enum Status {
                Open,
                Settled,
            }

            #[derive(TsType)]
            #[ts(namespace = "Admin.Billing")]
            pub struct Invoice {
                pub billing_status: Status,
                pub order_summary: orders::Summary,
                pub owner: Role,
            }
        }
    }

    // Single-file mode: inline `export namespace` blocks, no collision between Orders.Status & Billing.Status
    let mut single = TypeScriptGenerator::default();
    single.add_type::<ns_fixture::billing::Invoice>();
    let dts = single.emit().unwrap();

    assert!(dts.contains("export namespace Orders {\n"));
    assert!(dts.contains("    export type Status = 'Draft' | 'Paid';\n"));
    assert!(dts.contains("        status: Orders.Status;\n"));
    assert!(dts.contains("export namespace Billing {\n"));
    assert!(dts.contains("    export type Status = 'Open' | 'Settled';\n"));
    assert!(dts.contains("export namespace Admin {\n    export namespace Billing {\n"));
    assert!(dts.contains("            billing_status: Billing.Status;\n"));
    assert!(dts.contains("            order_summary: Orders.Summary;\n"));
    assert!(dts.contains("            owner: Role;\n"));

    // Multi-file mode: separate files under namespaces/ with exact cross-file `import type`s
    let mut multi = TypeScriptGenerator::default();
    multi
        .multi_file(true)
        .add_type::<ns_fixture::billing::Invoice>();
    let output = multi.emit_files().unwrap();

    let inertia = output.get("inertia.d.ts").expect("inertia.d.ts exists");
    let admin = output
        .get("namespaces/admin.d.ts")
        .expect("namespaces/admin.d.ts exists");
    let billing_file = output
        .get("namespaces/billing.d.ts")
        .expect("namespaces/billing.d.ts exists");
    let orders_file = output
        .get("namespaces/orders.d.ts")
        .expect("namespaces/orders.d.ts exists");
    let index = output.get("index.ts").expect("index.ts exists");

    assert!(inertia.contains("import type { Admin } from './namespaces/admin';"));
    assert!(inertia.contains("import type { Billing } from './namespaces/billing';"));
    assert!(inertia.contains("import type { Orders } from './namespaces/orders';"));
    assert!(inertia.contains("export type { Admin, Billing, Orders };"));
    assert!(inertia.contains("export interface Role {"));
    assert!(!inertia.contains("export namespace Orders {"));

    assert!(admin.contains("import type { Role } from '../inertia';"));
    assert!(admin.contains("import type { Billing } from './billing';"));
    assert!(admin.contains("import type { Orders } from './orders';"));
    assert!(admin.contains("export namespace Admin {\n    export namespace Billing {\n"));

    assert!(billing_file.contains("export namespace Billing {"));
    assert!(orders_file.contains("export namespace Orders {"));
    assert!(index.contains("export type * from './inertia';"));
}

#[test]
fn emits_const_enum_runtime_objects_metadata_and_vite_env_files() {
    /// Publication lifecycle of an article.
    #[derive(TsType)]
    #[serde(rename_all = "snake_case")]
    #[ts(const_enum, meta(label, is_public, priority))]
    enum PublishState {
        /// Hidden draft.
        Draft,
        /// Visible to readers.
        Published,
        #[serde(rename = "archived_v1")]
        Archived,
    }

    impl PublishState {
        fn label(&self) -> &'static str {
            match self {
                Self::Draft => "Draft",
                Self::Published => "Published",
                Self::Archived => "Archived",
            }
        }

        fn is_public(&self) -> bool {
            matches!(self, Self::Published)
        }

        fn priority(&self) -> u8 {
            match self {
                Self::Draft => 1,
                Self::Published => 2,
                Self::Archived => 0,
            }
        }
    }

    #[derive(TsType)]
    #[ts(namespace = "Billing", const_enum)]
    #[serde(rename_all = "kebab-case")]
    enum InvoiceState {
        PendingPayment,
        PaidInFull,
    }

    #[derive(TsType)]
    struct ArticleSummary {
        state: PublishState,
        invoice_state: InvoiceState,
    }

    let mut generator = TypeScriptGenerator::default();
    generator
        .add_type::<ArticleSummary>()
        .with_vite_env_keys(["VITE_APP_NAME", "VITE_REVERB_HOST"]);
    let output = generator.emit_files().unwrap();

    let inertia = output.get("inertia.d.ts").expect("inertia.d.ts");
    let enums = output.get("enums.ts").expect("enums.ts");
    let vite_env = output.get("vite-env.d.ts").expect("vite-env.d.ts");
    let index = output.get("index.ts").expect("index.ts");

    // Root const enum type is imported from `./enums` instead of duplicated in `inertia.d.ts`
    assert!(inertia.contains("import type { PublishState } from './enums';"));
    assert!(!inertia.contains("export type PublishState ="));
    assert!(inertia.contains("    state: PublishState;\n"));
    assert!(inertia.contains("    invoice_state: Billing.InvoiceState;\n"));

    // Runtime `as const` objects, types, values arrays, and metadata tables in `enums.ts`
    assert!(enums.contains(" * Publication lifecycle of an article.\n"));
    assert!(enums.contains("export const PublishState = {\n"));
    assert!(enums.contains("    /** Hidden draft. */\n    Draft: 'draft',\n"));
    assert!(enums.contains("    /** Visible to readers. */\n    Published: 'published',\n"));
    assert!(enums.contains("    Archived: 'archived_v1',\n"));
    assert!(
        enums.contains(
            "export type PublishState = (typeof PublishState)[keyof typeof PublishState];"
        )
    );
    assert!(enums.contains(
        "export const PublishStateValues = ['draft', 'published', 'archived_v1'] as const;"
    ));
    assert!(enums.contains("export const PublishStateMeta = {\n"));
    assert!(enums.contains("        is_public: false,\n"));
    assert!(enums.contains("        label: 'Draft',\n"));
    assert!(enums.contains("        priority: 1,\n"));
    assert!(enums.contains("        is_public: true,\n"));

    // Namespaced const enum uses erasable flat PascalCase runtime export (no runtime `namespace`)
    assert!(enums.contains("export const BillingInvoiceState = {\n"));
    assert!(enums.contains("    PendingPayment: 'pending-payment',\n"));
    assert!(enums.contains("    PaidInFull: 'paid-in-full',\n"));
    assert!(enums.contains(
        "export const BillingInvoiceStateValues = ['pending-payment', 'paid-in-full'] as const;"
    ));
    assert!(!enums.contains("export namespace Billing"));

    // Vite env augmentation
    assert!(vite_env.contains("/// <reference types=\"vite/client\" />"));
    assert!(vite_env.contains("    readonly VITE_APP_NAME: string;\n"));
    assert!(vite_env.contains("    readonly VITE_REVERB_HOST: string;\n"));

    // Barrel `index.ts` references vite-env and re-exports inertia + enums cleanly
    assert!(index.contains("/// <reference path=\"./vite-env.d.ts\" />"));
    assert!(index.contains("export type * from './inertia';"));
    assert!(index.contains("export * from './enums';"));
}

#[test]
fn emits_wayfinder_routes_with_typed_queries_pages_and_form_spoofing() {
    use laravel_inertia_types::RouteDescriptor;

    #[derive(InertiaPage)]
    #[page("Posts/Index")]
    struct PostsIndexProps {
        total: usize,
    }

    #[laravel::query]
    #[derive(InertiaInput)]
    struct PostsIndexQuery {
        #[default]
        q: String,
        #[default = 1]
        page: u32,
    }

    let mut generator = TypeScriptGenerator::default();
    generator
        .add_routes([
            RouteDescriptor {
                methods: vec!["get".into(), "head".into()],
                uri: "/posts".into(),
                domain: None,
                handler: "my_app::http::handlers::posts::index".into(),
                query_type: None,
                page_component: None,
            },
            RouteDescriptor {
                methods: vec!["get".into(), "head".into()],
                uri: "/posts/{post:slug}".into(),
                domain: None,
                handler: "my_app::http::handlers::posts::show".into(),
                query_type: None,
                page_component: None,
            },
            RouteDescriptor {
                methods: vec!["patch".into()],
                uri: "/posts/{post}".into(),
                domain: None,
                handler: "my_app::http::handlers::posts::update".into(),
                query_type: None,
                page_component: None,
            },
            RouteDescriptor {
                methods: vec!["delete".into()],
                uri: "/posts/{post}".into(),
                domain: None,
                handler: "my_app::http::handlers::posts::delete".into(),
                query_type: None,
                page_component: None,
            },
            RouteDescriptor {
                methods: vec!["get".into(), "head".into()],
                uri: "/teams/{team}/members/{member?}".into(),
                domain: Some("{tenant}.example.com".into()),
                handler: "my_app::http::handlers::admin::teams::members".into(),
                query_type: None,
                page_component: None,
            },
        ])
        .link_route_query::<PostsIndexQuery>("posts::index")
        .link_route_page::<PostsIndexProps>("posts::index");

    let output = generator.emit_files().unwrap();

    assert!(output.get("routes/wayfinder.ts").is_some());
    let posts_ts = output.get("routes/posts.ts").expect("routes/posts.ts");
    let admin_teams_ts = output
        .get("routes/admin/teams.ts")
        .expect("routes/admin/teams.ts");
    let admin_index = output
        .get("routes/admin/index.ts")
        .expect("routes/admin/index.ts");
    let routes_index = output.get("routes/index.ts").expect("routes/index.ts");
    let root_index = output.get("index.ts").expect("index.ts");

    // Strongly-typed query import & `.withComponent()` instant visit helper
    assert!(posts_ts.contains("import type { PostsIndexQuery } from '../inertia';"));
    assert!(posts_ts.contains("export const index = (options?: RouteQueryOptions<PostsIndexQuery>): RouteDefinition<'get'>"));
    assert!(posts_ts.contains("index.component = 'Posts/Index' as const;"));
    assert!(posts_ts.contains("index.withComponent = (options?: RouteQueryOptions<PostsIndexQuery>): RouteDefinitionWithComponent<'get'>"));

    // Model-bound route key `{post:slug}` supports scalar, `{ slug }`, tuple, or `{ post }`
    assert!(posts_ts.contains("{ slug: string | number }"));
    assert!(posts_ts.contains("show.definition = {\n    methods: ['get', 'head'],\n    url: '/posts/{post:slug}',\n} as const;"));

    // PATCH & DELETE `.form()` use POST with `_method` spoofing, and reserved `delete` uses safe binding
    assert!(posts_ts.contains("update.form = "));
    assert!(posts_ts.contains("_method: 'PATCH'"));
    assert!(posts_ts.contains("const delete_ = "));
    assert!(posts_ts.contains("_method: 'DELETE'"));
    assert!(posts_ts.contains("export { delete_ as delete };"));

    // Nested admin module + domain + optional param
    assert!(
        admin_teams_ts.contains("url: '//{tenant}.example.com/teams/{team}/members/{member?}'")
    );
    assert!(admin_teams_ts.contains("validateParameters(normalizedArgs, ['tenant', 'team'])"));
    assert!(admin_index.contains("export * as teams from './teams';"));
    assert!(routes_index.contains("export * as admin from './admin';"));
    assert!(routes_index.contains("export * as posts from './posts';"));
    assert!(root_index.contains("export * as routes from './routes';"));
}

#[test]
fn emits_broadcast_channels_events_and_echo_global_augmentation() {
    use laravel::event::Event;
    use laravel_inertia_types::{BroadcastChannelKind, InertiaBroadcast};

    /// Fired when an order ships to a customer.
    #[derive(Event, InertiaBroadcast)]
    #[event(broadcast(
        private = "orders.{order_id}",
        public = "shipping-feed",
        name = "order.shipped"
    ))]
    struct OrderShippedEvent {
        pub order_id: i64,
        pub tracking_number: String,
        internal_secret: String,
    }

    #[derive(InertiaBroadcast)]
    #[broadcast(presence = "rooms.{room_slug}")]
    struct UserJoinedRoom {
        room_slug: String,
        pub display_name: String,
    }

    let mut generator = TypeScriptGenerator::default();
    generator
        .add_broadcast::<OrderShippedEvent>()
        .add_broadcast::<UserJoinedRoom>()
        .add_broadcast_channel(BroadcastChannelKind::Private, "users.{user_id}");

    let output = generator.emit_files().unwrap();
    let inertia = output.get("inertia.d.ts").expect("inertia.d.ts");
    let broadcast = output.get("broadcast.ts").expect("broadcast.ts");
    let index = output.get("index.ts").expect("index.ts");

    // Only `pub` fields appear on the serialized payload types
    assert!(inertia.contains("export interface OrderShippedEvent {"));
    assert!(inertia.contains("    order_id: number;\n"));
    assert!(inertia.contains("    tracking_number: string;\n"));
    assert!(!inertia.contains("internal_secret"));
    assert!(inertia.contains("export interface UserJoinedRoom {\n    display_name: string;\n}"));

    // Channel parameter types resolved from struct fields (including private `room_slug: String`!)
    assert!(
        broadcast.contains("import type { OrderShippedEvent, UserJoinedRoom } from './inertia';")
    );
    assert!(
        broadcast
            .contains("orders: (order_id: number): BroadcastChannelDefinition<'private'> => ({")
    );
    assert!(broadcast.contains("name: `orders.${order_id}`,"));
    assert!(broadcast.contains("shippingFeed: (): BroadcastChannelDefinition<'public'> => ({"));
    assert!(broadcast.contains("name: 'shipping-feed',"));
    assert!(
        broadcast
            .contains("rooms: (room_slug: string): BroadcastChannelDefinition<'presence'> => ({")
    );
    assert!(broadcast.contains("name: `rooms.${room_slug}`,"));
    assert!(broadcast.contains(
        "users: (user_id: string | number): BroadcastChannelDefinition<'private'> => ({"
    ));

    // BroadcastEvents constants, payloads map, and global Echo `Events` augmentation
    assert!(broadcast.contains("OrderShippedEvent: 'order.shipped',"));
    assert!(broadcast.contains("UserJoinedRoom: 'UserJoinedRoom',"));
    assert!(broadcast.contains("'order.shipped': OrderShippedEvent;"));
    assert!(broadcast.contains("UserJoinedRoom: UserJoinedRoom;"));
    assert!(broadcast.contains("declare global {\n    interface Events {"));
    assert!(index.contains("export * from './broadcast';"));
}

#[test]
fn translations_payload_emits_standalone_or_imports_from_translations_module() {
    use laravel_inertia_types::{TranslationCatalog, TranslationsPayload};

    #[derive(InertiaShared)]
    #[allow(dead_code)]
    struct SharedWithTranslations {
        translations: TranslationsPayload,
    }

    #[derive(TsType)]
    #[ts(namespace = "I18n")]
    #[allow(dead_code)]
    struct WrappedI18n {
        payload: TranslationsPayload,
    }

    // 1. Without `.with_translations(...)`, `inertia.d.ts` declares `TranslationLine` and
    //    `TranslationsPayload` directly.
    let mut standalone_gen = TypeScriptGenerator::default();
    standalone_gen.set_shared::<SharedWithTranslations>();
    let standalone_out = standalone_gen.emit_files().unwrap();
    let standalone_dts = standalone_out.get("inertia.d.ts").unwrap();
    assert!(
        standalone_dts.contains("export type TranslationLine = string | Record<string, string>;")
    );
    assert!(standalone_dts.contains("export interface TranslationsPayload {"));
    assert!(standalone_out.get("translations.ts").is_none());

    // 2. With `.with_translations(...)` and `multi_file(true)`, `inertia.d.ts` and
    //    `namespaces/i18n.d.ts` import `TranslationsPayload` from `translations.ts` with no
    //    duplicate declarations in `index.ts`.
    let mut catalog = TranslationCatalog::new("en", "en");
    catalog
        .add_locale_json(
            "es",
            r#"{ "Dashboard": "Panel", "Hi :name": "Hola :name" }"#,
            "lang/es.json",
        )
        .unwrap();

    let mut full_gen = TypeScriptGenerator::default();
    full_gen
        .multi_file(true)
        .set_shared::<SharedWithTranslations>()
        .add_type::<WrappedI18n>()
        .with_translations(catalog);
    let full_out = full_gen.emit_files().unwrap();

    let inertia_dts = full_out.get("inertia.d.ts").unwrap();
    assert!(inertia_dts.contains("import type { TranslationsPayload } from './translations';"));
    assert!(!inertia_dts.contains("export interface TranslationsPayload"));
    assert!(!inertia_dts.contains("export type TranslationLine"));

    let ns_dts = full_out.get("namespaces/i18n.d.ts").unwrap();
    assert!(ns_dts.contains("import type { TranslationsPayload } from '../translations';"));

    let translations_ts = full_out.get("translations.ts").unwrap();
    assert!(translations_ts.contains("export const Locales = ['en', 'es'] as const;"));
    assert!(translations_ts.contains("Dashboard: never;"));
    assert!(translations_ts.contains("'Hi :name': { name: TranslationValue };"));
    assert!(translations_ts.contains("es: () => import('./translations/es'),"));

    let es_ts = full_out.get("translations/es.ts").unwrap();
    assert!(es_ts.contains("Dashboard: 'Panel',"));
    assert!(es_ts.contains("'Hi :name': 'Hola :name',"));

    let index_ts = full_out.get("index.ts").unwrap();
    assert!(index_ts.contains("export * from './translations';"));

    // 3. Empty catalog still generates valid fallback types (`TranslationKey = string`).
    let mut empty_gen = TypeScriptGenerator::default();
    empty_gen.with_translations(TranslationCatalog::new("en", "en"));
    let empty_out = empty_gen.emit_files().unwrap();
    let empty_ts = empty_out.get("translations.ts").unwrap();
    assert!(empty_ts.contains("export type TranslationKey = string;"));
    assert!(empty_ts.contains("export type PluralTranslationKey = string;"));
}
