# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [3.0.1](https://github.com/sdf-labs/dbt-asdl/compare/v3.0.0...v3.0.1) - 2026-12-29

### Other

- show panic messages from wasm32-wasip1 tests ([#50](https://github.com/sdf-labs/dbt-asdl/pull/50))
- bump README dependency snippets to 3.0 ([#48](https://github.com/sdf-labs/dbt-asdl/pull/48))

## [3.0.0](https://github.com/sdf-labs/dbt-asdl/compare/v2.1.2...v3.0.0) - 2026-12-29

### Added

- add load-time @stable validation, O(1) PortRef binding, and C ABI docs ([#46](https://github.com/sdf-labs/dbt-asdl/pull/46))
- generate cbindgen C ABI header asdl.h with inline C runtime ([#44](https://github.com/sdf-labs/dbt-asdl/pull/44))
- [**breaking**] finalize binary C ABI v3 descriptors, diagnostics, parse options, and bundles ([#43](https://github.com/sdf-labs/dbt-asdl/pull/43))
- [**breaking**] gate runtime, loader, and codegen behind Cargo features ([#42](https://github.com/sdf-labs/dbt-asdl/pull/42))
- [**breaking**] export #[repr(C)] arena AST directly through C ABI v3 ([#40](https://github.com/sdf-labs/dbt-asdl/pull/40))

### Other

- test runtime feature on wasm32-wasip1 under wasmtime ([#47](https://github.com/sdf-labs/dbt-asdl/pull/47))
- rebase C++ flat_runtime.hpp onto C ABI header asdl.h ([#45](https://github.com/sdf-labs/dbt-asdl/pull/45))

## [2.1.2](https://github.com/sdf-labs/dbt-asdl/compare/v2.1.1...v2.1.2) - 2026-12-24

### Fixed

- give self-referential products the arena lifetime ([#39](https://github.com/sdf-labs/dbt-asdl/pull/39))
- skip arena Clone on products that embed a sequence product ([#38](https://github.com/sdf-labs/dbt-asdl/pull/38))

### Other

- replace emit! formatting with minijinja templates ([#34](https://github.com/sdf-labs/dbt-asdl/pull/34))

## [2.1.1](https://github.com/sdf-labs/dbt-asdl/compare/v2.1.0...v2.1.1) - 2026-12-17

### Fixed

- unify builtin type list with dialect primitives ([#32](https://github.com/sdf-labs/dbt-asdl/pull/32))

## [2.1.0](https://github.com/sdf-labs/dbt-asdl/compare/v2.0.0...v2.1.0) - 2026-12-17

### Added

- expose read-only ASDL schema and Rust layout inspection API ([#30](https://github.com/sdf-labs/dbt-asdl/pull/30))

## [2.0.0](https://github.com/sdf-labs/dbt-asdl/compare/v1.0.1...v2.0.0) - 2026-10-23

### Other

- Support arbitrary root types per FlatTree ([#29](https://github.com/sdf-labs/dbt-asdl/pull/29))
- Support scalar and simple-sum sequences in flat AST codegen ([#27](https://github.com/sdf-labs/dbt-asdl/pull/27))

## [1.0.1](https://github.com/sdf-labs/dbt-asdl/compare/v1.0.0...v1.0.1) - 2026-10-22

### Other

- bump README dependency snippets to 1.0 ([#26](https://github.com/sdf-labs/dbt-asdl/pull/26))

## [1.0.0](https://github.com/sdf-labs/dbt-asdl/compare/v0.3.0...v1.0.0) - 2026-10-22

### Other

- Document Rust and C++ tree build and API usage in README ([#24](https://github.com/sdf-labs/dbt-asdl/pull/24))
- Add C++ flat AST codegen for typed record structs and views ([#23](https://github.com/sdf-labs/dbt-asdl/pull/23))
- Package C++ runtime header under include/dbt_asdl with Rust/CLI helpers and CMake target ([#22](https://github.com/sdf-labs/dbt-asdl/pull/22))
- Add C++ shim layer for FlatTree and static FFI integration tests ([#20](https://github.com/sdf-labs/dbt-asdl/pull/20))

## [0.3.0](https://github.com/sdf-labs/dbt-asdl/compare/v0.2.0...v0.3.0) - 2026-10-21

### Other

- Bump RUNTIME_ABI_VERSION. ([#19](https://github.com/sdf-labs/dbt-asdl/pull/19))
- Optimize host-side Tree, Node, SeqView, and Value layouts ([#18](https://github.com/sdf-labs/dbt-asdl/pull/18))
- Optimize flat ABI schema descriptor and header layouts ([#17](https://github.com/sdf-labs/dbt-asdl/pull/17))
- Fold FlatNode into packed u32 sum references ([#16](https://github.com/sdf-labs/dbt-asdl/pull/16))
- Optimize flat ABI optional scalar layouts ([#14](https://github.com/sdf-labs/dbt-asdl/pull/14))

## [0.2.0](https://github.com/sdf-labs/dbt-asdl/compare/v0.1.0...v0.2.0) - 2026-10-21

### Other

- Specify ABI_VERSION in ASDL module header and add version drift tests ([#13](https://github.com/sdf-labs/dbt-asdl/pull/13))
- Add cross-library flat ABI integration tests ([#12](https://github.com/sdf-labs/dbt-asdl/pull/12))
- Add end-to-end integration tests for mini_sql.asdl ([#11](https://github.com/sdf-labs/dbt-asdl/pull/11))
- Lift flat_runtime into dbt-asdl library ([#10](https://github.com/sdf-labs/dbt-asdl/pull/10))
- Add an `emit!` macro and use it for all codegen output ([#9](https://github.com/sdf-labs/dbt-asdl/pull/9))
- add release-plz release workflows
- Rename the flat ABI types from `Sql*` to `Flat*` ([#6](https://github.com/sdf-labs/dbt-asdl/pull/6))
- Make generated Rust code self-contained and reorganize public API ([#5](https://github.com/sdf-labs/dbt-asdl/pull/5))
- Add flat #[repr(C)] Rust AST code generator (rust::generate_flat)
- Bump version to 0.2.0 and untrack Cargo.lock
