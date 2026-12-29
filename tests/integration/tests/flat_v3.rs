//! End-to-end tests for generated v3 pointer-based `gen_flat.rs` over `mini_sql.asdl`.

#![allow(missing_docs, dead_code)]

use dbt_asdl::{
    Arena, ArenaStr, AsdlExpectedField, AsdlExpectedType, AsdlLocation, AsdlSpan, AsdlStr,
    Diagnostic, Dialect, DialectBundle, FlatCtorInfo, FlatEnc, FlatFieldInfo, FlatTypeInfo,
    FlatTypeKind, LoadError, OptBool, OptByte, OptEnum, OptInt, OptLong, OptPortRef, ParseOptions,
    ParseOutput, ParseStatus, PortTable, RUNTIME_ABI_VERSION, StableSpec, Tree, Value, arena_list,
    resolve_type_names, validate_expected_types, validate_schema,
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

fn parse_mini_rich<'a>(arena: &'a Arena, sql: &'a str) -> ParseOutput<'a, arena::FileRef<'a>> {
    let trimmed = sql.trim();
    let span = AsdlSpan::new(
        AsdlLocation::new(OptInt::some(1), OptInt::some(0), OptLong::some(0)),
        AsdlLocation::new(
            OptInt::some(1),
            OptInt::some(sql.len() as i32),
            OptLong::some(sql.len() as i64),
        ),
    );
    match trimmed {
        "warn" => {
            let root = parse_mini(arena, "db SELECT 1").expect("valid mini tree");
            ParseOutput::with_warnings(
                root,
                vec![
                    Diagnostic::warning("deprecated cast syntax")
                        .with_span(span)
                        .with_code(1001),
                    Diagnostic::note("prefer explicit type width"),
                ],
            )
        }
        "partial" => {
            let root = parse_mini(arena, "db SELECT 1").expect("valid mini tree");
            ParseOutput::partial(
                root,
                Diagnostic::error("recovered syntax error")
                    .with_span(span)
                    .with_code(2001),
            )
        }
        "multi_err" => ParseOutput::error(vec![
            Diagnostic::error("unexpected token")
                .with_span(span)
                .with_code(3001),
            Diagnostic::error("unterminated expression").with_code(3002),
        ]),
        "big" => {
            let _ = arena.alloc_slice_copy(&[0_u8; 8192]);
            let root = parse_mini(arena, "db SELECT 1").expect("valid mini tree");
            ParseOutput::ok(root)
        }
        _ => match parse_mini(arena, sql) {
            Ok(root) => ParseOutput::ok(root),
            Err(err) => ParseOutput::error(err),
        },
    }
}

mod exported_mini {
    use super::gen_flat::SCHEMA;
    use super::parse_mini_rich;

    dbt_asdl::export_sql_dialect!(sql_dialect_mini_inproc, "mini_inproc", "3.0.0", parse_mini_rich);
    dbt_asdl::export_sql_dialect!(sql_dialect_mini_alias, "mini_alias", "3.0.1", parse_mini_rich);
    dbt_asdl::export_sql_dialects!(
        sql_dialects_inproc,
        [sql_dialect_mini_inproc, sql_dialect_mini_alias]
    );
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
    assert_eq!(tree.module_name(), "MiniSql");
    let schema = tree.schema();
    let types = unsafe { std::slice::from_raw_parts(schema.types, schema.type_count as usize) };
    assert!(types[gen_flat::ty::DATA_TYPE as usize].is_stable());
    assert!(types[gen_flat::ty::WHEN_THEN as usize].is_stable());
    assert!(!types[gen_flat::ty::EXPR as usize].is_stable());
    assert!(!types[gen_flat::ty::STRING as usize].is_stable());

    let code_loc_fields = {
        let t = &types[gen_flat::ty::CODE_LOCATION as usize];
        unsafe {
            std::slice::from_raw_parts(
                schema.fields.add(t.field_off as usize),
                t.field_count as usize,
            )
        }
    };
    assert_eq!(code_loc_fields[0].type_index, gen_flat::ty::INT);
    assert_eq!(code_loc_fields[2].type_index, gen_flat::ty::LONG);
    assert!(!code_loc_fields[0].is_attr());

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
    let dt0_fields = to0.fields();
    assert!(dt0_fields[0].is_attr());
    assert!(dt0_fields[1].is_attr());
    assert_eq!(dt0_fields[1].type_index, gen_flat::ty::BOOL);
    assert!(!dt0_fields[2].is_attr());
    assert_eq!(dt0_fields[2].type_index, gen_flat::ty::BOOL);
    assert!(!dt0_fields[3].is_attr());
    assert_eq!(dt0_fields[3].type_index, gen_flat::ty::BYTE);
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
    let ident_parts_field = &left_ident.fields()[1];
    assert_eq!(ident_parts_field.type_index, gen_flat::ty::IDENTIFIER);
    assert!(!ident_parts_field.is_attr());
    assert!(left_ident.fields()[0].is_attr());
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

    let empty_err = dialect.parse("   ").expect_err("empty input must fail");
    assert_eq!(empty_err.status(), ParseStatus::Error);
    assert_eq!(empty_err.message(), "empty input");
    let panic_err = dialect.parse("panic").expect_err("panic must be caught");
    assert_eq!(panic_err.status(), ParseStatus::Panic);
    assert_eq!(panic_err.message(), "panic in parse");

    let bundle_raw = unsafe { &*exported_mini::sql_dialects_inproc() };
    let bundle = unsafe { DialectBundle::from_raw(bundle_raw) }.expect("valid inproc bundle");
    assert_eq!(bundle.len(), 2);
    let alias_dialect = bundle
        .lookup("mini_alias", gen_flat::ABI_VERSION)
        .expect("bundle lookup validates alias dialect");
    assert_eq!(alias_dialect.name(), "mini_alias");
    assert_eq!(alias_dialect.module_name(), "MiniSql");

    let copied_tree: Tree<'static> = {
        let ephemeral = String::from("db SELECT 4");
        let ep_start = ephemeral.as_ptr() as usize;
        let ep_end = ep_start + ephemeral.len();
        let t = dialect.parse_copy(&ephemeral).expect("parse_copy succeeds");
        assert!(t.has_copied_input());
        let root_ref = t.as_root::<arena::File<'_>>().expect("exact cast");
        let arena::Expr::Cast(c1) = root_ref.exprs[1] else {
            panic!("expected Cast");
        };
        let arena::Expr::Identifier(id) = c1.e else {
            panic!("expected Identifier");
        };
        let ptr = id.parts[0].as_str().as_ptr() as usize;
        assert!(ptr < ep_start || ptr >= ep_end);
        t
    };
    let copied_raw = copied_tree
        .into_raw()
        .expect("copied-input static tree converts to raw");
    let adopted_copied = unsafe { Tree::<'static>::from_raw(copied_raw) }.unwrap();
    assert_eq!(adopted_copied.to_sexpr(), tree.to_sexpr());

    let limited = dialect.parse_with_options(&sql, ParseOptions::new().with_max_arena_bytes(64));
    assert_eq!(limited.status(), ParseStatus::AllocLimit);
    assert!(!limited.has_root());
    assert_eq!(limited.diagnostics().len(), 1);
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

#[repr(C)]
#[derive(Debug, Default, PartialEq, Eq)]
struct CppLayoutMetrics {
    code_location_size: usize,
    span_size: usize,
    data_type_int_size: usize,
    data_type_bool_size: usize,
    data_type_size: usize,
    literal_number_size: usize,
    literal_string_size: usize,
    literal_null_size: usize,
    literal_size: usize,
    when_then_size: usize,
    expr_identifier_size: usize,
    expr_literal_size: usize,
    expr_binary_op_size: usize,
    expr_case_size: usize,
    expr_cast_size: usize,
    expr_size: usize,
    file_size: usize,
    cast_notes_off: usize,
    cast_flags_off: usize,
    cast_ops_off: usize,
    file_spans_off: usize,
}

unsafe extern "C" {
    fn cpp_fill_layout_metrics(out: *mut CppLayoutMetrics);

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

    fn cpp_inspect_expr_root(raw: *mut dbt_asdl::FlatTree) -> i32;

    fn cpp_test_abi_and_primitives() -> i32;

    fn cpp_inspect_borrowed_const_tree(raw: *const dbt_asdl::FlatTree) -> i32;

    fn cpp_test_schema_drift_guards(exact_raw: *const dbt_asdl::FlatTree) -> i32;

    fn cpp_test_bundle_diagnostics_and_parse_modes(
        bundle: *const dbt_asdl::FlatDialectBundle,
    ) -> i32;
    fn cpp_test_expected_types_and_port_binding(
        exact_raw: *const dbt_asdl::FlatTree,
        bundle: *const dbt_asdl::FlatDialectBundle,
    ) -> i32;
}

#[test]
fn cpp_layouts_match_rust_exactly() {
    use std::mem::{offset_of, size_of};

    let mut cpp = CppLayoutMetrics::default();
    unsafe { cpp_fill_layout_metrics(&mut cpp) };

    assert_eq!(cpp.code_location_size, size_of::<CodeLocation>());
    assert_eq!(cpp.span_size, size_of::<Span>());
    assert_eq!(cpp.data_type_int_size, size_of::<arena::data_type::Int>());
    assert_eq!(cpp.data_type_bool_size, size_of::<arena::data_type::Bool>());
    assert_eq!(cpp.data_type_size, size_of::<arena::DataType<'static>>());
    assert_eq!(cpp.literal_number_size, size_of::<arena::literal::Number<'static>>());
    assert_eq!(cpp.literal_string_size, size_of::<arena::literal::String<'static>>());
    assert_eq!(cpp.literal_null_size, size_of::<arena::literal::Null>());
    assert_eq!(cpp.literal_size, size_of::<arena::Literal<'static>>());
    assert_eq!(cpp.when_then_size, size_of::<arena::WhenThen<'static>>());
    assert_eq!(cpp.expr_identifier_size, size_of::<arena::expr::Identifier<'static>>());
    assert_eq!(cpp.expr_literal_size, size_of::<arena::expr::Literal<'static>>());
    assert_eq!(cpp.expr_binary_op_size, size_of::<arena::expr::BinaryOp<'static>>());
    assert_eq!(cpp.expr_case_size, size_of::<arena::expr::Case<'static>>());
    assert_eq!(cpp.expr_cast_size, size_of::<arena::expr::Cast<'static>>());
    assert_eq!(cpp.expr_size, size_of::<arena::Expr<'static>>());
    assert_eq!(cpp.file_size, size_of::<arena::File<'static>>());
    assert_eq!(cpp.cast_notes_off, offset_of!(arena::expr::Cast<'static>, notes));
    assert_eq!(cpp.cast_flags_off, offset_of!(arena::expr::Cast<'static>, flags));
    assert_eq!(cpp.cast_ops_off, offset_of!(arena::expr::Cast<'static>, ops));
    assert_eq!(cpp.file_spans_off, offset_of!(arena::File<'static>, spans));
}

#[test]
fn cpp_shim_inspects_and_walks_v3_arena_tree() {
    let sql = "db SELECT 1";

    let tree = Tree::try_build::<arena::File<'_>, String>(sql, parse_mini)
        .expect("Tree::try_build succeeds");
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
    assert_eq!(rc, 0, "cpp_inspect_mini_sql_tree failed with code {rc}");
    assert_eq!(
        report,
        CppTreeReport {
            runtime_abi_version: RUNTIME_ABI_VERSION,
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
        }
    );
    assert_eq!(
        std::str::from_utf8(&sexpr_buf[..sexpr_len]).expect("valid UTF-8"),
        expected_sexpr
    );

    let walk_tree = Tree::try_build::<arena::File<'_>, String>(sql, parse_mini)
        .expect("Tree::try_build succeeds");
    let walk_raw = walk_tree.into_raw().expect("borrowed tree converts to raw");
    let mut summary = CppWalkSummary::default();
    let mut walk_sexpr_len = 0usize;
    let rc = unsafe {
        cpp_walk_and_summarize(
            walk_raw,
            &mut summary,
            sexpr_buf.as_mut_ptr(),
            sexpr_buf.len(),
            &mut walk_sexpr_len,
        )
    };
    assert_eq!(rc, 0, "cpp_walk_and_summarize failed with code {rc}");
    assert_eq!(summary.ident_part_count, 12);
    assert_eq!(summary.number_sum, 84);
    assert_eq!(summary.binary_op_count, 1);
    assert_eq!(summary.cast_count, 2);
    assert_eq!(summary.when_then_count, 2);
    assert_eq!(summary.note_count, 2);
    assert_eq!(summary.cast_flag_sum, 100);
    assert_eq!(summary.cast_op_count, 2);
    assert!(summary.node_count > 20);
    assert_eq!(
        std::str::from_utf8(&sexpr_buf[..walk_sexpr_len]).expect("valid UTF-8"),
        expected_sexpr
    );

    let expr_tree = Tree::build::<arena::Expr<'_>>(sql, |arena, _src| {
        arena::Expr::case(arena, span_at(0, 10), None, arena_list![], None)
    });
    let expr_raw = expr_tree
        .into_raw()
        .expect("borrowed expr tree converts to raw");
    assert_eq!(unsafe { cpp_inspect_expr_root(expr_raw) }, 0);

    assert_eq!(unsafe { cpp_test_abi_and_primitives() }, 0);

    let owned_tree: Tree<'static> =
        Tree::try_build_owned::<arena::File<'_>, String>(String::from("db SELECT 1"), parse_mini)
            .expect("Tree::try_build_owned succeeds");
    assert_eq!(unsafe { cpp_inspect_borrowed_const_tree(owned_tree.as_raw()) }, 0);
    assert_eq!(unsafe { cpp_test_schema_drift_guards(owned_tree.as_raw()) }, 0);
    assert_eq!(owned_tree.to_sexpr(), expected_sexpr);

    let bundle_ptr = exported_mini::sql_dialects_inproc();
    let rc = unsafe { cpp_test_bundle_diagnostics_and_parse_modes(bundle_ptr) };
    assert_eq!(rc, 0, "cpp_test_bundle_diagnostics_and_parse_modes failed with code {rc}");

    let rc = unsafe { cpp_test_expected_types_and_port_binding(owned_tree.as_raw(), bundle_ptr) };
    assert_eq!(rc, 0, "cpp_test_expected_types_and_port_binding failed with code {rc}");
}

#[repr(C)]
#[derive(Debug, Default, PartialEq, Eq)]
struct CWalkSummary {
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
    attr_field_count: u32,
    simple_sum_resolved_count: u32,
}

unsafe extern "C" {
    fn c_test_layout_and_constants() -> i32;
    fn c_test_schema_reflection(
        schema: *const dbt_asdl::FlatSchema,
        expected_abi_version: u32,
    ) -> i32;
    fn c_walk_and_summarize(tree: *const dbt_asdl::FlatTree, out: *mut CWalkSummary) -> i32;
    fn c_test_bundle_and_parse_modes(bundle: *const dbt_asdl::FlatDialectBundle) -> i32;
    fn c_test_expected_types_and_port_binding(
        tree: *const dbt_asdl::FlatTree,
        expected: *const dbt_asdl::AsdlExpectedType,
        expected_count: usize,
        port_names: *const dbt_asdl::AsdlStr,
        port_count: usize,
    ) -> i32;
}

#[test]
fn c11_shim_validates_reflects_walks_and_parses_v3_abi() {
    assert_eq!(unsafe { c_test_layout_and_constants() }, 0);
    assert_eq!(unsafe { c_test_schema_reflection(&gen_flat::SCHEMA, gen_flat::ABI_VERSION) }, 0);

    let sql = "db SELECT 1";
    let tree = Tree::try_build::<arena::File<'_>, String>(sql, parse_mini)
        .expect("Tree::try_build succeeds");
    let mut summary = CWalkSummary::default();
    let rc = unsafe { c_walk_and_summarize(tree.as_raw(), &mut summary) };
    assert_eq!(rc, 0, "c_walk_and_summarize failed with code {rc}");
    assert_eq!(summary.ident_part_count, 12);
    assert_eq!(summary.number_sum, 84);
    assert_eq!(summary.binary_op_count, 1);
    assert_eq!(summary.cast_count, 2);
    assert_eq!(summary.when_then_count, 2);
    assert_eq!(summary.note_count, 2);
    assert_eq!(summary.cast_flag_sum, 100);
    assert_eq!(summary.cast_op_count, 2);
    assert!(summary.node_count > 20);
    assert!(summary.attr_field_count > 10);
    assert_eq!(summary.simple_sum_resolved_count, 4);

    let bundle_ptr = exported_mini::sql_dialects_inproc();
    let rc = unsafe { c_test_bundle_and_parse_modes(bundle_ptr) };
    assert_eq!(rc, 0, "c_test_bundle_and_parse_modes failed with code {rc}");

    let rc = unsafe {
        c_test_expected_types_and_port_binding(
            tree.as_raw(),
            gen_flat::EXPECTED_TYPES.as_ptr(),
            gen_flat::EXPECTED_TYPES.len(),
            gen_flat::port::PORT_TYPE_NAMES.as_ptr(),
            gen_flat::port::PORT_TYPE_NAMES.len(),
        )
    };
    assert_eq!(rc, 0, "c_test_expected_types_and_port_binding failed with code {rc}");
}

#[test]
fn expected_types_and_bound_port_resolution_reject_stable_drift() {
    use gen_flat::StableNodeExt;

    assert_eq!(gen_flat::port::PORT_COUNT, 1);
    assert_eq!(gen_flat::port::Expr::INDEX, 0);
    assert_eq!(gen_flat::EXPECTED_TYPES.len(), 5);

    assert_eq!(
        unsafe { validate_expected_types(&gen_flat::SCHEMA, gen_flat::EXPECTED_TYPES) },
        Ok(())
    );
    let mut resolved_indices = [0u16; gen_flat::port::PORT_COUNT];
    assert_eq!(
        unsafe {
            resolve_type_names(
                &gen_flat::SCHEMA,
                &gen_flat::port::PORT_TYPE_NAMES,
                &mut resolved_indices,
            )
        },
        Ok(())
    );
    assert_eq!(resolved_indices, [gen_flat::ty::EXPR]);

    let descriptor = unsafe { &*exported_mini::sql_dialect_mini_inproc() };
    let dialect = unsafe { Dialect::from_descriptor(descriptor, gen_flat::ABI_VERSION) }
        .expect("in-process descriptor validates");
    let ports = dialect
        .bind(&gen_flat::STABLE_SPEC)
        .expect("dialect.bind validates @stable subset and builds PortTable");
    assert_eq!(ports.len(), 1);
    assert!(!ports.is_empty());
    assert_eq!(ports[gen_flat::port::Expr::INDEX], gen_flat::ty::EXPR);
    assert_eq!(ports.type_index::<gen_flat::port::Expr>(), Some(gen_flat::ty::EXPR));
    assert_eq!(ports.as_slice(), &[gen_flat::ty::EXPR]);
    assert_eq!(ports.abi_version(), gen_flat::ABI_VERSION);
    assert_eq!(ports.schema_hash(), gen_flat::SCHEMA_HASH);

    let schema_ports =
        unsafe { gen_flat::bind_schema(&gen_flat::SCHEMA) }.expect("bind_schema succeeds");
    assert_eq!(schema_ports, ports);

    let tree = dialect.parse("db SELECT 1").expect("parse succeeds");
    let tree_ports = tree
        .bind(&gen_flat::STABLE_SPEC)
        .expect("tree.bind succeeds");
    assert_eq!(tree_ports, ports);

    let root = tree.root();
    let Some(Value::Seq(exprs)) = root.field("exprs") else {
        panic!("expected exprs");
    };
    let Some(Value::Node(cast0)) = exprs.get(0) else {
        panic!("expected cast0");
    };
    let Some(Value::Node(case_node)) = cast0.field("e") else {
        panic!("expected case");
    };
    let Some(Value::Seq(cases)) = case_node.field("cases") else {
        panic!("expected cases");
    };
    let Some(Value::Node(wt0_node)) = cases.get(0) else {
        panic!("expected wt0");
    };
    let wt0 = wt0_node.as_when_then().expect("@stable when_then");
    let when_node = unsafe { tree.port_node_bound(&ports, wt0.when) }
        .expect("O(1) bound port resolution succeeds");
    assert_eq!(when_node.kind(), Some("BinaryOp"));
    assert!(
        unsafe { tree.opt_port_node_bound(&ports, OptPortRef::<gen_flat::port::Expr>::NONE) }
            .is_none()
    );

    // Mismatched schema_hash PortTable must be refused by port_node_bound.
    let mut drifted_schema = gen_flat::SCHEMA;
    drifted_schema.schema_hash ^= 0x1;
    let drifted_ports =
        unsafe { gen_flat::bind_schema(&drifted_schema) }.expect("drifted hash binds cleanly");
    assert!(unsafe { tree.port_node_bound(&drifted_ports, wt0.when) }.is_none());

    // Wrong ABI version on Dialect::bind returns LoadError::Abi.
    let wrong_abi_spec = StableSpec {
        abi_version: gen_flat::ABI_VERSION + 1,
        expected_types: gen_flat::EXPECTED_TYPES,
        port_type_names: &gen_flat::port::PORT_TYPE_NAMES,
    };
    assert!(matches!(dialect.bind(&wrong_abi_spec), Err(LoadError::Abi(_))));

    // Mutated @stable descriptors must be rejected at load time.
    let base = gen_flat::SCHEMA;
    let base_types: Vec<FlatTypeInfo> =
        unsafe { std::slice::from_raw_parts(base.types, base.type_count as usize) }.to_vec();
    let base_ctors: Vec<FlatCtorInfo> =
        unsafe { std::slice::from_raw_parts(base.ctors, base.ctor_count as usize) }.to_vec();
    let base_fields: Vec<FlatFieldInfo> =
        unsafe { std::slice::from_raw_parts(base.fields, base.field_count as usize) }.to_vec();

    // 1. Removed @stable flag on data_type.
    {
        let mut types = base_types.clone();
        types[gen_flat::ty::DATA_TYPE as usize].flags = 0;
        let mut bad = base;
        bad.types = types.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("flags"), "unexpected error: {err}");
    }

    // 2. Mutated record_size on when_then.
    {
        let mut types = base_types.clone();
        types[gen_flat::ty::WHEN_THEN as usize].record_size += 8;
        let mut bad = base;
        bad.types = types.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("record_size"), "unexpected error: {err}");
    }

    // 3. Mutated record_align on code_location.
    {
        let mut types = base_types.clone();
        types[gen_flat::ty::CODE_LOCATION as usize].record_align = 16;
        let mut bad = base;
        bad.types = types.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("record_align"), "unexpected error: {err}");
    }

    // 4. Mutated inline product encoding on span (InlineNode -> Node).
    {
        let mut types = base_types.clone();
        types[gen_flat::ty::SPAN as usize].enc = FlatEnc::Node as u8;
        let mut bad = base;
        bad.types = types.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("encoding"), "unexpected error: {err}");
    }

    // 5. Mutated field offset on when_then.
    {
        let mut fields = base_fields.clone();
        let foff = base_types[gen_flat::ty::WHEN_THEN as usize].field_off as usize;
        fields[foff].offset += 2;
        let mut bad = base;
        bad.fields = fields.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("offset"), "unexpected error: {err}");
    }

    // 6. Mutated field attribute flag on data_type::Int.nullable.
    {
        let mut fields = base_fields.clone();
        let ctor_off = base_types[gen_flat::ty::DATA_TYPE as usize].ctor_off as usize;
        let foff = base_ctors[ctor_off].field_off as usize;
        fields[foff + 1].flags = 0;
        let mut bad = base;
        bad.fields = fields.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("flags"), "unexpected error: {err}");
    }

    // 7. Mutated field target type on when_then.op (bin_op -> int).
    {
        let mut fields = base_fields.clone();
        let foff = base_types[gen_flat::ty::WHEN_THEN as usize].field_off as usize;
        fields[foff + 2].type_index = gen_flat::ty::INT;
        fields[foff + 2].enc = FlatEnc::OptInt as u8;
        let mut bad = base;
        bad.fields = fields.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("encoding"), "unexpected error: {err}");
    }

    // 8. Mutated constructor payload_size on data_type::Int.
    {
        let mut ctors = base_ctors.clone();
        let ctor_off = base_types[gen_flat::ty::DATA_TYPE as usize].ctor_off as usize;
        ctors[ctor_off].payload_size += 8;
        let mut bad = base;
        bad.ctors = ctors.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("payload_size"), "unexpected error: {err}");
    }

    // 9. Mutated simple sum constructor count on bin_op.
    {
        let mut types = base_types.clone();
        types[gen_flat::ty::BIN_OP as usize].ctor_count -= 1;
        let mut bad = base;
        bad.types = types.as_ptr();
        let err = unsafe { gen_flat::bind_schema(&bad) }.unwrap_err();
        assert!(err.contains("constructors"), "unexpected error: {err}");
    }

    // 10. Sequence element encoding mismatch (file.exprs expects Node, not InlineNode).
    {
        let foff = base_types[gen_flat::ty::FILE as usize].field_off as usize;
        let expected_fields = [
            AsdlExpectedField {
                name: AsdlStr::from_static("exprs"),
                type_name: AsdlStr::from_static("expr"),
                offset: base_fields[foff].offset,
                enc: FlatEnc::Seq as u8,
                flags: 0,
                elem_enc: FlatEnc::InlineNode as u8,
            },
            AsdlExpectedField {
                name: AsdlStr::from_static("spans"),
                type_name: AsdlStr::from_static("span"),
                offset: base_fields[foff + 1].offset,
                enc: FlatEnc::Seq as u8,
                flags: 0,
                elem_enc: FlatEnc::InlineNode as u8,
            },
        ];
        let expected_file = [AsdlExpectedType {
            name: AsdlStr::from_static("file"),
            kind: FlatTypeKind::Product as u8,
            enc: FlatEnc::Node as u8,
            record_size: base_types[gen_flat::ty::FILE as usize].record_size,
            record_align: base_types[gen_flat::ty::FILE as usize].record_align,
            flags: 0,
            ctor_count: 0,
            field_count: 2,
            ctors: std::ptr::null(),
            fields: expected_fields.as_ptr(),
        }];
        let err = unsafe { validate_expected_types(&base, &expected_file) }.unwrap_err();
        assert!(err.contains("sequence element encoding"), "unexpected error: {err}");
    }

    // 11. Non-node port target rejected by PortTable::bind.
    {
        static BAD_PORT_NAMES: [AsdlStr; 1] = [AsdlStr::from_static("string")];
        static BAD_SPEC: StableSpec<1> = StableSpec {
            abi_version: gen_flat::ABI_VERSION,
            expected_types: gen_flat::EXPECTED_TYPES,
            port_type_names: &BAD_PORT_NAMES,
        };
        let err = unsafe { PortTable::bind(&base, &BAD_SPEC) }.unwrap_err();
        assert!(err.contains("not a product or sum"), "unexpected error: {err}");
    }

    // 12. Missing type name rejected by resolve_type_names.
    {
        let names = [AsdlStr::from_static("missing_type")];
        let mut out = [0u16; 1];
        let err = unsafe { resolve_type_names(&base, &names, &mut out) }.unwrap_err();
        assert!(err.contains("not found"), "unexpected error: {err}");
    }
}
