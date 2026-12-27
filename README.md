# dbt-asdl

`dbt-asdl` parses Abstract Syntax Description Language (ASDL) files and generates Abstract Syntax Tree (AST) source code.

## Overview

The parser reads an ASDL specification and validates all type and constructor definitions. This dialect extends the Zephyr ASDL grammar with fixed-width integer types (`byte`, `int`, `long`), the `bool` type, and `@stable` type annotations.

The Rust tree backend (`dbt_asdl::codegen::rust::generate_trees`) writes five source files from one `.asdl` input file:

- `<stem>.rs`: shared `#[repr(C)]` types (fieldless `#[repr(u8)]` enums and lifetime-free plain structs).
- `<stem>_arena.rs`: the `#[repr(C)]` arena-allocated tree, which uses `dbt_asdl::Arena` and generated `&'a Arena` constructors.
- `<stem>_owned.rs`: the self-owned tree, which uses `Box` links, `Box<str>` strings, and standard `Vec` containers.
- `<stem>_views.rs`: the read-only view API over both tree representations.
- `<stem>_sexpr.rs`: the `dbt_asdl::Sexpr` implementations for the generated AST types.

The flat Rust backend (`dbt_asdl::codegen::rust::generate_flat`) writes one source file (`<dst>`) for a zero-copy `#[repr(C)]` ABI across shared library and language boundaries. This file contains `ArenaRoot` implementations for `O(1)` `FlatTree` export, constructor tag enums, `@stable` typed projections, layout freeze output, and `FlatSchema` descriptor tables.

The flat C++ backend (`dbt_asdl::codegen::cpp::generate_flat`) writes one C++17 header file for flat tree consumers. This header provides direct `#[repr(C)]` C++ mirrors, `as_<root>(TreeView)` fast-path casts, drift-safe `stable::*` projections, and `Node`-cursor `<Type>View` classes.

The C++ runtime header (`include/dbt_asdl/flat_runtime.hpp`) wraps `*mut FlatTree` in `dbt_asdl::Tree` and `dbt_asdl::TreeView` for untyped and typed tree traversal. `dbt_asdl::codegen::cpp::write_runtime_header` writes `<dbt_asdl/flat_runtime.hpp>` into an include directory for build scripts and SDK bundles.

### Cargo Features

`dbt-asdl` splits its runtime and code generator across three Cargo features:

- `runtime` (default): `#[repr(C)]` arena AST primitives, `Sexpr`, and `FlatTree` runtime (`bumpalo` only).
- `loader`: host-side `cdylib` dialect loader (`Dialect`, `LoadError`). Enables `runtime`.
- `codegen`: ASDL parser (`schema`), Rust and C++ code generators (`codegen`), and the `dbt-asdl` CLI (`minijinja` and `serde`).

## Rust Build (`build.rs`)

1. Add `dbt-asdl` to `[dependencies]` and `[build-dependencies]` in `Cargo.toml`:

```toml
[dependencies]
dbt-asdl = "2.0"

[build-dependencies]
dbt-asdl = { version = "2.0", default-features = false, features = ["codegen"] }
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

### Flat Tree in Rust

Because the `arena` AST is `#[repr(C)]`, `dbt_asdl::Tree::build` wraps the `Arena` in a `FlatTree` in `O(1)` time. Slices of the input SQL string borrow directly from `src` with no copy.

When the producer and consumer share the same schema hash, `tree.as_root` casts directly to `&'t arena::File<'t>` in `O(1)` time. Across drifted schemas with the same `ABI_VERSION`, `dbt_asdl::Node` cursors, `StableNodeExt`, and `tree.port_node` provide safe typed access:

```rust
pub mod gen_flat {
    include!(concat!(env!("OUT_DIR"), "/gen_flat.rs"));
}

fn inspect_flat_in_rust(sql: &str) {
    use dbt_asdl::{ArenaStr, OptBool, OptByte, Tree, Value, arena_list};
    use gen_flat::{DataTypeTag, StableNodeExt};

    let tree = Tree::build::<arena::File<'_>>(sql, |arena, src| {
        let span = shared::Span::default();
        let ident = arena::Expr::identifier(arena, span, arena_list![in arena; ArenaStr::from_str(src)]);
        let int_ty = arena::DataType::int(arena, span, false, OptBool::NONE, OptByte::some(64));
        let cast = arena::Expr::cast(arena, span, ident, int_ty, arena_list![], arena_list![], arena_list![]);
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

To export a parser from a `cdylib`, use `dbt_asdl::export_sql_dialect!` with a `fn<'a>(&'a Arena, &'a str) -> Result<arena::FileRef<'a>, String>` function. On the host side, enable the `loader` feature and load the library with `dbt_asdl::Dialect::load`. Then call `dialect.parse(&sql)` for a borrowed `Tree<'src>`, or call `dialect.parse_owned(sql)` for a zero-copy `Tree<'static>`.

## C++ Build

### Rust-Centric Build (`build.rs` and `cc`)

When Cargo drives the build, use `build.rs` and the `cc` crate.

1. Add `dbt-asdl` and `cc` to `Cargo.toml`:

```toml
[dependencies]
dbt-asdl = "2.0"

[build-dependencies]
cc = "1"
dbt-asdl = { version = "2.0", default-features = false, features = ["codegen"] }
```

2. Generate the Rust AST, the flat Rust ABI, the C++ runtime header, and the flat C++ header in `build.rs`:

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

1. Build or install the CLI with `--features codegen`. Then emit the C++ runtime header and the generated AST header:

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

On the C++ side, `dbt_asdl::Tree::from_raw` validates the runtime ABI version and takes ownership of the `FlatTree*`. Its destructor calls `release` automatically. When the caller retains ownership, `dbt_asdl::TreeView::from_raw(const FlatTree*)` creates a non-owning view without a destructor.

For an exact schema match, `mini_sql::as_file(tree)` validates `ABI_VERSION` and `SCHEMA_HASH` and returns a direct `const mini_sql::File*` pointer. Across drifted schemas, use `dbt_asdl::Node` cursors and `@stable` projections such as `mini_sql::as_data_type(node)`.

```cpp
#include <dbt_asdl/flat_runtime.hpp>
#include "gen_flat.hpp"

extern "C" int64_t inspect_tree(dbt_asdl::FlatTree* raw) {
    auto tree_opt = dbt_asdl::Tree::from_raw(raw);
    if (!tree_opt) {
        return -1;
    }
    dbt_asdl::Tree tree = std::move(*tree_opt);

    const mini_sql::File* file = mini_sql::as_file(tree);
    if (!file) {
        return -2;
    }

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

    std::string sexpr = tree.to_sexpr();
    (void)sexpr;

    return total;
}
```

## Development

The C++ runtime header is `include/dbt_asdl/flat_runtime.hpp`. The C++ FFI test shim is `tests/flat_cpp.cpp`. Cargo compiles the shim through `tests/integration/build.rs` and the `cc` crate.

To give `clangd` the exact flags for the shim, generate a compilation database:

```sh
cmake -B build -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
```

`tests/.clangd` holds fallback flags for the case where the database is absent.

## License

This crate uses the Apache-2.0 license.
