# Translations (`translations.ts` & `TranslationsPayload`)

Enable `.translations(true)` (or `INERTIA_TYPES_TRANSLATIONS=true`) to bridge `laravel-rust` 0.5's `lang/*.json` files into your Inertia frontend with compile-time key and `:placeholder` checking, matching `laravel::lang::get!` and `laravel::lang::choice!` semantics.

## Configuration

```rust
use laravel_inertia_types::InertiaTypesConfig;

config
    .section_mut::<InertiaTypesConfig>()
    .translations(true)
    // Optional override (default: "lang", relative to `app.base_path`):
    .lang_dir("lang");
```

- **Scanned files (`lang_dir` / `INERTIA_TYPES_LANG_DIR`)**: Reads `<base_path>/<lang_dir>/*.json` (default `"lang"`) alongside `APP_LOCALE` and `APP_FALLBACK_LOCALE`. A missing `lang/` directory still emits valid fallback types (`TranslationKey = string`) so you can enable translations before adding your first language file.
- **Schema validation**: Validates every `<locale>.json` file against `laravel-rust` 0.5's format (plain strings or CLDR plural objects with `zero`, `one`, `two`, `few`, `many`, `other`, and exact `=0` counts). Untranslated empty strings `""` (such as entries created by `lang:publish`) stay in `TranslationKey` for autocomplete while falling back to the English wording at runtime.

## Two Delivery Modes (Use Either or Both)

### 1. Inertia Shared Prop (Synchronous & SSR-Ready)

Put `TranslationsPayload` on your `#[derive(InertiaShared)]` struct and call `TranslationsPayload::current()?` inside `HandleInertiaRequests::share` (paired with `laravel::lang::set_locale(request.preferred_locale())`).

```rust
use laravel::http::{Next, Request, Response, middleware};
use laravel::inertia::{self, Props};
use laravel::lang;
use laravel_inertia_types::{InertiaShared, TranslationsPayload};

#[middleware]
pub async fn localize(request: Request, next: Next) -> Response {
    lang::set_locale(request.preferred_locale());
    next.run(request).await
}

#[derive(InertiaShared)]
pub struct SharedProps {
    pub app_name: String,
    pub translations: TranslationsPayload,
}

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        laravel_inertia_types::shared(SharedProps {
            app_name: "DemoApp".to_owned(),
            translations: TranslationsPayload::current()?,
        })
    }
}
```

- Resolves broader subtags and `APP_FALLBACK_LOCALE` identically to `laravel::lang` (e.g. `pt_BR` inherits from `pt` and `APP_FALLBACK_LOCALE`).
- When `APP_DEBUG=false`, the parsed `lang/` catalog is cached per `Application` instance; when `APP_DEBUG=true`, files reload from disk so edits to `lang/*.json` take effect immediately.
- Can also be wrapped in `Once<TranslationsPayload>` for Inertia v3 once-props, or built explicitly via `TranslationsPayload::for_locale("es")` / `TranslationsPayload::from_dir(...)`.

Consume synchronously in TypeScript with zero extra network requests:

```ts
import { usePage } from '@inertiajs/react';
import { createTranslator, type PageProps } from '@/types/generated';

export default function Dashboard() {
    const { props } = usePage<PageProps<'Dashboard'>>();
    const { t, choice } = createTranslator(props.translations);

    return (
        <>
            <h1>{t('Dashboard')}</h1>
            <p>{t('Welcome back, :name!', { name: 'ada' })}</p>
            <p>{choice(0, ':count comment', ':count comments')}</p>
            <p>{choice(1204, ':count comment', ':count comments', { count: '1,204' })}</p>
        </>
    );
}
```

### 2. Lazy-Loaded Per-Locale TS Modules (Vite Code-Splitting)

Every `lang/<locale>.json` also emits a code-split chunk at `translations/<locale>.ts` (with broader/fallback inheritance pre-merged). Call `loadTranslator(locale)` or `loadTranslations(locale)` to dynamically `import()` only the requested locale:

```ts
import { Locales, loadTranslator, type Locale } from '@/types/generated';

const locale: Locale = 'es';
const { t, choice } = await loadTranslator(locale);

// Broader subtags resolve automatically (`es-MX` -> `es`), and English without
// `lang/en.json` falls back cleanly without fetching any chunk.
const esMx = await loadTranslator('es-MX');
```

## Type Safety & `laravel-rust` 0.5 Fidelity

Given `lang/es.json`:

```json
{
    "Dashboard": "Panel",
    "Welcome back, :name!": "¡Bienvenido de nuevo, :Name!",
    ":count comments": {
        "=0": "Sin comentarios",
        "one": ":count comentario",
        "other": ":count comentarios"
    },
    ":name left :count comments": {
        "one": ":Name dejó :count comentario",
        "other": ":Name dejó :count comentarios"
    }
}
```

`translations.ts` emits strict `TranslationParams` and `PluralTranslationParams` interfaces:

- `t('Dashboard')` — valid (passing extra params is a compile error).
- `t('Welcome back, :name!', { name: 'ada' })` — valid (`:Name` capitalizes `'Ada'`, `:NAME` uppercases `'ADA'`); omitting `{ name }` or misspelling it is a compile error.
- `choice(3, ':count comment', ':count comments')` — valid (`count` is automatic, optional `{ count: '1,204' }` overrides formatting).
- `choice(2, ':name left :count comment', ':name left :count comments', { name: 'ada' })` — requires `{ name }` at compile time.
- Uses `Intl.PluralRules` for CLDR cardinal categories (`zero`, `one`, `two`, `few`, `many`, `other`) after checking exact `={count}` matches, falling back to `count === 1 ? singular : plural` when no translation exists.
- For dynamic or uncatalogued runtime keys, use `translator.raw(key, params?)`, `translator.rawChoice(count, singular, plural, params?)`, and `translator.has(key)`.

---

[Back to README](../README.md)
