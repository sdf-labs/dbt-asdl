//! End-to-end integration tests for the AST, `Sexpr`, `cdylib` dialect ABI, and C++ shim
//! generated from `tests/fixtures/mini_sql.asdl`.

#![allow(missing_docs, dead_code)]

use dbt_asdl::{
    Arena, ArenaList, ArenaStr, OptBool, OptByte, OptEnum, OptInt, OptLong, Sexpr, Tree, arena_list,
};

mod shared {
    include!(concat!(env!("OUT_DIR"), "/gen.rs"));
}

pub mod arena {
    include!(concat!(env!("OUT_DIR"), "/gen_arena.rs"));
}

pub mod owned {
    include!(concat!(env!("OUT_DIR"), "/gen_owned.rs"));
}

mod gen_sexpr {
    include!(concat!(env!("OUT_DIR"), "/gen_sexpr.rs"));
}

mod gen_views {
    include!(concat!(env!("OUT_DIR"), "/gen_views.rs"));
}

pub mod gen_flat {
    include!(concat!(env!("OUT_DIR"), "/gen_flat.rs"));
}

pub use gen_views::*;
pub use shared::*;

fn loc(lineno: Option<i32>, col_offset: Option<i32>, index: Option<i64>) -> CodeLocation {
    CodeLocation::new(OptInt::from(lineno), OptInt::from(col_offset), OptLong::from(index))
}

fn span_at(start: i64, end: i64) -> Span {
    Span::new(
        loc(Some(1), Some(start as i32), Some(start)),
        loc(Some(1), Some(end as i32), Some(end)),
    )
}

fn unknown_span() -> Span {
    Span::default()
}

fn a_ident<'a>(arena: &'a Arena, span: Span, parts: &[&str]) -> arena::ExprRef<'a> {
    arena::Expr::identifier(
        arena,
        span,
        ArenaList::from_iter_in(parts.iter().map(|s| arena.alloc_str(s)), arena),
    )
}

fn a_number<'a>(arena: &'a Arena, span: Span, text: &str) -> arena::ExprRef<'a> {
    let lit = arena::Literal::number(arena, span, arena.alloc_str(text));
    arena::Expr::literal(arena, span, lit)
}

fn a_string<'a>(arena: &'a Arena, span: Span, value: &str) -> arena::ExprRef<'a> {
    let lit = arena::Literal::string(arena, span, arena.alloc_str(value));
    arena::Expr::literal(arena, span, lit)
}

fn a_null<'a>(arena: &'a Arena, span: Span) -> arena::ExprRef<'a> {
    let lit = arena::Literal::null(arena, span);
    arena::Expr::literal(arena, span, lit)
}

fn o_ident(span: Span, parts: &[&str]) -> owned::Expr {
    owned::Expr::Identifier(Box::new(owned::expr::Identifier {
        span,
        parts: parts.iter().map(|s| (*s).into()).collect(),
    }))
}

fn o_number(span: Span, text: &str) -> owned::Expr {
    owned::Expr::Literal(Box::new(owned::expr::Literal {
        span,
        value: Box::new(owned::Literal::Number(Box::new(owned::literal::Number {
            span,
            text: text.into(),
        }))),
    }))
}

fn o_string(span: Span, value: &str) -> owned::Expr {
    owned::Expr::Literal(Box::new(owned::expr::Literal {
        span,
        value: Box::new(owned::Literal::String(Box::new(owned::literal::String {
            span,
            value: value.into(),
        }))),
    }))
}

fn o_null(span: Span) -> owned::Expr {
    owned::Expr::Literal(Box::new(owned::expr::Literal {
        span,
        value: Box::new(owned::Literal::Null(Box::new(owned::literal::Null { span }))),
    }))
}

fn build_arena_expr<'a>(arena: &'a Arena, span: Span) -> arena::ExprRef<'a> {
    let cond1 = arena::Expr::binary_op(
        arena,
        span,
        a_ident(arena, span, &["t", "a"]),
        BinOp::Eq,
        a_number(arena, span, "1"),
    );
    let sub_expr = arena::Expr::binary_op(
        arena,
        span,
        a_ident(arena, span, &["b"]),
        BinOp::Sub,
        a_number(arena, span, "2"),
    );
    let int_ty = arena::DataType::int(arena, span, false, OptBool::some(true), OptByte::some(64));
    let then1 = arena::Expr::cast(
        arena,
        span,
        sub_expr,
        int_ty,
        arena_list![in arena; arena.alloc_str("fast"), arena.alloc_str("checked")],
        arena_list![in arena; 10, 20],
        arena_list![in arena; BinOp::Add, BinOp::Sub],
    );

    let cond2 = a_ident(arena, span, &["c"]);
    let then2 = a_string(arena, span, "ok\n");

    let bool_ty = arena::DataType::bool(arena, span, true);
    let else_expr = arena::Expr::cast(
        arena,
        span,
        a_null(arena, span),
        bool_ty,
        arena_list![],
        arena_list![],
        arena_list![],
    );

    let wt1 = arena::WhenThen::new(arena, cond1, then1, OptEnum::some(BinOp::Add));
    let wt2 = arena::WhenThen::new(arena, cond2, then2, OptEnum::NONE);

    arena::Expr::case(
        arena,
        span,
        Some(a_ident(arena, span, &["x"])),
        arena_list![in arena; &*wt1, &*wt2],
        Some(else_expr),
    )
}

fn build_owned_expr(span: Span) -> owned::Expr {
    let cond1 = owned::Expr::BinaryOp(Box::new(owned::expr::BinaryOp {
        span,
        left: Box::new(o_ident(span, &["t", "a"])),
        op: BinOp::Eq,
        right: Box::new(o_number(span, "1")),
    }));
    let sub_expr = owned::Expr::BinaryOp(Box::new(owned::expr::BinaryOp {
        span,
        left: Box::new(o_ident(span, &["b"])),
        op: BinOp::Sub,
        right: Box::new(o_number(span, "2")),
    }));
    let int_ty = owned::DataType::Int(Box::new(owned::data_type::Int {
        span,
        nullable: false,
        unsigned: Some(true),
        width: Some(64),
    }));
    let then1 = owned::Expr::Cast(Box::new(owned::expr::Cast {
        span,
        e: Box::new(sub_expr),
        to: Box::new(int_ty),
        notes: vec!["fast".into(), "checked".into()],
        flags: vec![10, 20],
        ops: vec![BinOp::Add, BinOp::Sub],
    }));

    let cond2 = o_ident(span, &["c"]);
    let then2 = o_string(span, "ok\n");

    let bool_ty = owned::DataType::Bool(Box::new(owned::data_type::Bool {
        span,
        nullable: true,
    }));
    let else_expr = owned::Expr::Cast(Box::new(owned::expr::Cast {
        span,
        e: Box::new(o_null(span)),
        to: Box::new(bool_ty),
        notes: Vec::new(),
        flags: Vec::new(),
        ops: Vec::new(),
    }));

    owned::Expr::Case(Box::new(owned::expr::Case {
        span,
        operand: Some(Box::new(o_ident(span, &["x"]))),
        cases: vec![
            owned::WhenThen {
                when: Box::new(cond1),
                then: Box::new(then1),
                op: Some(BinOp::Add),
            },
            owned::WhenThen {
                when: Box::new(cond2),
                then: Box::new(then2),
                op: None,
            },
        ],
        r#else: Some(Box::new(else_expr)),
    }))
}

#[test]
fn shared_types_and_sexpr() {
    let empty_loc = CodeLocation::default();
    assert_eq!(empty_loc.lineno(), None);
    assert_eq!(empty_loc.col_offset(), None);
    assert_eq!(empty_loc.index(), None);
    assert_eq!(empty_loc.to_sexpr(), "(CodeLocation)");

    let full_loc = loc(Some(3), Some(12), Some(48));
    assert_eq!(full_loc.lineno(), Some(3));
    assert_eq!(full_loc.col_offset(), Some(12));
    assert_eq!(full_loc.index(), Some(48));
    assert_eq!(full_loc.to_sexpr(), "(CodeLocation (lineno 3) (col_offset 12) (index 48))");

    let sp = Span::new(empty_loc, full_loc);
    assert_eq!(sp.start(), empty_loc);
    assert_eq!(sp.end(), full_loc);
    assert_eq!(
        sp.to_sexpr(),
        "(Span (start (CodeLocation)) (end (CodeLocation (lineno 3) (col_offset 12) (index 48))))"
    );

    assert_eq!(BinOp::Add.to_sexpr(), "Add");
    assert_eq!(BinOp::Sub.to_sexpr(), "Sub");
    assert_eq!(BinOp::Eq.to_sexpr(), "Eq");
}

#[test]
fn data_type_and_literal_variants_and_sexpr() {
    let arena = Arena::new();
    let sp1 = span_at(0, 5);
    let sp2 = span_at(10, 20);

    let dt_int_default: arena::DataTypeMut<'_> =
        arena::DataType::int(&arena, sp1, false, OptBool::NONE, OptByte::NONE);
    dt_int_default.set_span(sp2);
    let dt_int_ref = DataTypeRef::from(&*dt_int_default);
    assert_eq!(dt_int_ref.span(), sp2);
    assert_eq!((&*dt_int_default).to_sexpr(), "Int");
    assert_eq!(dt_int_ref.to_sexpr(), "Int");

    dt_int_default.set_nullable(true);
    assert_eq!((&*dt_int_default).to_sexpr(), "(Int (nullable true))");
    assert_eq!(
        dt_int_default.to_owned(),
        owned::DataType::Int(Box::new(owned::data_type::Int {
            span: sp1,
            nullable: true,
            unsigned: None,
            width: None,
        }))
    );

    let mut dt_bool = owned::DataType::Bool(Box::new(owned::data_type::Bool {
        span: sp1,
        nullable: false,
    }));
    assert_eq!(dt_bool.to_sexpr(), "Bool");
    dt_bool.set_span(sp2);
    dt_bool.set_nullable(true);
    let dt_bool_ref = DataTypeRef::from(&dt_bool);
    assert_eq!(dt_bool_ref.kind(), DataTypeKind::Bool);
    assert_eq!(dt_bool_ref.span(), sp2);
    assert!(dt_bool_ref.nullable());
    assert!(dt_bool_ref.as_int().is_none());
    assert!(dt_bool_ref.as_bool().unwrap().nullable());
    assert_eq!(dt_bool.to_sexpr(), "(Bool (nullable true))");
    assert_eq!(dt_bool_ref.to_sexpr(), "(Bool (nullable true))");

    let lit_num: arena::LiteralMut<'_> =
        arena::Literal::number(&arena, sp1, ArenaStr::from_str("3.14"));
    lit_num.set_span(sp2);
    let lit_num_owned = lit_num.to_owned();
    let lit_num_ref = LiteralRef::from(&lit_num_owned);
    assert_eq!((&*lit_num).to_sexpr(), "(Number (text \"3.14\"))");
    assert_eq!(lit_num_owned.to_sexpr(), "(Number (text \"3.14\"))");
    assert_eq!(lit_num_ref.to_sexpr(), "(Number (text \"3.14\"))");
    assert_eq!(lit_num_ref.kind(), LiteralKind::Number);
    assert_eq!(lit_num_ref.as_number().unwrap().text(), "3.14");
    assert!(lit_num_ref.as_string().is_none());
    assert!(lit_num_ref.as_null().is_none());

    let mut lit_str = owned::Literal::String(Box::new(owned::literal::String {
        span: sp1,
        value: "a\"b\\c\td\r\n\x07".into(),
    }));
    lit_str.set_span(sp2);
    assert_eq!(lit_str.to_sexpr(), "(String (value \"a\\\"b\\\\c\\td\\r\\n\\u{7}\"))");
    assert_eq!(LiteralRef::from(&lit_str).kind(), LiteralKind::String);
    assert_eq!(LiteralRef::from(&lit_str).as_string().unwrap().value(), "a\"b\\c\td\r\n\x07");

    let lit_null: arena::LiteralRef<'_> = arena::Literal::null(&arena, sp1);
    assert_eq!(lit_null.to_sexpr(), "Null");
    assert_eq!(
        lit_null.to_owned(),
        owned::Literal::Null(Box::new(owned::literal::Null { span: sp2 }))
    );
    let lit_null_ref = LiteralRef::from(lit_null);
    assert_eq!(lit_null_ref.kind(), LiteralKind::Null);
    assert_eq!(lit_null_ref.as_null().unwrap().span(), sp1);
}

#[test]
fn arena_and_owned_trees_equality_conversion_and_sexpr() {
    let arena = Arena::new();
    let arena_expr = build_arena_expr(&arena, span_at(1, 50));
    let arena_shifted = build_arena_expr(&arena, span_at(100, 200));
    let owned_expr = build_owned_expr(unknown_span());

    assert_eq!(arena_expr, arena_shifted);
    assert_eq!(arena_expr.to_owned(), owned_expr);
    assert_eq!(owned_expr.to_arena(&arena), arena_expr);

    let mut owned_diff = build_owned_expr(unknown_span());
    if let owned::Expr::Case(case_payload) = &mut owned_diff {
        case_payload.r#else = None;
    }
    assert_ne!(owned_expr, owned_diff);

    owned_diff.set_span(span_at(5, 9));
    assert_eq!(ExprRef::from(&owned_diff).span(), span_at(5, 9));

    let wt_arena: arena::WhenThenRef<'_> = arena::WhenThen::new(
        &arena,
        a_ident(&arena, span_at(1, 2), &["k"]),
        a_number(&arena, span_at(3, 4), "9"),
        OptEnum::some(BinOp::Add),
    );
    let wt_owned = owned::WhenThen {
        when: Box::new(o_ident(unknown_span(), &["k"])),
        then: Box::new(o_number(unknown_span(), "9")),
        op: Some(BinOp::Add),
    };
    assert_eq!(wt_arena.to_owned(), wt_owned);
    assert_eq!(wt_owned.to_arena(&arena), wt_arena);
    let wt_sexpr = "(WhenThen (when (Identifier (parts [\"k\"]))) (then (Literal (value (Number (text \"9\"))))) (op Add))";
    assert_eq!(wt_arena.to_sexpr(), wt_sexpr);
    assert_eq!(wt_owned.to_sexpr(), wt_sexpr);
    assert_eq!(WhenThenRef::from(wt_arena).to_sexpr(), wt_sexpr);

    let expected_sexpr = concat!(
        "(Case",
        " (operand (Identifier (parts [\"x\"])))",
        " (cases [",
        "(WhenThen",
        " (when (BinaryOp (left (Identifier (parts [\"t\" \"a\"]))) (op Eq) (right (Literal (value (Number (text \"1\")))))))",
        " (then (Cast (e (BinaryOp (left (Identifier (parts [\"b\"]))) (op Sub) (right (Literal (value (Number (text \"2\"))))))) (to (Int (unsigned true) (width 64))) (notes [\"fast\" \"checked\"]) (flags [10 20]) (ops [Add Sub])))",
        " (op Add)",
        ") ",
        "(WhenThen",
        " (when (Identifier (parts [\"c\"])))",
        " (then (Literal (value (String (value \"ok\\n\")))))",
        ")",
        "])",
        " (else (Cast (e (Literal (value Null))) (to (Bool (nullable true)))))",
        ")"
    );

    assert_eq!(arena_expr.to_sexpr(), expected_sexpr);
    assert_eq!(owned_expr.to_sexpr(), expected_sexpr);
    assert_eq!(ExprRef::from(&owned_expr).to_sexpr(), expected_sexpr);

    let bare_ident = a_ident(&arena, unknown_span(), &[]);
    assert_eq!(bare_ident.to_sexpr(), "Identifier");

    let bare_case: arena::ExprRef<'_> = arena::expr::Case::default().alloc(&arena);
    assert_eq!(bare_case.to_sexpr(), "Case");
}

fn inspect_case_tree(root: ExprRef<'_>) {
    assert_eq!(root.kind(), ExprKind::Case);
    assert!(root.as_identifier().is_none());
    assert!(root.as_literal().is_none());
    assert!(root.as_binary_op().is_none());
    assert!(root.as_cast().is_none());

    let case = root.as_case().expect("root is a Case");
    let operand = case.operand().expect("has operand");
    assert_eq!(operand.kind(), ExprKind::Identifier);
    let op_parts: Vec<&str> = operand.as_identifier().unwrap().parts().iter().collect();
    assert_eq!(op_parts, ["x"]);

    let cases: WhenThenList<'_> = case.cases();
    assert!(!cases.is_empty());
    assert_eq!(cases.len(), 2);
    assert_eq!(cases.iter().len(), 2);
    assert!(cases.get(2).is_none());
    assert_eq!(
        cases.to_sexpr(),
        concat!(
            "[",
            "(WhenThen",
            " (when (BinaryOp (left (Identifier (parts [\"t\" \"a\"]))) (op Eq) (right (Literal (value (Number (text \"1\")))))))",
            " (then (Cast (e (BinaryOp (left (Identifier (parts [\"b\"]))) (op Sub) (right (Literal (value (Number (text \"2\"))))))) (to (Int (unsigned true) (width 64))) (notes [\"fast\" \"checked\"]) (flags [10 20]) (ops [Add Sub])))",
            " (op Add)",
            ") ",
            "(WhenThen",
            " (when (Identifier (parts [\"c\"])))",
            " (then (Literal (value (String (value \"ok\\n\")))))",
            ")",
            "]"
        )
    );

    let wt0: WhenThenRef<'_> = cases.get(0).unwrap();
    assert_eq!(wt0.op(), Some(BinOp::Add));
    let bin = wt0.when().as_binary_op().unwrap();
    assert_eq!(bin.op(), BinOp::Eq);
    let lhs_parts: Vec<&str> = bin.left().as_identifier().unwrap().parts().iter().collect();
    assert_eq!(lhs_parts, ["t", "a"]);
    assert_eq!(
        bin.right()
            .as_literal()
            .unwrap()
            .value()
            .as_number()
            .unwrap()
            .text(),
        "1"
    );

    let cast1 = wt0.then().as_cast().unwrap();
    assert_eq!(cast1.e().as_binary_op().unwrap().op(), BinOp::Sub);
    let dt_int = cast1.to().as_int().unwrap();
    assert!(!dt_int.nullable());
    assert_eq!(dt_int.unsigned(), Some(true));
    assert_eq!(dt_int.width(), Some(64));

    let notes = cast1.notes();
    assert!(!notes.is_empty());
    assert_eq!(notes.len(), 2);
    assert_eq!(notes.get(0), Some("fast"));
    assert_eq!(notes.get(1), Some("checked"));
    assert_eq!(notes.get(2), None);
    let notes_vec: Vec<&str> = notes.into_iter().collect();
    assert_eq!(notes_vec, ["fast", "checked"]);
    assert_eq!(notes.to_sexpr(), "[\"fast\" \"checked\"]");
    assert_eq!(cast1.flags(), &[10, 20]);
    assert_eq!(cast1.ops(), &[BinOp::Add, BinOp::Sub]);

    let collected: Vec<WhenThenRef<'_>> = cases.into_iter().collect();
    assert_eq!(collected.len(), 2);
    let wt1 = collected[1];
    assert_eq!(wt1.op(), None);
    assert_eq!(
        wt1.then()
            .as_literal()
            .unwrap()
            .value()
            .as_string()
            .unwrap()
            .value(),
        "ok\n"
    );

    let else_expr = case.r#else().expect("has else");
    match else_expr.view() {
        ExprView::Cast(c) => {
            assert!(c.notes().is_empty());
            assert!(c.flags().is_empty());
            assert!(c.ops().is_empty());
            assert_eq!(c.e().as_literal().unwrap().value().kind(), LiteralKind::Null);
            match c.to().view() {
                DataTypeView::Bool(b_view) => assert!(b_view.nullable()),
                DataTypeView::Int(_) => panic!("expected Bool data type"),
            }
        }
        _ => panic!("expected Cast in else branch"),
    }
}

#[test]
fn views_api_runs_identically_over_arena_and_owned_trees() {
    let arena = Arena::new();
    let arena_expr = build_arena_expr(&arena, span_at(1, 50));
    let owned_expr = build_owned_expr(span_at(1, 50));

    inspect_case_tree(ExprRef::from(arena_expr));
    inspect_case_tree(ExprRef::from(&owned_expr));

    let arena_file: arena::FileRef<'_> = arena::File::new(
        &arena,
        arena_list![in &arena; arena_expr],
        arena_list![in &arena; span_at(1, 50)],
    );
    let owned_file = owned::File {
        exprs: vec![owned_expr],
        spans: vec![span_at(1, 50)],
    };
    assert_eq!(arena_file.to_owned(), owned_file);
    assert_eq!(owned_file.to_arena(&arena), arena_file);
    assert_eq!(arena_file.to_sexpr(), owned_file.to_sexpr());

    let file_ref = FileRef::from(arena_file);
    assert_eq!(file_ref.exprs().len(), 1);
    assert_eq!(file_ref.spans(), &[span_at(1, 50)]);
    inspect_case_tree(file_ref.exprs().get(0).unwrap());
}

fn mini_sql_dialect_cdylib() -> std::path::PathBuf {
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::OnceLock;

    static CDYLIB: OnceLock<PathBuf> = OnceLock::new();
    CDYLIB
        .get_or_init(|| {
            let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let child_manifest = manifest_dir.join("../mini-sql-dialect/Cargo.toml");
            let exe = std::env::current_exe().expect("test executable path");
            let outer_target = exe
                .parent()
                .and_then(|p| p.parent())
                .expect("target/<profile>/deps parent");
            let child_target = outer_target.join("mini-sql-dialect-target");

            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
            let status = Command::new(cargo)
                .args(["build", "--manifest-path"])
                .arg(&child_manifest)
                .arg("--target-dir")
                .arg(&child_target)
                .arg("--offline")
                .status()
                .expect("failed to invoke cargo build for mini-sql-dialect");
            assert!(status.success(), "building mini-sql-dialect cdylib failed");

            let dylib_name = format!(
                "{}mini_sql_dialect{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            );
            child_target.join("debug").join(dylib_name)
        })
        .clone()
}

fn child_node<'t>(node: dbt_asdl::Node<'t>, field: &str) -> dbt_asdl::Node<'t> {
    match node.field(field) {
        Some(dbt_asdl::Value::Node(n)) => n,
        _ => panic!("expected Node for field '{field}'"),
    }
}

fn assert_slice_within(slice: &str, buf_start: usize, buf_end: usize) {
    let ptr = slice.as_ptr() as usize;
    assert!(
        ptr >= buf_start && ptr + slice.len() <= buf_end,
        "expected slice {slice:?} ({ptr:#x}..{:#x}) to lie within caller buffer ({buf_start:#x}..{buf_end:#x})",
        ptr + slice.len()
    );
}

#[test]
fn flat_abi_loads_cdylib_and_exercises_tree_across_boundary() {
    use dbt_asdl::{
        DiagnosticSeverity, Dialect, DialectBundle, LoadError, ParseOptions, ParseStatus, Value,
    };
    use gen_flat::{DataTypeTag, StableNodeExt};

    let dylib_path = mini_sql_dialect_cdylib();

    match unsafe {
        Dialect::load(std::path::Path::new("/nonexistent/libfoo.so"), "mini", gen_flat::ABI_VERSION)
    } {
        Err(LoadError::Open(_)) => {}
        Err(other) => panic!("expected LoadError::Open, got {other:?}"),
        Ok(_) => panic!("expected LoadError::Open"),
    }

    match unsafe { Dialect::load(&dylib_path, "nosuch", gen_flat::ABI_VERSION) } {
        Err(LoadError::MissingSymbol(sym)) => assert_eq!(sym, "sql_dialect_nosuch"),
        Err(other) => panic!("expected LoadError::MissingSymbol, got {other:?}"),
        Ok(_) => panic!("expected LoadError::MissingSymbol"),
    }

    let dialect = unsafe { Dialect::load(&dylib_path, "mini", gen_flat::ABI_VERSION) }
        .expect("load mini-sql-dialect shared library");
    assert_eq!(dialect.name(), "mini");
    assert_eq!(dialect.dialect_version(), "0.1.0");
    assert_eq!(dialect.runtime_abi_version(), dbt_asdl::RUNTIME_ABI_VERSION);
    assert_eq!(dialect.abi_version(), gen_flat::ABI_VERSION);
    assert_eq!(dialect.schema_hash(), gen_flat::SCHEMA_HASH);
    assert_eq!(dialect.module_name(), "MiniSql");

    let bundle = unsafe { DialectBundle::load(&dylib_path, "sql_dialects") }
        .expect("load dialect bundle from cdylib");
    assert_eq!(bundle.runtime_abi_version(), dbt_asdl::RUNTIME_ABI_VERSION);
    assert_eq!(bundle.len(), 3);
    let bundle_names: Vec<&str> = bundle.descriptors().into_iter().map(|d| d.name()).collect();
    assert_eq!(bundle_names, ["mini", "legacy", "v2"]);
    assert!(matches!(
        bundle.lookup("nosuch", gen_flat::ABI_VERSION),
        Err(LoadError::MissingSymbol(_))
    ));
    let bundled_mini = bundle
        .lookup("mini", gen_flat::ABI_VERSION)
        .expect("bundle lookup returns validated mini dialect");
    assert_eq!(bundled_mini.schema_hash(), dialect.schema_hash());

    match dialect.parse("") {
        Err(e) => {
            assert_eq!(e.status(), ParseStatus::Error);
            assert_eq!(e.message(), "empty input");
        }
        Ok(_) => panic!("expected empty input error"),
    }
    match dialect.parse("bogus") {
        Err(e) => {
            assert_eq!(e.status(), ParseStatus::Error);
            assert_eq!(e.message(), "unsupported query mode: bogus");
        }
        Ok(_) => panic!("expected unsupported query mode error"),
    }
    match dialect.parse("panic") {
        Err(e) => {
            assert_eq!(e.status(), ParseStatus::Panic);
            assert_eq!(e.message(), "panic in parse");
        }
        Ok(_) => panic!("expected panic in parse error"),
    }

    let warn_tree = dialect.parse("warn").expect("warnings still succeed");
    assert_eq!(warn_tree.status(), ParseStatus::Ok);
    assert!(warn_tree.has_root());
    assert_eq!(warn_tree.diagnostics().len(), 2);
    let wd0 = warn_tree.diagnostics().get(0).unwrap();
    assert_eq!(wd0.severity(), DiagnosticSeverity::Warning);
    assert_eq!(wd0.code(), 1001);
    assert_eq!(wd0.message(), "deprecated cast syntax");
    assert_eq!(wd0.span().start.lineno.get(), Some(1));
    assert_eq!(wd0.span().end.col_offset.get(), Some(4));
    let wd1 = warn_tree.diagnostics().get(1).unwrap();
    assert_eq!(wd1.severity(), DiagnosticSeverity::Note);
    assert_eq!(wd1.message(), "prefer explicit type width");

    let partial_err = dialect
        .parse("partial")
        .expect_err("fallible parse rejects error-recovered partial trees");
    assert_eq!(partial_err.status(), ParseStatus::Error);
    assert_eq!(partial_err.message(), "recovered syntax error");
    let partial_tree = dialect.parse_with_options("partial", ParseOptions::new());
    assert_eq!(partial_tree.status(), ParseStatus::Error);
    assert!(partial_tree.has_root());
    assert_eq!(partial_tree.diagnostics().len(), 1);
    assert_eq!(partial_tree.diagnostics().get(0).unwrap().code(), 2001);
    assert_eq!(partial_tree.root().type_name(), "file");

    let multi_err = dialect.parse("multi_err").expect_err("multi_err fails");
    assert_eq!(multi_err.status(), ParseStatus::Error);
    assert_eq!(multi_err.diagnostics().len(), 2);
    assert_eq!(multi_err.diagnostics()[0].code, 3001);
    assert_eq!(multi_err.diagnostics()[1].code, 3002);

    let alloc_tree =
        dialect.parse_with_options("big", ParseOptions::new().with_max_arena_bytes(512));
    assert_eq!(alloc_tree.status(), ParseStatus::AllocLimit);
    assert!(!alloc_tree.has_root());
    assert_eq!(alloc_tree.diagnostics().len(), 1);

    let copied_tree: Tree<'static> = {
        let ephemeral = String::from("db SELECT 9");
        let ep_start = ephemeral.as_ptr() as usize;
        let ep_end = ep_start + ephemeral.len();
        let t = dialect
            .parse_copy(&ephemeral)
            .expect("cdylib parse_copy succeeds");
        assert!(t.has_copied_input());
        let root_ref = t.as_root::<arena::File<'_>>().expect("exact cast");
        if let arena::Expr::Cast(c1) = root_ref.exprs[1]
            && let arena::Expr::Identifier(id) = c1.e
        {
            let ptr = id.parts[0].as_str().as_ptr() as usize;
            assert!(ptr < ep_start || ptr >= ep_end);
        } else {
            panic!("expected Cast(Identifier)");
        }
        t
    };
    let copied_raw = copied_tree
        .into_raw()
        .expect("cdylib parse_copy static tree converts to raw");
    let adopted_copied = unsafe { Tree::<'static>::from_raw(copied_raw) }.unwrap();
    assert_eq!(adopted_copied.root().type_name(), "file");
    assert!(matches!(
        unsafe { Tree::from_raw(std::ptr::null_mut()) },
        Err(dbt_asdl::AbiError::NullTree)
    ));

    let sql = String::from("db SELECT 1");
    let sql_start = sql.as_ptr() as usize;
    let sql_end = sql_start + sql.len();

    let tree_from_arena = dialect.parse(&sql).expect("parse directly into Arena");
    let tree_from_owned = dialect
        .parse("owned")
        .expect("parse via owned::File::to_arena");

    assert_eq!(tree_from_arena.runtime_abi_version(), dbt_asdl::RUNTIME_ABI_VERSION);
    assert_eq!(tree_from_arena.abi_version(), gen_flat::ABI_VERSION);
    assert_eq!(tree_from_arena.schema_hash(), dialect.schema_hash());
    assert_eq!(tree_from_owned.runtime_abi_version(), dbt_asdl::RUNTIME_ABI_VERSION);
    assert_eq!(tree_from_owned.abi_version(), gen_flat::ABI_VERSION);
    assert_eq!(tree_from_owned.schema_hash(), dialect.schema_hash());

    let expected_sexpr = concat!(
        "(File",
        " (exprs [",
        "(Cast",
        " (e (Case",
        " (operand (Identifier (parts [\"db\" \"users\" \"id\"])))",
        " (cases [",
        "(WhenThen",
        " (when (BinaryOp (left (Identifier (parts [\"db\" \"users\" \"id\"]))) (op Eq) (right (Literal (value (Number (text \"42\")))))))",
        " (then (Literal (value (String (value \"ok\\n\\\"1\\\"\")))))",
        " (op Add)",
        ") ",
        "(WhenThen",
        " (when (Identifier (parts [\"db\" \"users\" \"id\"])))",
        " (then (Literal (value (Number (text \"42\")))))",
        ")",
        "])",
        " (else (Literal (value Null)))",
        "))",
        " (to (Int (nullable true) (unsigned false) (width 64)))",
        " (notes [\"narrow\" \"checked\"])",
        " (flags [10 20])",
        " (ops [Add Sub])",
        ") ",
        "(Cast",
        " (e (Identifier (parts [\"db\" \"users\" \"id\"])))",
        " (to Bool)",
        ")",
        "])",
        ")"
    );

    assert_eq!(tree_from_arena.to_sexpr(), expected_sexpr);
    assert_eq!(tree_from_owned.to_sexpr(), expected_sexpr);

    let fast_root: arena::FileRef<'_> = tree_from_arena
        .as_root::<arena::File<'_>>()
        .expect("exact schema fast cast succeeds");
    assert_eq!(fast_root.exprs.len(), 2);
    assert_eq!(fast_root.spans.len(), 2);
    if let arena::Expr::Cast(c1) = fast_root.exprs[1]
        && let arena::Expr::Identifier(id) = c1.e
    {
        assert_eq!(id.parts[0].as_str(), "db");
        assert_slice_within(id.parts[0].as_str(), sql_start, sql_end);
    } else {
        panic!("expected second expr to be Cast(Identifier)");
    }

    for (is_zero_copy, tree) in [(true, &tree_from_arena), (false, &tree_from_owned)] {
        let root = tree.root();
        assert_eq!(root.type_name(), "file");
        assert_eq!(root.kind(), None);
        assert_eq!(root.kind_id(), None);
        assert!(root.field("nonexistent").is_none());
        assert!(root.as_data_type().is_none());
        assert!(root.as_when_then().is_none());

        let Some(Value::Seq(exprs)) = root.field("exprs") else {
            panic!("expected exprs sequence");
        };
        assert!(!exprs.is_empty());
        assert_eq!(exprs.len(), 2);
        assert!(exprs.get(2).is_none());
        assert_eq!(exprs.elem_type(), tree.type_by_name("expr").unwrap());
        assert_eq!(root.fields().len(), 2);
        assert!(root.field_at(0).is_some());
        assert!(root.field_at(2).is_none());

        let Some(Value::Node(cast0)) = exprs.get(0) else {
            panic!("expected first expr node");
        };
        assert_eq!(cast0.type_name(), "expr");
        assert_eq!(cast0.kind(), Some("Cast"));
        assert_eq!(cast0.kind_id(), tree.kind_by_name("Cast"));
        assert!(tree.kind_by_name("NoSuchCtor").is_none());

        let Some(Value::Seq(notes)) = cast0.field("notes") else {
            panic!("expected notes sequence");
        };
        let note_strs: Vec<&str> = notes
            .iter()
            .map(|v| match v {
                Value::Str(s) => s,
                _ => panic!("expected Str in notes"),
            })
            .collect();
        assert_eq!(note_strs, ["narrow", "checked"]);

        let Some(Value::Seq(flags)) = cast0.field("flags") else {
            panic!("expected flags sequence");
        };
        assert_eq!(flags.elem_type(), tree.type_by_name("int").unwrap());
        let flag_ints: Vec<i32> = flags
            .iter()
            .map(|v| match v {
                Value::Int(n) => n,
                _ => panic!("expected Int in flags"),
            })
            .collect();
        assert_eq!(flag_ints, [10, 20]);

        let Some(Value::Seq(ops)) = cast0.field("ops") else {
            panic!("expected ops sequence");
        };
        assert_eq!(ops.elem_type(), tree.type_by_name("bin_op").unwrap());
        let op_names: Vec<&str> = ops
            .iter()
            .map(|v| match v {
                Value::SimpleSum(ty, tag) => tree.simple_variant_name(ty, tag).unwrap(),
                _ => panic!("expected SimpleSum in ops"),
            })
            .collect();
        assert_eq!(op_names, ["Add", "Sub"]);

        let to0 = child_node(cast0, "to");
        assert_eq!(to0.type_name(), "data_type");
        assert_eq!(to0.kind(), Some("Int"));
        assert!(matches!(to0.field("nullable"), Some(Value::Bool(true))));
        assert!(matches!(to0.field("unsigned"), Some(Value::Bool(false))));
        assert!(matches!(to0.field("width"), Some(Value::Byte(64))));

        let dt0 = to0.as_data_type().expect("@stable data_type projection");
        assert_eq!(dt0.node().as_ptr(), to0.as_ptr());
        assert_eq!(dt0.tag(), Some(DataTypeTag::Int));
        assert!(dt0.as_bool().is_none());
        let dt0_int = dt0.as_int().expect("Int payload");
        assert!(dt0_int.nullable);
        assert_eq!(dt0_int.unsigned.get(), Some(false));
        assert_eq!(dt0_int.width.get(), Some(64));
        assert_eq!(dt0_int.span.start.index.get(), Some(44));

        let case_node = child_node(cast0, "e");
        assert_eq!(case_node.kind(), Some("Case"));
        let operand = child_node(case_node, "operand");
        assert_eq!(operand.kind(), Some("Identifier"));
        let Some(Value::Seq(parts)) = operand.field("parts") else {
            panic!("expected parts sequence");
        };
        let part_strs: Vec<&str> = parts
            .iter()
            .map(|v| match v {
                Value::Str(s) => s,
                _ => panic!("expected Str in parts"),
            })
            .collect();
        assert_eq!(part_strs, ["db", "users", "id"]);
        if is_zero_copy {
            assert_slice_within(part_strs[0], sql_start, sql_end);
        }

        let Some(Value::Seq(cases)) = case_node.field("cases") else {
            panic!("expected cases sequence");
        };
        assert_eq!(cases.len(), 2);

        let Some(Value::Node(wt0_node)) = cases.get(0) else {
            panic!("expected wt0 node");
        };
        assert_eq!(wt0_node.type_name(), "when_then");
        assert_eq!(wt0_node.kind(), None);
        let Some(Value::SimpleSum(op_ty, op_tag)) = wt0_node.field("op") else {
            panic!("expected SimpleSum for wt0.op");
        };
        assert_eq!(tree.simple_variant_name(op_ty, op_tag), Some("Add"));

        let wt0_proj = wt0_node
            .as_when_then()
            .expect("@stable when_then projection");
        assert_eq!(wt0_proj.op.get(), Some(BinOp::Add));

        let when0 = unsafe { tree.port_node(wt0_proj.when) }.expect("when PortRef resolves");
        assert_eq!(when0.kind(), Some("BinaryOp"));
        let Some(Value::SimpleSum(bin_ty, bin_tag)) = when0.field("op") else {
            panic!("expected SimpleSum for BinaryOp.op");
        };
        assert_eq!(tree.simple_variant_name(bin_ty, bin_tag), Some("Eq"));
        let then0 = unsafe { tree.port_node(wt0_proj.then) }.expect("then PortRef resolves");
        assert_eq!(then0.kind(), Some("Literal"));

        let Some(Value::Node(wt1_node)) = cases.get(1) else {
            panic!("expected wt1 node");
        };
        assert!(matches!(wt1_node.field("op"), Some(Value::None)));
        let wt1_proj = wt1_node
            .as_when_then()
            .expect("@stable when_then projection");
        assert_eq!(wt1_proj.op.get(), None);

        let Some(Value::Node(cast1)) = exprs.get(1) else {
            panic!("expected second expr node");
        };
        let to1 = child_node(cast1, "to");
        let dt1 = to1.as_data_type().expect("@stable data_type projection");
        assert_eq!(dt1.tag(), Some(DataTypeTag::Bool));
        assert!(dt1.as_int().is_none());
        let dt1_bool = dt1.as_bool().expect("Bool payload");
        assert!(!dt1_bool.nullable);

        let Some(Value::Seq(spans)) = root.field("spans") else {
            panic!("expected spans sequence");
        };
        assert_eq!(spans.len(), 2);
        let Some(Value::Node(span0)) = spans.get(0) else {
            panic!("expected span0 node");
        };
        let start0 = child_node(span0, "start");
        assert!(matches!(start0.field("lineno"), Some(Value::Int(1))));
        assert!(matches!(start0.field("col_offset"), Some(Value::Int(0))));
        assert!(matches!(start0.field("index"), Some(Value::Long(0))));

        let Some(Value::Node(span1)) = spans.get(1) else {
            panic!("expected span1 node");
        };
        let start1 = child_node(span1, "start");
        assert!(matches!(start1.field("lineno"), Some(Value::None)));
        assert!(matches!(start1.field("col_offset"), Some(Value::None)));
        assert!(matches!(start1.field("index"), Some(Value::None)));
    }

    let owned_sql = String::from("catalog SELECT 2");
    let owned_start = owned_sql.as_ptr() as usize;
    let owned_end = owned_start + owned_sql.len();
    let owned_tree: Tree<'static> = dialect
        .parse_owned(owned_sql)
        .expect("parse_owned across cdylib succeeds");
    let Some(Value::Seq(owned_exprs)) = owned_tree.root().field("exprs") else {
        panic!("expected exprs seq");
    };
    let Some(Value::Node(owned_cast1)) = owned_exprs.get(1) else {
        panic!("expected cast1");
    };
    let owned_ident = child_node(owned_cast1, "e");
    let Some(Value::Seq(owned_parts)) = owned_ident.field("parts") else {
        panic!("expected parts seq");
    };
    let Some(Value::Str(first_part)) = owned_parts.get(0) else {
        panic!("expected first part Str");
    };
    assert_eq!(first_part, "catalog");
    assert_slice_within(first_part, owned_start, owned_end);

    let freeze = gen_flat::freeze_stable_layout();
    assert!(freeze.starts_with("abi_version: 1\n"));
    assert!(freeze.contains("type data_type: sum\n"));
    assert!(freeze.contains("type when_then: product size "));
    assert!(freeze.contains("when: Port<expr> @"));
    assert!(freeze.contains("then: Port<expr> @"));
    assert!(freeze.contains("op: OptEnum<bin_op(u8)> @"));
    assert!(freeze.contains("type code_location: product (inline in a stable field) size "));
    assert!(freeze.contains("type span: product (inline in a stable field) size "));
    assert!(freeze.contains("type bin_op: simple_sum (referenced by a stable field)\n"));
    assert!(freeze.contains("variant 0: Int size "));
    assert!(freeze.contains("nullable: bool @"));
    assert!(freeze.contains("unsigned: OptBool @"));
    assert!(freeze.contains("width: OptByte @"));
    assert_eq!(std::mem::size_of::<CodeLocation>(), 16);
}

#[test]
fn flat_abi_version_drift_and_incompatible_version_refusal() {
    use dbt_asdl::{AbiError, Dialect, LoadError, Value};
    use gen_flat::{DataTypeTag, StableNodeExt};

    let dylib_path = mini_sql_dialect_cdylib();

    match unsafe { Dialect::load(&dylib_path, "v2", gen_flat::ABI_VERSION) } {
        Err(LoadError::Abi(AbiError::AbiVersion { found, expected })) => {
            assert_eq!(found, 2);
            assert_eq!(expected, 1);
        }
        Err(other) => panic!("expected AbiError::AbiVersion, got {other:?}"),
        Ok(_) => panic!("expected version 2 library to be refused by version 1 host"),
    }

    let v2_dialect = unsafe { Dialect::load(&dylib_path, "v2", 2) }
        .expect("load v2 dialect when expecting ABI version 2");
    assert_eq!(v2_dialect.abi_version(), 2);

    let current = unsafe { Dialect::load(&dylib_path, "mini", gen_flat::ABI_VERSION) }.unwrap();
    let legacy = unsafe { Dialect::load(&dylib_path, "legacy", gen_flat::ABI_VERSION) }
        .expect("host built from newer .asdl loads dialect built from older compatible .asdl");

    assert_eq!(legacy.abi_version(), gen_flat::ABI_VERSION);
    assert_ne!(legacy.schema_hash(), current.schema_hash());

    let legacy_sql = String::from("SELECT col");
    let legacy_start = legacy_sql.as_ptr() as usize;
    let legacy_end = legacy_start + legacy_sql.len();

    let tree = legacy
        .parse(&legacy_sql)
        .expect("parse with legacy dialect");
    assert_eq!(tree.abi_version(), gen_flat::ABI_VERSION);
    assert_eq!(tree.schema_hash(), legacy.schema_hash());
    assert!(
        tree.as_root::<arena::File<'_>>().is_none(),
        "exact-schema fast cast must refuse a drifted schema"
    );

    let expected_legacy_sexpr = concat!(
        "(File (exprs [(Cast",
        " (e (Case (cases [(WhenThen",
        " (when (Paren (inner (Identifier (parts [\"col\"])))))",
        " (then (Literal (value (Boolean (val true)))))",
        " (op Eq))])))",
        " (to (Int (nullable true) (unsigned true) (width 32)))",
        " (legacy_hint \"v1-hint\"))]))"
    );
    assert_eq!(tree.to_sexpr(), expected_legacy_sexpr);

    let root = tree.root();
    let Some(Value::Seq(exprs)) = root.field("exprs") else {
        panic!("expected exprs sequence");
    };
    let Some(Value::Node(cast)) = exprs.get(0) else {
        panic!("expected Cast node");
    };
    assert_eq!(cast.kind(), Some("Cast"));

    assert!(cast.field("notes").is_none());
    assert!(matches!(cast.field("legacy_hint"), Some(Value::Str("v1-hint"))));

    assert!(tree.kind_by_name("Paren").is_some());
    assert!(tree.kind_by_name("Boolean").is_some());
    assert!(tree.kind_by_name("Null").is_none());

    let case_node = child_node(cast, "e");
    let Some(Value::Seq(cases)) = case_node.field("cases") else {
        panic!("expected cases sequence");
    };
    let Some(Value::Node(wt_node)) = cases.get(0) else {
        panic!("expected WhenThen node");
    };

    let wt_proj = wt_node
        .as_when_then()
        .expect("@stable when_then projection works across drifted schema");
    assert_eq!(wt_proj.op.get(), Some(BinOp::Eq));

    let when_node =
        unsafe { tree.port_node(wt_proj.when) }.expect("when PortRef resolves across drift");
    assert_eq!(when_node.kind(), Some("Paren"));
    let inner = child_node(when_node, "inner");
    assert_eq!(inner.kind(), Some("Identifier"));
    let Some(Value::Seq(parts)) = inner.field("parts") else {
        panic!("expected parts seq");
    };
    let Some(Value::Str(col_str)) = parts.get(0) else {
        panic!("expected col Str");
    };
    assert_eq!(col_str, "col");
    assert_slice_within(col_str, legacy_start, legacy_end);

    let then_node =
        unsafe { tree.port_node(wt_proj.then) }.expect("then PortRef resolves across drift");
    let lit_node = child_node(then_node, "value");
    assert_eq!(lit_node.kind(), Some("Boolean"));
    assert!(matches!(lit_node.field("val"), Some(Value::Bool(true))));

    let to_node = child_node(cast, "to");
    let dt = to_node
        .as_data_type()
        .expect("@stable data_type projection works across drifted schema");
    assert_eq!(dt.tag(), Some(DataTypeTag::Int));
    let dt_int = dt.as_int().expect("Int payload");
    assert!(dt_int.nullable);
    assert_eq!(dt_int.unsigned.get(), Some(true));
    assert_eq!(dt_int.width.get(), Some(32));

    let legacy_ports = legacy
        .bind(&gen_flat::STABLE_SPEC)
        .expect("legacy dialect binds against host @stable subset");
    let current_ports = current
        .bind(&gen_flat::STABLE_SPEC)
        .expect("current dialect binds against host @stable subset");
    let bound_when = unsafe { tree.port_node_bound(&legacy_ports, wt_proj.when) }
        .expect("O(1) bound port resolution works across drifted schema");
    assert_eq!(bound_when.kind(), Some("Paren"));
    assert!(
        unsafe { tree.port_node_bound(&current_ports, wt_proj.when) }.is_none(),
        "PortTable from a different schema hash must be refused"
    );

    // If a v2 dialect with a mutated @stable layout forged ABI_VERSION=1, bind_schema rejects it.
    let v2 = &v2_dialect;
    let mut forged_v2_schema = *v2.schema();
    forged_v2_schema.abi_version = gen_flat::ABI_VERSION;
    let drift_err = unsafe { gen_flat::bind_schema(&forged_v2_schema) }
        .expect_err("forged v2 schema with mutated data_type::Int must be rejected at load time");
    assert!(
        drift_err.contains("`data_type`.Int")
            && drift_err.contains("expected 4 fields, schema has 5"),
        "expected data_type.Int layout error, got: {drift_err}"
    );
}

#[repr(C)]
#[derive(Debug, Default, PartialEq, Eq)]
struct CppTreeReport {
    runtime_abi_version: u32,
    abi_version: u32,
    schema_hash: u64,
    expr_count: u32,
    span_count: u32,
    note_count: u32,
    ident_part_count: u32,
    case_count: u32,
    number_value: i32,
    dt0_nullable: u8,
    dt0_unsigned: u8,
    dt0_width: u8,
    dt1_nullable: u8,
    span0_end_index: i64,
    span1_end_index: i64,
}

#[repr(C)]
#[derive(Debug, Default, PartialEq, Eq)]
struct CppWalkSummary {
    node_count: u32,
    ident_part_count: u32,
    number_sum: i64,
    binary_op_count: u32,
    cast_count: u32,
    when_then_count: u32,
    note_count: u32,
    location_index_sum: i64,
    cast_flag_sum: i64,
    cast_op_count: u32,
}

unsafe extern "C" {
    fn cpp_inspect_mini_sql_tree(
        raw: *mut dbt_asdl::FlatTree,
        out: *mut CppTreeReport,
        sexpr_buf: *mut u8,
        sexpr_cap: usize,
        sexpr_len: *mut usize,
    ) -> i32;

    fn cpp_walk_and_summarize(
        raw: *mut dbt_asdl::FlatTree,
        out: *mut CppWalkSummary,
        sexpr_buf: *mut u8,
        sexpr_cap: usize,
        sexpr_len: *mut usize,
    ) -> i32;
}

#[test]
fn flat_cpp_shim_inspects_cdylib_and_owned_roundtrip_trees() {
    let dylib_path = mini_sql_dialect_cdylib();
    let dialect = unsafe { dbt_asdl::Dialect::load(&dylib_path, "mini", gen_flat::ABI_VERSION) }
        .expect("load mini-sql-dialect shared library");

    let sql = "db SELECT 1";
    let expected_report = CppTreeReport {
        runtime_abi_version: dbt_asdl::RUNTIME_ABI_VERSION,
        abi_version: gen_flat::ABI_VERSION,
        schema_hash: gen_flat::SCHEMA_HASH,
        expr_count: 2,
        span_count: 2,
        note_count: 2,
        ident_part_count: 3,
        case_count: 2,
        number_value: 42,
        dt0_nullable: 1,
        dt0_unsigned: 0,
        dt0_width: 64,
        dt1_nullable: 0,
        span0_end_index: 65,
        span1_end_index: 80,
    };

    for input in [sql, "owned"] {
        let tree = dialect.parse(input).expect("dialect.parse succeeds");
        let expected_sexpr = tree.to_sexpr();
        let raw = tree.into_raw().expect("borrowed tree converts to raw");

        let mut report = CppTreeReport::default();
        let mut sexpr_buf = vec![0u8; 4096];
        let mut sexpr_len = 0usize;

        let rc = unsafe {
            cpp_inspect_mini_sql_tree(
                raw,
                &mut report,
                sexpr_buf.as_mut_ptr(),
                sexpr_buf.len(),
                &mut sexpr_len,
            )
        };
        assert_eq!(rc, 0, "C++ tree inspection failed with code {rc}");
        assert_eq!(report, expected_report);
        assert_eq!(
            std::str::from_utf8(&sexpr_buf[..sexpr_len]).expect("valid UTF-8"),
            expected_sexpr
        );
    }

    let owned_file = owned::File {
        exprs: vec![build_owned_expr(span_at(1, 50))],
        spans: vec![span_at(1, 50)],
    };
    let tree_direct = Tree::build::<arena::File<'_>>(sql, |arena, _src| {
        let e = build_arena_expr(arena, span_at(1, 50));
        arena::File::new(arena, arena_list![in arena; e], arena_list![in arena; span_at(1, 50)])
    });
    let tree_from_owned =
        Tree::build::<arena::File<'_>>(sql, |arena, _src| owned_file.to_arena(arena));
    let expected_sexpr = tree_direct.to_sexpr();
    assert_eq!(tree_from_owned.to_sexpr(), expected_sexpr);

    for tree in [tree_direct, tree_from_owned] {
        let raw = tree.into_raw().expect("borrowed tree converts to raw");
        let mut summary = CppWalkSummary::default();
        let mut sexpr_buf = vec![0u8; 4096];
        let mut sexpr_len = 0usize;

        let rc = unsafe {
            cpp_walk_and_summarize(
                raw,
                &mut summary,
                sexpr_buf.as_mut_ptr(),
                sexpr_buf.len(),
                &mut sexpr_len,
            )
        };
        assert_eq!(rc, 0, "C++ walk and summarize failed with code {rc}");
        assert_eq!(summary.ident_part_count, 5);
        assert_eq!(summary.number_sum, 3);
        assert_eq!(summary.binary_op_count, 2);
        assert_eq!(summary.cast_count, 2);
        assert_eq!(summary.when_then_count, 2);
        assert_eq!(summary.note_count, 2);
        assert_eq!(summary.cast_flag_sum, 30);
        assert_eq!(summary.cast_op_count, 2);
        assert!(summary.node_count > 20);
        assert_eq!(summary.location_index_sum, 20 * (1 + 50));
        assert_eq!(
            std::str::from_utf8(&sexpr_buf[..sexpr_len]).expect("valid UTF-8"),
            expected_sexpr
        );
    }
}
