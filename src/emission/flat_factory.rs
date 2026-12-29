use std::collections::{HashMap, HashSet};

use crate::asdl::{BUILTIN_TYPES, Field, Module};
use crate::emission::flat_model::{
    CppCtorRecordModel, CppEnumModel, CppExpectedCtorModel, CppExpectedFieldModel,
    CppExpectedTypeModel, CppFieldModel, CppFlatFileContext, CppLinkedItemModel, CppProductModel,
    CppProjectionModel, CppStableCtorRecordModel, CppStableRecordModel, CppSumArmModel,
    CppSumViewModel, CppViewArmModel, FlatArenaRootModel, FlatExpectedCtorModel,
    FlatExpectedFieldModel, FlatExpectedTypeModel, FlatFreezeCtorModel, FlatFreezeFieldModel,
    FlatFreezeInlineProductModel, FlatFreezeItemModel, FlatPortTargetModel, FlatRecordFieldModel,
    FlatRustFileContext, FlatSchemaCtorModel, FlatSchemaFieldModel, FlatSchemaTypeModel,
    FlatSimpleSumModel, FlatStableCtorModel, FlatStableCtorRecordModel, FlatStableProjModel,
    FlatStableRecordModel, FlatStableSumModel, FlatTagEnumModel, FlatTypeConstModel,
};
use crate::flat::{FlatInfoKind, FlatLayout, FlatTypeInfo};
use crate::rust::{CodegenError, camel, rust_field, uncamel};

pub(crate) fn build_flat_rust_context(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
    layout: &FlatLayout,
) -> Result<FlatRustFileContext, CodegenError> {
    let infos = &layout.infos;

    let mut tag_enums = Vec::new();
    let mut arena_roots = Vec::new();

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        match info.kind {
            FlatInfoKind::Product => {
                arena_roots.push(FlatArenaRootModel {
                    rust_name: info.rust.clone(),
                    upper_name: info.name.to_uppercase(),
                    shared: info.shared,
                });
            }
            FlatInfoKind::CompoundSum => {
                tag_enums.push(FlatTagEnumModel {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
                });
                arena_roots.push(FlatArenaRootModel {
                    rust_name: info.rust.clone(),
                    upper_name: info.name.to_uppercase(),
                    shared: false,
                });
            }
            FlatInfoKind::SimpleSum => {}
        }
    }

    let (
        has_stable,
        port_targets,
        stable_records,
        stable_sums,
        stable_projections,
        freeze_items,
        referenced_inline_products,
        referenced_simple_sums,
    ) = build_stable_and_freeze(mod_node, infos);

    let (_, _, expected_type_names) = collect_stable_subset(mod_node, infos);
    let expected_types = build_rust_expected_types(&expected_type_names, infos);

    let (
        module_name_off,
        module_name_len,
        schema_strings,
        schema_fields,
        schema_ctors,
        schema_types,
        type_constants,
    ) = build_schema_tables(mod_node, layout)?;

    Ok(FlatRustFileContext {
        input_name: input_name.to_string(),
        abi_version: mod_node.version,
        schema_hash,
        module_name_off,
        module_name_len,
        tag_enums,
        arena_roots,
        has_stable,
        port_targets,
        stable_records,
        stable_sums,
        stable_projections,
        freeze_items,
        referenced_inline_products,
        referenced_simple_sums,
        schema_strings,
        expected_types,
        schema_fields,
        schema_ctors,
        schema_types,
        type_constants,
    })
}

fn topo_sort_plain_products<'a>(
    mod_node: &'a Module,
    infos: &HashMap<String, FlatTypeInfo>,
) -> Vec<&'a str> {
    let name_map: HashMap<&str, &'a str> = mod_node
        .dfns
        .iter()
        .map(|d| (d.name.as_str(), d.name.as_str()))
        .collect();
    let mut visited = HashSet::new();
    let mut out = Vec::new();

    fn visit<'a>(
        name: &'a str,
        infos: &HashMap<String, FlatTypeInfo>,
        name_map: &HashMap<&str, &'a str>,
        visited: &mut HashSet<&'a str>,
        out: &mut Vec<&'a str>,
    ) {
        if !visited.insert(name) {
            return;
        }
        let info = &infos[name];
        for f in info.record_fields(None) {
            if !f.opt
                && let Some(ti) = infos.get(&f.ty)
                && ti.plain
            {
                visit(name_map[f.ty.as_str()], infos, name_map, visited, out);
            }
        }
        out.push(name);
    }

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        if info.kind == FlatInfoKind::Product && info.plain {
            visit(d.name.as_str(), infos, &name_map, &mut visited, &mut out);
        }
    }
    out
}

pub(crate) fn build_cpp_flat_context(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
    layout: &FlatLayout,
) -> CppFlatFileContext {
    let infos = &layout.infos;
    let mod_snake = uncamel(&mod_node.name);
    let namespace = cpp_field(&mod_snake);
    let ns_prefix = format!("::{namespace}::");
    let header_guard = format!("DBT_ASDL_{}_FLAT_HPP", mod_snake.to_uppercase());

    let type_constants: Vec<FlatTypeConstModel> = layout
        .types
        .iter()
        .map(|t| FlatTypeConstModel {
            upper_name: t.to_uppercase(),
            index: layout.type_index[t],
        })
        .collect();

    let mut forward_decls = Vec::new();
    let mut enums = Vec::new();
    let mut linked_items = Vec::new();
    let mut stable_records = Vec::new();
    let mut sum_views = Vec::new();
    let mut projections = Vec::new();

    let plain_order = topo_sort_plain_products(mod_node, infos);
    let plain_products: Vec<CppProductModel> = plain_order
        .iter()
        .map(|&name| {
            let info = &infos[name];
            let fields = info
                .record_fields(None)
                .iter()
                .map(|f| CppFieldModel {
                    cpp_name: cpp_field(f.name.as_deref().unwrap()),
                    ty: cpp_record_ty(f, infos, ""),
                })
                .collect();
            CppProductModel {
                cpp_name: info.rust.clone(),
                fields,
            }
        })
        .collect();

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        match info.kind {
            FlatInfoKind::Product => {
                forward_decls.push(info.rust.clone());
                let rec_fields = info.record_fields(None);
                if !info.plain {
                    let fields = rec_fields
                        .iter()
                        .map(|f| CppFieldModel {
                            cpp_name: cpp_field(f.name.as_deref().unwrap()),
                            ty: cpp_record_ty(f, infos, ""),
                        })
                        .collect();
                    linked_items.push(CppLinkedItemModel::Product {
                        cpp_name: info.rust.clone(),
                        fields,
                    });
                }
                let node_ty = if info.stable && rec_fields.iter().any(|f| has_port_edge(f, infos)) {
                    let fields = rec_fields
                        .iter()
                        .map(|f| CppFieldModel {
                            cpp_name: cpp_field(f.name.as_deref().unwrap()),
                            ty: cpp_stable_proj_ty(f, infos, &ns_prefix),
                        })
                        .collect();
                    stable_records.push(CppStableRecordModel::Product {
                        cpp_name: info.rust.clone(),
                        host_ty: format!("{ns_prefix}{}", info.rust),
                        fields,
                    });
                    format!("stable::{}", info.rust)
                } else {
                    info.rust.clone()
                };
                projections.push(CppProjectionModel::Product {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    upper_name: info.name.to_uppercase(),
                    stable: info.stable,
                    node_ty,
                });
            }
            FlatInfoKind::SimpleSum => {
                enums.push(CppEnumModel::SimpleSum {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
                });
            }
            FlatInfoKind::CompoundSum => {
                forward_decls.push(info.rust.clone());
                enums.push(CppEnumModel::CompoundSum {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
                });

                let ns = cpp_field(&info.name);
                let mut ctor_records = Vec::new();
                let mut stable_ctors = Vec::new();
                let mut arms = Vec::new();
                let mut view_arms = Vec::new();
                for c in &info.constructors {
                    let cpp_name = camel(&c.name);
                    let snake_name = uncamel(&cpp_name);
                    let union_field = cpp_field(&snake_name);
                    let has_record = info.ctor_has_record(c);
                    let mut proj_ty = String::new();
                    if has_record {
                        let rec_fields = info.record_fields(Some(c));
                        let fields = rec_fields
                            .iter()
                            .map(|f| CppFieldModel {
                                cpp_name: cpp_field(f.name.as_deref().unwrap()),
                                ty: cpp_record_ty(f, infos, &ns_prefix),
                            })
                            .collect();
                        ctor_records.push(CppCtorRecordModel {
                            cpp_name: cpp_name.clone(),
                            union_field: union_field.clone(),
                            fields,
                        });
                        if info.stable && rec_fields.iter().any(|f| has_port_edge(f, infos)) {
                            let stable_fields = rec_fields
                                .iter()
                                .map(|f| CppFieldModel {
                                    cpp_name: cpp_field(f.name.as_deref().unwrap()),
                                    ty: cpp_stable_proj_ty(f, infos, &ns_prefix),
                                })
                                .collect();
                            stable_ctors.push(CppStableCtorRecordModel {
                                cpp_name: cpp_name.clone(),
                                host_ty: format!("{ns_prefix}{ns}::{cpp_name}"),
                                fields: stable_fields,
                            });
                            proj_ty = format!("stable::{ns}::{cpp_name}");
                        } else {
                            proj_ty = format!("{ns}::{cpp_name}");
                        }
                    }
                    arms.push(CppSumArmModel {
                        cpp_name: cpp_name.clone(),
                        snake_name: snake_name.clone(),
                        union_field,
                        has_record,
                    });
                    view_arms.push(CppViewArmModel {
                        cpp_name,
                        snake_name,
                        has_record,
                        proj_ty,
                    });
                }
                if !stable_ctors.is_empty() {
                    stable_records.push(CppStableRecordModel::CompoundSum {
                        namespace: ns.clone(),
                        ctors: stable_ctors,
                    });
                }
                linked_items.push(CppLinkedItemModel::CompoundSum {
                    cpp_name: info.rust.clone(),
                    namespace: ns,
                    ctors: ctor_records,
                    arms,
                });
                sum_views.push(CppSumViewModel {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    stable: info.stable,
                    arms: view_arms,
                });
                projections.push(CppProjectionModel::CompoundSum {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    upper_name: info.name.to_uppercase(),
                    stable: info.stable,
                });
            }
        }
    }

    let (has_stable, port_targets, expected_type_names) = collect_stable_subset(mod_node, infos);
    let expected_types = build_cpp_expected_types(&expected_type_names, infos, &ns_prefix);
    CppFlatFileContext {
        input_name: input_name.to_string(),
        header_guard,
        namespace,
        abi_version: mod_node.version,
        schema_hash,
        type_constants,
        forward_decls,
        enums,
        plain_products,
        linked_items,
        stable_records,
        has_stable,
        port_targets,
        expected_types,
        sum_views,
        projections,
    }
}

fn builtin_enc(ty: &str) -> Option<&'static str> {
    match ty {
        "identifier" | "string" => Some("Str"),
        "byte" => Some("Byte"),
        "int" => Some("Int"),
        "long" => Some("Long"),
        "bool" => Some("Bool"),
        _ => None,
    }
}

fn product_rust_ty(info: &FlatTypeInfo, lt: &str, mod_prefix: &str) -> String {
    if info.shared {
        format!("{mod_prefix}::shared::{}", info.rust)
    } else {
        format!("{mod_prefix}::arena::{}{lt}", info.rust)
    }
}

fn payload_rust_ty(
    sum: &FlatTypeInfo,
    ctor: &crate::asdl::Constructor,
    infos: &HashMap<String, FlatTypeInfo>,
    lt: &str,
    mod_prefix: &str,
) -> String {
    let mod_name = uncamel(&sum.rust);
    let c_rust = camel(&ctor.name);
    if sum.payload_has_lifetime(ctor, infos) {
        format!("{mod_prefix}::arena::{mod_name}::{c_rust}{lt}")
    } else {
        format!("{mod_prefix}::arena::{mod_name}::{c_rust}")
    }
}

fn has_port_edge(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> bool {
    if BUILTIN_TYPES.contains(&f.ty.as_str()) {
        return false;
    }
    let ti = &infos[&f.ty];
    if ti.kind == FlatInfoKind::SimpleSum {
        return false;
    }
    if f.opt {
        return true;
    }
    ti.compound()
}

fn proj_field_ty(
    f: &Field,
    infos: &HashMap<String, FlatTypeInfo>,
    port_prefix: &str,
    mod_prefix: &str,
    port_target_set: &mut HashSet<String>,
) -> String {
    let t = f.ty.as_str();
    if f.seq {
        return match t {
            "bool" => "dbt_asdl::ArenaList<'t, bool>".to_string(),
            "byte" => "dbt_asdl::ArenaList<'t, u8>".to_string(),
            "int" => "dbt_asdl::ArenaList<'t, i32>".to_string(),
            "long" => "dbt_asdl::ArenaList<'t, i64>".to_string(),
            "identifier" | "string" => {
                "dbt_asdl::ArenaList<'t, dbt_asdl::ArenaStr<'t>>".to_string()
            }
            _ => {
                let ti = &infos[t];
                if ti.kind == FlatInfoKind::SimpleSum {
                    format!("dbt_asdl::ArenaList<'t, {mod_prefix}::shared::{}>", ti.rust)
                } else if ti.plain {
                    format!("dbt_asdl::ArenaList<'t, {}>", product_rust_ty(ti, "<'t>", mod_prefix))
                } else {
                    port_target_set.insert(ti.name.clone());
                    format!(
                        "dbt_asdl::ArenaList<'t, dbt_asdl::PortRef<'t, {port_prefix}::{}>>",
                        ti.rust
                    )
                }
            }
        };
    }
    if f.opt {
        return match t {
            "bool" => "dbt_asdl::OptBool".to_string(),
            "byte" => "dbt_asdl::OptByte".to_string(),
            "int" => "dbt_asdl::OptInt".to_string(),
            "long" => "dbt_asdl::OptLong".to_string(),
            "identifier" | "string" => "dbt_asdl::OptStr<'t>".to_string(),
            _ => {
                let ti = &infos[t];
                if ti.kind == FlatInfoKind::SimpleSum {
                    format!("dbt_asdl::OptEnum<{mod_prefix}::shared::{}>", ti.rust)
                } else {
                    port_target_set.insert(ti.name.clone());
                    format!("dbt_asdl::OptPortRef<'t, {port_prefix}::{}>", ti.rust)
                }
            }
        };
    }
    match t {
        "bool" => "bool".to_string(),
        "byte" => "u8".to_string(),
        "int" => "i32".to_string(),
        "long" => "i64".to_string(),
        "identifier" | "string" => "dbt_asdl::ArenaStr<'t>".to_string(),
        _ => {
            let ti = &infos[t];
            if ti.kind == FlatInfoKind::SimpleSum {
                format!("{mod_prefix}::shared::{}", ti.rust)
            } else if ti.plain {
                product_rust_ty(ti, "<'t>", mod_prefix)
            } else {
                port_target_set.insert(ti.name.clone());
                format!("dbt_asdl::PortRef<'t, {port_prefix}::{}>", ti.rust)
            }
        }
    }
}

fn proj_field_is_copy(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> bool {
    if f.seq {
        return false;
    }
    if f.opt || BUILTIN_TYPES.contains(&f.ty.as_str()) {
        return true;
    }
    let ti = &infos[&f.ty];
    if ti.kind == FlatInfoKind::SimpleSum || ti.compound() {
        return true;
    }
    ti.copyable
}

fn build_proj_fields(
    fields: &[Field],
    infos: &HashMap<String, FlatTypeInfo>,
    port_prefix: &str,
    mod_prefix: &str,
    port_target_set: &mut HashSet<String>,
) -> (Vec<&'static str>, Vec<FlatRecordFieldModel>) {
    let copyable = fields.iter().all(|f| proj_field_is_copy(f, infos));
    let derives = if copyable {
        vec!["Clone", "Copy", "Debug"]
    } else {
        vec!["Debug"]
    };
    let rows = fields
        .iter()
        .map(|f| {
            let fname = f.name.as_deref().unwrap();
            FlatRecordFieldModel {
                rust_name: rust_field(fname),
                ty: proj_field_ty(f, infos, port_prefix, mod_prefix, port_target_set),
            }
        })
        .collect();
    (derives, rows)
}

fn freeze_label(f: &Field, infos: &HashMap<String, FlatTypeInfo>, inside_inline: bool) -> String {
    let t = f.ty.as_str();
    if f.seq {
        let elem_field = Field::new(f.ty.clone(), None, Vec::new());
        return format!("ArenaList<{}>", freeze_label(&elem_field, infos, inside_inline));
    }
    if f.opt {
        return match t {
            "bool" => "OptBool".to_string(),
            "byte" => "OptByte".to_string(),
            "int" => "OptInt".to_string(),
            "long" => "OptLong".to_string(),
            "identifier" | "string" => "OptStr".to_string(),
            _ => {
                let ti = &infos[t];
                if ti.kind == FlatInfoKind::SimpleSum {
                    format!("OptEnum<{t}(u8)>")
                } else if inside_inline && ti.plain {
                    format!("Option<&{}>", ti.rust)
                } else {
                    format!("OptPort<{t}>")
                }
            }
        };
    }
    match t {
        "bool" => "bool".to_string(),
        "byte" => "u8".to_string(),
        "int" => "i32".to_string(),
        "long" => "i64".to_string(),
        "identifier" | "string" => "ArenaStr".to_string(),
        _ => {
            let ti = &infos[t];
            if ti.kind == FlatInfoKind::SimpleSum {
                format!("{t}(u8)")
            } else if ti.plain {
                ti.rust.clone()
            } else {
                format!("Port<{t}>")
            }
        }
    }
}

fn collect_inline_deps(
    name: &str,
    infos: &HashMap<String, FlatTypeInfo>,
    referenced_inline_products: &mut HashSet<String>,
    referenced_simple_sums: &mut HashSet<String>,
) {
    let info = &infos[name];
    for f in info.record_fields(None) {
        if BUILTIN_TYPES.contains(&f.ty.as_str()) {
            continue;
        }
        let ti = &infos[&f.ty];
        if ti.kind == FlatInfoKind::SimpleSum && !ti.stable {
            referenced_simple_sums.insert(f.ty.clone());
        } else if ti.plain && !ti.stable && referenced_inline_products.insert(f.ty.clone()) {
            collect_inline_deps(&f.ty, infos, referenced_inline_products, referenced_simple_sums);
        }
    }
}

fn build_freeze_fields(
    fields: &[Field],
    infos: &HashMap<String, FlatTypeInfo>,
    inside_inline: bool,
    referenced_inline_products: &mut HashSet<String>,
    referenced_simple_sums: &mut HashSet<String>,
) -> Vec<FlatFreezeFieldModel> {
    fields
        .iter()
        .map(|f| {
            if !BUILTIN_TYPES.contains(&f.ty.as_str()) {
                let ti = &infos[&f.ty];
                if ti.kind == FlatInfoKind::SimpleSum && !ti.stable {
                    referenced_simple_sums.insert(f.ty.clone());
                } else if ti.plain
                    && !f.opt
                    && !ti.stable
                    && referenced_inline_products.insert(f.ty.clone())
                {
                    collect_inline_deps(
                        &f.ty,
                        infos,
                        referenced_inline_products,
                        referenced_simple_sums,
                    );
                }
            }
            let fname = f.name.as_deref().unwrap();
            FlatFreezeFieldModel {
                name: fname.to_string(),
                rust_name: rust_field(fname),
                label: freeze_label(f, infos, inside_inline),
            }
        })
        .collect()
}

type StableModels = (
    bool,
    Vec<FlatPortTargetModel>,
    Vec<FlatStableRecordModel>,
    Vec<FlatStableSumModel>,
    Vec<FlatStableProjModel>,
    Vec<FlatFreezeItemModel>,
    Vec<FlatFreezeInlineProductModel>,
    Vec<FlatSimpleSumModel>,
);

fn build_stable_and_freeze(
    mod_node: &Module,
    infos: &HashMap<String, FlatTypeInfo>,
) -> StableModels {
    let stable: Vec<&FlatTypeInfo> = mod_node
        .dfns
        .iter()
        .map(|d| &infos[&d.name])
        .filter(|info| info.stable)
        .collect();
    if stable.is_empty() {
        return (
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
    }

    let mut port_target_set = HashSet::new();
    let mut stable_records = Vec::new();
    let mut stable_sums = Vec::new();
    let mut stable_projections = Vec::new();
    let mut freeze_items = Vec::new();
    let mut referenced_inline_set = HashSet::new();
    let mut referenced_simple_set = HashSet::new();

    for info in stable {
        match info.kind {
            FlatInfoKind::Product => {
                let rec_fields = info.record_fields(None);
                let arena_ty_static = product_rust_ty(info, "<'static>", "super");
                let needs_proj = rec_fields.iter().any(|f| has_port_edge(f, infos));
                let (proj_ty, proj_ty_static) = if needs_proj {
                    let (derives, fields) = build_proj_fields(
                        &rec_fields,
                        infos,
                        "port",
                        "super",
                        &mut port_target_set,
                    );
                    stable_records.push(FlatStableRecordModel::Product {
                        name: info.name.clone(),
                        rust_name: info.rust.clone(),
                        arena_ty_static: arena_ty_static.clone(),
                        derives,
                        fields,
                    });
                    (format!("{}<'t>", info.rust), format!("{}<'static>", info.rust))
                } else {
                    (product_rust_ty(info, "<'t>", "super"), arena_ty_static.clone())
                };
                stable_projections.push(FlatStableProjModel::Product {
                    name: info.name.clone(),
                    proj_ty,
                    proj_ty_static: proj_ty_static.clone(),
                });
                freeze_items.push(FlatFreezeItemModel::Product {
                    name: info.name.clone(),
                    ty_static: proj_ty_static,
                    fields: build_freeze_fields(
                        &rec_fields,
                        infos,
                        false,
                        &mut referenced_inline_set,
                        &mut referenced_simple_set,
                    ),
                });
            }
            FlatInfoKind::CompoundSum => {
                let mod_name = uncamel(&info.rust);
                let mut proj_ctors = Vec::new();
                let mut view_ctors = Vec::new();
                let mut freeze_ctors = Vec::new();

                for c in &info.constructors {
                    let rust_name = camel(&c.name);
                    let has_record = info.ctor_has_record(c);
                    if !has_record {
                        freeze_ctors.push(FlatFreezeCtorModel {
                            rust_name,
                            has_record: false,
                            ty_static: String::new(),
                            fields: Vec::new(),
                        });
                        continue;
                    }
                    let rec_fields = info.record_fields(Some(c));
                    let needs_proj = rec_fields.iter().any(|f| has_port_edge(f, infos));
                    let (proj_ty, proj_ty_static) = if needs_proj {
                        let (derives, fields) = build_proj_fields(
                            &rec_fields,
                            infos,
                            "super::port",
                            "super::super",
                            &mut port_target_set,
                        );
                        proj_ctors.push(FlatStableCtorRecordModel {
                            rust_name: rust_name.clone(),
                            arena_ty_static: payload_rust_ty(
                                info,
                                c,
                                infos,
                                "<'static>",
                                "super::super",
                            ),
                            derives,
                            fields,
                        });
                        (
                            format!("{mod_name}::{rust_name}<'t>"),
                            format!("{mod_name}::{rust_name}<'static>"),
                        )
                    } else {
                        (
                            payload_rust_ty(info, c, infos, "<'t>", "super"),
                            payload_rust_ty(info, c, infos, "<'static>", "super"),
                        )
                    };
                    view_ctors.push(FlatStableCtorModel {
                        snake_name: uncamel(&rust_name),
                        rust_name: rust_name.clone(),
                        proj_ty,
                        proj_ty_static: proj_ty_static.clone(),
                    });
                    freeze_ctors.push(FlatFreezeCtorModel {
                        rust_name,
                        has_record: true,
                        ty_static: proj_ty_static,
                        fields: build_freeze_fields(
                            &rec_fields,
                            infos,
                            false,
                            &mut referenced_inline_set,
                            &mut referenced_simple_set,
                        ),
                    });
                }

                if !proj_ctors.is_empty() {
                    stable_records.push(FlatStableRecordModel::CompoundSum {
                        name: mod_name,
                        rust_name: info.rust.clone(),
                        ctors: proj_ctors,
                    });
                }
                stable_sums.push(FlatStableSumModel {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    ctors: view_ctors,
                });
                stable_projections.push(FlatStableProjModel::CompoundSum {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                });
                freeze_items.push(FlatFreezeItemModel::CompoundSum {
                    name: info.name.clone(),
                    ctors: freeze_ctors,
                });
            }
            FlatInfoKind::SimpleSum => {}
        }
    }

    let port_targets = mod_node
        .dfns
        .iter()
        .filter(|d| port_target_set.contains(&d.name))
        .enumerate()
        .map(|(index, d)| {
            let info = &infos[&d.name];
            FlatPortTargetModel {
                name: info.name.clone(),
                rust_name: info.rust.clone(),
                index,
            }
        })
        .collect();
    let referenced_inline_products = mod_node
        .dfns
        .iter()
        .filter(|d| referenced_inline_set.contains(&d.name))
        .map(|d| {
            let info = &infos[&d.name];
            let rec_fields = info.record_fields(None);
            let mut dummy_inline = HashSet::new();
            let mut dummy_simple = HashSet::new();
            FlatFreezeInlineProductModel {
                name: info.name.clone(),
                ty_static: product_rust_ty(info, "<'static>", "super"),
                fields: build_freeze_fields(
                    &rec_fields,
                    infos,
                    true,
                    &mut dummy_inline,
                    &mut dummy_simple,
                ),
            }
        })
        .collect();

    let referenced_simple_sums = mod_node
        .dfns
        .iter()
        .filter(|d| referenced_simple_set.contains(&d.name))
        .map(|d| {
            let info = &infos[&d.name];
            FlatSimpleSumModel {
                name: d.name.clone(),
                ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
            }
        })
        .collect();

    (
        true,
        port_targets,
        stable_records,
        stable_sums,
        stable_projections,
        freeze_items,
        referenced_inline_products,
        referenced_simple_sums,
    )
}

fn field_enc_name(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> &'static str {
    let t = f.ty.as_str();
    if f.seq {
        return "Seq";
    }
    let opt = f.opt;
    match t {
        "bool" => {
            if opt {
                "OptBool"
            } else {
                "Bool"
            }
        }
        "byte" => {
            if opt {
                "OptByte"
            } else {
                "Byte"
            }
        }
        "int" => {
            if opt {
                "OptInt"
            } else {
                "Int"
            }
        }
        "long" => {
            if opt {
                "OptLong"
            } else {
                "Long"
            }
        }
        "identifier" | "string" => {
            if opt {
                "OptStr"
            } else {
                "Str"
            }
        }
        _ => {
            let ti = &infos[t];
            if ti.kind == FlatInfoKind::SimpleSum {
                if opt { "OptSimpleSum" } else { "SimpleSum" }
            } else if opt {
                "OptNode"
            } else if ti.plain {
                "InlineNode"
            } else {
                "Node"
            }
        }
    }
}

fn field_elem_enc(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> Option<&'static str> {
    if !f.seq {
        return None;
    }
    let t = f.ty.as_str();
    if let Some(enc) = builtin_enc(t) {
        return Some(enc);
    }
    let ti = &infos[t];
    Some(match ti.kind {
        FlatInfoKind::SimpleSum => "SimpleSum",
        FlatInfoKind::Product if ti.plain => "InlineNode",
        FlatInfoKind::Product | FlatInfoKind::CompoundSum => "Node",
    })
}

fn c_enc_const(enc: &'static str) -> &'static str {
    match enc {
        "Bool" => "ASDL_ENC_BOOL",
        "Byte" => "ASDL_ENC_BYTE",
        "Int" => "ASDL_ENC_INT",
        "Long" => "ASDL_ENC_LONG",
        "SimpleSum" => "ASDL_ENC_SIMPLE_SUM",
        "Str" => "ASDL_ENC_STR",
        "Node" => "ASDL_ENC_NODE",
        "InlineNode" => "ASDL_ENC_INLINE_NODE",
        "OptBool" => "ASDL_ENC_OPT_BOOL",
        "OptByte" => "ASDL_ENC_OPT_BYTE",
        "OptInt" => "ASDL_ENC_OPT_INT",
        "OptLong" => "ASDL_ENC_OPT_LONG",
        "OptSimpleSum" => "ASDL_ENC_OPT_SIMPLE_SUM",
        "OptStr" => "ASDL_ENC_OPT_STR",
        "OptNode" => "ASDL_ENC_OPT_NODE",
        "Seq" => "ASDL_ENC_SEQ",
        other => unreachable!("unknown FlatEnc variant: {other}"),
    }
}

fn c_kind_const(kind: &'static str) -> &'static str {
    match kind {
        "Product" => "ASDL_TYPE_KIND_PRODUCT",
        "SimpleSum" => "ASDL_TYPE_KIND_SIMPLE_SUM",
        "Sum" => "ASDL_TYPE_KIND_SUM",
        other => unreachable!("unknown expected FlatTypeKind variant: {other}"),
    }
}

fn collect_stable_subset(
    mod_node: &Module,
    infos: &HashMap<String, FlatTypeInfo>,
) -> (bool, Vec<FlatPortTargetModel>, Vec<String>) {
    let stable: Vec<&FlatTypeInfo> = mod_node
        .dfns
        .iter()
        .map(|d| &infos[&d.name])
        .filter(|info| info.stable)
        .collect();
    if stable.is_empty() {
        return (false, Vec::new(), Vec::new());
    }

    let mut port_target_set = HashSet::new();
    let mut referenced_inline_set = HashSet::new();
    let mut referenced_simple_set = HashSet::new();

    let mut scan_fields = |fields: &[Field]| {
        for f in fields {
            if has_port_edge(f, infos) {
                port_target_set.insert(f.ty.clone());
            }
            if !BUILTIN_TYPES.contains(&f.ty.as_str()) {
                let ti = &infos[&f.ty];
                if ti.kind == FlatInfoKind::SimpleSum && !ti.stable {
                    referenced_simple_set.insert(f.ty.clone());
                } else if ti.plain
                    && !f.opt
                    && !ti.stable
                    && referenced_inline_set.insert(f.ty.clone())
                {
                    collect_inline_deps(
                        &f.ty,
                        infos,
                        &mut referenced_inline_set,
                        &mut referenced_simple_set,
                    );
                }
            }
        }
    };

    for info in &stable {
        match info.kind {
            FlatInfoKind::Product => {
                let rec_fields = info.record_fields(None);
                scan_fields(&rec_fields);
            }
            FlatInfoKind::CompoundSum => {
                for c in &info.constructors {
                    if info.ctor_has_record(c) {
                        let rec_fields = info.record_fields(Some(c));
                        scan_fields(&rec_fields);
                    }
                }
            }
            FlatInfoKind::SimpleSum => {}
        }
    }

    let port_targets = mod_node
        .dfns
        .iter()
        .filter(|d| port_target_set.contains(&d.name))
        .enumerate()
        .map(|(index, d)| {
            let info = &infos[&d.name];
            FlatPortTargetModel {
                name: info.name.clone(),
                rust_name: info.rust.clone(),
                index,
            }
        })
        .collect();

    let mut expected_names: Vec<String> = stable.iter().map(|info| info.name.clone()).collect();
    expected_names.extend(
        mod_node
            .dfns
            .iter()
            .filter(|d| referenced_inline_set.contains(&d.name))
            .map(|d| d.name.clone()),
    );
    expected_names.extend(
        mod_node
            .dfns
            .iter()
            .filter(|d| referenced_simple_set.contains(&d.name))
            .map(|d| d.name.clone()),
    );

    (true, port_targets, expected_names)
}

fn build_rust_expected_types(
    expected_names: &[String],
    infos: &HashMap<String, FlatTypeInfo>,
) -> Vec<FlatExpectedTypeModel> {
    expected_names
        .iter()
        .enumerate()
        .map(|(t_idx, name)| {
            let info = &infos[name];
            let kind = match info.kind {
                FlatInfoKind::Product => "Product",
                FlatInfoKind::SimpleSum => "SimpleSum",
                FlatInfoKind::CompoundSum => "Sum",
            };
            let enc = match info.kind {
                FlatInfoKind::SimpleSum => "SimpleSum",
                FlatInfoKind::Product if info.plain => "InlineNode",
                FlatInfoKind::Product | FlatInfoKind::CompoundSum => "Node",
            };
            let (record_size_expr, record_align_expr) = if info.kind == FlatInfoKind::Product {
                let ty = product_rust_ty(info, "<'static>", "super");
                (
                    format!("std::mem::size_of::<{ty}>() as u16"),
                    format!("std::mem::align_of::<{ty}>() as u8"),
                )
            } else {
                ("0".to_string(), "0".to_string())
            };

            let (fields_static, fields) = if info.kind == FlatInfoKind::Product {
                let owner = product_rust_ty(info, "<'static>", "super");
                let rf = info.record_fields(None);
                let attr_count = info.attributes.len();
                let rows: Vec<FlatExpectedFieldModel> = rf
                    .iter()
                    .enumerate()
                    .map(|(idx, f)| {
                        let fname = f.name.as_deref().unwrap();
                        FlatExpectedFieldModel {
                            name: fname.to_string(),
                            type_name: f.ty.clone(),
                            owner: owner.clone(),
                            rust_field: rust_field(fname),
                            enc: field_enc_name(f, infos),
                            is_attr: idx < attr_count,
                            elem_enc: field_elem_enc(f, infos),
                        }
                    })
                    .collect();
                let stat = (!rows.is_empty()).then(|| format!("EXPECTED_FIELDS_T{t_idx}"));
                (stat, rows)
            } else {
                (None, Vec::new())
            };

            let (ctors_static, ctors) =
                if matches!(info.kind, FlatInfoKind::SimpleSum | FlatInfoKind::CompoundSum) {
                    let rows: Vec<FlatExpectedCtorModel> = info
                        .constructors
                        .iter()
                        .enumerate()
                        .map(|(tag, c)| {
                            let cname = camel(&c.name);
                            let has_rec =
                                info.kind == FlatInfoKind::CompoundSum && info.ctor_has_record(c);
                            let payload_size_expr = if has_rec {
                                format!(
                                    "std::mem::size_of::<{}>() as u16",
                                    payload_rust_ty(info, c, infos, "<'static>", "super")
                                )
                            } else {
                                "dbt_asdl::NONE_U16".to_string()
                            };
                            let (c_fields_static, c_fields) = if has_rec {
                                let owner = payload_rust_ty(info, c, infos, "<'static>", "super");
                                let rf = info.record_fields(Some(c));
                                let attr_count = info.attributes.len();
                                let frows: Vec<FlatExpectedFieldModel> = rf
                                    .iter()
                                    .enumerate()
                                    .map(|(idx, f)| {
                                        let fname = f.name.as_deref().unwrap();
                                        FlatExpectedFieldModel {
                                            name: fname.to_string(),
                                            type_name: f.ty.clone(),
                                            owner: owner.clone(),
                                            rust_field: rust_field(fname),
                                            enc: field_enc_name(f, infos),
                                            is_attr: idx < attr_count,
                                            elem_enc: field_elem_enc(f, infos),
                                        }
                                    })
                                    .collect();
                                let fstat = (!frows.is_empty())
                                    .then(|| format!("EXPECTED_FIELDS_T{t_idx}_C{tag}"));
                                (fstat, frows)
                            } else {
                                (None, Vec::new())
                            };
                            FlatExpectedCtorModel {
                                name: cname,
                                tag,
                                payload_size_expr,
                                fields_static: c_fields_static,
                                fields: c_fields,
                            }
                        })
                        .collect();
                    let stat = (!rows.is_empty()).then(|| format!("EXPECTED_CTORS_T{t_idx}"));
                    (stat, rows)
                } else {
                    (None, Vec::new())
                };

            FlatExpectedTypeModel {
                name: info.name.clone(),
                kind,
                enc,
                record_size_expr,
                record_align_expr,
                stable: info.stable,
                ctors_static,
                ctors,
                fields_static,
                fields,
            }
        })
        .collect()
}

fn build_cpp_expected_types(
    expected_names: &[String],
    infos: &HashMap<String, FlatTypeInfo>,
    ns_prefix: &str,
) -> Vec<CppExpectedTypeModel> {
    expected_names
        .iter()
        .enumerate()
        .map(|(t_idx, name)| {
            let info = &infos[name];
            let kind = match info.kind {
                FlatInfoKind::Product => "Product",
                FlatInfoKind::SimpleSum => "SimpleSum",
                FlatInfoKind::CompoundSum => "Sum",
            };
            let enc = match info.kind {
                FlatInfoKind::SimpleSum => "SimpleSum",
                FlatInfoKind::Product if info.plain => "InlineNode",
                FlatInfoKind::Product | FlatInfoKind::CompoundSum => "Node",
            };
            let (record_size_expr, record_align_expr) = if info.kind == FlatInfoKind::Product {
                let owner = format!("{ns_prefix}{}", info.rust);
                (
                    format!("static_cast<uint16_t>(sizeof({owner}))"),
                    format!("static_cast<uint8_t>(alignof({owner}))"),
                )
            } else {
                ("0".to_string(), "0".to_string())
            };

            let (fields_static, fields) = if info.kind == FlatInfoKind::Product {
                let owner = format!("{ns_prefix}{}", info.rust);
                let rf = info.record_fields(None);
                let attr_count = info.attributes.len();
                let rows: Vec<CppExpectedFieldModel> = rf
                    .iter()
                    .enumerate()
                    .map(|(idx, f)| {
                        let fname = f.name.as_deref().unwrap();
                        CppExpectedFieldModel {
                            name: fname.to_string(),
                            type_name: f.ty.clone(),
                            owner: owner.clone(),
                            cpp_field: cpp_field(fname),
                            enc: c_enc_const(field_enc_name(f, infos)),
                            is_attr: idx < attr_count,
                            elem_enc: field_elem_enc(f, infos)
                                .map(c_enc_const)
                                .unwrap_or("ASDL_NONE_U8"),
                        }
                    })
                    .collect();
                let stat = (!rows.is_empty()).then(|| format!("EXPECTED_FIELDS_T{t_idx}"));
                (stat, rows)
            } else {
                (None, Vec::new())
            };

            let (ctors_static, ctors) =
                if matches!(info.kind, FlatInfoKind::SimpleSum | FlatInfoKind::CompoundSum) {
                    let ns = cpp_field(&info.name);
                    let rows: Vec<CppExpectedCtorModel> = info
                        .constructors
                        .iter()
                        .enumerate()
                        .map(|(tag, c)| {
                            let cname = camel(&c.name);
                            let has_rec =
                                info.kind == FlatInfoKind::CompoundSum && info.ctor_has_record(c);
                            let owner = format!("{ns_prefix}{ns}::{cname}");
                            let payload_size_expr = if has_rec {
                                format!("static_cast<uint16_t>(sizeof({owner}))")
                            } else {
                                "ASDL_NONE_U16".to_string()
                            };
                            let (c_fields_static, c_fields) = if has_rec {
                                let rf = info.record_fields(Some(c));
                                let attr_count = info.attributes.len();
                                let frows: Vec<CppExpectedFieldModel> = rf
                                    .iter()
                                    .enumerate()
                                    .map(|(idx, f)| {
                                        let fname = f.name.as_deref().unwrap();
                                        CppExpectedFieldModel {
                                            name: fname.to_string(),
                                            type_name: f.ty.clone(),
                                            owner: owner.clone(),
                                            cpp_field: cpp_field(fname),
                                            enc: c_enc_const(field_enc_name(f, infos)),
                                            is_attr: idx < attr_count,
                                            elem_enc: field_elem_enc(f, infos)
                                                .map(c_enc_const)
                                                .unwrap_or("ASDL_NONE_U8"),
                                        }
                                    })
                                    .collect();
                                let fstat = (!frows.is_empty())
                                    .then(|| format!("EXPECTED_FIELDS_T{t_idx}_C{tag}"));
                                (fstat, frows)
                            } else {
                                (None, Vec::new())
                            };
                            CppExpectedCtorModel {
                                name: cname,
                                tag,
                                payload_size_expr,
                                fields_static: c_fields_static,
                                fields: c_fields,
                            }
                        })
                        .collect();
                    let stat = (!rows.is_empty()).then(|| format!("EXPECTED_CTORS_T{t_idx}"));
                    (stat, rows)
                } else {
                    (None, Vec::new())
                };

            CppExpectedTypeModel {
                name: info.name.clone(),
                kind: c_kind_const(kind),
                enc: c_enc_const(enc),
                record_size_expr,
                record_align_expr,
                stable: info.stable,
                ctors_static,
                ctors,
                fields_static,
                fields,
            }
        })
        .collect()
}

fn field_enc(
    f: &Field,
    infos: &HashMap<String, FlatTypeInfo>,
    layout: &FlatLayout,
) -> (&'static str, u16) {
    let idx = layout.type_index[f.ty.as_str()] as u16;
    (field_enc_name(f, infos), idx)
}

type SchemaTables = (
    u16,
    u16,
    String,
    Vec<FlatSchemaFieldModel>,
    Vec<FlatSchemaCtorModel>,
    Vec<FlatSchemaTypeModel>,
    Vec<FlatTypeConstModel>,
);

fn build_schema_tables(
    mod_node: &Module,
    layout: &FlatLayout,
) -> Result<SchemaTables, CodegenError> {
    struct StringPool {
        bytes: String,
        offsets: HashMap<String, (u16, u16)>,
    }

    impl StringPool {
        fn new() -> Self {
            Self {
                bytes: String::new(),
                offsets: HashMap::new(),
            }
        }

        fn intern(&mut self, s: &str) -> Result<(u16, u16), CodegenError> {
            if let Some(&entry) = self.offsets.get(s) {
                return Ok(entry);
            }
            let off = u16::try_from(self.bytes.len()).map_err(|_| {
                CodegenError("schema string pool exceeds u16::MAX bytes".to_string())
            })?;
            let len = u16::try_from(s.len()).map_err(|_| {
                CodegenError(format!("schema identifier '{s}' exceeds u16::MAX bytes"))
            })?;
            self.bytes.push_str(s);
            self.offsets.insert(s.to_string(), (off, len));
            Ok((off, len))
        }
    }

    let infos = &layout.infos;
    let mut pool = StringPool::new();
    let (module_name_off, module_name_len) = pool.intern(&mod_node.name)?;
    let mut schema_fields = Vec::new();
    let mut product_field_range: HashMap<String, (u16, u16)> = HashMap::new();
    let mut ctor_field_range: HashMap<(String, usize), (u16, u16)> = HashMap::new();

    let push_fields = |owner: &str,
                       fields: &[Field],
                       attr_count: usize,
                       pool: &mut StringPool,
                       rows: &mut Vec<FlatSchemaFieldModel>|
     -> Result<(u16, u16), CodegenError> {
        if fields.is_empty() {
            return Ok((0, 0));
        }
        let foff = u16::try_from(rows.len())
            .map_err(|_| CodegenError("schema field table exceeds u16::MAX entries".to_string()))?;
        let fcnt = u16::try_from(fields.len())
            .map_err(|_| CodegenError("record field count exceeds u16::MAX".to_string()))?;
        for (idx, f) in fields.iter().enumerate() {
            let fname = f.name.as_deref().unwrap();
            let (name_off, name_len) = pool.intern(fname)?;
            let (enc, type_index) = field_enc(f, infos, layout);
            rows.push(FlatSchemaFieldModel {
                name_off,
                name_len,
                owner: owner.to_string(),
                rust_field: rust_field(fname),
                type_index,
                enc,
                is_attr: idx < attr_count,
            });
        }
        Ok((foff, fcnt))
    };

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        if info.kind == FlatInfoKind::Product {
            let owner = product_rust_ty(info, "<'static>", "super");
            let rf = info.record_fields(None);
            let range =
                push_fields(&owner, &rf, info.attributes.len(), &mut pool, &mut schema_fields)?;
            product_field_range.insert(info.name.clone(), range);
        } else if info.kind == FlatInfoKind::CompoundSum {
            for (tag, c) in info.constructors.iter().enumerate() {
                if info.ctor_has_record(c) {
                    let owner = payload_rust_ty(info, c, infos, "<'static>", "super");
                    let rf = info.record_fields(Some(c));
                    let range = push_fields(
                        &owner,
                        &rf,
                        info.attributes.len(),
                        &mut pool,
                        &mut schema_fields,
                    )?;
                    ctor_field_range.insert((info.name.clone(), tag), range);
                }
            }
        }
    }

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        if matches!(info.kind, FlatInfoKind::SimpleSum | FlatInfoKind::CompoundSum) {
            for c in &info.constructors {
                pool.intern(&camel(&c.name))?;
            }
        }
    }

    for t in &layout.types {
        pool.intern(t)?;
    }

    let mut schema_ctors = Vec::new();
    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        if !matches!(info.kind, FlatInfoKind::SimpleSum | FlatInfoKind::CompoundSum) {
            continue;
        }
        for (tag, c) in info.constructors.iter().enumerate() {
            let (name_off, name_len) = pool.intern(&camel(&c.name))?;
            let payload_size_expr =
                if info.kind == FlatInfoKind::CompoundSum && info.ctor_has_record(c) {
                    format!(
                        "std::mem::size_of::<{}>() as u16",
                        payload_rust_ty(info, c, infos, "<'static>", "super")
                    )
                } else {
                    "dbt_asdl::NONE_U16".to_string()
                };
            let (field_off, field_count) = ctor_field_range
                .get(&(info.name.clone(), tag))
                .copied()
                .unwrap_or((0, 0));
            schema_ctors.push(FlatSchemaCtorModel {
                name_off,
                name_len,
                tag,
                type_index: info.type_index.unwrap(),
                payload_size_expr,
                field_off,
                field_count,
            });
        }
    }

    let mut schema_types = Vec::new();
    for t in &layout.types {
        let (name_off, name_len) = pool.intern(t)?;
        let row = if BUILTIN_TYPES.contains(&t.as_str()) {
            FlatSchemaTypeModel {
                name_off,
                name_len,
                kind: "Builtin",
                enc: builtin_enc(t).unwrap(),
                record_size_expr: "0".to_string(),
                record_align_expr: "0".to_string(),
                stable: false,
                ctor_off: 0,
                ctor_count: 0,
                field_off: 0,
                field_count: 0,
            }
        } else {
            let info = &infos[t];
            let kind = match info.kind {
                FlatInfoKind::Product => "Product",
                FlatInfoKind::SimpleSum => "SimpleSum",
                FlatInfoKind::CompoundSum => "Sum",
            };
            let enc = match info.kind {
                FlatInfoKind::SimpleSum => "SimpleSum",
                FlatInfoKind::Product if info.plain => "InlineNode",
                FlatInfoKind::Product | FlatInfoKind::CompoundSum => "Node",
            };
            let (record_size_expr, record_align_expr) = if info.kind == FlatInfoKind::Product {
                let ty = product_rust_ty(info, "<'static>", "super");
                (
                    format!("std::mem::size_of::<{ty}>() as u16"),
                    format!("std::mem::align_of::<{ty}>() as u8"),
                )
            } else {
                ("0".to_string(), "0".to_string())
            };
            let (ctor_off, ctor_count) =
                if matches!(info.kind, FlatInfoKind::SimpleSum | FlatInfoKind::CompoundSum) {
                    (info.ctor_off.unwrap(), info.constructors.len())
                } else {
                    (0, 0)
                };
            let (field_off, field_count) = if info.kind == FlatInfoKind::Product {
                product_field_range[&info.name]
            } else {
                (0, 0)
            };
            FlatSchemaTypeModel {
                name_off,
                name_len,
                kind,
                enc,
                record_size_expr,
                record_align_expr,
                stable: info.stable,
                ctor_off,
                ctor_count,
                field_off,
                field_count,
            }
        };
        schema_types.push(row);
    }

    let type_constants = layout
        .types
        .iter()
        .map(|t| FlatTypeConstModel {
            upper_name: t.to_uppercase(),
            index: layout.type_index[t],
        })
        .collect();

    Ok((
        module_name_off,
        module_name_len,
        pool.bytes,
        schema_fields,
        schema_ctors,
        schema_types,
        type_constants,
    ))
}

fn cpp_field(name: &str) -> String {
    match name {
        "alignas" | "alignof" | "and" | "and_eq" | "asm" | "auto" | "bitand" | "bitor" | "bool"
        | "break" | "case" | "catch" | "char" | "char8_t" | "char16_t" | "char32_t" | "class"
        | "compl" | "concept" | "const" | "consteval" | "constexpr" | "constinit"
        | "const_cast" | "continue" | "co_await" | "co_return" | "co_yield" | "decltype"
        | "default" | "delete" | "do" | "double" | "dynamic_cast" | "else" | "enum"
        | "explicit" | "export" | "extern" | "false" | "float" | "for" | "friend" | "goto"
        | "if" | "inline" | "int" | "long" | "mutable" | "namespace" | "new" | "noexcept"
        | "not" | "not_eq" | "nullptr" | "operator" | "or" | "or_eq" | "private" | "protected"
        | "public" | "register" | "reinterpret_cast" | "requires" | "return" | "short"
        | "signed" | "sizeof" | "static" | "static_assert" | "static_cast" | "struct"
        | "switch" | "template" | "this" | "thread_local" | "throw" | "true" | "try"
        | "typedef" | "typeid" | "typename" | "union" | "unsigned" | "using" | "virtual"
        | "void" | "volatile" | "wchar_t" | "while" | "xor" | "xor_eq" => {
            format!("{name}_")
        }
        _ => name.to_string(),
    }
}

fn cpp_record_ty(f: &Field, infos: &HashMap<String, FlatTypeInfo>, ns_prefix: &str) -> String {
    let t = f.ty.as_str();
    if f.seq {
        let elem = match t {
            "bool" => "bool".to_string(),
            "byte" => "uint8_t".to_string(),
            "int" => "int32_t".to_string(),
            "long" => "int64_t".to_string(),
            "identifier" | "string" => "dbt_asdl::Str".to_string(),
            _ => {
                let ti = &infos[t];
                if ti.kind == FlatInfoKind::SimpleSum || ti.plain {
                    format!("{ns_prefix}{}", ti.rust)
                } else {
                    format!("const {ns_prefix}{}*", ti.rust)
                }
            }
        };
        return format!("dbt_asdl::ArenaList<{elem}>");
    }
    if f.opt {
        return match t {
            "bool" => "dbt_asdl::OptBool".to_string(),
            "byte" => "dbt_asdl::OptByte".to_string(),
            "int" => "dbt_asdl::OptInt".to_string(),
            "long" => "dbt_asdl::OptLong".to_string(),
            "identifier" | "string" => "dbt_asdl::OptStr".to_string(),
            _ => {
                let ti = &infos[t];
                if ti.kind == FlatInfoKind::SimpleSum {
                    format!("dbt_asdl::OptEnum<{ns_prefix}{}>", ti.rust)
                } else {
                    format!("const {ns_prefix}{}*", ti.rust)
                }
            }
        };
    }
    match t {
        "bool" => "bool".to_string(),
        "byte" => "uint8_t".to_string(),
        "int" => "int32_t".to_string(),
        "long" => "int64_t".to_string(),
        "identifier" | "string" => "dbt_asdl::Str".to_string(),
        _ => {
            let ti = &infos[t];
            if ti.kind == FlatInfoKind::SimpleSum || ti.plain {
                format!("{ns_prefix}{}", ti.rust)
            } else {
                format!("const {ns_prefix}{}*", ti.rust)
            }
        }
    }
}

fn cpp_stable_proj_ty(f: &Field, infos: &HashMap<String, FlatTypeInfo>, ns_prefix: &str) -> String {
    let t = f.ty.as_str();
    if f.seq {
        if !BUILTIN_TYPES.contains(&t) && infos[t].compound() {
            return "dbt_asdl::ArenaList<dbt_asdl::PortRef>".to_string();
        }
        return cpp_record_ty(f, infos, ns_prefix);
    }
    if f.opt {
        if !BUILTIN_TYPES.contains(&t) && infos[t].kind != FlatInfoKind::SimpleSum {
            return "dbt_asdl::OptPortRef".to_string();
        }
        return cpp_record_ty(f, infos, ns_prefix);
    }
    if !BUILTIN_TYPES.contains(&t) && infos[t].compound() {
        return "dbt_asdl::PortRef".to_string();
    }
    cpp_record_ty(f, infos, ns_prefix)
}
