use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct FlatRustFileContext {
    pub(crate) input_name: String,
    pub(crate) abi_version: u32,
    pub(crate) schema_hash: u64,
    pub(crate) module_name_off: u16,
    pub(crate) module_name_len: u16,
    pub(crate) tag_enums: Vec<FlatTagEnumModel>,
    pub(crate) arena_roots: Vec<FlatArenaRootModel>,
    pub(crate) has_stable: bool,
    pub(crate) port_targets: Vec<FlatPortTargetModel>,
    pub(crate) stable_records: Vec<FlatStableRecordModel>,
    pub(crate) stable_sums: Vec<FlatStableSumModel>,
    pub(crate) stable_projections: Vec<FlatStableProjModel>,
    pub(crate) freeze_items: Vec<FlatFreezeItemModel>,
    pub(crate) referenced_inline_products: Vec<FlatFreezeInlineProductModel>,
    pub(crate) referenced_simple_sums: Vec<FlatSimpleSumModel>,
    pub(crate) schema_strings: String,
    pub(crate) expected_types: Vec<FlatExpectedTypeModel>,
    pub(crate) schema_fields: Vec<FlatSchemaFieldModel>,
    pub(crate) schema_ctors: Vec<FlatSchemaCtorModel>,
    pub(crate) schema_types: Vec<FlatSchemaTypeModel>,
    pub(crate) type_constants: Vec<FlatTypeConstModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatTagEnumModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) ctors: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatArenaRootModel {
    pub(crate) rust_name: String,
    pub(crate) upper_name: String,
    pub(crate) shared: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatPortTargetModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) index: usize,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatStableRecordModel {
    Product {
        name: String,
        rust_name: String,
        arena_ty_static: String,
        derives: Vec<&'static str>,
        fields: Vec<FlatRecordFieldModel>,
    },
    CompoundSum {
        name: String,
        rust_name: String,
        ctors: Vec<FlatStableCtorRecordModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatStableCtorRecordModel {
    pub(crate) rust_name: String,
    pub(crate) arena_ty_static: String,
    pub(crate) derives: Vec<&'static str>,
    pub(crate) fields: Vec<FlatRecordFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatRecordFieldModel {
    pub(crate) rust_name: String,
    pub(crate) ty: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatStableSumModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) ctors: Vec<FlatStableCtorModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatStableCtorModel {
    pub(crate) rust_name: String,
    pub(crate) snake_name: String,
    pub(crate) proj_ty: String,
    pub(crate) proj_ty_static: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatStableProjModel {
    Product {
        name: String,
        proj_ty: String,
        proj_ty_static: String,
    },
    CompoundSum {
        name: String,
        rust_name: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatFreezeItemModel {
    Product {
        name: String,
        ty_static: String,
        fields: Vec<FlatFreezeFieldModel>,
    },
    CompoundSum {
        name: String,
        ctors: Vec<FlatFreezeCtorModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatFreezeInlineProductModel {
    pub(crate) name: String,
    pub(crate) ty_static: String,
    pub(crate) fields: Vec<FlatFreezeFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatFreezeCtorModel {
    pub(crate) rust_name: String,
    pub(crate) has_record: bool,
    pub(crate) ty_static: String,
    pub(crate) fields: Vec<FlatFreezeFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatFreezeFieldModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) label: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSimpleSumModel {
    pub(crate) name: String,
    pub(crate) ctors: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatExpectedFieldModel {
    pub(crate) name: String,
    pub(crate) type_name: String,
    pub(crate) owner: String,
    pub(crate) rust_field: String,
    pub(crate) enc: &'static str,
    pub(crate) is_attr: bool,
    pub(crate) elem_enc: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatExpectedCtorModel {
    pub(crate) name: String,
    pub(crate) tag: usize,
    pub(crate) payload_size_expr: String,
    pub(crate) fields_static: Option<String>,
    pub(crate) fields: Vec<FlatExpectedFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatExpectedTypeModel {
    pub(crate) name: String,
    pub(crate) kind: &'static str,
    pub(crate) enc: &'static str,
    pub(crate) record_size_expr: String,
    pub(crate) record_align_expr: String,
    pub(crate) stable: bool,
    pub(crate) ctors_static: Option<String>,
    pub(crate) ctors: Vec<FlatExpectedCtorModel>,
    pub(crate) fields_static: Option<String>,
    pub(crate) fields: Vec<FlatExpectedFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSchemaFieldModel {
    pub(crate) name_off: u16,
    pub(crate) name_len: u16,
    pub(crate) owner: String,
    pub(crate) rust_field: String,
    pub(crate) type_index: u16,
    pub(crate) enc: &'static str,
    pub(crate) is_attr: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSchemaCtorModel {
    pub(crate) name_off: u16,
    pub(crate) name_len: u16,
    pub(crate) tag: usize,
    pub(crate) type_index: usize,
    pub(crate) payload_size_expr: String,
    pub(crate) field_off: u16,
    pub(crate) field_count: u16,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSchemaTypeModel {
    pub(crate) name_off: u16,
    pub(crate) name_len: u16,
    pub(crate) kind: &'static str,
    pub(crate) enc: &'static str,
    pub(crate) record_size_expr: String,
    pub(crate) record_align_expr: String,
    pub(crate) stable: bool,
    pub(crate) ctor_off: usize,
    pub(crate) ctor_count: usize,
    pub(crate) field_off: u16,
    pub(crate) field_count: u16,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatTypeConstModel {
    pub(crate) upper_name: String,
    pub(crate) index: usize,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppFlatFileContext {
    pub(crate) input_name: String,
    pub(crate) header_guard: String,
    pub(crate) namespace: String,
    pub(crate) abi_version: u32,
    pub(crate) schema_hash: u64,
    pub(crate) type_constants: Vec<FlatTypeConstModel>,
    pub(crate) forward_decls: Vec<String>,
    pub(crate) enums: Vec<CppEnumModel>,
    pub(crate) plain_products: Vec<CppProductModel>,
    pub(crate) linked_items: Vec<CppLinkedItemModel>,
    pub(crate) stable_records: Vec<CppStableRecordModel>,
    pub(crate) has_stable: bool,
    pub(crate) port_targets: Vec<FlatPortTargetModel>,
    pub(crate) expected_types: Vec<CppExpectedTypeModel>,
    pub(crate) sum_views: Vec<CppSumViewModel>,
    pub(crate) projections: Vec<CppProjectionModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CppEnumModel {
    SimpleSum {
        name: String,
        cpp_name: String,
        ctors: Vec<String>,
    },
    CompoundSum {
        name: String,
        cpp_name: String,
        ctors: Vec<String>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct CppProductModel {
    pub(crate) cpp_name: String,
    pub(crate) fields: Vec<CppFieldModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CppLinkedItemModel {
    Product {
        cpp_name: String,
        fields: Vec<CppFieldModel>,
    },
    CompoundSum {
        cpp_name: String,
        namespace: String,
        ctors: Vec<CppCtorRecordModel>,
        arms: Vec<CppSumArmModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct CppCtorRecordModel {
    pub(crate) cpp_name: String,
    pub(crate) union_field: String,
    pub(crate) fields: Vec<CppFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppSumArmModel {
    pub(crate) cpp_name: String,
    pub(crate) snake_name: String,
    pub(crate) union_field: String,
    pub(crate) has_record: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppFieldModel {
    pub(crate) cpp_name: String,
    pub(crate) ty: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CppStableRecordModel {
    Product {
        cpp_name: String,
        host_ty: String,
        fields: Vec<CppFieldModel>,
    },
    CompoundSum {
        namespace: String,
        ctors: Vec<CppStableCtorRecordModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct CppStableCtorRecordModel {
    pub(crate) cpp_name: String,
    pub(crate) host_ty: String,
    pub(crate) fields: Vec<CppFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppViewArmModel {
    pub(crate) cpp_name: String,
    pub(crate) snake_name: String,
    pub(crate) has_record: bool,
    pub(crate) proj_ty: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppSumViewModel {
    pub(crate) name: String,
    pub(crate) cpp_name: String,
    pub(crate) stable: bool,
    pub(crate) arms: Vec<CppViewArmModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CppProjectionModel {
    Product {
        name: String,
        cpp_name: String,
        upper_name: String,
        stable: bool,
        node_ty: String,
    },
    CompoundSum {
        name: String,
        cpp_name: String,
        upper_name: String,
        stable: bool,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct CppExpectedFieldModel {
    pub(crate) name: String,
    pub(crate) type_name: String,
    pub(crate) owner: String,
    pub(crate) cpp_field: String,
    pub(crate) enc: &'static str,
    pub(crate) is_attr: bool,
    pub(crate) elem_enc: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppExpectedCtorModel {
    pub(crate) name: String,
    pub(crate) tag: usize,
    pub(crate) payload_size_expr: String,
    pub(crate) fields_static: Option<String>,
    pub(crate) fields: Vec<CppExpectedFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppExpectedTypeModel {
    pub(crate) name: String,
    pub(crate) kind: &'static str,
    pub(crate) enc: &'static str,
    pub(crate) record_size_expr: String,
    pub(crate) record_align_expr: String,
    pub(crate) stable: bool,
    pub(crate) ctors_static: Option<String>,
    pub(crate) ctors: Vec<CppExpectedCtorModel>,
    pub(crate) fields_static: Option<String>,
    pub(crate) fields: Vec<CppExpectedFieldModel>,
}
