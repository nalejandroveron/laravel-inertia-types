//! `laravel-rust` 0.5 translation support (`lang/*.json`): Rust shared-prop payload loader and
//! TypeScript codegen (`translations.ts` + per-locale `translations/<locale>.ts` modules).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::InertiaTypesConfig;
use crate::emitter::{GENERATED_HEADER, GeneratedOutput};
use crate::ts_type::{
    TsContext, TsDeclKind, TsField, TsType, format_ts_property_name, format_ts_string_literal,
};

/// Default directory (relative to `app.base_path`) containing `laravel-rust` JSON translation
/// files such as `lang/es.json` and `lang/pt_BR.json`.
pub const DEFAULT_LANG_DIR: &str = "lang";

/// CLDR plural categories supported by `laravel-rust` 0.5, in canonical display order.
pub const PLURAL_CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// Names of types exported from `translations.ts` that should be imported rather than re-declared
/// in `inertia.d.ts` when `translations.ts` is emitted.
pub(crate) const TRANSLATION_EXPORTED_TYPES: [&str; 2] = ["TranslationLine", "TranslationsPayload"];

/// Errors returned when reading or validating `lang/*.json` translation files.
#[derive(Debug, thiserror::Error)]
pub enum TranslationError {
    /// Failed to read a translation directory or file.
    #[error("failed to read `{path}`: {source}")]
    Io {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A translation file did not contain a valid JSON object.
    #[error("`{path}` isn't a valid JSON translation object: {source}")]
    InvalidJson {
        /// Path of the malformed JSON file.
        path: PathBuf,
        /// Underlying `serde_json` error.
        #[source]
        source: serde_json::Error,
    },
    /// A translation entry violated `laravel-rust`'s translation schema.
    #[error("`{path}` translates `{key}` with {reason}")]
    InvalidEntry {
        /// Path of the invalid translation file.
        path: PathBuf,
        /// English translation key whose value was invalid.
        key: String,
        /// Description of the validation failure.
        reason: String,
    },
}

/// A single translation entry in a `lang/<locale>.json` file or [`TranslationsPayload`].
///
/// Serializes identically to `laravel-rust` 0.5's JSON format: either a plain string or a map of
/// CLDR plural categories (`zero`, `one`, `two`, `few`, `many`, `other`) and exact counts (`=0`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TranslationLine {
    /// A plain text translation (`"Welcome back, :name!"`).
    Text(String),
    /// A pluralized translation keyed by CLDR plural category or exact count (`"=0"`, `"one"`,
    /// `"other"`).
    Plural(BTreeMap<String, String>),
}

impl TsType for TranslationLine {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.register_builtin::<Self, _>("TranslationLine", &[], |_| TsDeclKind::TypeAlias {
            rhs: "string | Record<string, string>".to_owned(),
        })
    }
}

/// Serializable active-locale translation payload designed for Inertia shared props
/// (`#[derive(InertiaShared)]`) and accepted directly by the generated `createTranslator(...)`
/// helper in TypeScript.
///
/// ```no_run
/// use laravel::http::Request;
/// use laravel::inertia::{self, Props};
/// use laravel_inertia_types::{InertiaShared, TranslationsPayload};
///
/// #[derive(InertiaShared)]
/// pub struct SharedProps {
///     pub translations: TranslationsPayload,
/// }
///
/// struct HandleInertiaRequests;
///
/// impl inertia::Middleware for HandleInertiaRequests {
///     async fn share(&self, _request: &Request) -> laravel::Result<Props> {
///         laravel_inertia_types::shared(SharedProps {
///             translations: TranslationsPayload::current()?,
///         })
///     }
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationsPayload {
    /// Active locale for the request (from `laravel::lang::locale()` or explicit override).
    pub locale: String,
    /// Fallback locale (from `APP_FALLBACK_LOCALE`).
    pub fallback_locale: String,
    /// Resolved translation messages for `locale` (merged broadest-to-narrowest over
    /// `fallback_locale` and broader subtags, omitting empty untranslated entries).
    pub messages: BTreeMap<String, TranslationLine>,
}

impl TsType for TranslationsPayload {
    fn ts_ref(ctx: &mut TsContext) -> String {
        ctx.register_builtin::<Self, _>("TranslationsPayload", &[], |ctx| {
            let line_ty = TranslationLine::ts_ref(ctx);
            TsDeclKind::Interface {
                fields: vec![
                    TsField::required("locale", "string"),
                    TsField::required("fallback_locale", "string"),
                    TsField::required("messages", format!("Record<string, {line_ty}>")),
                ],
            }
        })
    }
}

/// Per-application cached [`TranslationCatalog`] stored inside `laravel::config::Config` when
/// [`InertiaTypesServiceProvider`](crate::InertiaTypesServiceProvider) is registered.
#[derive(Debug, Default)]
pub(crate) struct TranslationCatalogCache {
    catalog: OnceLock<Arc<TranslationCatalog>>,
}

impl TranslationsPayload {
    /// Load resolved translations for the current request/application locale
    /// (`laravel::lang::locale()`), using `app.base_path`, `InertiaTypesConfig::lang_dir`
    /// (default `"lang"`), `APP_LOCALE`, and `APP_FALLBACK_LOCALE`.
    ///
    /// When `APP_DEBUG` is `false` and
    /// [`InertiaTypesServiceProvider`](crate::InertiaTypesServiceProvider) is registered, the
    /// parsed `lang/*.json` catalog is cached per application instance; in debug mode files are
    /// reloaded from disk so edits take effect immediately.
    ///
    /// # Errors
    ///
    /// Fails if a `lang/*.json` file cannot be read or contains invalid translation entries.
    ///
    /// # Panics
    ///
    /// Panics if called outside a running `laravel` application context (matching
    /// `laravel::lang::locale()` and `laravel::config()`).
    #[track_caller]
    pub fn current() -> Result<Self, TranslationError> {
        let locale = laravel::lang::locale();
        Self::for_locale(locale)
    }

    /// Load resolved translations for an explicit `locale`, using the current `laravel`
    /// application's configured `lang` directory and fallback locale.
    ///
    /// # Errors
    ///
    /// Fails if a `lang/*.json` file cannot be read or contains invalid translation entries.
    ///
    /// # Panics
    ///
    /// Panics if called outside a running `laravel` application context.
    #[track_caller]
    pub fn for_locale(locale: impl Into<String>) -> Result<Self, TranslationError> {
        let locale = locale.into();
        let config = laravel::config();
        let lang_dir = config
            .get::<InertiaTypesConfig>()
            .map_or_else(|| PathBuf::from(DEFAULT_LANG_DIR), |c| c.lang_dir.clone());

        if !config.app.debug
            && let Some(cache) = config.get::<TranslationCatalogCache>()
        {
            if let Some(catalog) = cache.catalog.get() {
                return Ok(Self::from_catalog(
                    &locale,
                    &config.app.fallback_locale,
                    catalog,
                ));
            }
            let loaded = Arc::new(collect_translations(
                &config.app.base_path,
                &lang_dir,
                &config.app.locale,
                &config.app.fallback_locale,
            )?);
            let catalog = cache.catalog.get_or_init(|| Arc::clone(&loaded));
            return Ok(Self::from_catalog(
                &locale,
                &config.app.fallback_locale,
                catalog,
            ));
        }

        let catalog = collect_translations(
            &config.app.base_path,
            &lang_dir,
            &config.app.locale,
            &config.app.fallback_locale,
        )?;
        Ok(Self::from_catalog(
            &locale,
            &config.app.fallback_locale,
            &catalog,
        ))
    }

    /// Load resolved translations for `locale` directly from `lang_dir` on disk (useful in tests
    /// or outside a running `laravel` application).
    ///
    /// # Errors
    ///
    /// Fails if a `lang/*.json` file in `lang_dir` cannot be read or is invalid.
    pub fn from_dir(
        locale: impl Into<String>,
        fallback_locale: impl Into<String>,
        lang_dir: impl AsRef<Path>,
    ) -> Result<Self, TranslationError> {
        let locale = locale.into();
        let fallback_locale = fallback_locale.into();
        let catalog =
            collect_translations(Path::new(""), lang_dir.as_ref(), &locale, &fallback_locale)?;
        Ok(Self::from_catalog(&locale, &fallback_locale, &catalog))
    }

    /// Build a [`TranslationsPayload`] for `locale` from an already-loaded [`TranslationCatalog`].
    #[must_use]
    pub fn from_catalog(
        locale: impl Into<String>,
        fallback_locale: impl Into<String>,
        catalog: &TranslationCatalog,
    ) -> Self {
        let locale = locale.into();
        let fallback_locale = fallback_locale.into();
        let messages = catalog.resolve_messages(&locale, &fallback_locale);
        Self {
            locale,
            fallback_locale,
            messages,
        }
    }
}

/// Metadata collected for a single translation key across all `lang/*.json` files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslationKeyMeta {
    /// Canonical `:placeholder` parameter names extracted from the key and its translations.
    pub placeholders: BTreeSet<String>,
    /// Whether any locale defines this key as a CLDR plural object.
    pub is_plural: bool,
}

/// Parsed contents of a single `lang/<locale>.json` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleMessages {
    /// Locale code as spelled by its filename (e.g. `"es"`, `"pt_BR"`).
    pub name: String,
    /// Non-empty translations defined in this locale file.
    pub messages: BTreeMap<String, TranslationLine>,
}

/// Complete translation catalog discovered from `lang/*.json` plus `APP_LOCALE` and
/// `APP_FALLBACK_LOCALE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationCatalog {
    /// Default application locale (`APP_LOCALE`, e.g. `"en"`).
    pub default_locale: String,
    /// Fallback locale (`APP_FALLBACK_LOCALE`, e.g. `"en"`).
    pub fallback_locale: String,
    /// Available locales in deterministic order (deduplicated by normalized name).
    pub locales: Vec<String>,
    /// Parsed `lang/<locale>.json` files keyed by normalized locale name (e.g. `"pt_br"`).
    pub files: BTreeMap<String, LocaleMessages>,
    /// Union of all translation keys across all `lang/*.json` files (including untranslated
    /// placeholder entries written by `lang:publish`).
    pub keys: BTreeMap<String, TranslationKeyMeta>,
}

impl Default for TranslationCatalog {
    fn default() -> Self {
        Self::new("en", "en")
    }
}

impl TranslationCatalog {
    /// Create an empty catalog with the given default and fallback locales.
    #[must_use]
    pub fn new(default_locale: impl Into<String>, fallback_locale: impl Into<String>) -> Self {
        let default_locale = default_locale.into();
        let fallback_locale = fallback_locale.into();
        let mut locale_names = BTreeMap::new();
        locale_names.insert(normalize_locale(&default_locale), default_locale.clone());
        locale_names
            .entry(normalize_locale(&fallback_locale))
            .or_insert_with(|| fallback_locale.clone());
        let locales = locale_names.into_values().collect();
        Self {
            default_locale,
            fallback_locale,
            locales,
            files: BTreeMap::new(),
            keys: BTreeMap::new(),
        }
    }

    /// Add a parsed JSON locale document into this catalog (useful for tests or programmatic
    /// catalog construction).
    ///
    /// # Errors
    ///
    /// Fails if `json` is not a valid JSON object or contains an entry violating `laravel-rust`'s
    /// translation format.
    pub fn add_locale_json(
        &mut self,
        locale: impl Into<String>,
        json: &str,
        source_path: impl Into<PathBuf>,
    ) -> Result<&mut Self, TranslationError> {
        let locale = locale.into();
        let path = source_path.into();
        let entries: BTreeMap<String, Value> =
            serde_json::from_str(json).map_err(|source| TranslationError::InvalidJson {
                path: path.clone(),
                source,
            })?;

        let mut active_messages = BTreeMap::new();
        for (key, value) in entries {
            let (is_plural, active_line, value_placeholders) =
                parse_translation_entry(&path, &key, value)?;
            let meta = self.keys.entry(key.clone()).or_default();
            meta.is_plural |= is_plural;
            meta.placeholders.extend(extract_placeholders(&key));
            meta.placeholders.extend(value_placeholders);

            if let Some(line) = active_line {
                active_messages.insert(key, line);
            }
        }

        let norm = normalize_locale(&locale);
        let entry = self.files.entry(norm).or_insert_with(|| LocaleMessages {
            name: locale.clone(),
            messages: BTreeMap::new(),
        });
        entry.name = locale;
        entry.messages.extend(active_messages);
        self.rebuild_locales();

        Ok(self)
    }

    /// Resolve the merged message map for `locale` over `fallback_locale`, following
    /// `laravel-rust` 0.5's resolution chain (fallback broadest → narrowest, then `locale`
    /// broadest → narrowest).
    #[must_use]
    pub fn resolve_messages(
        &self,
        locale: &str,
        fallback_locale: &str,
    ) -> BTreeMap<String, TranslationLine> {
        let mut merged = BTreeMap::new();

        for candidate in broadest_to_narrowest(fallback_locale)
            .into_iter()
            .chain(broadest_to_narrowest(locale))
        {
            if let Some(file) = self.files.get(&normalize_locale(&candidate)) {
                for (key, line) in &file.messages {
                    merged.insert(key.clone(), line.clone());
                }
            }
        }

        merged
    }

    fn rebuild_locales(&mut self) {
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        map.insert(
            normalize_locale(&self.default_locale),
            self.default_locale.clone(),
        );
        map.entry(normalize_locale(&self.fallback_locale))
            .or_insert_with(|| self.fallback_locale.clone());
        for (norm, file) in &self.files {
            // File spelling (e.g. `pt_BR`) wins over normalized spelling.
            map.insert(norm.clone(), file.name.clone());
        }
        self.locales = map.into_values().collect();
    }
}

/// Scan `<base_path>/<lang_dir>/*.json` and build a [`TranslationCatalog`].
///
/// A missing `lang` directory is treated as an empty catalog (containing only `default_locale` and
/// `fallback_locale`) so apps can enable `.translations(true)` before publishing their first
/// language file.
///
/// # Errors
///
/// Fails if the directory exists but cannot be read, or if any `<locale>.json` file is malformed
/// or violates `laravel-rust` 0.5's translation schema.
pub fn collect_translations(
    base_path: &Path,
    lang_dir: &Path,
    default_locale: &str,
    fallback_locale: &str,
) -> Result<TranslationCatalog, TranslationError> {
    let mut catalog = TranslationCatalog::new(default_locale, fallback_locale);
    let dir = resolve_lang_dir(base_path, lang_dir);

    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(catalog);
        }
        Err(source) => {
            return Err(TranslationError::Io { path: dir, source });
        }
    };

    let mut json_files: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| TranslationError::Io {
            path: dir.clone(),
            source,
        })?;
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        if let Some(locale) = locale_of_filename(name_str) {
            json_files.push((locale.to_owned(), entry.path()));
        }
    }

    // Sort deterministically by normalized locale name then raw filename.
    json_files
        .sort_by(|(a, _), (b, _)| normalize_locale(a).cmp(&normalize_locale(b)).then(a.cmp(b)));

    for (locale, path) in json_files {
        let raw = fs::read_to_string(&path).map_err(|source| TranslationError::Io {
            path: path.clone(),
            source,
        })?;
        catalog.add_locale_json(locale, &raw, path)?;
    }

    Ok(catalog)
}

/// Normalize a locale tag for comparison, matching `laravel::lang::normalize`
/// (`pt-BR` -> `pt_br`).
#[must_use]
pub fn normalize_locale(locale: &str) -> String {
    locale.replace('-', "_").to_ascii_lowercase()
}

/// Extract canonical `:placeholder` parameter names from a translation template.
///
/// Matches `laravel-rust` 0.5's `:name`, `:Name`, and `:NAME` placeholder rules:
/// - Ignores colons immediately preceded by an ASCII alphanumeric character (such as `10:30` or
///   `https://example.com`) and colons not followed by an ASCII letter.
/// - Canonicalizes Title-case (`:Name`) and ALL-CAPS (`:NAME`) placeholders to lowercase (`name`),
///   preserving mixed camelCase (`:firstName`) or snake_case (`:user_name`).
#[must_use]
pub fn extract_placeholders(template: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = template.as_bytes();
    let mut idx = 0;

    while idx < bytes.len() {
        if bytes[idx] == b':' {
            let preceded_by_alnum = idx > 0 && bytes[idx - 1].is_ascii_alphanumeric();
            let start = idx + 1;
            if !preceded_by_alnum && start < bytes.len() && bytes[start].is_ascii_alphabetic() {
                let mut end = start + 1;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                let raw = &template[start..end];
                out.insert(canonicalize_placeholder(raw));
                idx = end;
                continue;
            }
        }
        idx += 1;
    }

    out
}

fn canonicalize_placeholder(raw: &str) -> String {
    let has_letter = raw.bytes().any(|b| b.is_ascii_alphabetic());
    if !has_letter {
        return raw.to_owned();
    }
    let all_upper = raw
        .bytes()
        .filter(u8::is_ascii_alphabetic)
        .all(|b| b.is_ascii_uppercase());
    if all_upper {
        return raw.to_ascii_lowercase();
    }
    let mut chars = raw.chars();
    let is_title = chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars
            .filter(char::is_ascii_alphabetic)
            .all(|c| c.is_ascii_lowercase());
    if is_title {
        return raw.to_ascii_lowercase();
    }
    raw.to_owned()
}

fn locale_of_filename(file: &str) -> Option<&str> {
    file.strip_suffix(".json")
        .filter(|locale| !locale.is_empty() && !file.starts_with('.') && !file.contains('/'))
}

fn resolve_lang_dir(base_path: &Path, lang_dir: &Path) -> PathBuf {
    if lang_dir.is_absolute() || base_path == Path::new(".") || base_path.as_os_str().is_empty() {
        lang_dir.to_path_buf()
    } else {
        base_path.join(lang_dir)
    }
}

/// Return `[broader..., locale]` from broadest to narrowest (e.g. `"zh_Hant_TW"` ->
/// `["zh", "zh_Hant", "zh_Hant_TW"]`).
fn broadest_to_narrowest(locale: &str) -> Vec<String> {
    let mut chain: Vec<String> = std::iter::successors(Some(locale), |current| {
        current.rfind(['_', '-']).map(|end| &current[..end])
    })
    .filter(|part| !part.is_empty())
    .map(str::to_owned)
    .collect();
    chain.reverse();
    chain
}

fn parse_translation_entry(
    path: &Path,
    key: &str,
    value: Value,
) -> Result<(bool, Option<TranslationLine>, BTreeSet<String>), TranslationError> {
    match value {
        Value::String(text) => {
            if text.is_empty() {
                Ok((false, None, BTreeSet::new()))
            } else {
                let placeholders = extract_placeholders(&text);
                Ok((false, Some(TranslationLine::Text(text)), placeholders))
            }
        }
        Value::Object(entries) => {
            let mut forms = BTreeMap::new();
            let mut placeholders = BTreeSet::new();
            let mut has_other = false;

            for (form, form_val) in entries {
                if !is_valid_plural_form(&form) {
                    return Err(TranslationError::InvalidEntry {
                        path: path.to_path_buf(),
                        key: key.to_owned(),
                        reason: format!(
                            "the unknown plural form `{form}`: use `zero`, `one`, `two`, `few`, `many`, `other`, or a number such as `=0`"
                        ),
                    });
                }
                let Value::String(text) = form_val else {
                    return Err(TranslationError::InvalidEntry {
                        path: path.to_path_buf(),
                        key: key.to_owned(),
                        reason: format!("a plural form `{form}` that isn't a string"),
                    });
                };
                if form == "other" {
                    has_other = true;
                }
                if !text.is_empty() {
                    placeholders.extend(extract_placeholders(&text));
                    forms.insert(form, text);
                }
            }

            if !has_other {
                return Err(TranslationError::InvalidEntry {
                    path: path.to_path_buf(),
                    key: key.to_owned(),
                    reason: "plural forms that don't include `other`".to_owned(),
                });
            }

            let active = forms
                .contains_key("other")
                .then_some(TranslationLine::Plural(forms));
            Ok((true, active, placeholders))
        }
        _ => Err(TranslationError::InvalidEntry {
            path: path.to_path_buf(),
            key: key.to_owned(),
            reason: "a value that isn't a string or an object of plural forms".to_owned(),
        }),
    }
}

fn is_valid_plural_form(name: &str) -> bool {
    if PLURAL_CATEGORIES.contains(&name) {
        return true;
    }
    let Some(num) = name.strip_prefix('=') else {
        return false;
    };
    is_valid_decimal_literal(num)
}

fn is_valid_decimal_literal(s: &str) -> bool {
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    if s.is_empty() {
        return false;
    }
    match s.split_once('.') {
        Some((int_part, frac_part)) => {
            !int_part.is_empty()
                && !frac_part.is_empty()
                && int_part.bytes().all(|b| b.is_ascii_digit())
                && frac_part.bytes().all(|b| b.is_ascii_digit())
        }
        None => s.bytes().all(|b| b.is_ascii_digit()),
    }
}

fn compare_plural_forms(a: &str, b: &str) -> Ordering {
    let exact = |form: &str| form.strip_prefix('=').and_then(|n| n.parse::<f64>().ok());
    let category = |form: &str| PLURAL_CATEGORIES.iter().position(|c| *c == form);

    match (exact(a), exact(b)) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => category(a).cmp(&category(b)).then_with(|| a.cmp(b)),
    }
}

/// Emit `translations.ts` and per-locale `translations/<locale>.ts` modules into `output`.
pub fn render_translations_files(catalog: &TranslationCatalog, output: &mut GeneratedOutput) {
    // Emit one lazy-loadable TS module per locale file (with fallback/broader inheritance already
    // merged so dynamic `loadTranslations(locale)` fetches a single chunk and matches Rust's
    // `TranslationsPayload` byte-for-byte).
    let mut used_stems: BTreeSet<String> = BTreeSet::new();
    let mut loader_entries: Vec<(String, String)> = Vec::new();

    for (norm, file) in &catalog.files {
        let stem = unique_locale_stem(&file.name, &mut used_stems);
        let resolved = catalog.resolve_messages(&file.name, &catalog.fallback_locale);
        let module_src = render_locale_module(&resolved);
        output.insert(format!("translations/{stem}.ts"), module_src);
        loader_entries.push((norm.clone(), stem));
    }

    let main_src = render_translations_main(catalog, &loader_entries);
    output.insert("translations.ts", main_src);
}

fn render_locale_module(messages: &BTreeMap<String, TranslationLine>) -> String {
    let mut out = String::new();
    out.push_str(GENERATED_HEADER);
    out.push('\n');
    out.push_str("\nimport type { TranslationMessages } from '../translations';\n");
    out.push_str("\nexport const messages: TranslationMessages = {");
    if messages.is_empty() {
        out.push_str("};\n");
    } else {
        out.push('\n');
        for (key, line) in messages {
            let prop = format_ts_property_name(key);
            match line {
                TranslationLine::Text(text) => {
                    let val = format_ts_string_literal(text);
                    let _ = writeln!(out, "    {prop}: {val},");
                }
                TranslationLine::Plural(forms) => {
                    let mut sorted_forms: Vec<(&str, &str)> = forms
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();
                    sorted_forms.sort_by(|(a, _), (b, _)| compare_plural_forms(a, b));
                    let _ = writeln!(out, "    {prop}: {{");
                    for (form, text) in sorted_forms {
                        let form_prop = format_ts_property_name(form);
                        let val = format_ts_string_literal(text);
                        let _ = writeln!(out, "        {form_prop}: {val},");
                    }
                    out.push_str("    },\n");
                }
            }
        }
        out.push_str("};\n");
    }
    out.push_str("\nexport default messages;\n");
    out
}

fn render_translations_main(
    catalog: &TranslationCatalog,
    loader_entries: &[(String, String)],
) -> String {
    let mut out = String::new();
    out.push_str(GENERATED_HEADER);
    out.push('\n');

    let default_lit = format_ts_string_literal(&catalog.default_locale);
    let fallback_lit = format_ts_string_literal(&catalog.fallback_locale);
    let locales_lits: Vec<String> = catalog
        .locales
        .iter()
        .map(|l| format_ts_string_literal(l))
        .collect();

    let _ = writeln!(
        out,
        "\nexport const DEFAULT_LOCALE = {default_lit} as const;"
    );
    let _ = writeln!(
        out,
        "export const FALLBACK_LOCALE = {fallback_lit} as const;"
    );
    let _ = writeln!(
        out,
        "\nexport const Locales = [{}] as const;",
        locales_lits.join(", ")
    );
    out.push_str("export type Locale = (typeof Locales)[number];\n");

    out.push_str(
        r#"
export type TranslationValue = string | number;

export type TranslationPluralCategory = 'zero' | 'one' | 'two' | 'few' | 'many' | 'other';

export type TranslationPluralForms = {
    other: string;
    zero?: string;
    one?: string;
    two?: string;
    few?: string;
    many?: string;
    [exact: `=${number}`]: string | undefined;
    [form: string]: string | undefined;
};

export type TranslationLine = string | Record<string, string>;

export type TranslationMessages = Record<string, TranslationLine>;

export interface TranslationsPayload {
    locale: Locale | (string & {});
    fallback_locale: Locale | (string & {});
    messages: TranslationMessages;
}

export interface CreateTranslatorInput {
    locale: Locale | (string & {});
    fallback_locale?: Locale | (string & {});
    messages: TranslationMessages;
}
"#,
    );

    if catalog.keys.is_empty() {
        out.push_str(
            r#"
export type TranslationParams = Record<string, Record<string, TranslationValue>>;

export type TranslationKey = string;
"#,
        );
    } else {
        out.push_str("\nexport interface TranslationParams {\n");
        for (key, meta) in &catalog.keys {
            let prop = format_ts_property_name(key);
            if meta.placeholders.is_empty() {
                let _ = writeln!(out, "    {prop}: never;");
            } else {
                let fields: Vec<String> = meta
                    .placeholders
                    .iter()
                    .map(|p| format!("{}: TranslationValue", format_ts_property_name(p)))
                    .collect();
                let _ = writeln!(out, "    {prop}: {{ {} }};", fields.join("; "));
            }
        }
        out.push_str("}\n");
        out.push_str("\nexport type TranslationKey = keyof TranslationParams;\n");
    }

    let plural_keys: Vec<(&String, &TranslationKeyMeta)> = catalog
        .keys
        .iter()
        .filter(|(_, meta)| meta.is_plural)
        .collect();

    if plural_keys.is_empty() {
        out.push_str(
            r#"
export type PluralTranslationParams = Record<string, Record<string, TranslationValue>>;

export type PluralTranslationKey = string;
"#,
        );
    } else {
        out.push_str("\nexport interface PluralTranslationParams {\n");
        for (key, meta) in plural_keys {
            let prop = format_ts_property_name(key);
            let mut fields: Vec<String> = Vec::new();
            for p in &meta.placeholders {
                if p == "count" {
                    continue;
                }
                fields.push(format!("{}: TranslationValue", format_ts_property_name(p)));
            }
            fields.push("count?: TranslationValue".to_owned());
            let _ = writeln!(out, "    {prop}: {{ {} }};", fields.join("; "));
        }
        out.push_str("}\n");
        out.push_str("\nexport type PluralTranslationKey = keyof PluralTranslationParams;\n");
    }

    out.push_str(
        r#"
type HasRequiredKeys<T> = string extends keyof T
    ? false
    : {
          [K in keyof T]-?: Partial<Pick<T, K>> extends Pick<T, K> ? never : K;
      }[keyof T] extends never
      ? false
      : true;

export type TranslateArgs<K extends TranslationKey> = [TranslationParams[K]] extends [never]
    ? []
    : HasRequiredKeys<TranslationParams[K]> extends true
      ? [params: TranslationParams[K]]
      : [params?: TranslationParams[K]];

export type PluralChoiceArgs<K extends PluralTranslationKey> = [
    PluralTranslationParams[K],
] extends [never]
    ? [params?: { count?: TranslationValue }]
    : HasRequiredKeys<PluralTranslationParams[K]> extends true
      ? [params: PluralTranslationParams[K]]
      : [params?: PluralTranslationParams[K]];

export interface Translator {
    readonly locale: Locale | (string & {});
    readonly fallbackLocale: Locale | (string & {});
    readonly messages: TranslationMessages;
    t: <K extends TranslationKey>(key: K, ...args: TranslateArgs<K>) => string;
    choice: <K extends PluralTranslationKey>(
        count: number,
        singular: string,
        plural: K,
        ...args: PluralChoiceArgs<K>
    ) => string;
    raw: (key: string, params?: Record<string, TranslationValue>) => string;
    rawChoice: (
        count: number,
        singular: string,
        plural: string,
        params?: Record<string, TranslationValue>,
    ) => string;
    has: (key: string) => boolean;
}
"#,
    );

    if loader_entries.is_empty() {
        out.push_str(
            "\nconst localeLoaders: Partial<Record<string, () => Promise<{ messages: TranslationMessages }>>> = {};\n",
        );
    } else {
        out.push_str(
            "\nconst localeLoaders: Partial<Record<string, () => Promise<{ messages: TranslationMessages }>>> = {\n",
        );
        for (norm, stem) in loader_entries {
            let prop = format_ts_property_name(norm);
            let import_lit = format_ts_string_literal(&format!("./translations/{stem}"));
            let _ = writeln!(out, "    {prop}: () => import({import_lit}),");
        }
        out.push_str("};\n");
    }

    out.push_str(
        r#"
export function normalizeLocale(locale: string): string {
    return locale.replace(/-/g, '_').toLowerCase();
}

const pluralRulesCache = new Map<string, Intl.PluralRules | null>();

function selectPluralCategory(count: number, locale: string): string {
    const tag = locale.replace(/_/g, '-');
    let rules = pluralRulesCache.get(tag);
    if (rules === undefined) {
        try {
            rules = new Intl.PluralRules(tag);
        } catch {
            rules = null;
        }
        pluralRulesCache.set(tag, rules);
    }
    return rules ? rules.select(count) : 'other';
}

function upperFirst(value: string): string {
    const [first, ...rest] = Array.from(value);
    return first === undefined ? '' : first.toUpperCase() + rest.join('');
}

function replacePlaceholders(
    template: string,
    params?: Record<string, TranslationValue>,
): string {
    if (!params) {
        return template;
    }
    const entries = Object.entries(params).filter(
        (entry): entry is [string, TranslationValue] => entry[1] !== undefined,
    );
    if (entries.length === 0) {
        return template;
    }

    let output = '';
    let rest = template;

    while (true) {
        const start = rest.indexOf(':');
        if (start === -1) {
            output += rest;
            break;
        }
        output += rest.slice(0, start);
        rest = rest.slice(start + 1);

        let end = 0;
        while (end < rest.length) {
            const code = rest.charCodeAt(end);
            const isIdent =
                (code >= 48 && code <= 57) ||
                (code >= 65 && code <= 90) ||
                (code >= 97 && code <= 122) ||
                code === 95;
            if (!isIdent) {
                break;
            }
            end += 1;
        }

        const placeholder = rest.slice(0, end);
        const after = rest.slice(end);
        let replaced: string | undefined;

        if (placeholder.length > 0) {
            for (const [name, rawValue] of entries) {
                if (name === placeholder) {
                    replaced = String(rawValue);
                    break;
                }
            }
            if (replaced === undefined) {
                for (const [name, rawValue] of entries) {
                    if (placeholder === upperFirst(name)) {
                        replaced = upperFirst(String(rawValue));
                        break;
                    }
                    if (placeholder === name.toUpperCase()) {
                        replaced = String(rawValue).toUpperCase();
                        break;
                    }
                }
            }
        }

        if (replaced !== undefined) {
            output += replaced;
        } else {
            output += ':' + placeholder;
        }
        rest = after;
    }

    return output;
}

function resolveLineText(line: TranslationLine | undefined): string | undefined {
    if (typeof line === 'string') {
        return line.length > 0 ? line : undefined;
    }
    if (line && typeof line === 'object') {
        const other = line.other;
        return typeof other === 'string' && other.length > 0 ? other : undefined;
    }
    return undefined;
}

function resolvePluralText(
    line: TranslationLine | undefined,
    count: number,
    locale: string,
): string | undefined {
    if (typeof line === 'string') {
        return line.length > 0 ? line : undefined;
    }
    if (!line || typeof line !== 'object') {
        return undefined;
    }
    const exact = line[`=${count}`];
    if (typeof exact === 'string' && exact.length > 0) {
        return exact;
    }
    const category = selectPluralCategory(count, locale);
    const categorized = line[category];
    if (typeof categorized === 'string' && categorized.length > 0) {
        return categorized;
    }
    const other = line.other;
    return typeof other === 'string' && other.length > 0 ? other : undefined;
}

/**
 * Create a strongly-typed translator matching `laravel-rust` 0.5's `lang::get!` and
 * `lang::choice!` semantics.
 *
 * Accepts either an Inertia shared prop produced by Rust's `TranslationsPayload::current()`
 * or a payload returned by `loadTranslations(locale)`.
 */
export function createTranslator(payload: CreateTranslatorInput): Translator {
    const locale = payload.locale;
    const fallbackLocale = payload.fallback_locale ?? FALLBACK_LOCALE;
    const messages = payload.messages;

    const raw = (key: string, params?: Record<string, TranslationValue>): string => {
        const template = resolveLineText(messages[key]) ?? key;
        return replacePlaceholders(template, params);
    };

    const rawChoice = (
        count: number,
        singular: string,
        plural: string,
        params?: Record<string, TranslationValue>,
    ): string => {
        const template =
            resolvePluralText(messages[plural], count, locale) ??
            (count === 1 ? singular : plural);
        const merged: Record<string, TranslationValue> = { count };
        if (params) {
            for (const [k, v] of Object.entries(params)) {
                if (v !== undefined) {
                    merged[k] = v;
                }
            }
        }
        return replacePlaceholders(template, merged);
    };

    const has = (key: string): boolean => resolveLineText(messages[key]) !== undefined;

    return {
        locale,
        fallbackLocale,
        messages,
        t: (key, ...args) => raw(key, args[0] as Record<string, TranslationValue> | undefined),
        choice: (count, singular, plural, ...args) =>
            rawChoice(
                count,
                singular,
                plural,
                args[0] as Record<string, TranslationValue> | undefined,
            ),
        raw,
        rawChoice,
        has,
    };
}

/**
 * Dynamically import the generated messages chunk for `locale` (with broader-subtag and
 * `FALLBACK_LOCALE` fallback), returning a `TranslationsPayload` ready for `createTranslator(...)`.
 */
export async function loadTranslations(
    locale: Locale | (string & {}) = DEFAULT_LOCALE,
): Promise<TranslationsPayload> {
    const normalized = normalizeLocale(locale);
    let loader = localeLoaders[normalized];
    if (!loader) {
        let candidate = normalized;
        while (candidate.includes('_')) {
            candidate = candidate.slice(0, candidate.lastIndexOf('_'));
            if (localeLoaders[candidate]) {
                loader = localeLoaders[candidate];
                break;
            }
        }
    }
    if (!loader) {
        loader = localeLoaders[normalizeLocale(FALLBACK_LOCALE)];
    }
    const messages = loader ? (await loader()).messages : {};
    return {
        locale,
        fallback_locale: FALLBACK_LOCALE,
        messages,
    };
}

/**
 * Dynamically load `locale`'s generated translation chunk and return a ready-to-use `Translator`.
 */
export async function loadTranslator(
    locale: Locale | (string & {}) = DEFAULT_LOCALE,
): Promise<Translator> {
    return createTranslator(await loadTranslations(locale));
}
"#,
    );

    out
}

fn unique_locale_stem(locale: &str, used: &mut BTreeSet<String>) -> String {
    let mut base: String = locale
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if base.is_empty() {
        base = "locale".to_owned();
    }
    if used.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}_{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_canonicalizes_laravel_placeholders() {
        assert_eq!(
            extract_placeholders("Welcome back, :name!"),
            BTreeSet::from(["name".to_owned()])
        );
        assert_eq!(
            extract_placeholders(":Name, :name, :NAME!"),
            BTreeSet::from(["name".to_owned()])
        );
        assert_eq!(
            extract_placeholders(
                ":firstName updated :item_count items at 10:30 (https://example.com) ratio 2:"
            ),
            BTreeSet::from(["firstName".to_owned(), "item_count".to_owned()])
        );
        assert_eq!(
            extract_placeholders("If the button doesn't work, paste this URL into your browser:"),
            BTreeSet::new()
        );
    }

    #[test]
    fn resolves_broader_and_fallback_locales_and_skips_empty_entries() {
        let mut catalog = TranslationCatalog::new("en", "en");
        catalog
            .add_locale_json(
                "pt",
                r#"{
                    "Dashboard": "Painel",
                    "Save": "Guardar",
                    "Untranslated": ""
                }"#,
                "lang/pt.json",
            )
            .unwrap();
        catalog
            .add_locale_json(
                "pt_BR",
                r#"{
                    "Save": "Salvar",
                    ":count comments": {
                        "=0": "Sem comentários",
                        "one": ":count comentário",
                        "other": ":count comentários"
                    },
                    "Empty plural": {
                        "one": "",
                        "other": ""
                    }
                }"#,
                "lang/pt_BR.json",
            )
            .unwrap();

        assert_eq!(catalog.locales, vec!["en", "pt", "pt_BR"]);
        // Untranslated keys are still tracked in the TS key catalog!
        assert!(catalog.keys.contains_key("Untranslated"));
        assert!(catalog.keys.get("Empty plural").unwrap().is_plural);

        let payload = TranslationsPayload::from_catalog("pt_BR", "en", &catalog);
        assert_eq!(
            payload.messages.get("Dashboard"),
            Some(&TranslationLine::Text("Painel".to_owned()))
        );
        assert_eq!(
            payload.messages.get("Save"),
            Some(&TranslationLine::Text("Salvar".to_owned()))
        );
        assert!(!payload.messages.contains_key("Untranslated"));
        assert!(!payload.messages.contains_key("Empty plural"));
    }

    #[test]
    fn rejects_invalid_plural_forms_and_missing_other() {
        let mut catalog = TranslationCatalog::new("en", "en");
        let missing_other = catalog.add_locale_json(
            "es",
            r#"{ ":count comments": { "one": ":count comentario" } }"#,
            "lang/es.json",
        );
        assert!(missing_other.is_err());

        let unknown_form = catalog.add_locale_json(
            "es",
            r#"{ ":count comments": { "many_ish": "x", "other": "y" } }"#,
            "lang/es.json",
        );
        assert!(unknown_form.is_err());

        let non_string_val = catalog.add_locale_json("es", r#"{ "Count": 42 }"#, "lang/es.json");
        assert!(non_string_val.is_err());
    }
}
