use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct FlatRustFileContext {
    pub(crate) input_name: String,
    pub(crate) abi_version: u32,
    pub(crate) schema_hash: u64,
    pub(crate) ref_types: Vec<FlatRefTypeModel>,
    pub(crate) tag_enums: Vec<FlatTagEnumModel>,
    pub(crate) records: Vec<FlatRecordItemModel>,
    pub(crate) sections: Vec<FlatSectionModel>,
    pub(crate) builder_pushes: Vec<FlatBuilderPushModel>,
    pub(crate) seq_pools: Vec<FlatSeqPoolModel>,
    pub(crate) has_stable: bool,
    pub(crate) stable_sums: Vec<FlatStableSumModel>,
    pub(crate) stable_projections: Vec<FlatStableProjModel>,
    pub(crate) freeze_items: Vec<FlatFreezeItemModel>,
    pub(crate) referenced_simple_sums: Vec<FlatSimpleSumModel>,
    pub(crate) schema_strings: String,
    pub(crate) schema_fields: Vec<FlatSchemaFieldModel>,
    pub(crate) schema_ctors: Vec<FlatSchemaCtorModel>,
    pub(crate) schema_types: Vec<FlatSchemaTypeModel>,
    pub(crate) type_constants: Vec<FlatTypeConstModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatRefTypeModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatTagEnumModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) ctors: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatRecordItemModel {
    Product {
        name: String,
        rust_name: String,
        stable: bool,
        fields: Vec<FlatRecordFieldModel>,
    },
    CompoundSum {
        name: String,
        rust_name: String,
        stable: bool,
        ctors: Vec<FlatCtorRecordModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatRecordFieldModel {
    pub(crate) rust_name: String,
    pub(crate) ty: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatCtorRecordModel {
    pub(crate) rust_name: String,
    pub(crate) fields: Vec<FlatRecordFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSectionModel {
    pub(crate) name: String,
    pub(crate) elem: String,
    pub(crate) cast_ptr: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatBuilderPushModel {
    Product {
        name: String,
        rust_name: String,
        upper_name: String,
    },
    SumRecord {
        sum_name: String,
        sum_rust: String,
        sum_upper: String,
        ctor_rust: String,
        ctor_snake: String,
    },
    SumBare {
        sum_name: String,
        sum_rust: String,
        sum_upper: String,
        ctor_rust: String,
        ctor_snake: String,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSeqPoolModel {
    pub(crate) ty_name: String,
    pub(crate) elem: String,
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
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatStableProjModel {
    Product { name: String, rust_name: String },
    CompoundSum { name: String, rust_name: String },
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FlatFreezeItemModel {
    Product {
        name: String,
        rust_name: String,
        fields: Vec<FlatFreezeFieldModel>,
    },
    CompoundSum {
        name: String,
        ctors: Vec<FlatFreezeCtorModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatFreezeCtorModel {
    pub(crate) rust_name: String,
    pub(crate) has_record: bool,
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
pub(crate) struct FlatSchemaFieldModel {
    pub(crate) name_off: u16,
    pub(crate) name_len: u16,
    pub(crate) owner: String,
    pub(crate) rust_field: String,
    pub(crate) type_index: Option<u16>,
    pub(crate) enc: &'static str,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSchemaCtorModel {
    pub(crate) name_off: u16,
    pub(crate) name_len: u16,
    pub(crate) tag: usize,
    pub(crate) type_index: usize,
    pub(crate) payload_section: Option<u16>,
    pub(crate) field_off: u16,
    pub(crate) field_count: u16,
}

#[derive(Debug, Serialize)]
pub(crate) struct FlatSchemaTypeModel {
    pub(crate) name_off: u16,
    pub(crate) name_len: u16,
    pub(crate) kind: &'static str,
    pub(crate) enc: &'static str,
    pub(crate) node_section: Option<u16>,
    pub(crate) seq_section: Option<u16>,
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
pub(crate) struct ConvertFileContext {
    pub(crate) input_name: String,
    pub(crate) items: Vec<ConvertItemModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ConvertItemModel {
    Product {
        name: String,
        rust_name: String,
        arg_ty: String,
        fields: Vec<ConvertFieldModel>,
    },
    CompoundSum {
        name: String,
        rust_name: String,
        arms: Vec<ConvertArmModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct ConvertArmModel {
    pub(crate) ctor_rust: String,
    pub(crate) ctor_snake: String,
    pub(crate) bare: bool,
    pub(crate) fields: Vec<ConvertFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ConvertFieldModel {
    pub(crate) rust_name: String,
    pub(crate) expr: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppFlatFileContext {
    pub(crate) input_name: String,
    pub(crate) header_guard: String,
    pub(crate) namespace: String,
    pub(crate) abi_version: u32,
    pub(crate) schema_hash: u64,
    pub(crate) ref_types: Vec<String>,
    pub(crate) enums: Vec<CppEnumModel>,
    pub(crate) records: Vec<CppRecordItemModel>,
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
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CppRecordItemModel {
    Product {
        cpp_name: String,
        fields: Vec<CppFieldModel>,
    },
    CompoundSum {
        namespace: String,
        ctors: Vec<CppCtorRecordModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct CppCtorRecordModel {
    pub(crate) cpp_name: String,
    pub(crate) fields: Vec<CppFieldModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppFieldModel {
    pub(crate) cpp_name: String,
    pub(crate) ty: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppSumViewModel {
    pub(crate) name: String,
    pub(crate) cpp_name: String,
    pub(crate) namespace: String,
    pub(crate) ctors: Vec<CppViewCtorModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct CppViewCtorModel {
    pub(crate) cpp_name: String,
    pub(crate) snake_name: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CppProjectionModel {
    Product { name: String, cpp_name: String },
    CompoundSum { name: String, cpp_name: String },
}
