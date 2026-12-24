use std::collections::HashMap;

use crate::asdl::{Constructor, Field, Module};
use crate::emission::tree_model::{
    AttrSetterModel, BackendCtorModel, BackendFieldModel, BackendFileContext, BackendItemModel,
    ListViewModel, SexprArmModel, SexprFieldModel, SexprFileContext, SexprItemModel,
    SharedFileContext, SharedGetterModel, SharedItemModel, StructFieldModel, SumViewCtorModel,
    ViewGetterModel, ViewItemModel, ViewsFileContext,
};
use crate::rust::{
    Backend, CodegenError, InfoKind, RustLayout, TypeInfo, builtin_rust_type, camel,
    is_scalar_builtin, rust_field, rust_type, seq_list_types, uncamel,
};

pub(crate) struct TreeContexts {
    pub(crate) shared: SharedFileContext,
    pub(crate) arena: BackendFileContext,
    pub(crate) owned: BackendFileContext,
    pub(crate) views: ViewsFileContext,
    pub(crate) sexpr: SexprFileContext,
}

pub(crate) fn build_tree_contexts(
    mod_node: &Module,
    input_name: &str,
    layout: &RustLayout,
) -> Result<TreeContexts, CodegenError> {
    let infos = &layout.types;
    let shared_names: Vec<String> = mod_node
        .dfns
        .iter()
        .filter_map(|d| {
            let info = &infos[&d.name];
            (info.kind == InfoKind::SimpleSum || info.shared).then(|| info.rust.clone())
        })
        .collect();
    let seq_types = seq_list_types(mod_node, infos);

    let mut shared_items = Vec::new();
    let mut arena_items = Vec::new();
    let mut owned_items = Vec::new();
    let mut view_items = Vec::new();
    let mut sexpr_items = Vec::new();
    let mut list_names = Vec::new();

    for dfn in &mod_node.dfns {
        let info = &infos[&dfn.name];
        match info.kind {
            InfoKind::Product if info.shared => {
                shared_items.push(build_shared_product(info, infos)?);
                if let Some(view_item) = build_shared_product_getters(info, infos) {
                    view_items.push(view_item);
                }
                sexpr_items.push(build_shared_product_sexpr(info));
            }
            InfoKind::Product => {
                arena_items.push(build_backend_product(info, infos, Backend::Arena)?);
                owned_items.push(build_backend_product(info, infos, Backend::Owned)?);
                let list_view = seq_types.contains(&dfn.name).then(|| {
                    list_names.push(format!("{}List", info.rust));
                    build_list_view(info)
                });
                view_items.push(build_product_view(info, infos, list_view));
                sexpr_items.push(build_product_sexpr(info));
            }
            InfoKind::SimpleSum => {
                let ctors: Vec<String> = info.constructors.iter().map(|c| camel(&c.name)).collect();
                shared_items.push(SharedItemModel::SimpleSum {
                    rust_name: info.rust.clone(),
                    ctors: ctors.clone(),
                });
                sexpr_items.push(SexprItemModel::SimpleSum {
                    rust_name: info.rust.clone(),
                    ctors,
                });
            }
            InfoKind::CompoundSum => {
                arena_items.push(build_backend_sum(info, infos, Backend::Arena)?);
                owned_items.push(build_backend_sum(info, infos, Backend::Owned)?);
                let list_view = seq_types.contains(&dfn.name).then(|| {
                    list_names.push(format!("{}List", info.rust));
                    build_list_view(info)
                });
                view_items.push(build_sum_views(info, infos, list_view));
                sexpr_items.push(build_sum_sexpr(info));
            }
        }
    }

    let has_shared = !shared_names.is_empty();
    Ok(TreeContexts {
        shared: SharedFileContext {
            input_name: input_name.to_string(),
            items: shared_items,
        },
        arena: BackendFileContext {
            input_name: input_name.to_string(),
            shared_names: shared_names.clone(),
            items: arena_items,
        },
        owned: BackendFileContext {
            input_name: input_name.to_string(),
            shared_names,
            items: owned_items,
        },
        views: ViewsFileContext {
            input_name: input_name.to_string(),
            has_shared,
            items: view_items,
        },
        sexpr: SexprFileContext {
            input_name: input_name.to_string(),
            has_shared,
            items: sexpr_items,
            list_names,
        },
    })
}

fn field_name(f: &Field) -> &str {
    f.name.as_deref().unwrap_or("")
}

fn data_attrs(info: &TypeInfo) -> Vec<Field> {
    info.attributes
        .iter()
        .filter(|a| !field_name(a).starts_with("span"))
        .cloned()
        .collect()
}

fn partial_eq_cond(fields: &[&Field]) -> Option<String> {
    if fields.is_empty() {
        return None;
    }
    Some(
        fields
            .iter()
            .map(|f| {
                let rname = rust_field(field_name(f));
                format!("self.{rname} == other.{rname}")
            })
            .collect::<Vec<_>>()
            .join(" && "),
    )
}

fn build_attr_setters(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    backend: Backend,
) -> Result<Vec<AttrSetterModel>, CodegenError> {
    info.attributes
        .iter()
        .map(|a| {
            let name = field_name(a);
            Ok(AttrSetterModel {
                name: name.to_string(),
                rust_name: rust_field(name),
                ty: rust_type(a, infos, "", backend)?,
            })
        })
        .collect()
}

fn build_shared_product(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
) -> Result<SharedItemModel, CodegenError> {
    let attrs = &info.attributes;
    let data = data_attrs(info);
    let custom_partial_eq = data != *attrs;
    let mut derives = vec!["Copy", "Clone", "Debug"];
    if !custom_partial_eq {
        derives.extend(["PartialEq", "Eq"]);
    } else {
        derives.push("Eq");
    }

    let mut fields = Vec::new();
    for f in attrs.iter().chain(info.fields.iter()) {
        fields.push(StructFieldModel {
            rust_name: rust_field(field_name(f)),
            ty: rust_type(f, infos, "", Backend::Arena)?,
        });
    }

    let own: Vec<&Field> = data.iter().chain(info.fields.iter()).collect();
    Ok(SharedItemModel::Product {
        rust_name: info.rust.clone(),
        derives,
        fields,
        custom_partial_eq,
        partial_eq_cond: custom_partial_eq.then(|| partial_eq_cond(&own)).flatten(),
        attr_setters: build_attr_setters(info, infos, Backend::Arena)?,
    })
}

fn build_backend_product(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    backend: Backend,
) -> Result<BackendItemModel, CodegenError> {
    let attrs = &info.attributes;
    let data = data_attrs(info);
    let custom_partial_eq = data != *attrs;
    let tp = if backend == Backend::Arena {
        info.tp()
    } else {
        ""
    };

    let mut derives = Vec::new();
    if backend == Backend::Arena {
        let cloneable = info.plain && !attrs.iter().chain(info.fields.iter()).any(|f| f.seq);
        if info.copyable {
            derives.push("Copy");
        }
        if cloneable {
            derives.push("Clone");
        }
    } else {
        derives.push("Clone");
    }
    derives.push("Debug");
    if !custom_partial_eq {
        derives.extend(["PartialEq", "Eq"]);
    } else {
        derives.push("Eq");
    }

    let mut fields = Vec::new();
    for f in attrs.iter().chain(info.fields.iter()) {
        fields.push(BackendFieldModel {
            rust_name: rust_field(field_name(f)),
            ty: rust_type(f, infos, "", backend)?,
            to_owned_expr: to_owned_expr(f, infos),
        });
    }

    let own: Vec<&Field> = data.iter().chain(info.fields.iter()).collect();
    Ok(BackendItemModel::Product {
        name: info.name.clone(),
        rust_name: info.rust.clone(),
        tp,
        derives,
        fields,
        custom_partial_eq,
        partial_eq_cond: custom_partial_eq.then(|| partial_eq_cond(&own)).flatten(),
        attr_setters: build_attr_setters(info, infos, backend)?,
    })
}

fn payload_tp(
    attrs: &[Field],
    ctor: &Constructor,
    infos: &HashMap<String, TypeInfo>,
) -> &'static str {
    let arena = attrs.iter().chain(ctor.fields.iter()).any(|f| {
        f.seq
            || f.ty == "string"
            || infos
                .get(&f.ty)
                .is_some_and(|info| info.compound() || info.arena)
    });
    if arena { "<'a>" } else { "" }
}

fn is_copy_field(f: &Field, infos: &HashMap<String, TypeInfo>) -> bool {
    if f.seq {
        return false;
    }
    if builtin_rust_type(&f.ty).is_some() {
        return true;
    }
    let Some(info) = infos.get(&f.ty) else {
        return false;
    };
    info.kind == InfoKind::SimpleSum || info.copyable || info.compound()
}

fn build_backend_sum(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    backend: Backend,
) -> Result<BackendItemModel, CodegenError> {
    let attrs = &info.attributes;
    let data = data_attrs(info);
    let custom_partial_eq = data != *attrs;
    let mod_name = uncamel(&info.rust);
    let tp = if backend == Backend::Arena {
        info.tp()
    } else {
        ""
    };

    let mut ctors = Vec::new();
    for c in &info.constructors {
        let all: Vec<&Field> = attrs.iter().chain(c.fields.iter()).collect();
        let has_payload = !all.is_empty();
        let (ctp, mut derives) = if backend == Backend::Arena {
            let ctp = payload_tp(attrs, c, infos);
            let mut derives = Vec::new();
            if all.iter().all(|f| is_copy_field(f, infos)) {
                derives.extend(["Clone", "Copy"]);
            }
            (ctp, derives)
        } else {
            ("", vec!["Clone"])
        };
        derives.push("Debug");
        if !custom_partial_eq {
            derives.extend(["PartialEq", "Eq"]);
        } else {
            derives.push("Eq");
        }

        let mut fields = Vec::new();
        for f in &all {
            fields.push(BackendFieldModel {
                rust_name: rust_field(field_name(f)),
                ty: rust_type(f, infos, "super::", backend)?,
                to_owned_expr: to_owned_expr(f, infos),
            });
        }

        let own: Vec<&Field> = data.iter().chain(c.fields.iter()).collect();
        ctors.push(BackendCtorModel {
            name: c.name.clone(),
            rust_name: camel(&c.name),
            tp: ctp,
            has_payload,
            derives,
            fields,
            custom_partial_eq,
            partial_eq_cond: custom_partial_eq.then(|| partial_eq_cond(&own)).flatten(),
        });
    }

    Ok(BackendItemModel::CompoundSum {
        name: info.name.clone(),
        rust_name: info.rust.clone(),
        mod_name,
        tp,
        ctors,
        attr_setters: build_attr_setters(info, infos, backend)?,
    })
}

fn to_owned_expr(f: &Field, infos: &HashMap<String, TypeInfo>) -> String {
    let info = infos.get(&f.ty);
    let name = format!("self.{}", rust_field(field_name(f)));
    let per_backend = info.is_some_and(|i| i.kind != InfoKind::SimpleSum && !i.shared);
    if f.seq {
        if f.ty == "string" {
            return format!("{name}.iter().map(|x| (*x).into()).collect()");
        }
        if per_backend {
            return format!("{name}.iter().map(|x| (*x).to_owned()).collect()");
        }
        return format!("{name}.iter().copied().collect()");
    }
    if f.opt {
        if f.ty == "string" {
            return format!("{name}.map(|s| s.into())");
        }
        if per_backend {
            if info.unwrap().compound() {
                return format!("{name}.map(|x| Box::new(x.to_owned()))");
            }
            return format!("{name}.as_ref().map(|x| x.to_owned())");
        }
        return name;
    }
    if f.ty == "string" {
        return format!("{name}.into()");
    }
    if per_backend {
        if info.unwrap().compound() {
            return format!("Box::new({name}.to_owned())");
        }
        return format!("{name}.to_owned()");
    }
    name
}

fn accessor_bodies(
    f: &Field,
    infos: &HashMap<String, TypeInfo>,
    place: &str,
) -> (String, String, String) {
    let b = format!("{place}.{}", rust_field(field_name(f)));
    let info = infos.get(&f.ty);
    let r = info.map(|i| i.rust.as_str()).unwrap_or("");
    let shared = info.is_none_or(|i| i.kind == InfoKind::SimpleSum || i.shared);

    if f.seq {
        if f.ty == "identifier" {
            return ("dbt_asdl::IdentList<'a>".to_string(), format!("&{b}"), format!("&{b}"));
        }
        if f.ty == "string" {
            return (
                "dbt_asdl::StringList<'a>".to_string(),
                format!("dbt_asdl::StringList::Owned(&{b})"),
                format!("dbt_asdl::StringList::Arena(&{b})"),
            );
        }
        if is_scalar_builtin(&f.ty) {
            let bty = builtin_rust_type(&f.ty).unwrap();
            return (format!("&'a [{bty}]"), format!("&{b}"), format!("&{b}"));
        }
        if shared {
            return (format!("&'a [{r}]"), format!("&{b}"), format!("&{b}"));
        }
        return (
            format!("{r}List<'a>"),
            format!("{r}List::Owned(&{b})"),
            format!("{r}List::Arena(&{b})"),
        );
    }
    if f.opt {
        if f.ty == "identifier" {
            return ("Option<dbt_asdl::Identifier>".to_string(), b.clone(), b);
        }
        if f.ty == "string" {
            return ("Option<&'a str>".to_string(), format!("{b}.as_deref()"), b);
        }
        if is_scalar_builtin(&f.ty) || shared {
            let inner = builtin_rust_type(&f.ty).unwrap_or(r);
            return (format!("Option<{inner}>"), b.clone(), b);
        }
        if info.unwrap().compound() {
            return (
                format!("Option<{r}Ref<'a>>"),
                format!("{b}.as_deref().map({r}Ref::Owned)"),
                format!("{b}.map({r}Ref::Arena)"),
            );
        }
        return (
            format!("Option<{r}Ref<'a>>"),
            format!("{b}.as_ref().map({r}Ref::Owned)"),
            format!("{b}.as_ref().map({r}Ref::Arena)"),
        );
    }
    if f.ty == "identifier" {
        return ("dbt_asdl::Identifier".to_string(), b.clone(), b);
    }
    if f.ty == "string" {
        return ("&'a str".to_string(), format!("&{b}"), b);
    }
    if is_scalar_builtin(&f.ty) || shared {
        let ret = builtin_rust_type(&f.ty).unwrap_or(r).to_string();
        return (ret, b.clone(), b);
    }
    if info.unwrap().compound() {
        return (
            format!("{r}Ref<'a>"),
            format!("{r}Ref::Owned(&{b})"),
            format!("{r}Ref::Arena({b})"),
        );
    }
    (
        format!("{r}Ref<'a>"),
        format!("{r}Ref::Owned(&{b})"),
        format!("{r}Ref::Arena(&{b})"),
    )
}

fn build_view_getter(f: &Field, infos: &HashMap<String, TypeInfo>, place: &str) -> ViewGetterModel {
    let fname = field_name(f);
    let (ret_ty, owned_expr, arena_expr) = accessor_bodies(f, infos, place);
    ViewGetterModel {
        name: fname.to_string(),
        rust_name: rust_field(fname),
        ret_ty,
        owned_expr,
        arena_expr,
    }
}

fn build_shared_product_getters(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
) -> Option<ViewItemModel> {
    let fields: Vec<&Field> = info.attributes.iter().chain(info.fields.iter()).collect();
    if fields.is_empty() {
        return None;
    }
    let getters = fields
        .into_iter()
        .map(|f| {
            let fname = field_name(f);
            let (ret_ty, _, _) = accessor_bodies(f, infos, "self");
            SharedGetterModel {
                name: fname.to_string(),
                rust_name: rust_field(fname),
                ret_ty,
            }
        })
        .collect();
    Some(ViewItemModel::SharedProduct {
        rust_name: info.rust.clone(),
        tp: info.tp(),
        getters,
    })
}

fn build_list_view(info: &TypeInfo) -> ListViewModel {
    let r = &info.rust;
    let arena_item = if info.compound() {
        format!("arena::{r}Ref<'a>")
    } else {
        format!("arena::{r}{}", info.tp())
    };
    ListViewModel {
        name: info.name.clone(),
        rust_name: info.rust.clone(),
        list_name: format!("{r}List"),
        arena_item,
        compound: info.compound(),
    }
}

fn build_product_view(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    list_view: Option<ListViewModel>,
) -> ViewItemModel {
    let getters = info
        .attributes
        .iter()
        .chain(info.fields.iter())
        .map(|f| build_view_getter(f, infos, "n"))
        .collect();
    ViewItemModel::Product {
        name: info.name.clone(),
        rust_name: info.rust.clone(),
        tp: info.tp(),
        getters,
        list_view,
    }
}

fn build_sum_views(
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    list_view: Option<ListViewModel>,
) -> ViewItemModel {
    let attr_getters = info
        .attributes
        .iter()
        .map(|a| build_view_getter(a, infos, "p"))
        .collect();
    let ctors = info
        .constructors
        .iter()
        .map(|c| {
            let rust_name = camel(&c.name);
            let bare = info.attributes.is_empty() && c.fields.is_empty();
            let getters = info
                .attributes
                .iter()
                .chain(c.fields.iter())
                .map(|f| build_view_getter(f, infos, "p"))
                .collect();
            SumViewCtorModel {
                snake_name: uncamel(&rust_name),
                view_name: format!("{}{rust_name}View", info.rust),
                rust_name,
                bare,
                getters,
            }
        })
        .collect();
    ViewItemModel::CompoundSum {
        name: info.name.clone(),
        rust_name: info.rust.clone(),
        tp: info.tp(),
        attr_getters,
        ctors,
        list_view,
    }
}

fn default_test_rs(f: &Field, value: &str) -> Option<String> {
    if f.seq {
        return Some(format!("{value}.is_empty()"));
    }
    if f.opt {
        return Some(format!("{value}.is_none()"));
    }
    if f.ty == "bool" {
        return Some(format!("!{value}"));
    }
    None
}

fn build_sexpr_field(f: &Field, access: String) -> SexprFieldModel {
    let guard = if f.seq {
        Some(format!("!{access}.is_empty()"))
    } else if f.opt {
        Some(format!("{access}.is_some()"))
    } else if f.ty == "bool" {
        Some(access.clone())
    } else {
        None
    };
    SexprFieldModel {
        name: field_name(f).to_string(),
        access,
        guard,
    }
}

fn build_shared_product_sexpr(info: &TypeInfo) -> SexprItemModel {
    let fields = data_attrs(info)
        .iter()
        .chain(info.fields.iter())
        .map(|f| {
            let rname = rust_field(field_name(f));
            build_sexpr_field(f, format!("self.{rname}"))
        })
        .collect();
    SexprItemModel::SharedProduct {
        rust_name: info.rust.clone(),
        fields,
    }
}

fn build_product_sexpr(info: &TypeInfo) -> SexprItemModel {
    let fields = data_attrs(info)
        .iter()
        .chain(info.fields.iter())
        .map(|f| {
            let rname = rust_field(field_name(f));
            build_sexpr_field(f, format!("self.{rname}()"))
        })
        .collect();
    SexprItemModel::Product {
        rust_name: info.rust.clone(),
        arena: info.arena,
        fields,
    }
}

fn build_sum_sexpr(info: &TypeInfo) -> SexprItemModel {
    let data = data_attrs(info);
    let arms = info
        .constructors
        .iter()
        .map(|c| {
            let ctor_name = camel(&c.name);
            if info.attributes.is_empty() && c.fields.is_empty() {
                return SexprArmModel::Bare { ctor_name };
            }
            let own: Vec<&Field> = data.iter().chain(c.fields.iter()).collect();
            if own.is_empty() {
                return SexprArmModel::EmptyPayload { ctor_name };
            }
            let tests: Vec<Option<String>> = own
                .iter()
                .map(|f| default_test_rs(f, &format!("v.{}()", rust_field(field_name(f)))))
                .collect();
            let atom_cond = tests
                .iter()
                .all(Option::is_some)
                .then(|| tests.into_iter().flatten().collect::<Vec<_>>().join(" && "));
            let fields = own
                .into_iter()
                .map(|f| {
                    let rname = rust_field(field_name(f));
                    build_sexpr_field(f, format!("v.{rname}()"))
                })
                .collect();
            SexprArmModel::Record {
                ctor_name,
                atom_cond,
                fields,
            }
        })
        .collect();
    SexprItemModel::CompoundSum {
        rust_name: info.rust.clone(),
        arena: info.arena,
        arms,
    }
}
