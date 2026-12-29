//! ASDL parser, code generator, and zero-copy AST runtime.
//!
//! # Cargo features
//!
//! - `runtime` (default): `#[repr(C)]` arena AST primitives, `Sexpr`, and `FlatTree` runtime.
//! - `loader`: host-side `cdylib` dialect loader (`Dialect`, `LoadError`). Enables `runtime`.
//! - `codegen`: ASDL parser (`schema`), Rust/C++ AST generators (`codegen`), and the `dbt-asdl` CLI.
//!
//! # Examples
//!
//! Enable the `codegen` feature in `[build-dependencies]` and call `codegen::rust::generate_trees`
//! or `codegen::rust::generate_flat` from `build.rs`:
//!
//! ```no_run
//! # #[cfg(feature = "codegen")]
//! # fn main() {
//! use std::env;
//! use std::path::PathBuf;
//!
//! let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
//! let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
//! let asdl_path = manifest.join("sql.asdl");
//!
//! dbt_asdl::codegen::rust::generate_trees(&asdl_path, out_dir.join("gen.rs"))
//!     .expect("failed to generate Rust AST from sql.asdl");
//!
//! dbt_asdl::codegen::rust::generate_flat(&asdl_path, out_dir.join("gen_flat.rs"))
//!     .expect("failed to generate flat Rust AST from sql.asdl");
//! # }
//! # #[cfg(not(feature = "codegen"))]
//! # fn main() {}
//! ```

#[cfg(all(feature = "loader", not(any(unix, windows))))]
compile_error!(
    "the `loader` feature needs dynamic libraries and supports only unix and windows targets. \
     Disable `loader` for this target."
);

#[cfg(feature = "runtime")]
mod arena;
#[cfg(feature = "codegen")]
pub(crate) mod asdl;
#[cfg(feature = "codegen")]
pub(crate) mod emission;
#[cfg(feature = "runtime")]
pub mod ffi;
#[cfg(feature = "codegen")]
pub(crate) mod flat;
#[cfg(feature = "runtime")]
mod flat_runtime;
#[cfg(feature = "codegen")]
pub(crate) mod rust;
#[cfg(feature = "runtime")]
mod sexpr;

#[cfg(feature = "runtime")]
pub use arena::{ARENA_LIST_INLINE_CAPACITY, Arena, ArenaList, ArenaStr, OptStr};
#[cfg(feature = "runtime")]
pub use flat_runtime::*;
#[cfg(feature = "runtime")]
pub use sexpr::{Sexpr, StringList, StringListIter};

/// Read-only ASDL schema AST and parser API.
#[cfg(feature = "codegen")]
pub mod schema {
    pub use crate::asdl::{
        ASDLSyntaxError, BUILTIN_TYPES, Constructor, Field, Module, Product, Quantifier, Sum, Type,
        TypeKind, check_with_builtins, parse as parse_file, parse_str,
    };
}

/// Target-language AST code generators.
#[cfg(feature = "codegen")]
pub mod codegen {
    /// C ABI header emission for foreign-language consumers of flat ASTs.
    pub mod c {
        pub use crate::flat::{ASDL_H, write_c_runtime_header as write_runtime_header};
    }

    /// C++ AST code generation and runtime header emission for flat AST consumers.
    pub mod cpp {
        pub use crate::flat::{
            FLAT_RUNTIME_HPP, generate_cpp_flat as generate_flat, write_runtime_header,
        };
    }

    /// Rust AST code generation and layout inspection from ASDL specifications.
    pub mod rust {
        pub use crate::flat::generate_flat;
        pub use crate::rust::{
            CodegenError, InfoKind, RustLayout, TypeInfo, analyze, builtin_rust_type, camel,
            generate_trees, is_scalar_builtin, rust_field, uncamel,
        };
    }
}

#[cfg(all(test, feature = "codegen"))]
mod tests {
    use crate::asdl::*;
    use crate::codegen::rust::{generate_flat, generate_trees};
    use crate::flat::{fnv1a64, generate_cpp_flat_from_module, generate_flat_from_module};
    use crate::rust::{CodegenError, generate};

    const MINI_SQL_ASDL: &str = include_str!("../tests/fixtures/mini_sql.asdl");

    #[test]
    fn parses_and_checks_mini_asdl() {
        let mod_node = parse_str(MINI_SQL_ASDL).expect("mini.asdl parses");
        assert_eq!(mod_node.name, "MiniSql");
        assert_eq!(mod_node.version, 1);
        assert_eq!(mod_node.dfns.len(), 8);
        assert_eq!(mod_node.dfns[3].annotations, vec!["stable"]);
        assert_eq!(mod_node.dfns[5].annotations, vec!["stable"]);
        assert_eq!(check_with_builtins(&mod_node, BUILTIN_TYPES), Ok(()));
    }

    #[test]
    fn parses_annotations_and_rejects_unknown_or_duplicate() {
        let valid = "module M { @stable foo = Bar | Baz }";
        let m = parse_str(valid).unwrap();
        assert_eq!(m.dfns[0].annotations, vec!["stable"]);

        let unknown = "module M { @bogus foo = Bar }";
        let err = parse_str(unknown).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Syntax error on line 1: Unknown annotation @bogus (known: @stable)"
        );

        let dup = "module M { @stable @stable foo = Bar }";
        let err = parse_str(dup).unwrap_err();
        assert_eq!(err.to_string(), "Syntax error on line 1: Duplicate annotation @stable");
        assert_eq!(m.version, 1);

        let v2 = parse_str("module M version 2 { foo = Bar }").unwrap();
        assert_eq!(v2.version, 2);

        let zero_ver = parse_str("module M version 0 { foo = Bar }").unwrap_err();
        assert_eq!(zero_ver.to_string(), "Syntax error on line 1: Module version must be >= 1");

        let bad_ver = parse_str("module M version two { foo = Bar }").unwrap_err();
        assert_eq!(bad_ver.to_string(), "Syntax error on line 1: Unmatched Int (found TypeId)");
    }

    #[test]
    fn check_detects_redefined_constructor_and_undefined_type() {
        let src = "module M {
  a = Foo(unknown_t x)
  b = Foo
}";
        let m = parse_str(src).unwrap();
        let errs = check_with_builtins(&m, BUILTIN_TYPES).unwrap_err();
        assert_eq!(
            errs,
            vec![
                "Redefinition of constructor Foo",
                "Defined in a and b",
                "Undefined type unknown_t, used in Foo",
            ]
        );
    }

    #[test]
    fn generates_mini_sql_trees() {
        let tmp_dir = std::env::temp_dir().join(format!("dbt_asdl_test_{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let spec_path = tmp_dir.join("mini_sql.asdl");
        std::fs::write(&spec_path, MINI_SQL_ASDL).unwrap();

        let paths = generate_trees(&spec_path, tmp_dir.join("gen.rs")).unwrap();
        assert_eq!(paths.len(), 5);

        let shared = std::fs::read_to_string(tmp_dir.join("gen.rs")).unwrap();
        let arena = std::fs::read_to_string(tmp_dir.join("gen_arena.rs")).unwrap();
        let owned = std::fs::read_to_string(tmp_dir.join("gen_owned.rs")).unwrap();
        let views = std::fs::read_to_string(tmp_dir.join("gen_views.rs")).unwrap();
        let sexpr = std::fs::read_to_string(tmp_dir.join("gen_sexpr.rs")).unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);

        insta::assert_snapshot!("mini_sql_shared", shared);
        insta::assert_snapshot!("mini_sql_arena", arena);
        insta::assert_snapshot!("mini_sql_owned", owned);
        insta::assert_snapshot!("mini_sql_views", views);
        insta::assert_snapshot!("mini_sql_sexpr", sexpr);
    }

    #[test]
    fn generates_product_edge_cases() {
        let spec = r#"
module Edge {
  span = (int start, int end)
  shared_with_attr = (int x) attributes (span span, bool flag)
  plain_str = (string text, int count) attributes (span span)
  plain_seq = (int* nums, plain_str? opt_str, plain_str req_str)
}
"#;
        let mod_node = parse_str(spec).unwrap();
        let generated = generate(&mod_node, "edge.asdl").unwrap();

        insta::assert_snapshot!("edge_shared", generated.shared);
        insta::assert_snapshot!("edge_arena", generated.arena);
        insta::assert_snapshot!("edge_owned", generated.owned);
        insta::assert_snapshot!("edge_views", generated.views);
        insta::assert_snapshot!("edge_sexpr", generated.sexpr);
    }

    #[test]
    fn validates_restrictions_and_collisions() {
        let unnamed = parse_str("module M { p = (int) }").unwrap();
        assert_eq!(
            generate(&unnamed, "m.asdl").unwrap_err(),
            CodegenError("p: fields must be named (got positional 'int')".to_string())
        );

        let multi_q = parse_str("module M { p = (int?* x) }").unwrap();
        assert_eq!(
            generate(&multi_q, "m.asdl").unwrap_err(),
            CodegenError("p.x: at most one quantifier (? or *) is supported".to_string())
        );

        let attr_simple = parse_str("module M { s = A | B attributes (int x) }").unwrap();
        assert_eq!(
            generate(&attr_simple, "m.asdl").unwrap_err(),
            CodegenError("s: attributes on a field-less sum make no sense".to_string())
        );

        let constant_ty = parse_str("module M { p = (constant c) }").unwrap();
        assert_eq!(
            generate(&constant_ty, "m.asdl").unwrap_err(),
            CodegenError("m.asdl: ASDL check failed".to_string())
        );

        let attr_kind = parse_str("module M { s = A(int x) attributes (int kind) }").unwrap();
        assert_eq!(
            generate(&attr_kind, "m.asdl").unwrap_err(),
            CodegenError("s: attribute 'kind' collides with a generated method".to_string())
        );

        let node_field = parse_str("module M { s = A(int node) }").unwrap();
        assert_eq!(
            generate(&node_field, "m.asdl").unwrap_err(),
            CodegenError("s.A.node: field name reserved for view structs".to_string())
        );

        let collision = parse_str("module M { string_list = A }").unwrap();
        assert_eq!(
            generate(&collision, "m.asdl").unwrap_err(),
            CodegenError(
                "generated read-API name 'StringList' collides with an existing name".to_string()
            )
        );

        let empty_prod = parse_str("module M { empty = () }").unwrap();
        assert_eq!(
            generate(&empty_prod, "m.asdl").unwrap_err(),
            CodegenError("empty: product must have at least one field or attribute".to_string())
        );

        let ctor_to_owned = parse_str("module M { s = ToOwned(int x) }").unwrap();
        assert_eq!(
            generate(&ctor_to_owned, "m.asdl").unwrap_err(),
            CodegenError(
                "s.ToOwned: constructor method 'to_owned' collides with a generated method"
                    .to_string()
            )
        );

        let ctor_with_attr =
            parse_str("module M { s = WithSpan(int x) attributes (int span) }").unwrap();
        assert_eq!(
            generate(&ctor_with_attr, "m.asdl").unwrap_err(),
            CodegenError(
                "s.WithSpan: constructor method 'with_span' collides with a generated method"
                    .to_string()
            )
        );

        let ctor_set_attr =
            parse_str("module M { s = SetSpan(int x) attributes (int span) }").unwrap();
        assert_eq!(
            generate(&ctor_set_attr, "m.asdl").unwrap_err(),
            CodegenError(
                "s.SetSpan: constructor method 'set_span' collides with a generated method"
                    .to_string()
            )
        );

        let variants: Vec<String> = (0..256).map(|i| format!("V{i}")).collect();
        let too_many_simple =
            parse_str(&format!("module M {{ big = {} }}", variants.join(" | "))).unwrap();
        assert_eq!(
            generate(&too_many_simple, "m.asdl").unwrap_err(),
            CodegenError("big: simple sum has 256 constructors (maximum is 255)".to_string())
        );

        let shared_field_new = parse_str("module M { change = (int old, int new) }").unwrap();
        assert_eq!(
            generate(&shared_field_new, "m.asdl").unwrap_err(),
            CodegenError("change.new: field name collides with a generated method".to_string())
        );

        let shared_field_alloc = parse_str("module M { p = (int alloc) }").unwrap();
        assert_eq!(
            generate(&shared_field_alloc, "m.asdl").unwrap_err(),
            CodegenError("p.alloc: field name collides with a generated method".to_string())
        );

        let shared_field_with_attr =
            parse_str("module M { p = (int with_span) attributes (int span) }").unwrap();
        assert_eq!(
            generate(&shared_field_with_attr, "m.asdl").unwrap_err(),
            CodegenError("p.with_span: field name collides with a generated method".to_string())
        );

        let shared_field_set_attr =
            parse_str("module M { p = (int set_span) attributes (int span) }").unwrap();
        assert_eq!(
            generate(&shared_field_set_attr, "m.asdl").unwrap_err(),
            CodegenError("p.set_span: field name collides with a generated method".to_string())
        );

        let arena_field_new = parse_str("module M { change = (string old, string new) }").unwrap();
        assert!(generate(&arena_field_new, "m.asdl").is_ok());
    }

    #[test]
    fn generates_mini_sql_flat() {
        let tmp_dir =
            std::env::temp_dir().join(format!("dbt_asdl_flat_test_{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let spec_path = tmp_dir.join("mini_sql.asdl");
        std::fs::write(&spec_path, MINI_SQL_ASDL).unwrap();

        let paths = generate_flat(&spec_path, tmp_dir.join("gen_flat.rs")).unwrap();
        assert_eq!(paths, vec![tmp_dir.join("gen_flat.rs")]);

        let cpp_paths =
            crate::codegen::cpp::generate_flat(&spec_path, tmp_dir.join("gen_flat.hpp")).unwrap();
        assert_eq!(cpp_paths, vec![tmp_dir.join("gen_flat.hpp")]);

        let flat = std::fs::read_to_string(tmp_dir.join("gen_flat.rs")).unwrap();
        let cpp_flat = std::fs::read_to_string(tmp_dir.join("gen_flat.hpp")).unwrap();

        let _ = std::fs::remove_dir_all(&tmp_dir);

        assert!(
            !flat.replace("MiniSql", "").contains("Sql"),
            "the flat target must not mention Sql outside the ASDL module name"
        );
        insta::assert_snapshot!("mini_sql_flat", flat);
        insta::assert_snapshot!("mini_sql_cpp_flat", cpp_flat);
    }

    #[test]
    fn validates_flat_restrictions() {
        let scalar_and_simple_sum_seq = parse_str(
            "module M { op = Add | Sub @stable p = (byte* bs, int* is, long* ls, bool* flags, op* ops) file = (p* ps) }",
        )
        .unwrap();
        let flat = generate_flat_from_module(&scalar_and_simple_sum_seq, "m.asdl", fnv1a64(b""))
            .expect("scalar and simple-sum sequences are supported");
        assert!(flat.contains("ops: ArenaList<op(u8)>"));
        assert!(flat.contains("unsafe impl dbt_asdl::ArenaRoot for super::arena::P<'_>"));
        assert!(flat.contains("unsafe impl dbt_asdl::ArenaRoot for super::arena::File<'_>"));
        assert!(flat.contains("enc: dbt_asdl::FlatEnc::InlineNode as u8,"));
        assert!(flat.contains("enc: dbt_asdl::FlatEnc::Seq as u8,"));
        assert!(!flat.contains("use dbt_asdl::*;"));

        let without_file = parse_str("module M { p = (int x) }").unwrap();
        let flat_no_file = generate_flat_from_module(&without_file, "m.asdl", fnv1a64(b""))
            .expect("flat layout does not require a 'file' root type");
        assert!(flat_no_file.contains("unsafe impl dbt_asdl::ArenaRoot for super::shared::P"));

        let empty_prod = parse_str("module M { empty = () }").unwrap();
        assert_eq!(
            generate_flat_from_module(&empty_prod, "m.asdl", fnv1a64(b"")).unwrap_err(),
            CodegenError("empty: product must have at least one field or attribute".to_string())
        );
    }

    #[test]
    fn inspects_schema_and_rust_layout() {
        let module = crate::schema::parse_str(MINI_SQL_ASDL).expect("mini_sql.asdl parses");
        let layout = crate::codegen::rust::analyze(&module, "mini_sql.asdl")
            .expect("mini_sql.asdl analyzes");
        assert_eq!(layout.order.len(), module.dfns.len());

        let span = layout.get("span").expect("span type exists");
        assert_eq!(span.rust, "Span");
        assert_eq!(span.kind, crate::codegen::rust::InfoKind::Product);
        assert!(span.plain);
        assert!(span.copyable);
        assert!(span.shared);
        assert!(!span.arena);
        assert!(!span.is_compound());
        assert_eq!(span.lifetime_param(), "");

        let op = layout.get("bin_op").expect("bin_op exists");
        assert_eq!(op.rust, "BinOp");
        assert_eq!(op.kind, crate::codegen::rust::InfoKind::SimpleSum);
        assert!(!op.is_compound());
        assert!(!op.arena);

        let expr = layout.get("expr").expect("expr exists");
        assert_eq!(expr.rust, "Expr");
        assert_eq!(expr.kind, crate::codegen::rust::InfoKind::CompoundSum);
        assert!(expr.is_compound());
        assert!(expr.arena);
        assert_eq!(expr.lifetime_param(), "<'a>");

        let binary_ctor = expr
            .constructors
            .iter()
            .find(|c| c.name == "BinaryOp")
            .expect("Binary constructor exists");
        let left_field = &binary_ctor.fields[0];
        assert_eq!(
            layout
                .arena_field_type(left_field, "")
                .expect("arena field type"),
            "ExprRef<'a>"
        );
        assert_eq!(
            layout
                .owned_field_type(left_field, "")
                .expect("owned field type"),
            "Box<Expr>"
        );

        assert_eq!(crate::codegen::rust::camel("select_item"), "SelectItem");
        assert_eq!(crate::codegen::rust::uncamel("SelectItem"), "select_item");
        assert_eq!(crate::codegen::rust::rust_field("type"), "r#type");
        assert_eq!(crate::codegen::rust::rust_field("name"), "name");
        assert_eq!(
            crate::codegen::rust::builtin_rust_type("string"),
            Some("dbt_asdl::ArenaStr<'a>")
        );
        assert_eq!(
            crate::codegen::rust::builtin_rust_type("identifier"),
            Some("dbt_asdl::ArenaStr<'a>")
        );
        assert!(crate::codegen::rust::is_scalar_builtin("bool"));
        assert!(!crate::codegen::rust::is_scalar_builtin("string"));
        assert!(!crate::codegen::rust::is_scalar_builtin("identifier"));
    }

    #[test]
    fn generates_mixed_bare_and_payload_sum_arms() {
        let module = parse_str("module M { @stable expr = Lit(int value) | Empty }").unwrap();
        let trees = generate(&module, "m.asdl").expect("tree codegen succeeds");
        assert!(trees.arena.contains("    Empty = 1,\n"));
        assert!(
            trees
                .arena
                .contains("Self::Empty => super::owned::Expr::Empty,")
        );
        assert!(trees.owned.contains("    Empty,\n"));
        assert!(
            trees
                .views
                .contains("owned::Expr::Empty => ExprView::Empty,")
        );
        assert!(
            trees
                .sexpr
                .contains("ExprView::Empty => out.push_str(\"Empty\"),")
        );

        let flat =
            generate_flat_from_module(&module, "m.asdl", fnv1a64(b"")).expect("flat codegen");
        assert!(flat.contains("payload_size: dbt_asdl::NONE_U16,"));
        assert!(flat.contains("variant 1: Empty (bare)"));
        assert!(flat.contains("unsafe impl dbt_asdl::ArenaRoot for super::arena::Expr<'_>"));

        let cpp =
            generate_cpp_flat_from_module(&module, "m.asdl", fnv1a64(b"")).expect("cpp codegen");
        assert!(cpp.contains("Empty = 1,"));
        assert!(!cpp.contains("as_empty"));
        assert!(cpp.contains("bool is_empty() const noexcept {"));
        assert!(!cpp.contains("struct Empty {"));
    }

    #[test]
    fn generates_cpp_topologically_sorted_plain_products() {
        let spec = r#"
module Topo {
  outer = (span loc, span? opt_loc, inner* items)
  span = (code_location start, code_location end)
  code_location = (int line, int col)
  inner = (int* nums)
}
"#;
        let module = parse_str(spec).unwrap();
        let cpp =
            generate_cpp_flat_from_module(&module, "topo.asdl", fnv1a64(b"")).expect("cpp codegen");

        let pos_loc = cpp
            .find("struct CodeLocation {")
            .expect("CodeLocation defined");
        let pos_span = cpp.find("struct Span {").expect("Span defined");
        let pos_inner = cpp.find("struct Inner {").expect("Inner defined");
        let pos_outer = cpp.find("struct Outer {").expect("Outer defined");

        assert!(pos_loc < pos_span, "CodeLocation must precede Span");
        assert!(pos_span < pos_outer, "Span must precede Outer");
        assert!(pos_inner < pos_outer, "Inner must precede Outer");
        assert!(cpp.contains("const Span* opt_loc;"));
        assert!(cpp.contains("dbt_asdl::ArenaList<Inner> items;"));
    }

    #[test]
    fn generates_span_only_empty_product_partial_eq() {
        let spec = r#"
module M {
  span = (int start, int end)
  shared_marker = () attributes (span span)
  arena_marker = () attributes (string span_source)
}
"#;
        let module = parse_str(spec).unwrap();
        let trees = generate(&module, "m.asdl").expect("tree codegen succeeds");

        let expected_shared = "\
#[repr(C)]
#[derive(Copy, Clone, Debug, Eq)]
pub struct SharedMarker {
    pub span: Span,
}

impl PartialEq for SharedMarker {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}";
        assert!(trees.shared.contains(expected_shared));

        let expected_arena = "\
#[repr(C)]
#[derive(Copy, Clone, Debug, Eq)]
pub struct ArenaMarker<'a> {
    pub span_source: dbt_asdl::ArenaStr<'a>,
}

impl<'a> PartialEq for ArenaMarker<'a> {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}";
        assert!(trees.arena.contains(expected_arena));

        let expected_owned = "\
#[derive(Clone, Debug, Eq)]
pub struct ArenaMarker {
    pub span_source: Box<str>,
}

impl PartialEq for ArenaMarker {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}";
        assert!(trees.owned.contains(expected_owned));
    }

    #[test]
    fn omits_shared_imports_when_no_shared_types() {
        let spec = r#"
module M {
  marker = () attributes (string span_source)
  expr = Tagged(marker m) | Empty
}
"#;
        let module = parse_str(spec).unwrap();
        let trees = generate(&module, "m.asdl").expect("tree codegen succeeds");

        assert_eq!(
            trees.shared,
            "// File automatically generated by dbt-asdl from m.asdl. Do not edit.\n"
        );
        assert!(!trees.arena.contains("super::shared"));
        assert!(!trees.owned.contains("super::shared"));
        assert!(!trees.views.contains("super::shared"));
        assert!(!trees.sexpr.contains("super::shared"));
    }

    #[test]
    fn omits_arena_clone_when_a_sequence_product_is_embedded() {
        let module = parse_str(include_str!("../tests/fixtures/embedded_seq.asdl")).unwrap();
        let trees = generate(&module, "embedded_seq.asdl").expect("tree codegen succeeds");

        for name in ["Holder", "ByValue", "Outer"] {
            let expected = format!(
                "#[repr(C)]\n#[derive(Debug, PartialEq, Eq, Default)]\npub struct {name}<'a> {{"
            );
            assert!(trees.arena.contains(&expected), "{name} must not derive Clone");
        }
        assert!(
            trees.arena.contains(
                "#[repr(C)]\n#[derive(Debug, PartialEq, Eq)]\npub struct ByAttribute<'a> {"
            ),
            "ByAttribute must not derive Clone"
        );
        assert!(
            trees.arena.contains(
                "#[repr(C)]\n#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]\npub struct ByOption<'a> {"
            ),
            "ByOption holds Option<HolderRef<'a>> and derives Copy + Clone"
        );
    }

    #[test]
    fn gives_self_referential_products_the_arena_lifetime() {
        let module = parse_str(include_str!("../tests/fixtures/self_ref.asdl")).unwrap();
        let trees = generate(&module, "self_ref.asdl").expect("tree codegen succeeds");
        let layout = crate::codegen::rust::analyze(&module, "self_ref.asdl").expect("analyzes");

        for name in ["chain", "ring", "scope", "colored", "trailing", "leading"] {
            let info = layout.get(name).expect("type exists");
            assert!(info.arena, "{name} must carry the arena lifetime");
            let expected = format!("pub struct {}<'a> {{", info.rust);
            assert!(trees.arena.contains(&expected), "{name} must declare the arena lifetime");
        }
    }

    #[test]
    fn nested_stable_sum_projection_uses_super_super_paths() {
        let spec = r#"
module Nested {
  span = (int start, int end)
  tag = A | B
  note = (string text)
  expr = Lit(int v)
  @stable
  item = WithPorts(expr target, tag t, tag? opt_t, tag* tags, note n, note* notes)
       attributes (span span)
}
"#;
        let module = parse_str(spec).unwrap();
        let flat = generate_flat_from_module(&module, "nested.asdl", fnv1a64(b""))
            .expect("flat codegen succeeds");

        assert!(flat.contains("pub span: super::super::shared::Span,"));
        assert!(flat.contains("pub t: super::super::shared::Tag,"));
        assert!(flat.contains("pub opt_t: dbt_asdl::OptEnum<super::super::shared::Tag>,"));
        assert!(flat.contains("pub tags: dbt_asdl::ArenaList<'t, super::super::shared::Tag>,"));
        assert!(flat.contains("pub n: super::super::arena::Note<'t>,"));
        assert!(
            flat.contains("pub notes: dbt_asdl::ArenaList<'t, super::super::arena::Note<'t>>,")
        );
        assert!(flat.contains("pub target: dbt_asdl::PortRef<'t, super::port::Expr>,"));
        assert!(
            flat.contains("std::mem::size_of::<super::super::arena::item::WithPorts<'static>>()")
        );
        assert!(!flat.contains("crate::"));
    }

    #[test]
    fn emits_zero_port_and_seq_elem_enc_expected_tables() {
        let spec = r#"
module ZeroPortAndSeq {
  span = (int start, int end)
  @stable
  op = Add | Sub
  prop = (string k, expr? v)
  expr = Lit(int n)
  @stable
  pair = (string key, int? value, op tag)
  @stable
  holder = (span* spans, prop* props, expr* exprs)
}
"#;
        let module = parse_str(spec).unwrap();
        let flat =
            generate_flat_from_module(&module, "zp.asdl", fnv1a64(b"")).expect("flat Rust codegen");
        let cpp = generate_cpp_flat_from_module(&module, "zp.asdl", fnv1a64(b""))
            .expect("flat C++ codegen");

        assert!(flat.contains("pub const PORT_COUNT: usize = 2;"));
        assert!(flat.contains("elem_enc: dbt_asdl::FlatEnc::InlineNode as u8,"));
        assert!(flat.contains("elem_enc: dbt_asdl::FlatEnc::Node as u8,"));
        assert_eq!(
            flat.matches("        name: dbt_asdl::AsdlStr::from_static(\"op\"),")
                .count(),
            1
        );
        assert!(cpp.contains("ASDL_ENC_INLINE_NODE"));
        assert!(cpp.contains("ASDL_ENC_NODE"));

        let no_ports = parse_str("module NoPorts { @stable pair = (string k, int? v) }").unwrap();
        let no_ports_rs = generate_flat_from_module(&no_ports, "np.asdl", fnv1a64(b""))
            .expect("zero-port flat Rust codegen");
        let no_ports_cpp = generate_cpp_flat_from_module(&no_ports, "np.asdl", fnv1a64(b""))
            .expect("zero-port flat C++ codegen");
        assert!(no_ports_rs.contains("pub const PORT_COUNT: usize = 0;"));
        assert!(no_ports_rs.contains("pub static EXPECTED_TYPES:"));
        assert!(no_ports_cpp.contains("inline constexpr size_t PORT_COUNT = 0;"));
        assert!(no_ports_cpp.contains("std::array<::AsdlStr, PORT_COUNT> PORT_TYPE_NAMES{};"));
    }
}
