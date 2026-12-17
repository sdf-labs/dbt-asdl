use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::asdl::{self, Constructor, Field, Module, Type, TypeKind};

const BUILTIN_RUST: &[(&str, &str)] = &[
    ("identifier", "dbt_asdl::Identifier"),
    ("string", "&'a str"),
    ("byte", "u8"),
    ("int", "i32"),
    ("long", "i64"),
    ("bool", "bool"),
];

const OWNED_STRING: &str = "Box<str>";

const SCALAR_BUILTINS: &[&str] = &["byte", "int", "long", "bool"];

const RUST_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "gen", "try", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual", "yield",
];

/// Error returned while validating or generating Rust AST code from an ASDL module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenError(pub String);

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "asdl_rs: error: {}", self.0)
    }
}

impl std::error::Error for CodegenError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeneratedRust {
    pub(crate) shared: String,
    pub(crate) arena: String,
    pub(crate) owned: String,
    pub(crate) views: String,
    pub(crate) sexpr: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backend {
    Arena,
    Owned,
}

/// Structural category of an ASDL type in generated Rust code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoKind {
    /// Record product type.
    Product,
    /// Field-less enum (`Copy`, no arena lifetime).
    SimpleSum,
    /// Tagged union with at least one constructor carrying fields.
    CompoundSum,
}

/// Rust layout and naming metadata computed for one ASDL type definition.
#[derive(Debug, Clone)]
pub struct TypeInfo {
    /// Original ASDL type name (for example `select_item`).
    pub name: String,
    /// Generated Rust type identifier (for example `SelectItem`).
    pub rust: String,
    /// Common `attributes (...)` fields shared by all values of this type.
    pub attributes: Vec<Field>,
    /// Product, simple sum, or compound sum classification.
    pub kind: InfoKind,
    /// Record fields (populated when `kind == InfoKind::Product`).
    pub fields: Vec<Field>,
    /// Constructors (populated for sum types).
    pub constructors: Vec<Constructor>,
    /// `true` when this product contains only built-in types, simple sums, or other plain products.
    pub plain: bool,
    /// `true` when this type derives `Copy` in the arena representation.
    pub copyable: bool,
    /// `true` when the arena representation carries an `'a` lifetime parameter.
    pub arena: bool,
    /// `true` when this product is emitted once in the shared module instead of per backend.
    pub shared: bool,
}

impl TypeInfo {
    fn from_dfn(dfn: &Type) -> Self {
        let name = dfn.name.clone();
        let rust = camel(&dfn.name);
        let attributes = dfn.value.attributes().to_vec();
        match &dfn.value {
            TypeKind::Product(prod) => Self {
                name,
                rust,
                attributes,
                kind: InfoKind::Product,
                fields: prod.fields.clone(),
                constructors: Vec::new(),
                plain: false,
                copyable: false,
                arena: false,
                shared: false,
            },
            TypeKind::Sum(sum) => {
                let fieldless = sum.types.iter().all(|c| c.fields.is_empty());
                let kind = if fieldless {
                    InfoKind::SimpleSum
                } else {
                    InfoKind::CompoundSum
                };
                Self {
                    name,
                    rust,
                    attributes,
                    kind,
                    fields: Vec::new(),
                    constructors: sum.types.clone(),
                    plain: false,
                    copyable: false,
                    arena: false,
                    shared: false,
                }
            }
        }
    }

    pub(crate) fn compound(&self) -> bool {
        self.kind != InfoKind::SimpleSum && !self.plain
    }

    /// Returns `true` when this type is passed by arena reference (`*Ref<'a>`) or `Box<T>`
    /// rather than by value.
    pub fn is_compound(&self) -> bool {
        self.compound()
    }

    pub(crate) fn tp(&self) -> &'static str {
        if self.arena { "<'a>" } else { "" }
    }

    /// Returns `"<'a>"` when this type carries an arena lifetime, or `""` otherwise.
    pub fn lifetime_param(&self) -> &'static str {
        self.tp()
    }
}

/// Validated Rust layout metadata for all types in an ASDL module.
#[derive(Debug, Clone)]
pub struct RustLayout {
    /// ASDL type names in declaration order.
    pub order: Vec<String>,
    /// Lookup table from ASDL type name to its Rust [`TypeInfo`].
    pub types: HashMap<String, TypeInfo>,
}

impl RustLayout {
    /// Returns the [`TypeInfo`] for `name`, if defined in this module.
    pub fn get(&self, name: &str) -> Option<&TypeInfo> {
        self.types.get(name)
    }

    /// Returns the Rust type expression for `field` in the arena backend.
    ///
    /// `qual` is an optional module prefix (for example `"arena::"` or `""`).
    pub fn arena_field_type(&self, field: &Field, qual: &str) -> Result<String, CodegenError> {
        rust_type(field, &self.types, qual, Backend::Arena)
    }

    /// Returns the Rust type expression for `field` in the owned backend.
    ///
    /// `qual` is an optional module prefix (for example `"owned::"` or `""`).
    pub fn owned_field_type(&self, field: &Field, qual: &str) -> Result<String, CodegenError> {
        rust_type(field, &self.types, qual, Backend::Owned)
    }
}

fn builtin_rust(ty: &str) -> Option<&'static str> {
    BUILTIN_RUST
        .iter()
        .find_map(|&(k, v)| (k == ty).then_some(v))
}

/// Returns the Rust arena type name for a built-in ASDL primitive (for example `"&'a str"` for
/// `"string"`), or `None` if `ty` is not a Rust-supported built-in.
pub fn builtin_rust_type(ty: &str) -> Option<&'static str> {
    builtin_rust(ty)
}

/// Returns `true` when `ty` is a scalar built-in primitive (`byte`, `int`, `long`, or `bool`).
pub fn is_scalar_builtin(ty: &str) -> bool {
    SCALAR_BUILTINS.contains(&ty)
}

/// Converts a snake_case ASDL type name to its CamelCase Rust identifier.
pub fn camel(name: &str) -> String {
    let mut out = String::new();
    for part in name.split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            for c in first.to_uppercase() {
                out.push(c);
            }
            out.push_str(chars.as_str());
        }
    }
    out
}

/// Converts a CamelCase ASDL constructor name to a snake_case Rust identifier.
pub fn uncamel(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() && i > 0 {
            out.push('_');
        }
        for c in ch.to_lowercase() {
            out.push(c);
        }
    }
    out
}

/// Escapes `name` with `r#` when it collides with a Rust keyword.
pub fn rust_field(name: &str) -> String {
    if RUST_KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

fn field_name(f: &Field) -> &str {
    f.name.as_deref().unwrap_or("")
}

fn all_fields(info: &TypeInfo) -> Vec<Field> {
    let mut fields = Vec::new();
    fields.extend(info.attributes.iter().cloned());
    fields.extend(info.fields.iter().cloned());
    for c in &info.constructors {
        fields.extend(c.fields.iter().cloned());
    }
    fields
}

fn compute_value_semantics(order: &[String], infos: &mut HashMap<String, TypeInfo>) {
    fn is_plain(
        name: &str,
        infos: &HashMap<String, TypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let Some(info) = infos.get(name) else {
            return true;
        };
        if info.kind != InfoKind::Product || visiting.contains(name) {
            return false;
        }
        visiting.insert(name.to_string());
        let res = all_fields(info).iter().all(|f| {
            let t = f.ty.as_str();
            if builtin_rust(t).is_some()
                || infos.get(t).is_none_or(|i| i.kind == InfoKind::SimpleSum)
            {
                return true;
            }
            is_plain(t, infos, visiting)
        });
        visiting.remove(name);
        res
    }

    fn is_copyable(
        name: &str,
        infos: &HashMap<String, TypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let Some(info) = infos.get(name) else {
            return true;
        };
        if info.kind == InfoKind::SimpleSum {
            return true;
        }
        if info.kind != InfoKind::Product || visiting.contains(name) {
            return false;
        }
        visiting.insert(name.to_string());
        let res = all_fields(info).iter().all(|f| {
            if f.seq {
                return false;
            }
            if builtin_rust(&f.ty).is_some() {
                return true;
            }
            is_copyable(&f.ty, infos, visiting)
        });
        visiting.remove(name);
        res
    }

    fn is_shared(
        name: &str,
        infos: &HashMap<String, TypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let info = &infos[name];
        if info.kind != InfoKind::Product || visiting.contains(name) {
            return false;
        }
        visiting.insert(name.to_string());
        let res = all_fields(info).iter().all(|f| {
            if f.seq || f.ty == "string" {
                return false;
            }
            let Some(t) = infos.get(&f.ty) else {
                return true;
            };
            if t.kind == InfoKind::SimpleSum {
                return true;
            }
            is_shared(&f.ty, infos, visiting)
        });
        visiting.remove(name);
        res
    }

    fn needs_arena(
        name: &str,
        infos: &HashMap<String, TypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let info = &infos[name];
        if info.kind == InfoKind::SimpleSum {
            return false;
        }
        if info.kind == InfoKind::CompoundSum {
            return true;
        }
        for f in all_fields(info) {
            if f.seq || f.ty == "string" {
                return true;
            }
            if let Some(t) = infos.get(&f.ty)
                && t.kind != InfoKind::SimpleSum
                && !visiting.contains(&f.ty)
            {
                visiting.insert(name.to_string());
                let sub = t.compound() || needs_arena(&f.ty, infos, visiting);
                visiting.remove(name);
                if sub {
                    return true;
                }
            }
        }
        false
    }

    for name in order {
        if infos[name].kind == InfoKind::Product {
            let plain = is_plain(name, infos, &mut HashSet::new());
            let copyable = is_copyable(name, infos, &mut HashSet::new());
            let shared = plain && is_shared(name, infos, &mut HashSet::new());
            let info = infos.get_mut(name).unwrap();
            info.plain = plain;
            info.copyable = copyable;
            info.shared = shared;
        }
    }
    for name in order {
        let mut visiting = HashSet::new();
        visiting.insert(name.clone());
        let arena = needs_arena(name, infos, &mut visiting);
        infos.get_mut(name).unwrap().arena = arena;
    }
}

fn rust_type(
    field: &Field,
    infos: &HashMap<String, TypeInfo>,
    qual: &str,
    backend: Backend,
) -> Result<String, CodegenError> {
    let (base, linked, tp) = match infos.get(&field.ty) {
        None => {
            let Some(mut base) = builtin_rust(&field.ty).map(str::to_string) else {
                return Err(CodegenError(format!(
                    "unsupported field type '{}' (field '{}')",
                    field.ty,
                    field_name(field)
                )));
            };
            if backend == Backend::Owned && field.ty == "string" {
                base = OWNED_STRING.to_string();
            }
            (base, false, "")
        }
        Some(info) if info.kind == InfoKind::SimpleSum || info.shared => {
            (format!("{qual}{}", info.rust), false, "")
        }
        Some(info) => {
            let tp = if backend == Backend::Arena {
                info.tp()
            } else {
                ""
            };
            (format!("{qual}{}", info.rust), info.compound(), tp)
        }
    };
    let item = match backend {
        Backend::Arena => {
            if linked {
                format!("{base}Ref<'a>")
            } else {
                format!("{base}{tp}")
            }
        }
        Backend::Owned => {
            if linked {
                format!("Box<{base}>")
            } else {
                base.clone()
            }
        }
    };
    if field.seq {
        return Ok(match backend {
            Backend::Arena => format!("Vec<'a, {item}>"),
            Backend::Owned => format!("Vec<{}>", if linked { base } else { item }),
        });
    }
    if field.opt {
        return Ok(format!("Option<{item}>"));
    }
    Ok(item)
}

fn validate_fields(where_ctx: &str, fields: &[Field]) -> Result<(), CodegenError> {
    for f in fields {
        let Some(name) = &f.name else {
            return Err(CodegenError(format!(
                "{where_ctx}: fields must be named (got positional '{}')",
                f.ty
            )));
        };
        if f.quantifiers.len() > 1 {
            return Err(CodegenError(format!(
                "{where_ctx}.{name}: at most one quantifier (? or *) is supported"
            )));
        }
    }
    Ok(())
}

fn validate(mod_node: &Module) -> Result<(), CodegenError> {
    for dfn in &mod_node.dfns {
        match &dfn.value {
            TypeKind::Product(prod) => {
                validate_fields(&dfn.name, &prod.fields)?;
            }
            TypeKind::Sum(sum) => {
                if !sum.attributes.is_empty() && sum.types.iter().all(|c| c.fields.is_empty()) {
                    return Err(CodegenError(format!(
                        "{}: attributes on a field-less sum make no sense",
                        dfn.name
                    )));
                }
                for c in &sum.types {
                    validate_fields(&format!("{}.{}", dfn.name, c.name), &c.fields)?;
                }
            }
        }
        validate_fields(&format!("{} attributes", dfn.name), dfn.value.attributes())?;
    }
    Ok(())
}

fn seq_list_types(mod_node: &Module, infos: &HashMap<String, TypeInfo>) -> HashSet<String> {
    let mut out = HashSet::new();
    for dfn in &mod_node.dfns {
        let info = &infos[&dfn.name];
        for f in all_fields(info) {
            if !f.seq {
                continue;
            }
            if let Some(t) = infos.get(&f.ty)
                && t.kind != InfoKind::SimpleSum
                && !t.shared
            {
                out.insert(f.ty.clone());
            }
        }
    }
    out
}

fn validate_view_names(
    mod_node: &Module,
    order: &[String],
    infos: &HashMap<String, TypeInfo>,
) -> Result<(), CodegenError> {
    let taken: HashSet<String> = infos.values().map(|info| info.rust.clone()).collect();
    let mut generated: HashSet<String> = HashSet::new();

    let mut claim = |name: &str| -> Result<(), CodegenError> {
        if taken.contains(name) || generated.contains(name) {
            return Err(CodegenError(format!(
                "generated read-API name '{name}' collides with an existing name"
            )));
        }
        generated.insert(name.to_string());
        Ok(())
    };

    claim("IdentList")?;
    claim("StringList")?;
    claim("StringListIter")?;
    for t in seq_list_types(mod_node, infos) {
        let r = &infos[&t].rust;
        claim(&format!("{r}List"))?;
        claim(&format!("{r}ListIter"))?;
    }
    for name in order {
        let info = &infos[name];
        let per_backend = info.kind != InfoKind::SimpleSum && !info.shared;
        if per_backend {
            claim(&format!("{}Ref", info.rust))?;
        }
        for a in &info.attributes {
            let aname = field_name(a);
            if aname == "kind" || aname == "view" {
                return Err(CodegenError(format!(
                    "{}: attribute '{aname}' collides with a generated method",
                    info.name
                )));
            }
        }
        if info.kind == InfoKind::Product {
            continue;
        }
        claim(&format!("{}Kind", info.rust))?;
        claim(&format!("{}View", info.rust))?;
        for c in &info.constructors {
            if !info.attributes.is_empty() || !c.fields.is_empty() {
                claim(&format!("{}{}View", info.rust, camel(&c.name)))?;
            }
            for f in &c.fields {
                if field_name(f) == "node" {
                    return Err(CodegenError(format!(
                        "{}.{}.node: field name reserved for view structs",
                        info.name, c.name
                    )));
                }
            }
        }
    }
    Ok(())
}

fn data_attrs(info: &TypeInfo) -> Vec<Field> {
    info.attributes
        .iter()
        .filter(|a| !field_name(a).starts_with("span"))
        .cloned()
        .collect()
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

fn emit_field_sexpr(w: &mut Vec<String>, f: &Field, value: &str, indent: &str) {
    let fname = field_name(f);
    let guard = if f.seq {
        Some(format!("!{value}.is_empty()"))
    } else if f.opt {
        Some(format!("{value}.is_some()"))
    } else if f.ty == "bool" {
        Some(value.to_string())
    } else {
        None
    };
    let Some(guard) = guard else {
        emit!(w, "{indent}out.push_str(\" ({fname} \");");
        emit!(w, "{indent}{value}.write_sexpr(out);");
        emit!(w, "{indent}out.push(')');");
        return;
    };
    emit!(w, "{indent}if {guard} {{");
    emit!(w, "{indent}    out.push_str(\" ({fname} \");");
    emit!(w, "{indent}    {value}.write_sexpr(out);");
    emit!(w, "{indent}    out.push(')');");
    emit!(w, "{indent}}}");
}

fn emit_simple_sum(w: &mut Vec<String>, info: &TypeInfo) {
    emit!(w, "#[derive(Clone, Copy, Debug, PartialEq, Eq)]");
    emit!(w, "pub enum {} {{", info.rust);
    for c in &info.constructors {
        emit!(w, "    {},", camel(&c.name));
    }
    emit!(w, "}}");
}

fn emit_shared_product(
    w: &mut Vec<String>,
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
) -> Result<(), CodegenError> {
    let attrs = &info.attributes;
    let data = data_attrs(info);
    let mut derives = vec!["Copy", "Clone", "Debug"];
    if data == *attrs {
        derives.extend(["PartialEq", "Eq"]);
    } else {
        derives.push("Eq");
    }
    emit!(w, "#[derive({})]", derives.join(", "));
    emit!(w, "pub struct {} {{", info.rust);
    for f in attrs.iter().chain(info.fields.iter()) {
        let rname = rust_field(field_name(f));
        let rty = rust_type(f, infos, "", Backend::Arena)?;
        emit!(w, "    pub {rname}: {rty},");
    }
    emit!(w, "}}");
    if data != *attrs {
        let own: Vec<&Field> = data.iter().chain(info.fields.iter()).collect();
        emit!(w, "");
        emit!(w, "impl PartialEq for {} {{", info.rust);
        emit!(w, "    fn eq(&self, other: &Self) -> bool {{");
        let cond = own
            .iter()
            .map(|f| {
                let rname = rust_field(field_name(f));
                format!("self.{rname} == other.{rname}")
            })
            .collect::<Vec<_>>()
            .join(" && ");
        emit!(w, "        {cond}");
        emit!(w, "    }}");
        emit!(w, "}}");
    }
    Ok(())
}

fn emit_arena_ref_alias(w: &mut Vec<String>, info: &TypeInfo) {
    emit!(w, "/// A reference to a `{}` node in the parse arena.", info.name);
    emit!(w, "pub type {}Ref<'a> = &'a {}{};", info.rust, info.rust, info.tp());
    emit!(w, "/// A mutable construction handle to a `{}` node: a", info.name);
    emit!(w, "/// node is built and adjusted through this, then frozen into a");
    emit!(w, "/// `<T>Ref` (an automatic `&mut` -> `&` coercion) when it is linked");
    emit!(w, "/// into the tree. Only construction code sees these; readers get");
    emit!(w, "/// `<T>Ref`.");
    emit!(w, "pub type {}Mut<'a> = &'a mut {}{};", info.rust, info.rust, info.tp());
    emit!(w, "");
}

fn emit_owned_ref_alias(w: &mut Vec<String>, info: &TypeInfo) {
    emit!(w, "/// A reference to an owned `{}` node.", info.name);
    emit!(w, "pub type {}Ref<'a> = &'a {};", info.rust, info.rust);
    emit!(w, "");
}

fn emit_product(
    w: &mut Vec<String>,
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    backend: Backend,
) -> Result<(), CodegenError> {
    let attrs = &info.attributes;
    let data = data_attrs(info);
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
    if data == *attrs {
        derives.extend(["PartialEq", "Eq"]);
    } else {
        derives.push("Eq");
    }
    emit!(w, "#[derive({})]", derives.join(", "));
    emit!(w, "pub struct {}{tp} {{", info.rust);
    for f in attrs.iter().chain(info.fields.iter()) {
        let rname = rust_field(field_name(f));
        let rty = rust_type(f, infos, "", backend)?;
        emit!(w, "    pub {rname}: {rty},");
    }
    emit!(w, "}}");
    if data != *attrs {
        let own: Vec<&Field> = data.iter().chain(info.fields.iter()).collect();
        emit!(w, "");
        emit!(w, "impl{tp} PartialEq for {}{tp} {{", info.rust);
        emit!(w, "    fn eq(&self, other: &Self) -> bool {{");
        let cond = own
            .iter()
            .map(|f| {
                let rname = rust_field(field_name(f));
                format!("self.{rname} == other.{rname}")
            })
            .collect::<Vec<_>>()
            .join(" && ");
        emit!(w, "        {cond}");
        emit!(w, "    }}");
        emit!(w, "}}");
    }
    Ok(())
}

fn payload_tp(
    attrs: &[Field],
    ctor: &Constructor,
    infos: &HashMap<String, TypeInfo>,
) -> &'static str {
    let arena = attrs
        .iter()
        .chain(ctor.fields.iter())
        .any(|f| f.seq || f.ty == "string" || infos.get(&f.ty).is_some_and(|info| info.compound()));
    if arena { "<'a>" } else { "" }
}

fn is_copy_field(f: &Field, infos: &HashMap<String, TypeInfo>) -> bool {
    if f.seq {
        return false;
    }
    if builtin_rust(&f.ty).is_some() {
        return true;
    }
    let Some(info) = infos.get(&f.ty) else {
        return false;
    };
    info.kind == InfoKind::SimpleSum || info.copyable || info.compound()
}

fn emit_compound_sum(
    w: &mut Vec<String>,
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    backend: Backend,
) -> Result<(), CodegenError> {
    let attrs = &info.attributes;
    let data = data_attrs(info);
    let mod_name = uncamel(&info.rust);
    let tp = if backend == Backend::Arena {
        info.tp()
    } else {
        ""
    };
    let ctors: Vec<(&Constructor, String, Vec<Field>)> = info
        .constructors
        .iter()
        .map(|c| {
            let mut fields = attrs.clone();
            fields.extend(c.fields.iter().cloned());
            (c, camel(&c.name), fields)
        })
        .collect();
    emit!(w, "/// The `{}` variant payloads: one struct per constructor,", info.name);
    emit!(w, "/// each held indirectly so the enum stays one word.");
    emit!(w, "pub mod {mod_name} {{");
    if backend == Backend::Arena {
        emit!(w, "    #[allow(unused_imports)]");
        emit!(w, "    use bumpalo::collections::Vec;");
    }
    emit!(w, "    #[allow(unused_imports)]");
    emit!(w, "    use super::*;");
    for (c, name, fields) in &ctors {
        if fields.is_empty() {
            continue;
        }
        let (ctp, mut derives) = if backend == Backend::Arena {
            let ctp = payload_tp(attrs, c, infos);
            let mut derives = Vec::new();
            if fields.iter().all(|f| is_copy_field(f, infos)) {
                derives.extend(["Clone", "Copy"]);
            }
            (ctp, derives)
        } else {
            ("", vec!["Clone"])
        };
        derives.push("Debug");
        if data == *attrs {
            derives.extend(["PartialEq", "Eq"]);
        } else {
            derives.push("Eq");
        }
        emit!(w, "");
        emit!(w, "    /// `{}::{name}`.", info.rust);
        emit!(w, "    #[derive({})]", derives.join(", "));
        emit!(w, "    pub struct {name}{ctp} {{");
        for f in fields {
            let rname = rust_field(field_name(f));
            let rty = rust_type(f, infos, "super::", backend)?;
            emit!(w, "        pub {rname}: {rty},");
        }
        emit!(w, "    }}");
        if data != *attrs {
            let own: Vec<&Field> = data.iter().chain(c.fields.iter()).collect();
            emit!(w, "");
            emit!(w, "    impl{ctp} PartialEq for {name}{ctp} {{");
            if !own.is_empty() {
                let cond = own
                    .iter()
                    .map(|f| {
                        let rname = rust_field(field_name(f));
                        format!("self.{rname} == other.{rname}")
                    })
                    .collect::<Vec<_>>()
                    .join(" && ");
                emit!(w, "        fn eq(&self, other: &Self) -> bool {{");
                emit!(w, "            {cond}");
            } else {
                emit!(w, "        fn eq(&self, _other: &Self) -> bool {{");
                emit!(w, "            true");
            }
            emit!(w, "        }}");
            emit!(w, "    }}");
        }
        if backend == Backend::Arena {
            emit!(w, "");
            emit!(w, "    /// A mutable construction handle to a `{}` payload.", c.name);
            emit!(w, "    pub type {name}Mut<'a> = &'a mut {name}{ctp};");
        }
    }
    emit!(w, "}}");
    emit!(w, "");

    let mut derives = vec!["Debug", "PartialEq", "Eq"];
    if backend == Backend::Owned {
        derives.insert(0, "Clone");
    }
    emit!(w, "#[derive({})]", derives.join(", "));
    emit!(w, "pub enum {}{tp} {{", info.rust);
    for (_, name, fields) in &ctors {
        if fields.is_empty() {
            emit!(w, "    {name},");
        } else if backend == Backend::Arena {
            emit!(w, "    {name}({mod_name}::{name}Mut<'a>),");
        } else {
            emit!(w, "    {name}(Box<{mod_name}::{name}>),");
        }
    }
    emit!(w, "}}");
    Ok(())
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

fn emit_to_owned(w: &mut Vec<String>, info: &TypeInfo, infos: &HashMap<String, TypeInfo>) {
    let tp = info.tp();
    let target = format!("crate::owned::{}", info.rust);
    if info.kind == InfoKind::Product {
        emit!(w, "");
        emit!(w, "impl{tp} {}{tp} {{", info.rust);
        emit!(w, "    /// Deep-convert this node into the self-owned tree.");
        emit!(w, "    pub fn to_owned(&self) -> {target} {{");
        emit!(w, "        {target} {{");
        for f in info.attributes.iter().chain(info.fields.iter()) {
            let rname = rust_field(field_name(f));
            let expr = to_owned_expr(f, infos);
            emit!(w, "            {rname}: {expr},");
        }
        emit!(w, "        }}");
        emit!(w, "    }}");
        emit!(w, "}}");
        return;
    }
    let mod_name = uncamel(&info.rust);
    for c in &info.constructors {
        let name = camel(&c.name);
        let fields: Vec<&Field> = info.attributes.iter().chain(c.fields.iter()).collect();
        if fields.is_empty() {
            continue;
        }
        let ctp = payload_tp(&info.attributes, c, infos);
        emit!(w, "");
        emit!(w, "impl{ctp} {mod_name}::{name}{ctp} {{");
        emit!(w, "    /// Deep-convert this payload into the self-owned tree.");
        emit!(w, "    pub fn to_owned(&self) -> crate::owned::{mod_name}::{name} {{");
        emit!(w, "        crate::owned::{mod_name}::{name} {{");
        for f in fields {
            let rname = rust_field(field_name(f));
            let expr = to_owned_expr(f, infos);
            emit!(w, "            {rname}: {expr},");
        }
        emit!(w, "        }}");
        emit!(w, "    }}");
        emit!(w, "}}");
    }
    emit!(w, "");
    emit!(w, "impl{tp} {}{tp} {{", info.rust);
    emit!(w, "    /// Deep-convert this node into the self-owned tree.");
    emit!(w, "    pub fn to_owned(&self) -> {target} {{");
    emit!(w, "        match self {{");
    for c in &info.constructors {
        let name = camel(&c.name);
        if info.attributes.is_empty() && c.fields.is_empty() {
            emit!(w, "            Self::{name} => {target}::{name},");
        } else {
            emit!(w, "            Self::{name}(p) =>");
            emit!(w, "                {target}::{name}(Box::new((**p).to_owned())),");
        }
    }
    emit!(w, "        }}");
    emit!(w, "    }}");
    emit!(w, "}}");
}

fn emit_attr_setters(
    w: &mut Vec<String>,
    info: &TypeInfo,
    infos: &HashMap<String, TypeInfo>,
    backend: Backend,
) -> Result<(), CodegenError> {
    let tp = if backend == Backend::Arena {
        info.tp()
    } else {
        ""
    };
    let mod_name = uncamel(&info.rust);
    for a in &info.attributes {
        let aname = field_name(a);
        let ty = rust_type(a, infos, "", backend)?;
        let field = rust_field(aname);
        emit!(w, "impl{tp} {}{tp} {{", info.rust);
        emit!(w, "    /// Set the `{aname}` attribute.");
        emit!(w, "    pub fn with_{aname}(mut self, v: {ty}) -> Self {{");
        if info.kind == InfoKind::Product {
            emit!(w, "        self.{field} = v;");
            emit!(w, "        self");
        } else {
            emit!(w, "        self.set_{aname}(v);");
            emit!(w, "        self");
        }
        emit!(w, "    }}");
        emit!(w, "    /// Set the `{aname}` attribute in place, with no rebuild.");
        emit!(w, "    pub fn set_{aname}(&mut self, v: {ty}) {{");
        if info.kind == InfoKind::Product {
            emit!(w, "        self.{field} = v;");
        } else {
            emit!(w, "        match self {{");
            for c in &info.constructors {
                emit!(w, "            Self::{}(p) => p.set_{aname}(v),", camel(&c.name));
            }
            emit!(w, "        }}");
        }
        emit!(w, "    }}");
        emit!(w, "}}");
        if info.kind != InfoKind::Product {
            for c in &info.constructors {
                let name = camel(&c.name);
                let ctp = if backend == Backend::Arena {
                    payload_tp(&info.attributes, c, infos)
                } else {
                    ""
                };
                emit!(w, "impl{ctp} {mod_name}::{name}{ctp} {{");
                emit!(w, "    /// Set the `{aname}` attribute.");
                emit!(w, "    pub fn with_{aname}(mut self, v: {ty}) -> Self {{");
                emit!(w, "        self.{field} = v;");
                emit!(w, "        self");
                emit!(w, "    }}");
                emit!(w, "    /// Set the `{aname}` attribute in place.");
                emit!(w, "    pub fn set_{aname}(&mut self, v: {ty}) {{");
                emit!(w, "        self.{field} = v;");
                emit!(w, "    }}");
                emit!(w, "}}");
            }
        }
        emit!(w, "");
    }
    Ok(())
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
            let bty = builtin_rust(&f.ty).unwrap();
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
            let inner = builtin_rust(&f.ty).unwrap_or(r);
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
        let ret = builtin_rust(&f.ty).unwrap_or(r).to_string();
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

fn emit_either_ref(wv: &mut Vec<String>, info: &TypeInfo) {
    let r = &info.rust;
    let tp = info.tp();
    emit!(wv, "/// A read-only reference to a `{}` node, in either tree", info.name);
    emit!(wv, "/// representation: what every accessor takes and returns.");
    emit!(wv, "#[derive(Clone, Copy, Debug)]");
    emit!(wv, "pub enum {r}Ref<'a> {{");
    emit!(wv, "    Owned(&'a owned::{r}),");
    emit!(wv, "    Arena(&'a arena::{r}{tp}),");
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "impl<'a> From<&'a owned::{r}> for {r}Ref<'a> {{");
    emit!(wv, "    fn from(node: &'a owned::{r}) -> Self {{");
    emit!(wv, "        {r}Ref::Owned(node)");
    emit!(wv, "    }}");
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "impl<'a> From<&'a arena::{r}{tp}> for {r}Ref<'a> {{");
    emit!(wv, "    fn from(node: &'a arena::{r}{tp}) -> Self {{");
    emit!(wv, "        {r}Ref::Arena(node)");
    emit!(wv, "    }}");
    emit!(wv, "}}");
    emit!(wv, "");
}

fn emit_product_view(wv: &mut Vec<String>, info: &TypeInfo, infos: &HashMap<String, TypeInfo>) {
    let r = &info.rust;
    let fields: Vec<&Field> = info.attributes.iter().chain(info.fields.iter()).collect();
    if fields.is_empty() {
        return;
    }
    emit!(wv, "impl<'a> {r}Ref<'a> {{");
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            emit!(wv, "");
        }
        let fname = field_name(f);
        let (ret, ob, ab) = accessor_bodies(f, infos, "n");
        emit!(wv, "    /// The `{fname}` field.");
        emit!(wv, "    pub fn {}(self) -> {ret} {{", rust_field(fname));
        emit!(wv, "        match self {{");
        emit!(wv, "            {r}Ref::Owned(n) => {ob},");
        emit!(wv, "            {r}Ref::Arena(n) => {ab},");
        emit!(wv, "        }}");
        emit!(wv, "    }}");
    }
    emit!(wv, "}}");
}

fn emit_product_getters(wv: &mut Vec<String>, info: &TypeInfo, infos: &HashMap<String, TypeInfo>) {
    let fields: Vec<&Field> = info.attributes.iter().chain(info.fields.iter()).collect();
    if fields.is_empty() {
        return;
    }
    let tp = info.tp();
    emit!(wv, "impl{tp} {}{tp} {{", info.rust);
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            emit!(wv, "");
        }
        let fname = field_name(f);
        let rfield = rust_field(fname);
        let (ret, _, _) = accessor_bodies(f, infos, "self");
        let expr = format!("self.{rfield}");
        emit!(wv, "    /// The `{fname}` field.");
        emit!(wv, "    pub fn {rfield}(&self) -> {ret} {{");
        emit!(wv, "        {expr}");
        emit!(wv, "    }}");
    }
    emit!(wv, "}}");
}

fn emit_variant_view(
    wv: &mut Vec<String>,
    sum_info: &TypeInfo,
    ctor: &Constructor,
    infos: &HashMap<String, TypeInfo>,
) -> Option<String> {
    let r = &sum_info.rust;
    let name = camel(&ctor.name);
    let vname = format!("{r}{name}View");
    let fields: Vec<&Field> = sum_info
        .attributes
        .iter()
        .chain(ctor.fields.iter())
        .collect();
    if fields.is_empty() {
        return None;
    }
    emit!(wv, "/// `{r}::{name} {{ .. }}`.");
    emit!(wv, "#[derive(Clone, Copy, Debug)]");
    emit!(wv, "pub struct {vname}<'a> {{");
    emit!(wv, "    node: {r}Ref<'a>,");
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "impl<'a> {vname}<'a> {{");
    emit!(wv, "    /// The whole node, for `kind()` / `view()` / attribute getters.");
    emit!(wv, "    pub fn node(self) -> {r}Ref<'a> {{");
    emit!(wv, "        self.node");
    emit!(wv, "    }}");
    for f in fields {
        emit!(wv, "");
        let fname = field_name(f);
        let (ret, ob, ab) = accessor_bodies(f, infos, "p");
        emit!(wv, "    /// The `{fname}` field.");
        emit!(wv, "    pub fn {}(self) -> {ret} {{", rust_field(fname));
        emit!(wv, "        match self.node {{");
        emit!(wv, "            {r}Ref::Owned(owned::{r}::{name}(p)) => {ob},");
        emit!(wv, "            {r}Ref::Arena(arena::{r}::{name}(p)) => {ab},");
        emit!(
            wv,
            "            _ => unreachable!(\"view checked the variant at construction\"),"
        );
        emit!(wv, "        }}");
        emit!(wv, "    }}");
    }
    emit!(wv, "}}");
    Some(vname)
}

fn emit_sum_views(wv: &mut Vec<String>, info: &TypeInfo, infos: &HashMap<String, TypeInfo>) {
    let r = &info.rust;
    let ctors: Vec<(&Constructor, String)> = info
        .constructors
        .iter()
        .map(|c| (c, camel(&c.name)))
        .collect();
    let bare: HashSet<String> = ctors
        .iter()
        .filter(|(c, _)| info.attributes.is_empty() && c.fields.is_empty())
        .map(|(_, name)| name.clone())
        .collect();

    emit!(wv, "#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]");
    emit!(wv, "pub enum {r}Kind {{");
    for (_, name) in &ctors {
        emit!(wv, "    {name},");
    }
    emit!(wv, "}}");
    emit!(wv, "");

    emit_either_ref(wv, info);

    emit!(wv, "impl<'a> {r}Ref<'a> {{");
    emit!(wv, "    /// The node's constructor, without borrowing its payload.");
    emit!(wv, "    pub fn kind(self) -> {r}Kind {{");
    emit!(wv, "        match self {{");
    emit!(wv, "            {r}Ref::Owned(n) => match n {{");
    for (_, name) in &ctors {
        let pat = if bare.contains(name) {
            name.clone()
        } else {
            format!("{name}(_)")
        };
        emit!(wv, "                owned::{r}::{pat} => {r}Kind::{name},");
    }
    emit!(wv, "            }},");
    emit!(wv, "            {r}Ref::Arena(n) => match n {{");
    for (_, name) in &ctors {
        let pat = if bare.contains(name) {
            name.clone()
        } else {
            format!("{name}(_)")
        };
        emit!(wv, "                arena::{r}::{pat} => {r}Kind::{name},");
    }
    emit!(wv, "            }},");
    emit!(wv, "        }}");
    emit!(wv, "    }}");
    for a in &info.attributes {
        let aname = field_name(a);
        let (ret, ob, ab) = accessor_bodies(a, infos, "p");
        emit!(wv, "");
        emit!(wv, "    /// The `{aname}` attribute.");
        emit!(wv, "    pub fn {}(self) -> {ret} {{", rust_field(aname));
        emit!(wv, "        match self {{");
        emit!(wv, "            {r}Ref::Owned(n) => match n {{");
        for (_, name) in &ctors {
            emit!(wv, "                owned::{r}::{name}(p) => {ob},");
        }
        emit!(wv, "            }},");
        emit!(wv, "            {r}Ref::Arena(n) => match n {{");
        for (_, name) in &ctors {
            emit!(wv, "                arena::{r}::{name}(p) => {ab},");
        }
        emit!(wv, "            }},");
        emit!(wv, "        }}");
        emit!(wv, "    }}");
    }
    emit!(wv, "");
    emit!(wv, "    /// The borrowed view of this node, for matching.");
    emit!(wv, "    pub fn view(self) -> {r}View<'a> {{");
    emit!(wv, "        match self {{");
    emit!(wv, "            {r}Ref::Owned(n) => match n {{");
    for (_, name) in &ctors {
        if bare.contains(name) {
            emit!(wv, "                owned::{r}::{name} => {r}View::{name},");
        } else {
            emit!(wv, "                owned::{r}::{name}(_) =>");
            emit!(wv, "                    {r}View::{name}({r}{name}View {{ node: self }}),");
        }
    }
    emit!(wv, "            }},");
    emit!(wv, "            {r}Ref::Arena(n) => match n {{");
    for (_, name) in &ctors {
        if bare.contains(name) {
            emit!(wv, "                arena::{r}::{name} => {r}View::{name},");
        } else {
            emit!(wv, "                arena::{r}::{name}(_) =>");
            emit!(wv, "                    {r}View::{name}({r}{name}View {{ node: self }}),");
        }
    }
    emit!(wv, "            }},");
    emit!(wv, "        }}");
    emit!(wv, "    }}");
    for (_, name) in &ctors {
        if bare.contains(name) {
            continue;
        }
        emit!(wv, "");
        emit!(wv, "    /// The node as `{name}`, or None. Composes with `?`.");
        emit!(wv, "    pub fn as_{}(self) -> Option<{r}{name}View<'a>> {{", uncamel(name));
        emit!(wv, "        match self.view() {{");
        emit!(wv, "            {r}View::{name}(v) => Some(v),");
        emit!(wv, "            _ => None,");
        emit!(wv, "        }}");
        emit!(wv, "    }}");
    }
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "/// A borrowed view of a `{}` node: one arm per constructor.", info.name);
    emit!(wv, "#[derive(Clone, Copy, Debug)]");
    emit!(wv, "pub enum {r}View<'a> {{");
    for (_, name) in &ctors {
        if bare.contains(name) {
            emit!(wv, "    {name},");
        } else {
            emit!(wv, "    {name}({r}{name}View<'a>),");
        }
    }
    emit!(wv, "}}");
    for (c, name) in &ctors {
        if bare.contains(name) {
            continue;
        }
        emit!(wv, "");
        emit_variant_view(wv, info, c, infos);
    }
}

fn emit_list_iter(wv: &mut Vec<String>, name: &str, item: &str) {
    emit!(wv, "/// An iterator over a `{name}`.");
    emit!(wv, "pub struct {name}Iter<'a> {{");
    emit!(wv, "    list: {name}<'a>,");
    emit!(wv, "    next: usize,");
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "impl<'a> Iterator for {name}Iter<'a> {{");
    emit!(wv, "    type Item = {item};");
    emit!(wv, "");
    emit!(wv, "    fn next(&mut self) -> Option<Self::Item> {{");
    emit!(wv, "        let item = self.list.get(self.next)?;");
    emit!(wv, "        self.next += 1;");
    emit!(wv, "        Some(item)");
    emit!(wv, "    }}");
    emit!(wv, "");
    emit!(wv, "    fn size_hint(&self) -> (usize, Option<usize>) {{");
    emit!(wv, "        let remaining = self.list.len() - self.next;");
    emit!(wv, "        (remaining, Some(remaining))");
    emit!(wv, "    }}");
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "impl ExactSizeIterator for {name}Iter<'_> {{}}");
    emit!(wv, "");
    emit!(wv, "impl<'a> IntoIterator for {name}<'a> {{");
    emit!(wv, "    type Item = {item};");
    emit!(wv, "    type IntoIter = {name}Iter<'a>;");
    emit!(wv, "");
    emit!(wv, "    fn into_iter(self) -> Self::IntoIter {{");
    emit!(wv, "        self.iter()");
    emit!(wv, "    }}");
    emit!(wv, "}}");
}

fn emit_list_view(wv: &mut Vec<String>, info: &TypeInfo) {
    let r = &info.rust;
    let arena_item = if info.compound() {
        format!("arena::{r}Ref<'a>")
    } else {
        format!("arena::{r}{}", info.tp())
    };
    emit!(wv, "/// A borrowed list of `{}` nodes, in either tree", info.name);
    emit!(wv, "/// representation.");
    emit!(wv, "#[derive(Clone, Copy, Debug)]");
    emit!(wv, "pub enum {r}List<'a> {{");
    emit!(wv, "    Owned(&'a [owned::{r}]),");
    emit!(wv, "    Arena(&'a [{arena_item}]),");
    emit!(wv, "}}");
    emit!(wv, "");
    emit!(wv, "impl<'a> {r}List<'a> {{");
    emit!(wv, "    /// The number of nodes in the list.");
    emit!(wv, "    pub fn len(self) -> usize {{");
    emit!(wv, "        match self {{");
    emit!(wv, "            {r}List::Owned(s) => s.len(),");
    emit!(wv, "            {r}List::Arena(s) => s.len(),");
    emit!(wv, "        }}");
    emit!(wv, "    }}");
    emit!(wv, "");
    emit!(wv, "    /// Whether the list holds no nodes.");
    emit!(wv, "    pub fn is_empty(self) -> bool {{");
    emit!(wv, "        self.len() == 0");
    emit!(wv, "    }}");
    emit!(wv, "");
    emit!(wv, "    /// The node at `i`, or None when out of bounds.");
    emit!(wv, "    pub fn get(self, i: usize) -> Option<{r}Ref<'a>> {{");
    emit!(wv, "        match self {{");
    emit!(wv, "            {r}List::Owned(s) => s.get(i).map({r}Ref::Owned),");
    if info.compound() {
        emit!(wv, "            {r}List::Arena(s) => s.get(i).copied().map({r}Ref::Arena),");
    } else {
        emit!(wv, "            {r}List::Arena(s) => s.get(i).map({r}Ref::Arena),");
    }
    emit!(wv, "        }}");
    emit!(wv, "    }}");
    emit!(wv, "");
    emit!(wv, "    /// Iterate over the nodes, as `XRef` handles.");
    emit!(wv, "    pub fn iter(self) -> {r}ListIter<'a> {{");
    emit!(wv, "        {r}ListIter {{ list: self, next: 0 }}");
    emit!(wv, "    }}");
    emit!(wv, "}}");
    emit!(wv, "");
    emit_list_iter(wv, &format!("{r}List"), &format!("{r}Ref<'a>"));
}

fn emit_simple_sum_sexpr(ws: &mut Vec<String>, info: &TypeInfo) {
    emit!(ws, "impl Sexpr for {} {{", info.rust);
    emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
    emit!(ws, "        out.push_str(match self {{");
    for c in &info.constructors {
        let cname = camel(&c.name);
        emit!(ws, "            Self::{cname} => \"{cname}\",");
    }
    emit!(ws, "        }});");
    emit!(ws, "    }}");
    emit!(ws, "}}");
}

fn emit_product_fields_sexpr(ws: &mut Vec<String>, fields: &[Field], value: &str, indent: &str) {
    for f in fields {
        let rname = rust_field(field_name(f));
        emit_field_sexpr(ws, f, &format!("{value}.{rname}()"), indent);
    }
}

fn emit_shared_product_sexpr(ws: &mut Vec<String>, info: &TypeInfo) {
    emit!(ws, "impl Sexpr for {} {{", info.rust);
    emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
    emit!(ws, "        out.push_str(\"({}\");", info.rust);
    for f in data_attrs(info).iter().chain(info.fields.iter()) {
        let rname = rust_field(field_name(f));
        emit_field_sexpr(ws, f, &format!("self.{rname}"), "        ");
    }
    emit!(ws, "        out.push(')');");
    emit!(ws, "    }}");
    emit!(ws, "}}");
}

fn emit_product_ref_sexpr(ws: &mut Vec<String>, info: &TypeInfo) {
    emit!(ws, "impl Sexpr for {}Ref<'_> {{", info.rust);
    emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
    emit!(ws, "        out.push_str(\"({}\");", info.rust);
    let mut fields = data_attrs(info);
    fields.extend(info.fields.iter().cloned());
    emit_product_fields_sexpr(ws, &fields, "self", "        ");
    emit!(ws, "        out.push(')');");
    emit!(ws, "    }}");
    emit!(ws, "}}");
}

fn emit_sum_ref_sexpr(ws: &mut Vec<String>, info: &TypeInfo) {
    let r = &info.rust;
    let data = data_attrs(info);
    emit!(ws, "impl Sexpr for {r}Ref<'_> {{");
    emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
    emit!(ws, "        match self.view() {{");
    for c in &info.constructors {
        let name = camel(&c.name);
        if info.attributes.is_empty() && c.fields.is_empty() {
            emit!(ws, "            {r}View::{name} => out.push_str(\"{name}\"),");
            continue;
        }
        let mut own = data.clone();
        own.extend(c.fields.iter().cloned());
        if own.is_empty() {
            emit!(ws, "            {r}View::{name}(_) => out.push_str(\"{name}\"),");
            continue;
        }
        emit!(ws, "            {r}View::{name}(v) => {{");
        let tests: Vec<Option<String>> = own
            .iter()
            .map(|f| default_test_rs(f, &format!("v.{}()", rust_field(field_name(f)))))
            .collect();
        let atom_cond = if tests.iter().all(Option::is_some) {
            Some(tests.into_iter().flatten().collect::<Vec<_>>().join(" && "))
        } else {
            None
        };
        let indent = if let Some(cond) = &atom_cond {
            emit!(ws, "                if {cond} {{");
            emit!(ws, "                    out.push_str(\"{name}\");");
            emit!(ws, "                }} else {{");
            "        "
        } else {
            ""
        };
        emit!(ws, "{indent}            out.push_str(\"({name}\");");
        let field_indent = format!("            {indent}");
        for f in &own {
            let rname = rust_field(field_name(f));
            emit_field_sexpr(ws, f, &format!("v.{rname}()"), &field_indent);
        }
        emit!(ws, "{indent}            out.push(')');");
        if atom_cond.is_some() {
            emit!(ws, "                }}");
        }
        emit!(ws, "            }}");
    }
    emit!(ws, "        }}");
    emit!(ws, "    }}");
    emit!(ws, "}}");
}

fn emit_list_sexpr(ws: &mut Vec<String>, name: &str) {
    emit!(ws, "impl Sexpr for {name}<'_> {{");
    emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
    emit!(ws, "        out.push('[');");
    emit!(ws, "        for (i, item) in self.iter().enumerate() {{");
    emit!(ws, "            if i > 0 {{");
    emit!(ws, "                out.push(' ');");
    emit!(ws, "            }}");
    emit!(ws, "            item.write_sexpr(out);");
    emit!(ws, "        }}");
    emit!(ws, "        out.push(']');");
    emit!(ws, "    }}");
    emit!(ws, "}}");
}

fn emit_delegating_sexpr(ws: &mut Vec<String>, info: &TypeInfo) {
    let r = &info.rust;
    emit!(ws, "impl Sexpr for owned::{r} {{");
    emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
    emit!(ws, "        {r}Ref::Owned(self).write_sexpr(out);");
    emit!(ws, "    }}");
    emit!(ws, "}}");
    if info.arena {
        emit!(ws, "");
        emit!(ws, "impl<'a> Sexpr for &'a arena::{r}<'a> {{");
        emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
        emit!(ws, "        {r}Ref::Arena(self).write_sexpr(out);");
        emit!(ws, "    }}");
        emit!(ws, "}}");
    } else {
        emit!(ws, "");
        emit!(ws, "impl Sexpr for arena::{r} {{");
        emit!(ws, "    fn write_sexpr(&self, out: &mut String) {{");
        emit!(ws, "        {r}Ref::Arena(self).write_sexpr(out);");
        emit!(ws, "    }}");
        emit!(ws, "}}");
    }
}

/// Validates `mod_node` for Rust code generation and computes [`RustLayout`] metadata.
pub fn analyze(mod_node: &Module, input_name: &str) -> Result<RustLayout, CodegenError> {
    let mut builtins: Vec<&str> = asdl::BUILTIN_TYPES.to_vec();
    for &(k, _) in BUILTIN_RUST {
        if !builtins.contains(&k) {
            builtins.push(k);
        }
    }
    if asdl::check_with_builtins(mod_node, &builtins).is_err() {
        return Err(CodegenError(format!("{input_name}: ASDL check failed")));
    }

    let order: Vec<String> = mod_node.dfns.iter().map(|d| d.name.clone()).collect();
    let mut types: HashMap<String, TypeInfo> = mod_node
        .dfns
        .iter()
        .map(|dfn| (dfn.name.clone(), TypeInfo::from_dfn(dfn)))
        .collect();

    validate(mod_node)?;
    compute_value_semantics(&order, &mut types);
    validate_view_names(mod_node, &order, &types)?;

    Ok(RustLayout { order, types })
}

pub(crate) fn generate(mod_node: &Module, input_name: &str) -> Result<GeneratedRust, CodegenError> {
    let infos = analyze(mod_node, input_name)?.types;

    let mut shared = Vec::new();
    let mut arena = Vec::new();
    let mut owned = Vec::new();
    let mut views = Vec::new();
    let mut sexpr = Vec::new();

    let header =
        format!("// File automatically generated by dbt-asdl from {input_name}. Do not edit.");

    let shared_names: Vec<&str> = mod_node
        .dfns
        .iter()
        .filter_map(|d| {
            let info = &infos[&d.name];
            (info.kind == InfoKind::SimpleSum || info.shared).then_some(info.rust.as_str())
        })
        .collect();
    let shared_joined = shared_names.join(", ");

    shared.push(header.clone());
    emit!(shared, "");
    arena.push(header.clone());
    emit!(arena, "");
    emit!(arena, "#[allow(unused_imports)]");
    emit!(arena, "use bumpalo::collections::Vec;");
    emit!(arena, "");
    emit!(arena, "pub use crate::shared::{{{shared_joined}}};");
    emit!(arena, "");

    owned.push(header.clone());
    emit!(owned, "");
    emit!(owned, "pub use crate::shared::{{{shared_joined}}};");
    emit!(owned, "");

    views.push(header.clone());
    emit!(views, "");
    emit!(views, "use crate::shared::*;");
    emit!(views, "use crate::{{arena, owned}};");
    emit!(views, "");

    sexpr.push(header);
    emit!(sexpr, "");
    emit!(sexpr, "use dbt_asdl::Sexpr;");
    emit!(sexpr, "use crate::shared::*;");
    emit!(sexpr, "use crate::gen_views::*;");
    emit!(sexpr, "use crate::{{arena, owned}};");
    emit!(sexpr, "");

    let seq_types = seq_list_types(mod_node, &infos);
    let mut list_infos = Vec::new();
    for dfn in &mod_node.dfns {
        let info = &infos[&dfn.name];
        if info.kind == InfoKind::Product && info.shared {
            emit_shared_product(&mut shared, info, &infos)?;
            if !info.attributes.is_empty() {
                emit_attr_setters(&mut shared, info, &infos, Backend::Arena)?;
            }
            emit_product_getters(&mut views, info, &infos);
            emit_shared_product_sexpr(&mut sexpr, info);
        } else if info.kind == InfoKind::Product {
            emit_arena_ref_alias(&mut arena, info);
            emit_product(&mut arena, info, &infos, Backend::Arena)?;
            emit_owned_ref_alias(&mut owned, info);
            emit_product(&mut owned, info, &infos, Backend::Owned)?;
            if !info.attributes.is_empty() {
                emit_attr_setters(&mut arena, info, &infos, Backend::Arena)?;
                emit_attr_setters(&mut owned, info, &infos, Backend::Owned)?;
            }
            emit_to_owned(&mut arena, info, &infos);
            emit_either_ref(&mut views, info);
            emit_product_view(&mut views, info, &infos);
            if seq_types.contains(&dfn.name) {
                emit_list_view(&mut views, info);
                list_infos.push(info);
            }
            emit_product_ref_sexpr(&mut sexpr, info);
            emit_delegating_sexpr(&mut sexpr, info);
        } else if info.kind == InfoKind::SimpleSum {
            emit_simple_sum(&mut shared, info);
            emit_simple_sum_sexpr(&mut sexpr, info);
        } else {
            emit_arena_ref_alias(&mut arena, info);
            emit_compound_sum(&mut arena, info, &infos, Backend::Arena)?;
            emit_owned_ref_alias(&mut owned, info);
            emit_compound_sum(&mut owned, info, &infos, Backend::Owned)?;
            if !info.attributes.is_empty() {
                emit_attr_setters(&mut arena, info, &infos, Backend::Arena)?;
                emit_attr_setters(&mut owned, info, &infos, Backend::Owned)?;
            }
            emit_to_owned(&mut arena, info, &infos);
            emit_sum_views(&mut views, info, &infos);
            if seq_types.contains(&dfn.name) {
                emit_list_view(&mut views, info);
                list_infos.push(info);
            }
            emit_sum_ref_sexpr(&mut sexpr, info);
            emit_delegating_sexpr(&mut sexpr, info);
        }
        emit!(shared, "");
        emit!(arena, "");
        emit!(owned, "");
        emit!(views, "");
        emit!(sexpr, "");
    }

    for info in list_infos {
        emit_list_sexpr(&mut sexpr, &format!("{}List", info.rust));
    }

    Ok(GeneratedRust {
        shared: format!("{}\n", shared.join("\n")),
        arena: format!("{}\n", arena.join("\n")),
        owned: format!("{}\n", owned.join("\n")),
        views: format!("{}\n", views.join("\n")),
        sexpr: format!("{}\n", sexpr.join("\n")),
    })
}

/// Generates the five Rust AST source files from an ASDL specification file.
///
/// The generator reads the ASDL specification at `src` and writes five files
/// into the parent directory of `dst`:
///
/// - `<stem>.rs`: shared types (fieldless enums and plain copyable structs).
/// - `<stem>_arena.rs`: the arena-allocated tree, which uses a `bumpalo` arena lifetime.
/// - `<stem>_owned.rs`: the self-owned tree, which uses `Box` links and standard `Vec` containers.
/// - `<stem>_views.rs`: the read-only view API over both tree representations.
/// - `<stem>_sexpr.rs`: the [`Sexpr`](crate::Sexpr) implementations for the generated AST types.
///
/// This function returns the paths of the five generated files.
///
/// # Errors
///
/// If the generator cannot read `src` or write an output file, this function
/// returns an I/O error. If the ASDL specification is not valid, this function
/// returns a syntax or code-generation error.
///
/// # Examples
///
/// ```
/// use std::fs;
///
/// let dir = std::env::temp_dir().join("dbt_asdl_doctest");
/// fs::create_dir_all(&dir)?;
///
/// let spec = dir.join("expr.asdl");
/// fs::write(&spec, "module Expr { expr = Lit(int value) | Add(expr left, expr right) }")?;
///
/// let files = dbt_asdl::codegen::rust::generate_trees(&spec, dir.join("gen.rs"))?;
/// assert_eq!(files.len(), 5);
/// assert!(dir.join("gen_arena.rs").is_file());
/// assert!(dir.join("gen_owned.rs").is_file());
///
/// fs::remove_dir_all(&dir)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn generate_trees(
    src: impl AsRef<Path>,
    dst: impl AsRef<Path>,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let src = src.as_ref();
    let dst = dst.as_ref();
    let input_name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("input.asdl");
    let mod_node = asdl::parse(src)?;
    let generated = generate(&mod_node, input_name)?;

    let stem = dst.file_stem().and_then(|s| s.to_str()).unwrap_or("gen");
    let ext = dst
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    let mut written = Vec::with_capacity(5);
    fs::write(dst, &generated.shared)?;
    written.push(dst.to_path_buf());

    for (suffix, content) in [
        ("_arena", &generated.arena),
        ("_owned", &generated.owned),
        ("_views", &generated.views),
        ("_sexpr", &generated.sexpr),
    ] {
        let sibling = dst.with_file_name(format!("{stem}{suffix}{ext}"));
        fs::write(&sibling, content)?;
        written.push(sibling);
    }

    Ok(written)
}
