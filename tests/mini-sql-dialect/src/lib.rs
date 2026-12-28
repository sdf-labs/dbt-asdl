//! Test dialect shared library generated from `tests/fixtures/mini_sql.asdl`.

#![allow(missing_docs, dead_code)]

use dbt_asdl::{
    Arena, ArenaStr, AsdlLocation, AsdlSpan, Diagnostic, OptBool, OptByte, OptEnum, OptInt,
    OptLong, ParseOutput, arena_list,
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

mod gen_views {
    include!(concat!(env!("OUT_DIR"), "/gen_views.rs"));
}

mod gen_sexpr {
    include!(concat!(env!("OUT_DIR"), "/gen_sexpr.rs"));
}

mod gen_flat {
    include!(concat!(env!("OUT_DIR"), "/gen_flat.rs"));
}
use gen_flat::SCHEMA;

fn span_at(start: i64, end: i64) -> shared::Span {
    shared::Span::new(
        shared::CodeLocation::new(
            OptInt::some(1),
            OptInt::some(start as i32),
            OptLong::some(start),
        ),
        shared::CodeLocation::new(OptInt::some(1), OptInt::some(end as i32), OptLong::some(end)),
    )
}

fn build_arena_file<'a>(arena: &'a Arena, first_ident: &'a str) -> arena::FileRef<'a> {
    let ident_expr = arena::Expr::identifier(
        arena,
        span_at(0, 8),
        arena_list![
            in arena;
            ArenaStr::from_str(first_ident),
            arena.alloc_str("users"),
            arena.alloc_str("id"),
        ],
    );
    let num_lit = arena::Literal::number(arena, span_at(11, 13), arena.alloc_str("42"));
    let num_expr = arena::Expr::literal(arena, span_at(11, 13), num_lit);
    let cond =
        arena::Expr::binary_op(arena, span_at(0, 13), ident_expr, shared::BinOp::Eq, num_expr);

    let str_lit = arena::Literal::string(arena, span_at(19, 25), arena.alloc_str("ok\n\"1\""));
    let then_expr = arena::Expr::literal(arena, span_at(19, 25), str_lit);

    let null_lit = arena::Literal::null(arena, span_at(31, 35));
    let else_expr = arena::Expr::literal(arena, span_at(31, 35), null_lit);

    let wt1 = arena::WhenThen::new(arena, cond, then_expr, OptEnum::some(shared::BinOp::Add));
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
        arena_list![in arena; 10, 20],
        arena_list![in arena; shared::BinOp::Add, shared::BinOp::Sub],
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

    let extra_span = shared::Span::new(
        shared::CodeLocation::default(),
        shared::CodeLocation::new(OptInt::some(2), OptInt::some(10), OptLong::some(80)),
    );

    arena::File::new(
        arena,
        arena_list![in arena; &*cast_int, &*cast_bool],
        arena_list![in arena; span_at(0, 65), extra_span],
    )
}

fn build_owned_file() -> owned::File {
    let ident_expr = || {
        owned::Expr::Identifier(Box::new(owned::expr::Identifier {
            span: span_at(0, 8),
            parts: vec!["db".into(), "users".into(), "id".into()],
        }))
    };
    let num_expr = || {
        owned::Expr::Literal(Box::new(owned::expr::Literal {
            span: span_at(11, 13),
            value: Box::new(owned::Literal::Number(Box::new(owned::literal::Number {
                span: span_at(11, 13),
                text: "42".into(),
            }))),
        }))
    };
    let cond = owned::Expr::BinaryOp(Box::new(owned::expr::BinaryOp {
        span: span_at(0, 13),
        left: Box::new(ident_expr()),
        op: shared::BinOp::Eq,
        right: Box::new(num_expr()),
    }));
    let then_expr = owned::Expr::Literal(Box::new(owned::expr::Literal {
        span: span_at(19, 25),
        value: Box::new(owned::Literal::String(Box::new(owned::literal::String {
            span: span_at(19, 25),
            value: "ok\n\"1\"".into(),
        }))),
    }));
    let else_expr = owned::Expr::Literal(Box::new(owned::expr::Literal {
        span: span_at(31, 35),
        value: Box::new(owned::Literal::Null(Box::new(owned::literal::Null {
            span: span_at(31, 35),
        }))),
    }));
    let case_expr = owned::Expr::Case(Box::new(owned::expr::Case {
        span: span_at(0, 40),
        operand: Some(Box::new(ident_expr())),
        cases: vec![
            owned::WhenThen {
                when: Box::new(cond),
                then: Box::new(then_expr),
                op: Some(shared::BinOp::Add),
            },
            owned::WhenThen {
                when: Box::new(ident_expr()),
                then: Box::new(num_expr()),
                op: None,
            },
        ],
        r#else: Some(Box::new(else_expr)),
    }));
    let cast_int = owned::Expr::Cast(Box::new(owned::expr::Cast {
        span: span_at(0, 51),
        e: Box::new(case_expr),
        to: Box::new(owned::DataType::Int(Box::new(owned::data_type::Int {
            span: span_at(44, 50),
            nullable: true,
            unsigned: Some(false),
            width: Some(64),
        }))),
        notes: vec!["narrow".into(), "checked".into()],
        flags: vec![10, 20],
        ops: vec![shared::BinOp::Add, shared::BinOp::Sub],
    }));
    let cast_bool = owned::Expr::Cast(Box::new(owned::expr::Cast {
        span: span_at(55, 65),
        e: Box::new(ident_expr()),
        to: Box::new(owned::DataType::Bool(Box::new(owned::data_type::Bool {
            span: span_at(60, 64),
            nullable: false,
        }))),
        notes: Vec::new(),
        flags: Vec::new(),
        ops: Vec::new(),
    }));
    let extra_span = shared::Span::new(
        shared::CodeLocation::default(),
        shared::CodeLocation::new(OptInt::some(2), OptInt::some(10), OptLong::some(80)),
    );
    owned::File {
        exprs: vec![cast_int, cast_bool],
        spans: vec![span_at(0, 65), extra_span],
    }
}

fn parse<'a>(arena: &'a Arena, sql: &'a str) -> ParseOutput<'a, arena::FileRef<'a>> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return ParseOutput::error("empty input");
    }
    let span = AsdlSpan::new(
        AsdlLocation::new(OptInt::some(1), OptInt::some(0), OptLong::some(0)),
        AsdlLocation::new(
            OptInt::some(1),
            OptInt::some(sql.len() as i32),
            OptLong::some(sql.len() as i64),
        ),
    );
    match trimmed {
        "panic" => panic!("deliberate panic inside dialect cdylib"),
        "owned" => ParseOutput::ok(build_owned_file().to_arena(arena)),
        "warn" => ParseOutput::with_warnings(
            build_arena_file(arena, "db"),
            vec![
                Diagnostic::warning("deprecated cast syntax")
                    .with_span(span)
                    .with_code(1001),
                Diagnostic::note("prefer explicit type width"),
            ],
        ),
        "partial" => ParseOutput::partial(
            build_arena_file(arena, "db"),
            Diagnostic::error("recovered syntax error")
                .with_span(span)
                .with_code(2001),
        ),
        "multi_err" => ParseOutput::error(vec![
            Diagnostic::error("unexpected token")
                .with_span(span)
                .with_code(3001),
            Diagnostic::error("unterminated expression").with_code(3002),
        ]),
        "big" => {
            let _ = arena.alloc_slice_copy(&[0_u8; 8192]);
            ParseOutput::ok(build_arena_file(arena, "db"))
        }
        _ if trimmed.starts_with("db ") || trimmed.starts_with("catalog ") => {
            let first_tok = sql.split_whitespace().next().unwrap_or("");
            ParseOutput::ok(build_arena_file(arena, first_tok))
        }
        other => ParseOutput::error(format!("unsupported query mode: {other}")),
    }
}

dbt_asdl::export_sql_dialect!(sql_dialect_mini, "mini", "0.1.0", parse);

mod legacy_dialect {
    use dbt_asdl::{
        Arena, ArenaStr, OptBool, OptByte, OptEnum, OptInt, OptLong, OptStr, arena_list,
    };

    mod shared {
        include!(concat!(env!("OUT_DIR"), "/legacy/gen.rs"));
    }

    pub mod arena {
        include!(concat!(env!("OUT_DIR"), "/legacy/gen_arena.rs"));
    }

    pub mod owned {
        include!(concat!(env!("OUT_DIR"), "/legacy/gen_owned.rs"));
    }

    mod gen_views {
        include!(concat!(env!("OUT_DIR"), "/legacy/gen_views.rs"));
    }

    mod gen_sexpr {
        include!(concat!(env!("OUT_DIR"), "/legacy/gen_sexpr.rs"));
    }

    mod gen_flat {
        include!(concat!(env!("OUT_DIR"), "/legacy/gen_flat.rs"));
    }
    use gen_flat::SCHEMA;

    fn span_at(start: i64, end: i64) -> shared::Span {
        shared::Span::new(
            shared::CodeLocation::new(
                OptInt::some(1),
                OptInt::some(start as i32),
                OptLong::some(start),
            ),
            shared::CodeLocation::new(
                OptInt::some(1),
                OptInt::some(end as i32),
                OptLong::some(end),
            ),
        )
    }

    pub fn parse<'a>(arena: &'a Arena, sql: &'a str) -> Result<arena::FileRef<'a>, String> {
        if sql.trim().is_empty() {
            return Err("empty input".to_string());
        }
        let sp = span_at(0, 20);

        let col_part = match sql.find("col") {
            Some(idx) => ArenaStr::from_str(&sql[idx..idx + 3]),
            None => arena.alloc_str("col"),
        };
        let ident = arena::Expr::identifier(arena, sp, arena_list![in arena; col_part]);
        let paren = arena::Expr::paren(arena, sp, ident);

        let bool_lit = arena::Literal::boolean(arena, sp, true);
        let bool_expr = arena::Expr::literal(arena, sp, bool_lit);

        let wt = arena::WhenThen::new(arena, paren, bool_expr, OptEnum::some(shared::BinOp::Eq));
        let case_expr = arena::Expr::case(arena, sp, None, arena_list![in arena; &*wt], None);

        let int_ty = arena::DataType::int(arena, sp, true, OptBool::some(true), OptByte::some(32));
        let cast_expr = arena::Expr::cast(
            arena,
            sp,
            case_expr,
            int_ty,
            OptStr::some(arena.alloc_str("v1-hint")),
        );

        Ok(arena::File::new(
            arena,
            arena_list![in arena; &*cast_expr],
            arena_list![in arena; sp],
        ))
    }

    dbt_asdl::export_sql_dialect!(sql_dialect_legacy, "legacy", "0.1.0", parse);
}

mod v2_dialect {
    use dbt_asdl::{Arena, arena_list};

    mod shared {
        include!(concat!(env!("OUT_DIR"), "/v2/gen.rs"));
    }

    pub mod arena {
        include!(concat!(env!("OUT_DIR"), "/v2/gen_arena.rs"));
    }

    pub mod owned {
        include!(concat!(env!("OUT_DIR"), "/v2/gen_owned.rs"));
    }

    mod gen_views {
        include!(concat!(env!("OUT_DIR"), "/v2/gen_views.rs"));
    }

    mod gen_sexpr {
        include!(concat!(env!("OUT_DIR"), "/v2/gen_sexpr.rs"));
    }

    mod gen_flat {
        include!(concat!(env!("OUT_DIR"), "/v2/gen_flat.rs"));
    }
    use gen_flat::SCHEMA;

    pub fn parse<'a>(arena: &'a Arena, _sql: &'a str) -> Result<arena::FileRef<'a>, String> {
        Ok(arena::File::new(arena, arena_list![], arena_list![]))
    }

    dbt_asdl::export_sql_dialect!(sql_dialect_v2, "v2", "0.2.0", parse);
}

dbt_asdl::export_sql_dialects!(
    sql_dialects,
    [
        sql_dialect_mini,
        legacy_dialect::sql_dialect_legacy,
        v2_dialect::sql_dialect_v2,
    ]
);
