mod flat_factory;
mod flat_model;
mod template;
mod tree_factory;
mod tree_model;

use crate::asdl::Module;
use crate::emission::flat_factory::{build_cpp_flat_context, build_flat_rust_contexts};
use crate::emission::template::{TemplateKind, render};
use crate::emission::tree_factory::build_tree_contexts;
use crate::flat::{FlatLayout, GeneratedFlat};
use crate::rust::{CodegenError, GeneratedRust, RustLayout};

pub(crate) fn render_rust_trees(
    mod_node: &Module,
    input_name: &str,
    layout: &RustLayout,
) -> Result<GeneratedRust, CodegenError> {
    let contexts = build_tree_contexts(mod_node, input_name, layout)?;
    Ok(GeneratedRust {
        shared: render(TemplateKind::SharedRs, &contexts.shared)?,
        arena: render(TemplateKind::ArenaRs, &contexts.arena)?,
        owned: render(TemplateKind::OwnedRs, &contexts.owned)?,
        views: render(TemplateKind::ViewsRs, &contexts.views)?,
        sexpr: render(TemplateKind::SexprRs, &contexts.sexpr)?,
    })
}

pub(crate) fn render_rust_flat(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
    layout: &FlatLayout,
) -> Result<GeneratedFlat, CodegenError> {
    let (flat_ctx, convert_ctx) =
        build_flat_rust_contexts(mod_node, input_name, schema_hash, layout)?;
    Ok(GeneratedFlat {
        flat: render(TemplateKind::FlatRs, &flat_ctx)?,
        convert: render(TemplateKind::ConvertRs, &convert_ctx)?,
    })
}

pub(crate) fn render_cpp_flat(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
    layout: &FlatLayout,
) -> Result<String, CodegenError> {
    let ctx = build_cpp_flat_context(mod_node, input_name, schema_hash, layout);
    render(TemplateKind::FlatHpp, &ctx)
}
