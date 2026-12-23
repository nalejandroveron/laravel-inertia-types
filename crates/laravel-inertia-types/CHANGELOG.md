# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.1](https://github.com/nalejandroveron/laravel-inertia-types/compare/laravel-inertia-types-v0.4.0...laravel-inertia-types-v0.4.1) - 2026-12-23

### Other

- standardize CI, templates, packaging, and workspace lints

## [0.4.0](https://github.com/nalejandroveron/laravel-inertia-types/compare/laravel-inertia-types-v0.3.1...laravel-inertia-types-v0.4.0) - 2026-12-23

### Added

- add laravel-rust 0.5 translations codegen and shared-prop payload
- [**breaking**] target laravel-rust 0.5

### Other

- split documentation into docs/ guides with README index
- trim unused imports in README examples

## [0.3.1](https://github.com/nalejandroveron/laravel-inertia-types/compare/laravel-inertia-types-v0.3.0...laravel-inertia-types-v0.3.1) - 2026-12-20

### Fixed

- implement `ApplicationExt::with_auto_generated_types` for `ApplicationBuilder` so `app::configure().with_auto_generated_types().run()` works directly in `src/main.rs`
- split Quick Start in README between `src/app.rs` and `src/main.rs`

## [0.3.0](https://github.com/nalejandroveron/laravel-inertia-types/compare/laravel-inertia-types-v0.2.0...laravel-inertia-types-v0.3.0) - 2026-12-20

### Added

- [**breaking**] require with_auto_generated_types() for local serve auto-generation
- [**breaking**] add full-stack Wayfinder-style codegen, namespaces, runtime enums, Vite env, and broadcasts

### Fixed

- emit export type for InertiaInput and support generic/nested inputs

## [0.2.0](https://github.com/nalejandroveron/laravel-inertia-types/compare/laravel-inertia-types-v0.1.1...laravel-inertia-types-v0.2.0) - 2026-12-20

### Added

- automatically create or amend .gitignore for generated inertia.d.ts

## [0.1.1](https://github.com/nalejandroveron/laravel-inertia-types/compare/laravel-inertia-types-v0.1.0...laravel-inertia-types-v0.1.1) - 2026-12-20

### Added

- add InertiaInput derive and remaining Laravel/std TsType impls

### Other

- document InertiaInput and built-in type mappings
- update README version in release-plz PRs
