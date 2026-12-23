#![allow(missing_docs)]

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use laravel::Application;
use laravel::config::Env;
use laravel::testing::MakesConsoleRequests;
use laravel_inertia_types::{
    ApplicationExt, Deferred, GeneratedOutput, InertiaFlash, InertiaInput, InertiaPage,
    InertiaShared, InertiaTypesConfig, InertiaTypesServiceProvider, LargeInt, SyncOutcome,
    sync_inertia_types, sync_output_dir,
};

#[derive(InertiaShared)]
#[allow(dead_code)]
struct AppSharedProps {
    app_name: String,
    version: i64,
}

#[derive(InertiaFlash)]
#[allow(dead_code)]
struct AppFlashData {
    toast: Option<String>,
}

#[derive(InertiaPage)]
#[page("Home/Index")]
#[allow(dead_code)]
struct HomeIndexProps {
    greeting: String,
    stats: Deferred<Vec<i64>>,
}

#[laravel::input]
#[derive(InertiaInput)]
#[validate(anyone)]
#[allow(dead_code)]
struct UpdateProfileInput {
    #[validate(required)]
    name: String,
    bio: laravel::validation::Sometimes<Option<String>>,
}

#[tokio::test]
async fn service_provider_registers_command_and_supports_output_dir_check_prune_and_noop_write() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("types/generated");
    let dts_file = out_dir.join("inertia.d.ts");
    let index_file = out_dir.join("index.ts");
    let gitignore_path = out_dir.join(".gitignore");

    let app = Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config({
            let out_dir = out_dir.clone();
            move |config, _| {
                config
                    .section_mut::<InertiaTypesConfig>()
                    .output_dir(out_dir);
            }
        })
        .create();

    // --check before files exist fails with exit code 1 without creating the directory or `.gitignore`
    app.command("inertia:types --check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("out of date");
    assert!(!out_dir.exists());
    assert!(!gitignore_path.exists());

    // First run writes inertia.d.ts, index.ts, and wildcard `.gitignore`
    app.command("inertia:types")
        .await
        .assert_successful()
        .assert_error_output_contains("Generated TypeScript definitions");
    assert!(dts_file.exists());
    assert!(index_file.exists());
    assert_eq!(fs::read_to_string(&gitignore_path).unwrap(), "*\n");

    let content = fs::read_to_string(&dts_file).unwrap();
    assert!(content.contains("import '@inertiajs/core';"));
    assert!(content.contains("'Home/Index': HomeIndexProps;"));
    assert!(
        content
            .contains("export type OwnPageProps<K extends keyof InertiaPages> = InertiaPages[K];")
    );
    assert!(content.contains(
        "export type PageProps<K extends keyof InertiaPages> = AppSharedProps & InertiaPages[K];"
    ));
    assert!(content.contains("sharedPageProps: AppSharedProps;"));
    assert!(content.contains("flashDataType: AppFlashData;"));
    assert!(content.contains("stats?: Array<number>;"));
    assert!(content.contains("export type UpdateProfileInput = {"));
    assert!(content.contains("bio?: string | null;"));

    let index_content = fs::read_to_string(&index_file).unwrap();
    assert!(index_content.contains("export type * from './inertia';"));

    // Record mtimes, sleep briefly, run again -> must NOT rewrite unchanged files or `.gitignore`
    let mtime_before = fs::metadata(&dts_file).unwrap().modified().unwrap();
    let gi_mtime_before = fs::metadata(&gitignore_path).unwrap().modified().unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    app.command("inertia:types")
        .await
        .assert_successful()
        .assert_error_output_contains("up to date");
    let mtime_after = fs::metadata(&dts_file).unwrap().modified().unwrap();
    let gi_mtime_after = fs::metadata(&gitignore_path).unwrap().modified().unwrap();
    assert_eq!(
        mtime_before, mtime_after,
        "unchanged file must not be rewritten"
    );
    assert_eq!(
        gi_mtime_before, gi_mtime_after,
        "unchanged .gitignore must not be rewritten"
    );

    // --check now succeeds with exit code 0
    app.command("inertia:types --check")
        .await
        .assert_successful();

    // Corrupt file on disk -> --check fails with clear diff without overwriting
    let stale = format!("{content}\n// stale edit\n");
    fs::write(&dts_file, &stale).unwrap();
    app.command("inertia:types --check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("stale edit");
    assert_eq!(fs::read_to_string(&dts_file).unwrap(), stale);

    // Restore valid content and drop a stale generated .ts file -> --check detects it, regenerate prunes it
    fs::write(&dts_file, &content).unwrap();
    let stale_extra = out_dir.join("namespaces/deleted.d.ts");
    fs::create_dir_all(stale_extra.parent().unwrap()).unwrap();
    fs::write(&stale_extra, "// old\n").unwrap();
    app.command("inertia:types --check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("stale file");
    assert!(stale_extra.exists());

    app.command("inertia:types")
        .await
        .assert_successful()
        .assert_error_output_contains("1 removed");
    assert!(!stale_extra.exists());
    assert!(!stale_extra.parent().unwrap().exists());

    // --output overrides destination directory and creates its wildcard `.gitignore`
    let custom_out = dir.path().join("custom_generated");
    app.command(&format!("inertia:types --output {}", custom_out.display()))
        .await
        .assert_successful();
    assert_eq!(
        fs::read_to_string(custom_out.join("inertia.d.ts")).unwrap(),
        content
    );
    assert_eq!(
        fs::read_to_string(custom_out.join(".gitignore")).unwrap(),
        "*\n"
    );

    // --no-gitignore skips creating `.gitignore`
    let no_gi_out = dir.path().join("no_gitignore");
    app.command(&format!(
        "inertia:types --no-gitignore --output {}",
        no_gi_out.display()
    ))
    .await
    .assert_successful();
    assert!(no_gi_out.join("inertia.d.ts").exists());
    assert!(!no_gi_out.join(".gitignore").exists());
}

#[tokio::test]
async fn gitignore_config_can_be_disabled_or_amend_existing_file() {
    let dir = tempfile::tempdir().unwrap();

    // 1. Disabled via builder `.gitignore(false)`
    let disabled_out = dir.path().join("disabled");
    let disabled_app = Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config({
            let disabled_out = disabled_out.clone();
            move |config, _| {
                config
                    .section_mut::<InertiaTypesConfig>()
                    .output_dir(disabled_out)
                    .gitignore(false);
            }
        })
        .create();
    disabled_app
        .command("inertia:types")
        .await
        .assert_successful();
    assert!(disabled_out.join("inertia.d.ts").exists());
    assert!(!disabled_out.join(".gitignore").exists());

    // 2. Amends an existing `.gitignore` without losing prior entries
    let amend_dir = dir.path().join("amend");
    fs::create_dir_all(&amend_dir).unwrap();
    let amend_gi = amend_dir.join(".gitignore");
    fs::write(&amend_gi, "# existing\ncustom.log\n").unwrap();

    let amend_app = Application::configure()
        .replace_env(Env::from_iter([(
            "INERTIA_TYPES_OUTPUT_DIR",
            amend_dir.to_str().unwrap(),
        )]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();
    amend_app.command("inertia:types").await.assert_successful();
    assert_eq!(
        fs::read_to_string(&amend_gi).unwrap(),
        "# existing\ncustom.log\n*\n"
    );
}

#[tokio::test]
async fn env_vars_and_application_ext_sync_work() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("env_generated");

    let env = Env::from_iter([
        ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
        ("INERTIA_TYPES_LARGE_INT", "bigint"),
        ("INERTIA_TYPES_ALL_ERRORS", "true"),
        ("INERTIA_TYPES_JSDOC", "false"),
        ("INERTIA_TYPES_MULTI_FILE", "true"),
    ]);

    let app = Application::configure()
        .replace_env(env)
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();

    let cfg = app.config().section::<InertiaTypesConfig>();
    assert_eq!(cfg.output_dir, out_dir);
    assert_eq!(cfg.large_int, LargeInt::BigInt);
    assert!(cfg.all_errors);
    assert!(!cfg.jsdoc);
    assert!(cfg.multi_file);

    let outcome = sync_inertia_types(&app).unwrap();
    assert!(matches!(outcome, SyncOutcome::Written { .. }));

    let dts = fs::read_to_string(out_dir.join("inertia.d.ts")).unwrap();
    assert!(dts.contains("version: bigint;"));
    assert!(dts.contains("stats?: Array<bigint>;"));
    assert!(dts.contains("errorValueType: string[];"));
    assert!(!dts.contains("@see"));

    // Second sync reports Unchanged
    assert_eq!(sync_inertia_types(&app).unwrap(), SyncOutcome::Unchanged);

    // Direct sync_output_dir check
    let mut output = GeneratedOutput::new();
    output.insert(PathBuf::from("inertia.d.ts"), dts);
    output.insert(
        PathBuf::from("index.ts"),
        fs::read_to_string(out_dir.join("index.ts")).unwrap(),
    );
    assert_eq!(
        sync_output_dir(&out_dir, &output, true, true).unwrap(),
        SyncOutcome::Unchanged
    );
}

#[tokio::test]
async fn boot_does_not_write_in_non_local_envs_or_when_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("boot_generated");

    let app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "local"),
            ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
            ("INERTIA_TYPES_AUTO_GENERATE", "false"),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();

    app.boot().await.unwrap();
    assert!(!out_dir.exists());

    let prod_app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "production"),
            ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();

    prod_app.boot().await.unwrap();
    assert!(!out_dir.exists());

    // Local app wired via `ApplicationBuilder::with_auto_generated_types()` (`app::configure()`) boots cleanly
    let wired_out_dir = dir.path().join("wired_boot_generated");
    let wired_app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "local"),
            ("INERTIA_TYPES_OUTPUT_DIR", wired_out_dir.to_str().unwrap()),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_auto_generated_types()
        .create();

    wired_app.boot().await.unwrap();
}

#[tokio::test]
async fn vite_env_scans_dotenv_files_from_base_path() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join(".env.example"),
        "APP_NAME=Demo\nVITE_APP_NAME=Demo\nVITE_REVERB_KEY=\n",
    )
    .unwrap();
    fs::write(dir.path().join(".env"), "VITE_LOCAL_FEATURE=1\n").unwrap();

    let out_dir = dir.path().join("resources/js/types/generated");
    let app = Application::configure()
        .replace_env(Env::from_iter([
            ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
            ("INERTIA_TYPES_VITE_ENV", "true"),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config({
            let base = dir.path().to_path_buf();
            move |config, _| {
                config.app.base_path = base;
            }
        })
        .create();

    app.command("inertia:types").await.assert_successful();

    let vite_env = fs::read_to_string(out_dir.join("vite-env.d.ts")).unwrap();
    assert!(vite_env.contains("readonly VITE_APP_NAME: string;"));
    assert!(vite_env.contains("readonly VITE_REVERB_KEY: string;"));
    assert!(vite_env.contains("readonly VITE_LOCAL_FEATURE: string;"));
    assert!(!vite_env.contains("readonly APP_NAME:"));

    let index = fs::read_to_string(out_dir.join("index.ts")).unwrap();
    assert!(index.contains("/// <reference path=\"./vite-env.d.ts\" />"));
}

#[tokio::test]
async fn translations_command_env_vars_pruning_and_caching_work() {
    let dir = tempfile::tempdir().unwrap();
    let lang_dir = dir.path().join("custom_lang");
    fs::create_dir_all(&lang_dir).unwrap();
    fs::write(
        lang_dir.join("es.json"),
        r#"{ "Dashboard": "Panel", "Hello :name": "Hola :name" }"#,
    )
    .unwrap();
    fs::write(lang_dir.join("fr.json"), r#"{ "Dashboard": "Tableau" }"#).unwrap();

    let out_dir = dir.path().join("resources/js/types/generated");
    let app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_LOCALE", "en"),
            ("APP_FALLBACK_LOCALE", "en"),
            ("APP_DEBUG", "false"),
            ("INERTIA_TYPES_OUTPUT_DIR", out_dir.to_str().unwrap()),
            ("INERTIA_TYPES_TRANSLATIONS", "true"),
            ("INERTIA_TYPES_LANG_DIR", "custom_lang"),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config({
            let base = dir.path().to_path_buf();
            move |config, _| {
                config.app.base_path = base;
            }
        })
        .create();

    let cfg = app.config().section::<InertiaTypesConfig>();
    assert!(cfg.translations);
    assert_eq!(cfg.lang_dir, PathBuf::from("custom_lang"));

    app.command("inertia:types").await.assert_successful();
    assert!(out_dir.join("translations.ts").exists());
    assert!(out_dir.join("translations/es.ts").exists());
    assert!(out_dir.join("translations/fr.ts").exists());
    assert!(
        fs::read_to_string(out_dir.join("index.ts"))
            .unwrap()
            .contains("export * from './translations';")
    );

    // Removing `fr.json` prunes stale `translations/fr.ts` on regeneration
    fs::remove_file(lang_dir.join("fr.json")).unwrap();
    app.command("inertia:types")
        .await
        .assert_successful()
        .assert_error_output_contains("1 removed");
    assert!(!out_dir.join("translations/fr.ts").exists());
    assert!(out_dir.join("translations/es.ts").exists());

    // `TranslationsPayload::current()` respects `laravel::lang::set_locale` inside app scope
    app.scope(async || -> laravel::Result<()> {
        laravel::lang::set_locale("es");
        let payload = laravel_inertia_types::TranslationsPayload::current()?;
        assert_eq!(payload.locale, "es");
        assert_eq!(payload.fallback_locale, "en");
        assert_eq!(
            payload.messages.get("Dashboard"),
            Some(&laravel_inertia_types::TranslationLine::Text(
                "Panel".to_owned()
            ))
        );
        Ok(())
    })
    .await
    .unwrap();
}
