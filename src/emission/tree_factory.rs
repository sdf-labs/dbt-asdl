use std::collections::{HashMap, HashSet};

use crate::asdl::{Constructor, Field, Module};
use crate::emission::tree_model::{
    AttrSetterModel, BackendCtorModel, BackendFieldModel, BackendFileContext, BackendItemModel,
    ListViewModel, SexprArmModel, SexprFieldModel, SexprFileContext, SexprItemModel,
    SharedFileContext, SharedGetterModel, SharedItemModel, StructFieldModel, SumViewCtorModel,
    ViewGetterModel, ViewItemModel, ViewsFileContext,
};
use crate::rust::{
    Backend, CodegenError, InfoKind, RustLayout, TypeInfo, builtin_rust_type, camel,
    is_scalar_builtin, is_string_builtin, rust_field, rust_type, seq_list_types, uncamel,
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

fn is_defaultable_field(
    f: &Field,
    infos: &HashMap<String, TypeInfo>,
    visiting: &mut HashSet<String>,
) -> bool {
    if f.seq || f.opt || f.ty == "bool" {
        return true;
    }
    let Some(info) = infos.get(&f.ty) else {
        return false;
    };
    if info.kind != InfoKind::Product || !info.plain || visiting.contains(&f.ty) {
        return false;
    }
    visiting.insert(f.ty.clone());
    let res = info
        .attributes
        .iter()
        .chain(info.fields.iter())
        .all(|sub| is_defaultable_field(sub, infos, visiting));
    visiting.remove(&f.ty);
    res
}

fn is_defaultable_record(fields: &[&Field], infos: &HashMap<String, TypeInfo>) -> bool {
    fields
        .iter()
        .all(|f| is_defaultable_field(f, infos, &mut HashSet::new()))
}

fn arena_param_name(fields: &[BackendFieldModel]) -> &'static str {
    if fields.iter().any(|f| f.rust_name == "arena") {
        "__arena"
    } else {
        "arena"
    }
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
    let all: Vec<&Field> = attrs.iter().chain(info.fields.iter()).collect();
    let mut derives = vec!["Copy", "Clone", "Debug"];
    if !custom_partial_eq {
        derives.extend(["PartialEq", "Eq"]);
    } else {
        derives.push("Eq");
    }
    if is_defaultable_record(&all, infos) {
        derives.push("Default");
    }

    let mut fields = Vec::new();
    for f in &all {
        fields.push(StructFieldModel {
            rust_name: rust_field(field_name(f)),
            ty: rust_type(f, infos, "", Backend::Arena)?,
        });
    }

    let own: Vec<&Field> = data.iter().chain(info.fields.iter()).collect();
    let too_many_args = fields.len() > 7;
    Ok(SharedItemModel::Product {
        rust_name: info.rust.clone(),
        repr_c: true,
        derives,
        fields,
        too_many_args,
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
    let all: Vec<&Field> = attrs.iter().chain(info.fields.iter()).collect();
    let tp = if backend == Backend::Arena {
        info.tp()
    } else {
        ""
    };

    let mut derives = Vec::new();
    if backend == Backend::Arena {
        if info.copyable {
            derives.extend(["Copy", "Clone"]);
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
    if is_defaultable_record(&all, infos) {
        derives.push("Default");
    }

    let mut fields = Vec::new();
    let mut to_arena_uses_arena = info.compound();
    for f in &all {
        let ty = rust_type(f, infos, "", backend)?;
        to_arena_uses_arena |= field_to_arena_uses_arena(f, infos);
        fields.push(BackendFieldModel {
            rust_name: rust_field(field_name(f)),
            param_ty: ty.clone(),
            ty,
            to_owned_expr: to_owned_expr(f, infos),
            to_arena_expr: to_arena_expr(f, infos),
        });
    }

    let own: Vec<&Field> = data.iter().chain(info.fields.iter()).collect();
    let arena_param = arena_param_name(&fields);
    let too_many_args = (fields.len() + usize::from(info.compound())) > 7;
    Ok(BackendItemModel::Product {
        name: info.name.clone(),
        rust_name: info.rust.clone(),
        tp,
        arena_tp: info.tp(),
        compound: info.compound(),
        repr_c: backend == Backend::Arena,
        derives,
        fields,
        arena_param,
        too_many_args,
        to_arena_uses_arena,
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
            || is_string_builtin(&f.ty)
            || infos.get(&f.ty).is_some_and(|info| {
                info.compound() || info.arena || (f.opt && info.kind == InfoKind::Product)
            })
    });
    if arena { "<'a>" } else { "" }
}

fn is_copy_field(f: &Field, infos: &HashMap<String, TypeInfo>) -> bool {
    if f.seq {
        return false;
    }
    if f.opt || builtin_rust_type(&f.ty).is_some() {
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
        let arena_tp = payload_tp(attrs, c, infos);
        let (ctp, mut derives) = if backend == Backend::Arena {
            let mut derives = Vec::new();
            if all.iter().all(|f| is_copy_field(f, infos)) {
                derives.extend(["Clone", "Copy"]);
            }
            (arena_tp, derives)
        } else {
            ("", vec!["Clone"])
        };
        derives.push("Debug");
        if !custom_partial_eq {
            derives.extend(["PartialEq", "Eq"]);
        } else {
            derives.push("Eq");
        }
        if has_payload && is_defaultable_record(&all, infos) {
            derives.push("Default");
        }

        let mut fields = Vec::new();
        let mut to_arena_uses_arena = false;
        for f in &all {
            to_arena_uses_arena |= field_to_arena_uses_arena(f, infos);
            fields.push(BackendFieldModel {
                rust_name: rust_field(field_name(f)),
                ty: rust_type(f, infos, "super::", backend)?,
                param_ty: rust_type(f, infos, "", backend)?,
                to_owned_expr: to_owned_expr(f, infos),
                to_arena_expr: to_arena_expr(f, infos),
            });
        }

        let rust_name = camel(&c.name);
        let method_name = rust_field(&uncamel(&rust_name));
        let arena_param = arena_param_name(&fields);
        let too_many_args = (fields.len() + 1) > 7;
        let own: Vec<&Field> = data.iter().chain(c.fields.iter()).collect();
        ctors.push(BackendCtorModel {
            name: c.name.clone(),
            rust_name,
            method_name,
            tp: ctp,
            arena_tp,
            repr_c: backend == Backend::Arena,
            has_payload,
            derives,
            fields,
            arena_param,
            too_many_args,
            to_arena_uses_arena,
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
        if is_string_builtin(&f.ty) {
            return format!("{name}.iter().map(|x| x.as_str().into()).collect()");
        }
        if per_backend {
            return format!("{name}.iter().map(|x| (*x).to_owned()).collect()");
        }
        return format!("{name}.iter().copied().collect()");
    }
    if f.opt {
        if is_string_builtin(&f.ty) {
            return format!("{name}.as_str().map(Into::into)");
        }
        if is_scalar_builtin(&f.ty) || info.is_some_and(|i| i.kind == InfoKind::SimpleSum) {
            return format!("{name}.get()");
        }
        if info.is_some_and(|i| i.shared) {
            return format!("{name}.copied()");
        }
        if per_backend {
            if info.unwrap().compound() {
                return format!("{name}.map(|x| Box::new(x.to_owned()))");
            }
            return format!("{name}.map(|x| x.to_owned())");
        }
        return name;
    }
    if is_string_builtin(&f.ty) {
        return format!("{name}.as_str().into()");
    }
    if per_backend {
        if info.unwrap().compound() {
            return format!("Box::new({name}.to_owned())");
        }
        return format!("{name}.to_owned()");
    }
    name
}

fn field_to_arena_uses_arena(f: &Field, infos: &HashMap<String, TypeInfo>) -> bool {
    if f.seq || is_string_builtin(&f.ty) {
        return true;
    }
    let Some(info) = infos.get(&f.ty) else {
        return false;
    };
    if f.opt {
        return info.kind != InfoKind::SimpleSum;
    }
    info.kind != InfoKind::SimpleSum && !info.shared
}

fn to_arena_expr(f: &Field, infos: &HashMap<String, TypeInfo>) -> String {
    let info = infos.get(&f.ty);
    let name = format!("self.{}", rust_field(field_name(f)));
    let per_backend = info.is_some_and(|i| i.kind != InfoKind::SimpleSum && !i.shared);
    if f.seq {
        if is_string_builtin(&f.ty) {
            return format!(
                "dbt_asdl::ArenaList::from_iter_in({name}.iter().map(|s| arena.alloc_str(s)), arena)"
            );
        }
        if per_backend {
            return format!(
                "dbt_asdl::ArenaList::from_iter_in({name}.iter().map(|x| x.to_arena(arena)), arena)"
            );
        }
        return format!("dbt_asdl::ArenaList::from_slice_in(&{name}, arena)");
    }
    if f.opt {
        if is_string_builtin(&f.ty) {
            return format!(
                "dbt_asdl::OptStr::from({name}.as_deref().map(|s| arena.alloc_str(s)))"
            );
        }
        match f.ty.as_str() {
            "bool" => return format!("dbt_asdl::OptBool::from({name})"),
            "byte" => return format!("dbt_asdl::OptByte::from({name})"),
            "int" => return format!("dbt_asdl::OptInt::from({name})"),
            "long" => return format!("dbt_asdl::OptLong::from({name})"),
            _ => {}
        }
        if info.is_some_and(|i| i.kind == InfoKind::SimpleSum) {
            return format!("dbt_asdl::OptEnum::from({name})");
        }
        if info.is_some_and(|i| i.shared) {
            return format!("{name}.map(|x| &*arena.alloc(x))");
        }
        if per_backend {
            if info.unwrap().compound() {
                return format!("{name}.as_deref().map(|x| x.to_arena(arena))");
            }
            return format!("{name}.as_ref().map(|x| &*arena.alloc(x.to_arena(arena)))");
        }
        return name;
    }
    if is_string_builtin(&f.ty) {
        return format!("arena.alloc_str(&{name})");
    }
    if per_backend {
        return format!("{name}.to_arena(arena)");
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
        if is_string_builtin(&f.ty) {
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
        if is_string_builtin(&f.ty) {
            return (
                "Option<&'a str>".to_string(),
                format!("{b}.as_deref()"),
                format!("{b}.as_str()"),
            );
        }
        if is_scalar_builtin(&f.ty) || info.is_some_and(|i| i.kind == InfoKind::SimpleSum) {
            let inner = builtin_rust_type(&f.ty).unwrap_or(r);
            return (format!("Option<{inner}>"), b.clone(), format!("{b}.get()"));
        }
        if info.is_some_and(|i| i.shared) {
            return (format!("Option<{r}>"), b.clone(), format!("{b}.copied()"));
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
            format!("{b}.map({r}Ref::Arena)"),
        );
    }
    if is_string_builtin(&f.ty) {
        return ("&'a str".to_string(), format!("&{b}"), format!("{b}.as_str()"));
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
            let (ret_ty, _, expr) = accessor_bodies(f, infos, "self");
            SharedGetterModel {
                name: fname.to_string(),
                rust_name: rust_field(fname),
                ret_ty,
                expr,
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
