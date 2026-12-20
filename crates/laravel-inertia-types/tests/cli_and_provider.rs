use std::fs;
use std::time::Duration;

use laravel::Application;
use laravel::config::Env;
use laravel::testing::MakesConsoleRequests;
use laravel_inertia_types::{
    Deferred, InertiaFlash, InertiaInput, InertiaPage, InertiaShared, InertiaTypesConfig,
    InertiaTypesServiceProvider, LargeInt, SyncOutcome, sync_types_file,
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
async fn service_provider_registers_command_and_supports_output_check_and_noop_write() {
    let dir = tempfile::tempdir().unwrap();
    let out_file = dir.path().join("types/inertia.d.ts");

    let app = Application::configure()
        .replace_env(Env::default())
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .with_config({
            let out_file = out_file.clone();
            move |config, _| {
                config
                    .section_mut::<InertiaTypesConfig>()
                    .output_file(out_file);
            }
        })
        .create();

    // --check before file exists fails with exit code 1 without creating the file
    app.command("inertia:types --check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("out of date");
    assert!(!out_file.exists());

    // First run writes the file
    app.command("inertia:types")
        .await
        .assert_successful()
        .assert_error_output_contains("Generated TypeScript definitions");
    assert!(out_file.exists());

    let content = fs::read_to_string(&out_file).unwrap();
    assert!(content.contains("import '@inertiajs/core';"));
    assert!(content.contains("'Home/Index': HomeIndexProps;"));
    assert!(content.contains("sharedPageProps: AppSharedProps;"));
    assert!(content.contains("flashDataType: AppFlashData;"));
    assert!(content.contains("stats?: Array<number>;"));
    assert!(content.contains("export interface UpdateProfileInput {"));
    assert!(content.contains("bio?: string | null;"));

    // Record mtime, sleep briefly, run again -> must NOT rewrite file
    let mtime_before = fs::metadata(&out_file).unwrap().modified().unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    app.command("inertia:types")
        .await
        .assert_successful()
        .assert_error_output_contains("up to date");
    let mtime_after = fs::metadata(&out_file).unwrap().modified().unwrap();
    assert_eq!(
        mtime_before, mtime_after,
        "unchanged file must not be rewritten"
    );

    // --check now succeeds with exit code 0
    app.command("inertia:types --check")
        .await
        .assert_successful();

    // Corrupt file on disk -> --check fails with clear diff without overwriting
    let stale = format!("{content}\n// stale edit\n");
    fs::write(&out_file, &stale).unwrap();
    app.command("inertia:types --check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("stale edit");
    assert_eq!(fs::read_to_string(&out_file).unwrap(), stale);

    // --output overrides destination path
    let custom_out = dir.path().join("custom/out.d.ts");
    app.command(&format!("inertia:types --output {}", custom_out.display()))
        .await
        .assert_successful();
    assert_eq!(fs::read_to_string(&custom_out).unwrap(), content);
}

#[tokio::test]
async fn env_vars_and_formatter_and_no_format_work() {
    let dir = tempfile::tempdir().unwrap();
    let out_file = dir.path().join("env_inertia.d.ts");

    // Portable formatter using `sh -c`: appends a marker comment to the temp file argument.
    let formatter_cmd = "sh -c 'printf \"// formatted\\n\" >> \"$1\"' _";

    let env = Env::from_iter([
        ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
        ("INERTIA_TYPES_LARGE_INT", "bigint"),
        ("INERTIA_TYPES_FORMATTER", formatter_cmd),
    ]);

    let app = Application::configure()
        .replace_env(env)
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();

    // Verify env config parsed properly
    let cfg = app.config().section::<InertiaTypesConfig>();
    assert_eq!(cfg.output_file, out_file);
    assert_eq!(cfg.large_int, LargeInt::BigInt);
    assert!(cfg.formatter.is_some());

    // Run with formatter
    app.command("inertia:types").await.assert_successful();
    let formatted = fs::read_to_string(&out_file).unwrap();
    assert!(formatted.contains("version: bigint;"));
    assert!(formatted.contains("stats?: Array<bigint>;"));
    assert!(formatted.ends_with("// formatted\n"));

    // --check with formatter still sees it as up-to-date
    app.command("inertia:types --check")
        .await
        .assert_successful();

    // --no-format skips formatter
    let unformatted_out = dir.path().join("unformatted.d.ts");
    app.command(&format!(
        "inertia:types --no-format --output {}",
        unformatted_out.display()
    ))
    .await
    .assert_successful();
    let unformatted = fs::read_to_string(&unformatted_out).unwrap();
    assert!(!unformatted.ends_with("// formatted\n"));

    // Direct sync_types_file Unchanged check
    let outcome = sync_types_file(&unformatted_out, &unformatted, None, false).unwrap();
    assert_eq!(outcome, SyncOutcome::Unchanged);
}

#[tokio::test]
async fn boot_does_not_write_in_non_local_envs_or_when_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let out_file = dir.path().join("boot_inertia.d.ts");

    let app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "local"),
            ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
            ("INERTIA_TYPES_AUTO_GENERATE", "false"),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();

    app.boot().await.unwrap();
    assert!(!out_file.exists());

    let prod_app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "production"),
            ("INERTIA_TYPES_OUTPUT", out_file.to_str().unwrap()),
        ]))
        .with_providers(|providers| {
            providers.add(InertiaTypesServiceProvider);
        })
        .create();

    prod_app.boot().await.unwrap();
    assert!(!out_file.exists());
}
