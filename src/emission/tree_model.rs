use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct SharedFileContext {
    pub(crate) input_name: String,
    pub(crate) items: Vec<SharedItemModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum SharedItemModel {
    Product {
        rust_name: String,
        repr_c: bool,
        derives: Vec<&'static str>,
        fields: Vec<StructFieldModel>,
        too_many_args: bool,
        custom_partial_eq: bool,
        partial_eq_cond: Option<String>,
        attr_setters: Vec<AttrSetterModel>,
    },
    SimpleSum {
        rust_name: String,
        ctors: Vec<String>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct StructFieldModel {
    pub(crate) rust_name: String,
    pub(crate) ty: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct AttrSetterModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) ty: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct BackendFileContext {
    pub(crate) input_name: String,
    pub(crate) shared_names: Vec<String>,
    pub(crate) items: Vec<BackendItemModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum BackendItemModel {
    Product {
        name: String,
        rust_name: String,
        tp: &'static str,
        arena_tp: &'static str,
        compound: bool,
        repr_c: bool,
        derives: Vec<&'static str>,
        fields: Vec<BackendFieldModel>,
        arena_param: &'static str,
        too_many_args: bool,
        to_arena_uses_arena: bool,
        custom_partial_eq: bool,
        partial_eq_cond: Option<String>,
        attr_setters: Vec<AttrSetterModel>,
    },
    CompoundSum {
        name: String,
        rust_name: String,
        mod_name: String,
        tp: &'static str,
        ctors: Vec<BackendCtorModel>,
        attr_setters: Vec<AttrSetterModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct BackendFieldModel {
    pub(crate) rust_name: String,
    pub(crate) ty: String,
    pub(crate) param_ty: String,
    pub(crate) to_owned_expr: String,
    pub(crate) to_arena_expr: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct BackendCtorModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) method_name: String,
    pub(crate) tp: &'static str,
    pub(crate) arena_tp: &'static str,
    pub(crate) repr_c: bool,
    pub(crate) has_payload: bool,
    pub(crate) derives: Vec<&'static str>,
    pub(crate) fields: Vec<BackendFieldModel>,
    pub(crate) arena_param: &'static str,
    pub(crate) too_many_args: bool,
    pub(crate) to_arena_uses_arena: bool,
    pub(crate) custom_partial_eq: bool,
    pub(crate) partial_eq_cond: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ViewsFileContext {
    pub(crate) input_name: String,
    pub(crate) has_shared: bool,
    pub(crate) items: Vec<ViewItemModel>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ViewItemModel {
    SharedProduct {
        rust_name: String,
        tp: &'static str,
        getters: Vec<SharedGetterModel>,
    },
    Product {
        name: String,
        rust_name: String,
        tp: &'static str,
        getters: Vec<ViewGetterModel>,
        list_view: Option<ListViewModel>,
    },
    CompoundSum {
        name: String,
        rust_name: String,
        tp: &'static str,
        attr_getters: Vec<ViewGetterModel>,
        ctors: Vec<SumViewCtorModel>,
        list_view: Option<ListViewModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct SharedGetterModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) ret_ty: String,
    pub(crate) expr: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct ViewGetterModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) ret_ty: String,
    pub(crate) owned_expr: String,
    pub(crate) arena_expr: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct SumViewCtorModel {
    pub(crate) rust_name: String,
    pub(crate) snake_name: String,
    pub(crate) view_name: String,
    pub(crate) bare: bool,
    pub(crate) getters: Vec<ViewGetterModel>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ListViewModel {
    pub(crate) name: String,
    pub(crate) rust_name: String,
    pub(crate) list_name: String,
    pub(crate) arena_item: String,
    pub(crate) compound: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct SexprFileContext {
    pub(crate) input_name: String,
    pub(crate) has_shared: bool,
    pub(crate) items: Vec<SexprItemModel>,
    pub(crate) list_names: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum SexprItemModel {
    SimpleSum {
        rust_name: String,
        ctors: Vec<String>,
    },
    SharedProduct {
        rust_name: String,
        fields: Vec<SexprFieldModel>,
    },
    Product {
        rust_name: String,
        arena: bool,
        fields: Vec<SexprFieldModel>,
    },
    CompoundSum {
        rust_name: String,
        arena: bool,
        arms: Vec<SexprArmModel>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct SexprFieldModel {
    pub(crate) name: String,
    pub(crate) access: String,
    pub(crate) guard: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum SexprArmModel {
    Bare {
        ctor_name: String,
    },
    EmptyPayload {
        ctor_name: String,
    },
    Record {
        ctor_name: String,
        atom_cond: Option<String>,
        fields: Vec<SexprFieldModel>,
    },
}
