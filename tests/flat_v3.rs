//! End-to-end tests for generated v3 pointer-based `gen_flat.rs` over `mini_sql.asdl`.

#![allow(missing_docs, dead_code)]

use dbt_asdl::{
    Arena, ArenaStr, Dialect, OptBool, OptByte, OptEnum, OptInt, OptLong, RUNTIME_ABI_VERSION,
    Tree, Value, arena_list, validate_schema,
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

fn span_at(start: i64, end: i64) -> Span {
    Span::new(
        CodeLocation::new(OptInt::some(1), OptInt::some(start as i32), OptLong::some(start)),
        CodeLocation::new(OptInt::some(1), OptInt::some(end as i32), OptLong::some(end)),
    )
}

fn parse_mini<'a>(arena: &'a Arena, sql: &'a str) -> Result<arena::FileRef<'a>, String> {
    if sql.trim().is_empty() {
        return Err("empty input".to_string());
    }
    if sql == "panic" {
        panic!("deliberate panic");
    }

    let first_tok = sql.split_whitespace().next().unwrap_or("");
    let ident_expr = arena::Expr::identifier(
        arena,
        span_at(0, first_tok.len() as i64),
        arena_list![
            in arena;
            ArenaStr::from_str(first_tok),
            arena.alloc_str("users"),
            arena.alloc_str("id"),
        ],
    );
    let num_lit = arena::Literal::number(arena, span_at(11, 13), arena.alloc_str("42"));
    let num_expr = arena::Expr::literal(arena, span_at(11, 13), num_lit);
    let cond = arena::Expr::binary_op(arena, span_at(0, 13), ident_expr, BinOp::Eq, num_expr);

    let str_lit = arena::Literal::string(arena, span_at(19, 25), arena.alloc_str("ok\n\"1\""));
    let then_expr = arena::Expr::literal(arena, span_at(19, 25), str_lit);

    let null_lit = arena::Literal::null(arena, span_at(31, 35));
    let else_expr = arena::Expr::literal(arena, span_at(31, 35), null_lit);

    let wt1 = arena::WhenThen::new(arena, cond, then_expr, OptEnum::some(BinOp::Add));
    let wt2 = arena::WhenThen::new(arena, ident_expr, num_expr, OptEnum::NONE);
    let case_expr = arena::Expr::case(
        arena,
        span_at(0, 40),
        Some(ident_expr),
        arena_list![in arena; &*wt1, &*wt2],
        Some(else_expr),
    );

    let int_ty =
        arena::DataType::int(arena, span_at(44, 50), true, OptBool::some(false), OptByte::some(64));
    let cast_int = arena::Expr::cast(
        arena,
        span_at(0, 51),
        case_expr,
        int_ty,
        arena_list![in arena; arena.alloc_str("narrow"), arena.alloc_str("checked")],
        arena_list![in arena; 10, 20, 30, 40],
        arena_list![in arena; BinOp::Add, BinOp::Sub],
    );

    let bool_ty = arena::DataType::bool(arena, span_at(60, 64), false);
    let cast_bool = arena::Expr::cast(
        arena,
        span_at(55, 65),
        ident_expr,
        bool_ty,
        arena_list![],
        arena_list![],
        arena_list![],
    );

    let extra_span = Span::new(
        CodeLocation::default(),
        CodeLocation::new(OptInt::some(2), OptInt::some(10), OptLong::some(80)),
    );

    let file = arena::File::new(
        arena,
        arena_list![in arena; &*cast_int, &*cast_bool],
        arena_list![in arena; span_at(0, 65), extra_span],
    );
    Ok(file)
}

mod exported_mini {
    use super::gen_flat::SCHEMA;
    use super::parse_mini;

    dbt_asdl::export_sql_dialect!(sql_dialect_mini_inproc, "mini_inproc", "3.0.0", parse_mini);
    dbt_asdl::export_sql_dialect!(sql_dialect_mini_alias, "mini_alias", "3.0.1", parse_mini);
}

#[test]
fn generated_schema_validates_and_roundtrips_via_tree_and_dialect() {
    use gen_flat::{DataTypeTag, StableNodeExt};

    assert_eq!(unsafe { validate_schema(&gen_flat::SCHEMA, gen_flat::ABI_VERSION) }, Ok(()));

    let sql = String::from("db SELECT 1");
    let sql_start = sql.as_ptr() as usize;
    let sql_end = sql_start + sql.len();

    let tree = Tree::try_build::<arena::File<'_>, String>(&sql, parse_mini)
        .expect("Tree::try_build succeeds");
    assert_eq!(tree.runtime_abi_version(), RUNTIME_ABI_VERSION);
    assert_eq!(tree.abi_version(), gen_flat::ABI_VERSION);
    assert_eq!(tree.schema_hash(), gen_flat::SCHEMA_HASH);

    let fast_root: arena::FileRef<'_> = tree
        .as_root::<arena::File<'_>>()
        .expect("exact schema fast cast succeeds");
    assert_eq!(fast_root.exprs.len(), 2);
    assert_eq!(fast_root.spans.len(), 2);
    assert!(tree.as_root::<arena::Expr<'_>>().is_none());
    assert_eq!(
        tree.to_sexpr(),
        "(File (exprs [(Cast (e (Case (operand (Identifier (parts [\"db\" \"users\" \"id\"]))) (cases [(WhenThen (when (BinaryOp (left (Identifier (parts [\"db\" \"users\" \"id\"]))) (op Eq) (right (Literal (value (Number (text \"42\"))))))) (then (Literal (value (String (value \"ok\\n\\\"1\\\"\"))))) (op Add)) (WhenThen (when (Identifier (parts [\"db\" \"users\" \"id\"]))) (then (Literal (value (Number (text \"42\"))))))]) (else (Literal (value Null))))) (to (Int (nullable true) (unsigned false) (width 64))) (notes [\"narrow\" \"checked\"]) (flags [10 20 30 40]) (ops [Add Sub])) (Cast (e (Identifier (parts [\"db\" \"users\" \"id\"]))) (to Bool))]))"
    );

    let root = tree.root();
    assert_eq!(root.type_name(), "file");
    let Some(Value::Seq(exprs)) = root.field("exprs") else {
        panic!("expected exprs seq");
    };
    let Some(Value::Node(cast0)) = exprs.get(0) else {
        panic!("expected cast0");
    };
    assert_eq!(cast0.kind(), Some("Cast"));

    let Some(Value::Seq(flags)) = cast0.field("flags") else {
        panic!("expected spilled flags seq");
    };
    let flag_vals: Vec<i32> = flags
        .iter()
        .map(|v| match v {
            Value::Int(n) => n,
            _ => panic!("expected Int"),
        })
        .collect();
    assert_eq!(flag_vals, [10, 20, 30, 40]);

    let Some(Value::Node(to0)) = cast0.field("to") else {
        panic!("expected data_type node");
    };
    let dt0 = to0.as_data_type().expect("@stable data_type");
    assert_eq!(dt0.tag(), Some(DataTypeTag::Int));
    let dt0_int: &arena::data_type::Int = dt0.as_int().expect("direct arena::data_type::Int");
    assert!(dt0_int.nullable);
    assert_eq!(dt0_int.unsigned.get(), Some(false));
    assert_eq!(dt0_int.width.get(), Some(64));
    assert_eq!(dt0_int.span.start.index.get(), Some(44));

    let Some(Value::Node(case_node)) = cast0.field("e") else {
        panic!("expected Case node");
    };
    let Some(Value::Seq(cases)) = case_node.field("cases") else {
        panic!("expected cases seq");
    };
    let Some(Value::Node(wt0_node)) = cases.get(0) else {
        panic!("expected wt0");
    };
    let wt0: &gen_flat::WhenThen<'_> = wt0_node
        .as_when_then()
        .expect("@stable when_then projection");
    assert_eq!(wt0.op.get(), Some(BinOp::Add));

    let when_node =
        unsafe { tree.port_node(wt0.when) }.expect("port_node resolves typed PortRef to Node");
    assert_eq!(when_node.kind(), Some("BinaryOp"));
    let Some(Value::Node(left_ident)) = when_node.field("left") else {
        panic!("expected Identifier node");
    };
    let Some(Value::Seq(parts)) = left_ident.field("parts") else {
        panic!("expected parts seq");
    };
    let Some(Value::Str(first_part)) = parts.get(0) else {
        panic!("expected Str");
    };
    assert_eq!(first_part, "db");
    let part_ptr = first_part.as_ptr() as usize;
    assert!(part_ptr >= sql_start && part_ptr + first_part.len() <= sql_end);

    let freeze = gen_flat::freeze_stable_layout();
    assert!(freeze.starts_with("abi_version: 1\n"));
    assert!(freeze.contains("type data_type: sum\n"));
    assert!(freeze.contains("type when_then: product size "));
    assert!(freeze.contains("type code_location: product (inline in a stable field) size "));
    assert!(freeze.contains("type span: product (inline in a stable field) size "));
    assert!(freeze.contains("type bin_op: simple_sum (referenced by a stable field)\n"));

    let descriptor = unsafe { &*exported_mini::sql_dialect_mini_inproc() };
    let dialect = unsafe { Dialect::from_descriptor(descriptor, gen_flat::ABI_VERSION) }
        .expect("in-process descriptor handshake succeeds");
    assert_eq!(dialect.name(), "mini_inproc");
    assert_eq!(dialect.dialect_version(), "3.0.0");

    let parsed = dialect.parse(&sql).expect("dialect.parse succeeds");
    assert_eq!(parsed.to_sexpr(), tree.to_sexpr());
    assert!(parsed.as_root::<arena::File<'_>>().is_some());

    let owned_sql = String::from("catalog SELECT 2");
    let owned_start = owned_sql.as_ptr() as usize;
    let owned_end = owned_start + owned_sql.len();
    let owned_tree: Tree<'static> = dialect
        .parse_owned(owned_sql)
        .expect("dialect.parse_owned succeeds");
    let owned_root = owned_tree
        .as_root::<arena::File<'_>>()
        .expect("exact cast on owned tree");
    let arena::Expr::Cast(cast_p) = owned_root.exprs[1] else {
        panic!("expected Cast");
    };
    let arena::Expr::Identifier(id_p) = cast_p.e else {
        panic!("expected Identifier");
    };
    let s = id_p.parts[0].as_str();
    assert_eq!(s, "catalog");
    let s_ptr = s.as_ptr() as usize;
    assert!(s_ptr >= owned_start && s_ptr + s.len() <= owned_end);

    assert_eq!(dialect.parse("   ").err().as_deref(), Some("empty input"));
    assert_eq!(dialect.parse("panic").err().as_deref(), Some("panic in parse"));

    let alias_desc = unsafe { &*exported_mini::sql_dialect_mini_alias() };
    let alias_dialect = unsafe { Dialect::from_descriptor(alias_desc, gen_flat::ABI_VERSION) }
        .expect("second dialect in same module validates");
    assert_eq!(alias_dialect.name(), "mini_alias");

    let raw_borrowed = Tree::try_build::<arena::File<'_>, String>(&sql, parse_mini)
        .expect("borrowed build succeeds");
    assert!(!raw_borrowed.as_raw().is_null());
    assert_eq!(raw_borrowed.view().as_raw(), raw_borrowed.as_raw());
    let raw_ptr = raw_borrowed
        .into_raw()
        .expect("borrowed tree converts to raw");
    let adopted = unsafe { Tree::from_raw(raw_ptr) }.expect("re-adopting raw tree succeeds");
    assert_eq!(adopted.to_sexpr(), tree.to_sexpr());

    let owned_again = dialect
        .parse_owned(String::from("db SELECT 3"))
        .expect("parse_owned succeeds");
    let refused = owned_again
        .into_raw()
        .expect_err("owned tree must refuse into_raw so owned String is not leaked");
    assert!(refused.as_root::<arena::File<'_>>().is_some());
}
