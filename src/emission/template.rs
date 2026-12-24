use std::path::PathBuf;
use std::sync::OnceLock;

use minijinja::{Environment, UndefinedBehavior};
use serde::Serialize;

use crate::rust::CodegenError;

pub(crate) const TEMPLATE_DIR_ENV_VAR: &str = "DBT_ASDL_TEMPLATE_DIR";

const SHARED_RS_TEMPLATE: &str = include_str!("../../templates/Shared.rs.jinja");
const ARENA_RS_TEMPLATE: &str = include_str!("../../templates/Arena.rs.jinja");
const OWNED_RS_TEMPLATE: &str = include_str!("../../templates/Owned.rs.jinja");
const VIEWS_RS_TEMPLATE: &str = include_str!("../../templates/Views.rs.jinja");
const SEXPR_RS_TEMPLATE: &str = include_str!("../../templates/Sexpr.rs.jinja");
const FLAT_RS_TEMPLATE: &str = include_str!("../../templates/Flat.rs.jinja");
const CONVERT_RS_TEMPLATE: &str = include_str!("../../templates/Convert.rs.jinja");
const FLAT_HPP_TEMPLATE: &str = include_str!("../../templates/Flat.hpp.jinja");

#[derive(Clone, Copy, Debug)]
pub(crate) enum TemplateKind {
    SharedRs,
    ArenaRs,
    OwnedRs,
    ViewsRs,
    SexprRs,
    FlatRs,
    ConvertRs,
    FlatHpp,
}

impl TemplateKind {
    const ALL: [Self; 8] = [
        Self::SharedRs,
        Self::ArenaRs,
        Self::OwnedRs,
        Self::ViewsRs,
        Self::SexprRs,
        Self::FlatRs,
        Self::ConvertRs,
        Self::FlatHpp,
    ];

    const fn file_name(self) -> &'static str {
        match self {
            Self::SharedRs => "Shared.rs.jinja",
            Self::ArenaRs => "Arena.rs.jinja",
            Self::OwnedRs => "Owned.rs.jinja",
            Self::ViewsRs => "Views.rs.jinja",
            Self::SexprRs => "Sexpr.rs.jinja",
            Self::FlatRs => "Flat.rs.jinja",
            Self::ConvertRs => "Convert.rs.jinja",
            Self::FlatHpp => "Flat.hpp.jinja",
        }
    }

    const fn embedded_source(self) -> &'static str {
        match self {
            Self::SharedRs => SHARED_RS_TEMPLATE,
            Self::ArenaRs => ARENA_RS_TEMPLATE,
            Self::OwnedRs => OWNED_RS_TEMPLATE,
            Self::ViewsRs => VIEWS_RS_TEMPLATE,
            Self::SexprRs => SEXPR_RS_TEMPLATE,
            Self::FlatRs => FLAT_RS_TEMPLATE,
            Self::ConvertRs => CONVERT_RS_TEMPLATE,
            Self::FlatHpp => FLAT_HPP_TEMPLATE,
        }
    }
}

fn configure_environment(env: &mut Environment<'_>) {
    env.set_trim_blocks(true);
    env.set_lstrip_blocks(true);
    env.set_keep_trailing_newline(true);
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.add_filter("hex64", hex64_filter);
    env.add_filter("opt_u16", opt_u16_filter);
    env.add_filter("schema_bytes", schema_bytes_filter);
    env.add_filter("indent_block", indent_block_filter);
}

fn embedded_environment() -> &'static Environment<'static> {
    static ENV: OnceLock<Environment<'static>> = OnceLock::new();
    ENV.get_or_init(|| {
        let mut env = Environment::new();
        configure_environment(&mut env);
        for kind in TemplateKind::ALL {
            env.add_template(kind.file_name(), kind.embedded_source())
                .expect("embedded minijinja template must parse");
        }
        env
    })
}

pub(crate) fn render<T: Serialize>(kind: TemplateKind, ctx: &T) -> Result<String, CodegenError> {
    if let Some(dir) = std::env::var_os(TEMPLATE_DIR_ENV_VAR) {
        let path = PathBuf::from(dir).join(kind.file_name());
        let source = std::fs::read_to_string(&path).map_err(|err| {
            CodegenError(format!("cannot read template {}: {err}", path.display()))
        })?;
        let mut env = Environment::new();
        configure_environment(&mut env);
        return env
            .render_named_str(kind.file_name(), &source, ctx)
            .map_err(|err| CodegenError(format!("template {} failed: {err}", kind.file_name())));
    }

    embedded_environment()
        .get_template(kind.file_name())
        .and_then(|tmpl| tmpl.render(ctx))
        .map_err(|err| CodegenError(format!("template {} failed: {err}", kind.file_name())))
}

fn hex64_filter(value: u64) -> String {
    format!("0x{value:016x}")
}

fn opt_u16_filter(value: Option<u16>) -> String {
    value.map_or_else(|| "NONE_U16".to_string(), |v| v.to_string())
}

fn schema_bytes_filter(bytes: &str) -> String {
    if 34 + bytes.len() <= 80 {
        return format!("b\"{bytes}\"");
    }
    let chunks: Vec<&str> = bytes
        .as_bytes()
        .chunks(74)
        .map(|chunk| std::str::from_utf8(chunk).expect("ASCII schema identifiers"))
        .collect();
    let mut out = String::from("b\"\\\n");
    for (i, chunk) in chunks.iter().enumerate() {
        if i + 1 < chunks.len() {
            out.push_str("    ");
            out.push_str(chunk);
            out.push_str("\\\n");
        } else {
            out.push_str("    ");
            out.push_str(chunk);
            out.push('"');
        }
    }
    out
}

fn indent_block_filter(value: &str, indent: &str) -> String {
    value
        .trim_end_matches('\n')
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
