# dbt-asdl

`dbt-asdl` parses Abstract Syntax Description Language (ASDL) files and generates Abstract Syntax Tree (AST) source code.

## Overview

The parser reads a `.asdl` source file and validates all type and constructor definitions. The ASDL dialect implemented by `dbt-asdl` extends the original Zephyr ASDL specification with fixed-width integer types (`byte`, `int`, `long`), the `bool` type, and `@stable` type annotations.

The Rust tree backend (`dbt_asdl::codegen::rust::generate_trees`) writes five source files from one `.asdl` input file:

- `<stem>.rs`: shared `#[repr(C)]` types (fieldless `#[repr(u8)]` enums and lifetime-free plain structs).
- `<stem>_arena.rs`: the `#[repr(C)]` arena-allocated tree, which uses `dbt_asdl::Arena` and generated `&'a Arena` constructors. This is the tree usually used in compiler pipelines.
- `<stem>_owned.rs`: the self-owned tree, which uses `Box` links, `Box<str>` strings, and standard `Vec` containers. Can be used for passing (sub-)trees out of the arena scope, for further analysis or transformation.
- `<stem>_views.rs`: the read-only view API over both tree representations. Useful for analyzers that are agnostic to the concrete tree representation.
- `<stem>_sexpr.rs`: the `dbt_asdl::Sexpr` implementations for the generated AST types.

The flat Rust backend (`dbt_asdl::codegen::rust::generate_flat`) writes one source file (`<dst>`) for the zero-copy C ABI v3 across shared-library and language boundaries. This file emits `ArenaRoot` implementations, constructor tag enums, `@stable` typed projections, expected-layout tables, dense port indices, layout freeze output, and `FlatSchema` descriptor tables.

`cbindgen` generates the C ABI header (`include/dbt_asdl/asdl.h`) from `src/ffi.rs` for C99/C11, C++17, Python `cffi`, Go `cgo`, and JNI hosts. It defines the binary ABI descriptors and `static inline` functions for zero-copy traversal, schema validation, and load-time `@stable` checks. `dbt_asdl::codegen::c::write_runtime_header` and `dbt-asdl --emit-c-runtime` write `<dbt_asdl/asdl.h>` into an include directory.

The flat C++ backend (`dbt_asdl::codegen::cpp::generate_flat`) writes one C++17 header file for flat tree consumers. The C++ runtime header (`include/dbt_asdl/flat_runtime.hpp`) includes `<dbt_asdl/asdl.h>` and layers thin C++17 adapters (`dbt_asdl::Tree`, `dbt_asdl::TreeView`, `dbt_asdl::Node`, `dbt_asdl::PortTable`) over the C inline functions. `dbt_asdl::codegen::cpp::write_runtime_header` and `dbt-asdl --emit-cpp-runtime` write both `<dbt_asdl/asdl.h>` and `<dbt_asdl/flat_runtime.hpp>`.

### Cargo Features

`dbt-asdl` splits its runtime and code generator across three Cargo features:

- `runtime` (default): `#[repr(C)]` arena AST primitives, `Sexpr`, `ffi` overlay types, and the `FlatTree` runtime (`bumpalo` only).
- `loader`: host-side `cdylib` dialect loader (`Dialect`, `DialectBundle`, `LoadError`). Enables `runtime`.
- `codegen`: ASDL parser (`schema`), Rust/C/C++ code generators (`codegen`), and the `dbt-asdl` CLI (`minijinja` and `serde`).

The `runtime` feature supports `wasm32` targets, for example `wasm32-wasip1` and `wasm32-unknown-unknown`. These targets use `panic = "abort"`. As a result, a parser panic or an arena allocation over `max_arena_bytes` aborts the program. `ParseStatus::Panic` and `ParseStatus::AllocLimit` do not occur on these targets. The `loader` feature needs dynamic libraries and supports only unix and windows targets. On other targets, for example `wasm32`, `loader` stops the build with a `compile_error!`.

## Rust Build (`build.rs`)

1. Add `dbt-asdl` to `[dependencies]` and `[build-dependencies]` in `Cargo.toml`:

```toml
[dependencies]
dbt-asdl = "3.0"

[build-dependencies]
dbt-asdl = { version = "3.0", default-features = false, features = ["codegen"] }
```

2. Call `dbt_asdl::codegen::rust::generate_trees` from `build.rs`:

```rust
use std::env;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let asdl_path = manifest.join("sql.asdl");

    println!("cargo:rerun-if-changed={}", asdl_path.display());

    dbt_asdl::codegen::rust::generate_trees(&asdl_path, out_dir.join("gen.rs"))
        .expect("failed to generate Rust AST from sql.asdl");
}
```

## Rust API Usage

### Arena, Owned, and View Trees

The generated source files map to sibling modules through `super::` paths. You can host them at the crate root or inside a submodule:

```rust
pub mod shared {
    include!(concat!(env!("OUT_DIR"), "/gen.rs"));
}
pub mod arena {
    include!(concat!(env!("OUT_DIR"), "/gen_arena.rs"));
}
pub mod owned {
    include!(concat!(env!("OUT_DIR"), "/gen_owned.rs"));
}
pub mod gen_views {
    include!(concat!(env!("OUT_DIR"), "/gen_views.rs"));
}
mod gen_sexpr {
    include!(concat!(env!("OUT_DIR"), "/gen_sexpr.rs"));
}
```

Both `arena` and `owned` nodes convert into the read-only `gen_views` types (`<Type>Ref<'a>`). One function over `gen_views` inspects either representation and formats canonical S-expressions through `dbt_asdl::Sexpr`:

```rust
use dbt_asdl::{Arena, ArenaStr, Sexpr, arena_list};
use gen_views::{ExprKind, ExprRef};
use shared::Span;

fn count_parts(expr: ExprRef<'_>) -> usize {
    match expr.kind() {
        ExprKind::Identifier => expr.as_identifier().unwrap().parts().len(),
        ExprKind::BinaryOp => {
            let bin = expr.as_binary_op().unwrap();
            count_parts(bin.left()) + count_parts(bin.right())
        }
        _ => 0,
    }
}

fn example(span: Span) {
    let arena = Arena::new();
    let arena_expr: arena::ExprRef<'_> = arena::Expr::identifier(
        &arena,
        span,
        arena_list![in &arena; ArenaStr::from_str("t"), ArenaStr::from_str("a")],
    );

    let owned_expr = owned::Expr::Identifier(Box::new(owned::expr::Identifier {
        span,
        parts: vec!["t".into(), "a".into()],
    }));

    assert_eq!(count_parts(ExprRef::from(arena_expr)), 2);
    assert_eq!(count_parts(ExprRef::from(&owned_expr)), 2);
    assert_eq!(arena_expr.to_owned(), owned_expr);
    assert_eq!(owned_expr.to_arena(&arena), arena_expr);
    assert_eq!(arena_expr.to_sexpr(), "(Identifier (parts [\"t\" \"a\"]))");
}
```

### Flat Tree, Parse Options, and Diagnostics

The `arena` tree can be exported as a "flat" tree using `dbt_asdl::Tree::build`. Constructing a flat tree from an `arena` tree is an `O(1)` operation, and slices of the input SQL string borrow directly from `src` with no copy.

When the producer and consumer share the same schema hash, `tree.as_root` casts directly to `&'t arena::File<'t>` in `O(1)` time. Across drifted schemas with the same `ABI_VERSION`, `dbt_asdl::Node` cursors and `StableNodeExt` provide safe typed access:

```rust
pub mod gen_flat {
    include!(concat!(env!("OUT_DIR"), "/gen_flat.rs"));
}

fn inspect_flat_in_rust(sql: &str) {
    use dbt_asdl::{ArenaStr, OptBool, OptByte, Tree, Value, arena_list};
    use gen_flat::{DataTypeTag, StableNodeExt};

    let tree = Tree::build::<arena::File<'_>>(sql, |arena, src| {
        let span = shared::Span::default();
        let ident =
            arena::Expr::identifier(arena, span, arena_list![in arena; ArenaStr::from_str(src)]);
        let int_ty = arena::DataType::int(arena, span, false, OptBool::NONE, OptByte::some(64));
        let cast = arena::Expr::cast(
            arena,
            span,
            ident,
            int_ty,
            arena_list![],
            arena_list![],
            arena_list![],
        );
        arena::File::new(arena, arena_list![in arena; &*cast], arena_list![])
    });

    if let Some(file) = tree.as_root::<arena::File<'_>>() {
        assert_eq!(file.exprs.len(), 1);
    }

    let root = tree.root();
    if let Some(Value::Seq(exprs)) = root.field("exprs") {
        for item in exprs.iter() {
            if let Value::Node(expr_node) = item
                && expr_node.kind() == Some("Cast")
                && let Some(Value::Node(to_node)) = expr_node.field("to")
                && let Some(dt) = to_node.as_data_type()
                && dt.tag() == Some(DataTypeTag::Int)
            {
                let int_rec = dt.as_int().unwrap();
                assert_eq!(int_rec.width.get(), Some(64));
            }
        }
    }
}
```

To export a parser from a `cdylib`, use `dbt_asdl::export_sql_dialect!` with a closure or function that returns either `Result<arena::FileRef<'a>, E>` or `dbt_asdl::ParseOutput<'a, arena::FileRef<'a>>`. `ParseOutput` supports warnings (`ParseOutput::with_warnings`) and error-recovered partial trees (`ParseOutput::partial`) with structured `dbt_asdl::Diagnostic` entries (message, `AsdlSpan`, severity, and numeric code). To export multiple dialects from one shared library, use `dbt_asdl::export_sql_dialects!`.

On the host side, enable the `loader` feature and load one dialect with `dbt_asdl::Dialect::load`, or load a bundle with `dbt_asdl::DialectBundle::load`. Pass `dbt_asdl::ParseOptions` to configure each parse:

- `ParseOptions::new().with_copy_input(true)` (or `dialect.parse_copy(sql)`): copies `src` into the tree arena once and sets `TREE_FLAG_COPIED_INPUT`. You can call `Tree::into_raw` on the returned self-contained `Tree<'static>`.
- `ParseOptions::new().with_max_arena_bytes(limit)`: caps arena growth during a parse. If the parse exceeds the limit, the runtime frees the arena and returns `ParseStatus::AllocLimit` with one error diagnostic.
- `dialect.parse_with_options(sql, options)`: returns the full `Tree` parse-session envelope so you can read `tree.status()`, `tree.diagnostics()`, and `tree.try_root()` for warnings or partial trees.

### Load-Time `@stable` Validation and `O(1)` `PortRef` Binding

Generated `@stable` modules emit static `EXPECTED_TYPES`, `STABLE_SPEC`, `port::PORT_COUNT`, and `port::PORT_TYPE_NAMES` descriptors. These tables cover every `@stable` type together with its transitive inline plain products and referenced simple sums.

Bind a `Dialect`, `Tree`, or `FlatSchema` once at load time to validate every `@stable` layout invariant. This call resolves all port target type names into a compact `PortTable`. Then pass `&ports` to `tree.port_node_bound` or `tree.opt_port_node_bound` for `O(1)` `PortRef` resolution with no string comparison:

```rust
use dbt_asdl::{Dialect, LoadError, Value};
use gen_flat::StableNodeExt;

fn walk_bound_ports(dialect: &Dialect, sql: &str) -> Result<(), LoadError> {
    let ports = dialect.bind(&gen_flat::STABLE_SPEC)?;
    let tree = dialect.parse(sql).expect("valid SQL");

    let root = tree.root();
    if let Some(Value::Seq(exprs)) = root.field("exprs")
        && let Some(Value::Node(cast0)) = exprs.get(0)
        && let Some(Value::Node(case_node)) = cast0.field("e")
        && let Some(Value::Seq(cases)) = case_node.field("cases")
        && let Some(Value::Node(wt_node)) = cases.get(0)
        && let Some(wt) = wt_node.as_when_then()
    {
        let when_node = unsafe { tree.port_node_bound(&ports, wt.when) }
            .expect("bound port resolves in O(1)");
        assert!(when_node.kind().is_some());
    }
    Ok(())
}
```

## C ABI Usage (`asdl.h`)

Foreign hosts in C99/C11, Python `cffi`, Go `cgo`, or JNI only need `include/dbt_asdl/asdl.h`.

1. Emit `<dbt_asdl/asdl.h>` from the CLI or a Rust build script:

```sh
dbt-asdl --emit-c-runtime build/generated/include
```

2. Include `<dbt_asdl/asdl.h>` and validate the schema, resolve type names, and walk trees:

```c
#include <dbt_asdl/asdl.h>
#include <stdint.h>
#include <string.h>

int32_t parse_and_inspect_c(const AsdlDialectBundle *bundle, const char *sql, size_t sql_len) {
    const AsdlDialect *dialect = asdl_bundle_lookup(bundle, "mini", 4);
    AsdlStr err;
    AsdlStr target_name = {"expr", 4};
    uint16_t expr_type_index = 0;
    AsdlParseOptions opts = {ASDL_PARSE_COPY_INPUT, 0, 1024u * 1024u};
    AsdlTree *tree;
    AsdlNode root;

    if (dialect == NULL) {
        return -1;
    }
    if (!asdl_validate_schema(dialect->schema, dialect->schema->abi_version, &err)) {
        return -2;
    }
    if (!asdl_resolve_type_names(dialect->schema, &target_name, 1, &expr_type_index, &err)) {
        return -3;
    }

    tree = dialect->parse(sql, sql_len, &opts);
    if (tree == NULL) {
        return -4;
    }
    if (tree->status != ASDL_STATUS_OK || !asdl_tree_root(tree, &root)) {
        asdl_tree_free(tree);
        return -5;
    }

    AsdlValue exprs;
    int32_t count = 0;
    if (asdl_node_field_by_name(&root, "exprs", 5, &exprs) &&
        exprs.kind == ASDL_VALUE_KIND_SEQ) {
        count = (int32_t)exprs.data.seq.len;
    }

    asdl_tree_free(tree);
    return count;
}
```

For `@stable` consumers in C, call `asdl_validate_expected_types` at load time against your expected-layout table. Then pass the indices from `asdl_resolve_type_names` to `asdl_port_node_by_index` or `asdl_opt_port_node_by_index`.

## C++ Build

### Rust-Centric Build (`build.rs` and `cc`)

When Cargo drives the build, use `build.rs` and the `cc` crate.

1. Add `dbt-asdl` and `cc` to `Cargo.toml`:

```toml
[dependencies]
dbt-asdl = "3.0"

[build-dependencies]
cc = "1"
dbt-asdl = { version = "3.0", default-features = false, features = ["codegen"] }
```

2. Generate the Rust AST, the flat Rust ABI, the C/C++ runtime headers, and the flat C++ header in `build.rs`:

```rust
use std::env;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let asdl_path = manifest.join("mini_sql.asdl");
    let cpp_include = out_dir.join("cpp_include");

    println!("cargo:rerun-if-changed={}", asdl_path.display());
    println!("cargo:rerun-if-changed=src/consumer.cpp");

    dbt_asdl::codegen::rust::generate_trees(&asdl_path, out_dir.join("gen.rs")).unwrap();
    dbt_asdl::codegen::rust::generate_flat(&asdl_path, out_dir.join("gen_flat.rs")).unwrap();

    dbt_asdl::codegen::cpp::write_runtime_header(&cpp_include).unwrap();
    dbt_asdl::codegen::cpp::generate_flat(&asdl_path, cpp_include.join("gen_flat.hpp")).unwrap();

    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include(&cpp_include)
        .file("src/consumer.cpp")
        .compile("consumer");
}
```

### C++-Centric Build (CLI and CMake)

When CMake or another C++ build system drives the build, use the `dbt-asdl` CLI and the `dbt_asdl::dbt_asdl` CMake target.

1. Build or install the CLI with `--features codegen`. Then emit the runtime headers (`asdl.h` and `flat_runtime.hpp`) and the generated AST header:

```sh
dbt-asdl --emit-cpp-runtime build/generated/include
dbt-asdl --cpp-flat mini_sql.asdl build/generated/include/gen_flat.hpp
```

2. If the project uses CMake, link the `dbt_asdl::dbt_asdl` target from `add_subdirectory` or `FetchContent`:

```cmake
cmake_minimum_required(VERSION 3.15)
project(my_consumer LANGUAGES CXX)

set(DBT_ASDL_CPP_SHIM OFF CACHE BOOL "" FORCE)
add_subdirectory(path/to/dbt-asdl)

set(GEN_INCLUDE_DIR "${CMAKE_CURRENT_BINARY_DIR}/generated")
set(GEN_FLAT_HPP "${GEN_INCLUDE_DIR}/gen_flat.hpp")

add_custom_command(
    OUTPUT "${GEN_FLAT_HPP}"
    COMMAND dbt-asdl --cpp-flat
        "${CMAKE_CURRENT_SOURCE_DIR}/mini_sql.asdl"
        "${GEN_FLAT_HPP}"
    DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/mini_sql.asdl"
    VERBATIM
)

add_executable(my_consumer src/consumer.cpp "${GEN_FLAT_HPP}")
target_include_directories(my_consumer PRIVATE "${GEN_INCLUDE_DIR}")
target_link_libraries(my_consumer PRIVATE dbt_asdl::dbt_asdl)
```

## C++ API Usage

The Rust producer builds a `Tree` directly in an `Arena`, extracts the raw `*mut dbt_asdl::FlatTree`, and passes it to C++ while `sql` remains live:

```rust
unsafe extern "C" {
    fn inspect_tree(raw: *mut dbt_asdl::FlatTree) -> i64;
}

pub fn run_cpp_consumer(sql: &str) -> i64 {
    let tree = dbt_asdl::Tree::build::<arena::File<'_>>(sql, |arena, src| {
        let ident = arena::Expr::identifier(
            arena,
            shared::Span::default(),
            dbt_asdl::arena_list![in arena; dbt_asdl::ArenaStr::from_str(src)],
        );
        arena::File::new(arena, dbt_asdl::arena_list![in arena; &*ident], dbt_asdl::arena_list![])
    });
    let raw = tree.into_raw().expect("borrowed tree converts to raw");
    unsafe { inspect_tree(raw) }
}
```

On the C++ side, `dbt_asdl::Tree::from_raw` validates the runtime ABI version and takes ownership of the `FlatTree*`. Its destructor calls `asdl_tree_free` automatically. When the caller retains ownership, `dbt_asdl::TreeView::from_raw(const FlatTree*)` creates a non-owning view without a destructor. `tree.status()` and `tree.diagnostics()` return parse session errors, warnings, and notes.

For an exact schema match, `mini_sql::as_file(tree)` validates `ABI_VERSION` and `SCHEMA_HASH` and returns a direct `const mini_sql::File*` pointer. Across drifted schemas, `mini_sql::bind_schema` and `mini_sql::bind_dialect` validate the `@stable` subset once. Then `tree.port_node_bound<mini_sql::port::Expr>(ports, port_ref)` resolves `PortRef` values in `O(1)` time:

```cpp
#include <dbt_asdl/flat_runtime.hpp>
#include "gen_flat.hpp"

extern "C" int64_t inspect_tree(dbt_asdl::FlatTree* raw) {
    auto tree_opt = dbt_asdl::Tree::from_raw(raw);
    if (!tree_opt) {
        return -1;
    }
    dbt_asdl::Tree tree = std::move(*tree_opt);
    if (!tree.is_ok()) {
        return -2;
    }

    if (const mini_sql::File* file = mini_sql::as_file(tree)) {
        int64_t total = 0;
        for (const mini_sql::Expr* expr : file->exprs) {
            if (const mini_sql::expr::Literal* lit_ctor = expr->as_literal()) {
                if (const mini_sql::literal::Number* num = lit_ctor->value->as_number()) {
                    total += static_cast<int64_t>(num->text.size());
                }
            } else if (const mini_sql::expr::Identifier* id = expr->as_identifier()) {
                total += static_cast<int64_t>(id->parts.size());
            }
        }
        return total;
    }

    std::string err;
    auto ports = mini_sql::bind_schema(*tree.raw()->schema, &err);
    if (!ports) {
        return -3;
    }

    dbt_asdl::Node root = tree.root();
    if (auto exprs = root.field("exprs")) {
        if (auto seq = exprs->as_seq()) {
            for (dbt_asdl::Value item : *seq) {
                if (auto node = item.as_node()) {
                    if (auto cases = node->field("cases")) {
                        if (auto case_seq = cases->as_seq(); case_seq && !case_seq->empty()) {
                            if (auto wt_node = case_seq->get(0)->as_node()) {
                                if (const mini_sql::stable::WhenThen* wt = mini_sql::as_when_then(*wt_node)) {
                                    auto when_node =
                                        tree.port_node_bound<mini_sql::port::Expr>(*ports, wt->when);
                                    if (when_node) {
                                        return 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    return 0;
}
```

## Development

The generated C ABI header is `include/dbt_asdl/asdl.h` (configured by `cbindgen.toml` and `src/ffi.rs`). If you change `src/ffi.rs` or `cbindgen.toml`, regenerate the checked-in header with:

```sh
UPDATE_FFI_HEADER=1 cargo test -p dbt-asdl-tests --test ffi_header
```

The C++ runtime header is `include/dbt_asdl/flat_runtime.hpp`. The C11 FFI test shim is `tests/flat_c.c`, and the C++17 FFI test shim is `tests/flat_cpp.cpp`. Cargo compiles both shims through `tests/integration/build.rs` and the `cc` crate.

To give `clangd` the exact flags for the C++ shim, generate a compilation database:

```sh
cmake -B build -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
```

`tests/.clangd` holds fallback flags for the case where the database is absent.

To run the `runtime` tests on `wasm32-wasip1`, install [`wasmtime`](https://wasmtime.dev) and the target. Then run the tests with `wasmtime` as the runner:

```sh
rustup target add wasm32-wasip1
CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime \
  cargo test -p dbt-asdl --no-default-features --features runtime --target wasm32-wasip1
```

Tests that need `panic = "unwind"` show as ignored on this target.

## License

This crate uses the Apache-2.0 license.
