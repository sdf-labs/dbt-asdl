use std::collections::{HashMap, HashSet};

use crate::asdl::{BUILTIN_TYPES, Field, Module};
use crate::emission::flat_model::{
    ConvertArmModel, ConvertFieldModel, ConvertFileContext, ConvertItemModel, CppCtorRecordModel,
    CppEnumModel, CppFieldModel, CppFlatFileContext, CppProjectionModel, CppRecordItemModel,
    CppSumViewModel, CppViewCtorModel, FlatBuilderPushModel, FlatCtorRecordModel,
    FlatFreezeCtorModel, FlatFreezeFieldModel, FlatFreezeItemModel, FlatRecordFieldModel,
    FlatRecordItemModel, FlatRefTypeModel, FlatRustFileContext, FlatSchemaCtorModel,
    FlatSchemaFieldModel, FlatSchemaTypeModel, FlatSectionModel, FlatSeqPoolModel,
    FlatSimpleSumModel, FlatStableCtorModel, FlatStableProjModel, FlatStableSumModel,
    FlatTagEnumModel, FlatTypeConstModel,
};
use crate::flat::{FlatInfoKind, FlatLayout, FlatTypeInfo};
use crate::rust::{CodegenError, camel, rust_field, uncamel};

pub(crate) fn build_flat_rust_contexts(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
    layout: &FlatLayout,
) -> Result<(FlatRustFileContext, ConvertFileContext), CodegenError> {
    let infos = &layout.infos;

    let mut ref_types = Vec::new();
    let mut tag_enums = Vec::new();
    let mut records = Vec::new();
    let mut builder_pushes = Vec::new();
    let mut convert_items = Vec::new();

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        match info.kind {
            FlatInfoKind::Product => {
                ref_types.push(FlatRefTypeModel {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                });
                let rec_fields = info.record_fields(None);
                records.push(FlatRecordItemModel::Product {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    stable: info.stable,
                    fields: build_record_fields(&rec_fields, infos),
                });
                builder_pushes.push(FlatBuilderPushModel::Product {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    upper_name: info.name.to_uppercase(),
                });
                let arg_ty = if info.shared {
                    format!("ast::{}", info.rust)
                } else {
                    format!("ast::{}Ref", info.rust)
                };
                convert_items.push(ConvertItemModel::Product {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    arg_ty,
                    fields: build_convert_fields(&rec_fields, infos, "r"),
                });
            }
            FlatInfoKind::CompoundSum => {
                ref_types.push(FlatRefTypeModel {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                });
                tag_enums.push(FlatTagEnumModel {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
                });

                let ctor_records: Vec<FlatCtorRecordModel> = info
                    .constructors
                    .iter()
                    .filter(|c| info.ctor_has_record(c))
                    .map(|c| FlatCtorRecordModel {
                        rust_name: camel(&c.name),
                        fields: build_record_fields(&info.record_fields(Some(c)), infos),
                    })
                    .collect();
                if !ctor_records.is_empty() {
                    records.push(FlatRecordItemModel::CompoundSum {
                        name: info.name.clone(),
                        rust_name: info.rust.clone(),
                        stable: info.stable,
                        ctors: ctor_records,
                    });
                }

                let sum_upper = info.name.to_uppercase();
                let mut arms = Vec::new();
                for c in &info.constructors {
                    let ctor_rust = camel(&c.name);
                    let ctor_snake = uncamel(&c.name);
                    if info.ctor_has_record(c) {
                        builder_pushes.push(FlatBuilderPushModel::SumRecord {
                            sum_name: info.name.clone(),
                            sum_rust: info.rust.clone(),
                            sum_upper: sum_upper.clone(),
                            ctor_rust: ctor_rust.clone(),
                            ctor_snake: ctor_snake.clone(),
                        });
                        arms.push(ConvertArmModel {
                            ctor_rust,
                            ctor_snake,
                            bare: false,
                            fields: build_convert_fields(&info.record_fields(Some(c)), infos, "v"),
                        });
                    } else {
                        builder_pushes.push(FlatBuilderPushModel::SumBare {
                            sum_name: info.name.clone(),
                            sum_rust: info.rust.clone(),
                            sum_upper: sum_upper.clone(),
                            ctor_rust: ctor_rust.clone(),
                            ctor_snake: ctor_snake.clone(),
                        });
                        arms.push(ConvertArmModel {
                            ctor_rust,
                            ctor_snake,
                            bare: true,
                            fields: Vec::new(),
                        });
                    }
                }
                convert_items.push(ConvertItemModel::CompoundSum {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    arms,
                });
            }
            FlatInfoKind::SimpleSum => {}
        }
    }

    let sections = layout
        .sections
        .iter()
        .map(|(name, elem)| FlatSectionModel {
            name: name.clone(),
            elem: elem.clone(),
            cast_ptr: if elem == "u8" {
                "ptr".to_string()
            } else {
                format!("ptr as *mut {elem}")
            },
        })
        .collect();

    let seq_pools = layout
        .seq_pools
        .iter()
        .map(|(ty_name, elem, _)| FlatSeqPoolModel {
            ty_name: ty_name.clone(),
            elem: elem.clone(),
        })
        .collect();

    let (has_stable, stable_sums, stable_projections, freeze_items, referenced_simple_sums) =
        build_stable_and_freeze(mod_node, infos);

    let (schema_strings, schema_fields, schema_ctors, schema_types, type_constants) =
        build_schema_tables(mod_node, layout)?;

    let flat_ctx = FlatRustFileContext {
        input_name: input_name.to_string(),
        abi_version: mod_node.version,
        schema_hash,
        ref_types,
        tag_enums,
        records,
        sections,
        builder_pushes,
        seq_pools,
        has_stable,
        stable_sums,
        stable_projections,
        freeze_items,
        referenced_simple_sums,
        schema_strings,
        schema_fields,
        schema_ctors,
        schema_types,
        type_constants,
    };

    let convert_ctx = ConvertFileContext {
        input_name: input_name.to_string(),
        items: convert_items,
    };

    Ok((flat_ctx, convert_ctx))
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
    let header_guard = format!("DBT_ASDL_{}_FLAT_HPP", mod_snake.to_uppercase());

    let mut ref_types = Vec::new();
    let mut enums = Vec::new();
    let mut records = Vec::new();
    let mut sum_views = Vec::new();
    let mut projections = Vec::new();

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        match info.kind {
            FlatInfoKind::Product => {
                ref_types.push(info.rust.clone());
                let fields = info
                    .record_fields(None)
                    .iter()
                    .map(|f| CppFieldModel {
                        cpp_name: cpp_field(f.name.as_deref().unwrap()),
                        ty: cpp_record_ty(f, infos),
                    })
                    .collect();
                records.push(CppRecordItemModel::Product {
                    cpp_name: info.rust.clone(),
                    fields,
                });
                projections.push(CppProjectionModel::Product {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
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
                ref_types.push(info.rust.clone());
                enums.push(CppEnumModel::CompoundSum {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
                });

                let ns = cpp_field(&info.name);
                let ctor_records: Vec<CppCtorRecordModel> = info
                    .constructors
                    .iter()
                    .filter(|c| info.ctor_has_record(c))
                    .map(|c| CppCtorRecordModel {
                        cpp_name: camel(&c.name),
                        fields: info
                            .record_fields(Some(c))
                            .iter()
                            .map(|f| CppFieldModel {
                                cpp_name: cpp_field(f.name.as_deref().unwrap()),
                                ty: cpp_record_ty(f, infos),
                            })
                            .collect(),
                    })
                    .collect();
                if !ctor_records.is_empty() {
                    records.push(CppRecordItemModel::CompoundSum {
                        namespace: ns.clone(),
                        ctors: ctor_records,
                    });
                }

                let view_ctors = info
                    .constructors
                    .iter()
                    .filter(|c| info.ctor_has_record(c))
                    .map(|c| {
                        let cpp_name = camel(&c.name);
                        CppViewCtorModel {
                            snake_name: uncamel(&cpp_name),
                            cpp_name,
                        }
                    })
                    .collect();
                sum_views.push(CppSumViewModel {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                    namespace: ns,
                    ctors: view_ctors,
                });
                projections.push(CppProjectionModel::CompoundSum {
                    name: info.name.clone(),
                    cpp_name: info.rust.clone(),
                });
            }
        }
    }

    CppFlatFileContext {
        input_name: input_name.to_string(),
        header_guard,
        namespace,
        abi_version: mod_node.version,
        schema_hash,
        ref_types,
        enums,
        records,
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

fn record_ty(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> String {
    let t = f.ty.as_str();
    if f.seq {
        return "FlatSeq".to_string();
    }
    if f.opt {
        return match t {
            "bool" => "OptBool".to_string(),
            "byte" => "OptByte".to_string(),
            "int" => "OptInt".to_string(),
            "long" => "OptLong".to_string(),
            "identifier" | "string" => "FlatStr".to_string(),
            _ if infos[t].kind == FlatInfoKind::SimpleSum => "u8".to_string(),
            _ => format!("{}Ref", camel(t)),
        };
    }
    match t {
        "bool" | "byte" => "u8".to_string(),
        "int" => "i32".to_string(),
        "long" => "i64".to_string(),
        "identifier" | "string" => "FlatStr".to_string(),
        _ if infos[t].kind == FlatInfoKind::SimpleSum => "u8".to_string(),
        _ => format!("{}Ref", camel(t)),
    }
}

fn build_record_fields(
    fields: &[Field],
    infos: &HashMap<String, FlatTypeInfo>,
) -> Vec<FlatRecordFieldModel> {
    fields
        .iter()
        .map(|f| {
            let fname = f.name.as_deref().unwrap();
            FlatRecordFieldModel {
                rust_name: rust_field(fname),
                ty: record_ty(f, infos),
            }
        })
        .collect()
}

fn convert_expr(f: &Field, infos: &HashMap<String, FlatTypeInfo>, e: &str, b: &str) -> String {
    let t = f.ty.as_str();
    if f.seq {
        return match t {
            "byte" | "int" | "long" => format!("{b}.push_{t}_seq({e})"),
            "bool" => format!(
                "{{ let items: Vec<u8> = {e}.iter().map(|x| *x as u8).collect(); {b}.push_bool_seq(&items) }}"
            ),
            "string" => format!(
                "{{ let items: Vec<FlatStr> = {e}.iter().map(|s| {b}.push_str(s)).collect(); {b}.push_string_seq(&items) }}"
            ),
            "identifier" => format!(
                "{{ let items: Vec<FlatStr> = {e}.iter().map(|u| {b}.push_str(u.as_str())).collect(); {b}.push_identifier_seq(&items) }}"
            ),
            _ if infos[t].kind == FlatInfoKind::SimpleSum => format!(
                "{{ let items: Vec<u8> = {e}.iter().map(|x| *x as u8).collect(); {b}.push_{t}_seq(&items) }}"
            ),
            _ if infos[t].shared => format!(
                "{{ let items: Vec<{}Ref> = {e}.iter().map(|x| lower_{t}({b}, *x)).collect(); {b}.push_{t}_seq(&items) }}",
                camel(t)
            ),
            _ => format!(
                "{{ let items: Vec<{}Ref> = {e}.iter().map(|x| lower_{t}({b}, x)).collect(); {b}.push_{t}_seq(&items) }}",
                camel(t)
            ),
        };
    }
    if f.opt {
        return match t {
            "bool" => format!("OptBool::from({e})"),
            "byte" => format!("OptByte::from({e})"),
            "int" => format!("OptInt::from({e})"),
            "long" => format!("OptLong::from({e})"),
            "string" => format!("{e}.map(|s| {b}.push_str(s)).unwrap_or(FlatStr::NONE)"),
            "identifier" => {
                format!("{e}.map(|u| {b}.push_str(u.as_str())).unwrap_or(FlatStr::NONE)")
            }
            _ if infos[t].kind == FlatInfoKind::SimpleSum => {
                format!("{e}.map(|x| x as u8).unwrap_or(NONE_U8)")
            }
            _ => format!("{e}.map(|x| lower_{t}({b}, x)).unwrap_or({}Ref::NONE)", camel(t)),
        };
    }
    match t {
        "bool" => format!("{e} as u8"),
        "byte" | "int" | "long" => e.to_string(),
        "string" => format!("{b}.push_str({e})"),
        "identifier" => format!("{b}.push_str({e}.as_str())"),
        _ if infos[t].kind == FlatInfoKind::SimpleSum => format!("{e} as u8"),
        _ => format!("lower_{t}({b}, {e})"),
    }
}

fn build_convert_fields(
    fields: &[Field],
    infos: &HashMap<String, FlatTypeInfo>,
    receiver: &str,
) -> Vec<ConvertFieldModel> {
    fields
        .iter()
        .map(|f| {
            let fname = f.name.as_deref().unwrap();
            let rf = rust_field(fname);
            let e = format!("{receiver}.{rf}()");
            ConvertFieldModel {
                expr: convert_expr(f, infos, &e, "b"),
                rust_name: rf,
            }
        })
        .collect()
}

fn freeze_label(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> String {
    if f.seq {
        let elem_field = Field::new(f.ty.clone(), None, Vec::new());
        return format!("FlatSeq<{}>", freeze_label(&elem_field, infos));
    }
    if !BUILTIN_TYPES.contains(&f.ty.as_str()) && infos[&f.ty].kind == FlatInfoKind::SimpleSum {
        let suffix = if f.opt { "?" } else { "" };
        return format!("{}(u8){suffix}", f.ty);
    }
    record_ty(f, infos)
}

fn build_freeze_fields(
    fields: &[Field],
    infos: &HashMap<String, FlatTypeInfo>,
    referenced_simple_sums: &mut HashSet<String>,
) -> Vec<FlatFreezeFieldModel> {
    fields
        .iter()
        .map(|f| {
            if !BUILTIN_TYPES.contains(&f.ty.as_str())
                && infos[&f.ty].kind == FlatInfoKind::SimpleSum
            {
                referenced_simple_sums.insert(f.ty.clone());
            }
            let fname = f.name.as_deref().unwrap();
            FlatFreezeFieldModel {
                name: fname.to_string(),
                rust_name: rust_field(fname),
                label: freeze_label(f, infos),
            }
        })
        .collect()
}

type StableModels = (
    bool,
    Vec<FlatStableSumModel>,
    Vec<FlatStableProjModel>,
    Vec<FlatFreezeItemModel>,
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
        return (false, Vec::new(), Vec::new(), Vec::new(), Vec::new());
    }

    let mut stable_sums = Vec::new();
    let mut stable_projections = Vec::new();
    let mut freeze_items = Vec::new();
    let mut referenced_set = HashSet::new();

    for info in stable {
        match info.kind {
            FlatInfoKind::Product => {
                stable_projections.push(FlatStableProjModel::Product {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                });
                freeze_items.push(FlatFreezeItemModel::Product {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    fields: build_freeze_fields(
                        &info.record_fields(None),
                        infos,
                        &mut referenced_set,
                    ),
                });
            }
            FlatInfoKind::CompoundSum => {
                let ctors = info
                    .constructors
                    .iter()
                    .filter(|c| info.ctor_has_record(c))
                    .map(|c| {
                        let rust_name = camel(&c.name);
                        FlatStableCtorModel {
                            snake_name: uncamel(&rust_name),
                            rust_name,
                        }
                    })
                    .collect();
                stable_sums.push(FlatStableSumModel {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                    ctors,
                });
                stable_projections.push(FlatStableProjModel::CompoundSum {
                    name: info.name.clone(),
                    rust_name: info.rust.clone(),
                });

                let freeze_ctors = info
                    .constructors
                    .iter()
                    .map(|c| {
                        let has_record = info.ctor_has_record(c);
                        let fields = if has_record {
                            build_freeze_fields(
                                &info.record_fields(Some(c)),
                                infos,
                                &mut referenced_set,
                            )
                        } else {
                            Vec::new()
                        };
                        FlatFreezeCtorModel {
                            rust_name: camel(&c.name),
                            has_record,
                            fields,
                        }
                    })
                    .collect();
                freeze_items.push(FlatFreezeItemModel::CompoundSum {
                    name: info.name.clone(),
                    ctors: freeze_ctors,
                });
            }
            FlatInfoKind::SimpleSum => {}
        }
    }

    let referenced_simple_sums = mod_node
        .dfns
        .iter()
        .filter(|d| referenced_set.contains(&d.name))
        .map(|d| {
            let info = &infos[&d.name];
            FlatSimpleSumModel {
                name: d.name.clone(),
                ctors: info.constructors.iter().map(|c| camel(&c.name)).collect(),
            }
        })
        .collect();

    (true, stable_sums, stable_projections, freeze_items, referenced_simple_sums)
}

fn field_enc(
    f: &Field,
    infos: &HashMap<String, FlatTypeInfo>,
    layout: &FlatLayout,
) -> (&'static str, Option<u16>) {
    let t = f.ty.as_str();
    if f.seq {
        return ("Seq", Some(layout.type_index[t] as u16));
    }
    let opt = f.opt;
    match t {
        "bool" => (if opt { "OptBool" } else { "Bool" }, None),
        "byte" => (if opt { "OptByte" } else { "Byte" }, None),
        "int" => (if opt { "OptInt" } else { "Int" }, None),
        "long" => (if opt { "OptLong" } else { "Long" }, None),
        "identifier" | "string" => (if opt { "OptStr" } else { "Str" }, None),
        _ if infos[t].kind == FlatInfoKind::SimpleSum => (
            if opt { "OptSimpleSum" } else { "SimpleSum" },
            Some(layout.type_index[t] as u16),
        ),
        _ => (if opt { "OptNode" } else { "Node" }, Some(layout.type_index[t] as u16)),
    }
}

type SchemaTables = (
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
    let mut schema_fields = Vec::new();
    let mut product_field_range: HashMap<String, (u16, u16)> = HashMap::new();
    let mut ctor_field_range: HashMap<(String, usize), (u16, u16)> = HashMap::new();

    let push_fields = |owner: &str,
                       fields: &[Field],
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
        for f in fields {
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
            });
        }
        Ok((foff, fcnt))
    };

    for d in &mod_node.dfns {
        let info = &infos[&d.name];
        if info.kind == FlatInfoKind::Product {
            let rf = info.record_fields(None);
            let range = push_fields(&info.rust, &rf, &mut pool, &mut schema_fields)?;
            product_field_range.insert(info.name.clone(), range);
        } else if info.kind == FlatInfoKind::CompoundSum {
            for (tag, c) in info.constructors.iter().enumerate() {
                if info.ctor_has_record(c) {
                    let owner = format!("{}::{}", info.name, camel(&c.name));
                    let rf = info.record_fields(Some(c));
                    let range = push_fields(&owner, &rf, &mut pool, &mut schema_fields)?;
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
            let payload_section = layout
                .payload_section
                .get(&(info.name.clone(), tag))
                .map(|&sec| sec as u16);
            let (field_off, field_count) = ctor_field_range
                .get(&(info.name.clone(), tag))
                .copied()
                .unwrap_or((0, 0));
            schema_ctors.push(FlatSchemaCtorModel {
                name_off,
                name_len,
                tag,
                type_index: info.type_index.unwrap(),
                payload_section,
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
                node_section: None,
                seq_section: layout.seq_pool_section.get(t).map(|&idx| idx as u16),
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
            let enc = if info.kind == FlatInfoKind::SimpleSum {
                "SimpleSum"
            } else {
                "Node"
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
                node_section: info.node_section.map(|idx| idx as u16),
                seq_section: info.seq_section.map(|idx| idx as u16),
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

    Ok((pool.bytes, schema_fields, schema_ctors, schema_types, type_constants))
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

fn cpp_record_ty(f: &Field, infos: &HashMap<String, FlatTypeInfo>) -> String {
    let t = f.ty.as_str();
    if f.seq {
        return "dbt_asdl::FlatSeq".to_string();
    }
    if f.opt {
        return match t {
            "bool" => "dbt_asdl::OptBool".to_string(),
            "byte" => "dbt_asdl::OptByte".to_string(),
            "int" => "dbt_asdl::OptInt".to_string(),
            "long" => "dbt_asdl::OptLong".to_string(),
            "identifier" | "string" => "dbt_asdl::FlatStr".to_string(),
            _ if infos[t].kind == FlatInfoKind::SimpleSum => "uint8_t".to_string(),
            _ => format!("{}Ref", camel(t)),
        };
    }
    match t {
        "bool" | "byte" => "uint8_t".to_string(),
        "int" => "int32_t".to_string(),
        "long" => "int64_t".to_string(),
        "identifier" | "string" => "dbt_asdl::FlatStr".to_string(),
        _ if infos[t].kind == FlatInfoKind::SimpleSum => "uint8_t".to_string(),
        _ => format!("{}Ref", camel(t)),
    }
}
