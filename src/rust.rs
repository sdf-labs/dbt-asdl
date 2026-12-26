use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::asdl::{self, Constructor, Field, Module, Type, TypeKind};

const BUILTIN_RUST: &[(&str, &str)] = &[
    ("identifier", "dbt_asdl::ArenaStr<'a>"),
    ("string", "dbt_asdl::ArenaStr<'a>"),
    ("byte", "u8"),
    ("int", "i32"),
    ("long", "i64"),
    ("bool", "bool"),
];

const OWNED_STRING: &str = "Box<str>";

const SCALAR_BUILTINS: &[&str] = &["byte", "int", "long", "bool"];

pub(crate) fn is_string_builtin(ty: &str) -> bool {
    ty == "string" || ty == "identifier"
}

fn opt_builtin_rust(ty: &str) -> Option<&'static str> {
    match ty {
        "bool" => Some("dbt_asdl::OptBool"),
        "byte" => Some("dbt_asdl::OptByte"),
        "int" => Some("dbt_asdl::OptInt"),
        "long" => Some("dbt_asdl::OptLong"),
        "string" | "identifier" => Some("dbt_asdl::OptStr<'a>"),
        _ => None,
    }
}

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
pub(crate) enum Backend {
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
    /// `true` when this product derives `Copy` and `Clone` in the arena representation.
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

/// Returns the Rust arena type name for a built-in ASDL primitive (for example
/// `"dbt_asdl::ArenaStr<'a>"` for `"string"`), or `None` if `ty` is not a Rust-supported built-in.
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
            if f.opt || builtin_rust(&f.ty).is_some() {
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
            if f.seq || is_string_builtin(&f.ty) {
                return false;
            }
            let Some(t) = infos.get(&f.ty) else {
                return true;
            };
            if t.kind == InfoKind::SimpleSum {
                return true;
            }
            if f.opt {
                return false;
            }
            is_shared(&f.ty, infos, visiting)
        });
        visiting.remove(name);
        res
    }

    fn needs_arena(name: &str, infos: &HashMap<String, TypeInfo>) -> bool {
        let info = &infos[name];
        if info.kind == InfoKind::SimpleSum {
            return false;
        }
        if info.kind == InfoKind::CompoundSum {
            return true;
        }
        for f in all_fields(info) {
            if f.seq || is_string_builtin(&f.ty) {
                return true;
            }
            // The recursion enters only plain products. A plain product cannot be part of a
            // cycle, so the recursion ends.
            if let Some(t) = infos.get(&f.ty)
                && t.kind != InfoKind::SimpleSum
                && (f.opt || t.compound() || needs_arena(&f.ty, infos))
            {
                return true;
            }
        }
        false
    }

    for name in order {
        if infos[name].kind == InfoKind::Product {
            let plain = is_plain(name, infos, &mut HashSet::new());
            let copyable = plain && is_copyable(name, infos, &mut HashSet::new());
            let shared = plain && is_shared(name, infos, &mut HashSet::new());
            let info = infos.get_mut(name).unwrap();
            info.plain = plain;
            info.copyable = copyable;
            info.shared = shared;
        }
    }
    for name in order {
        let arena = needs_arena(name, infos);
        infos.get_mut(name).unwrap().arena = arena;
    }
}

pub(crate) fn rust_type(
    field: &Field,
    infos: &HashMap<String, TypeInfo>,
    qual: &str,
    backend: Backend,
) -> Result<String, CodegenError> {
    match infos.get(&field.ty) {
        None => {
            let Some(arena_base) = builtin_rust(&field.ty) else {
                return Err(CodegenError(format!(
                    "unsupported field type '{}' (field '{}')",
                    field.ty,
                    field_name(field)
                )));
            };
            let owned_base = if is_string_builtin(&field.ty) {
                OWNED_STRING
            } else {
                arena_base
            };
            if field.seq {
                return Ok(match backend {
                    Backend::Arena => format!("dbt_asdl::ArenaList<'a, {arena_base}>"),
                    Backend::Owned => format!("Vec<{owned_base}>"),
                });
            }
            if field.opt {
                return Ok(match backend {
                    Backend::Arena => opt_builtin_rust(&field.ty).unwrap().to_string(),
                    Backend::Owned => format!("Option<{owned_base}>"),
                });
            }
            Ok(match backend {
                Backend::Arena => arena_base.to_string(),
                Backend::Owned => owned_base.to_string(),
            })
        }
        Some(info) => {
            let base = format!("{qual}{}", info.rust);
            if field.seq {
                return Ok(match backend {
                    Backend::Arena => {
                        let elem = if info.compound() {
                            format!("{base}Ref<'a>")
                        } else {
                            format!("{base}{}", info.tp())
                        };
                        format!("dbt_asdl::ArenaList<'a, {elem}>")
                    }
                    Backend::Owned => format!("Vec<{base}>"),
                });
            }
            if field.opt {
                return Ok(match backend {
                    Backend::Arena => {
                        if info.kind == InfoKind::SimpleSum {
                            format!("dbt_asdl::OptEnum<{base}>")
                        } else if info.shared {
                            format!("Option<&'a {base}>")
                        } else {
                            format!("Option<{base}Ref<'a>>")
                        }
                    }
                    Backend::Owned => {
                        if info.compound() {
                            format!("Option<Box<{base}>>")
                        } else {
                            format!("Option<{base}>")
                        }
                    }
                });
            }
            Ok(match backend {
                Backend::Arena => {
                    if info.compound() {
                        format!("{base}Ref<'a>")
                    } else {
                        format!("{base}{}", info.tp())
                    }
                }
                Backend::Owned => {
                    if info.compound() {
                        format!("Box<{base}>")
                    } else {
                        base
                    }
                }
            })
        }
    }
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
                if prod.fields.is_empty() && prod.attributes.is_empty() {
                    return Err(CodegenError(format!(
                        "{}: product must have at least one field or attribute",
                        dfn.name
                    )));
                }
                validate_fields(&dfn.name, &prod.fields)?;
            }
            TypeKind::Sum(sum) => {
                let fieldless = sum.types.iter().all(|c| c.fields.is_empty());
                if !sum.attributes.is_empty() && fieldless {
                    return Err(CodegenError(format!(
                        "{}: attributes on a field-less sum make no sense",
                        dfn.name
                    )));
                }
                if fieldless {
                    if sum.types.len() > 255 {
                        return Err(CodegenError(format!(
                            "{}: simple sum has {} constructors (maximum is 255)",
                            dfn.name,
                            sum.types.len()
                        )));
                    }
                } else {
                    if sum.types.len() > u16::MAX as usize {
                        return Err(CodegenError(format!(
                            "{}: compound sum has {} constructors (maximum is {})",
                            dfn.name,
                            sum.types.len(),
                            u16::MAX
                        )));
                    }
                    let mut reserved: HashSet<String> = HashSet::new();
                    reserved.insert("to_owned".to_string());
                    for a in &sum.attributes {
                        let aname = field_name(a);
                        reserved.insert(format!("with_{aname}"));
                        reserved.insert(format!("set_{aname}"));
                    }
                    let mut seen_ctors: HashSet<String> = HashSet::new();
                    for c in &sum.types {
                        let ctor_snake = uncamel(&camel(&c.name));
                        if reserved.contains(&ctor_snake) {
                            return Err(CodegenError(format!(
                                "{}.{}: constructor method '{}' collides with a generated method",
                                dfn.name, c.name, ctor_snake
                            )));
                        }
                        if !seen_ctors.insert(ctor_snake.clone()) {
                            return Err(CodegenError(format!(
                                "{}.{}: constructor method '{}' collides with another constructor",
                                dfn.name, c.name, ctor_snake
                            )));
                        }
                    }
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

pub(crate) fn seq_list_types(
    mod_node: &Module,
    infos: &HashMap<String, TypeInfo>,
) -> HashSet<String> {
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
            if info.shared {
                let attr_setters: HashSet<String> = info
                    .attributes
                    .iter()
                    .flat_map(|a| {
                        let aname = field_name(a);
                        [format!("with_{aname}"), format!("set_{aname}")]
                    })
                    .collect();
                for f in info.fields.iter().chain(&info.attributes) {
                    let fname = field_name(f);
                    if fname == "new" || fname == "alloc" || attr_setters.contains(fname) {
                        return Err(CodegenError(format!(
                            "{}.{}: field name collides with a generated method",
                            info.name, fname
                        )));
                    }
                }
            }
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

/// Validates `mod_node` for Rust code generation and computes [`RustLayout`] metadata.
pub fn analyze(mod_node: &Module, input_name: &str) -> Result<RustLayout, CodegenError> {
    if asdl::check_with_builtins(mod_node, asdl::BUILTIN_TYPES).is_err() {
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
    let layout = analyze(mod_node, input_name)?;
    crate::emission::render_rust_trees(mod_node, input_name, &layout)
}

/// Generates the five Rust AST source files from an ASDL specification file.
///
/// The generator reads the ASDL specification at `src` and writes five files
/// into the parent directory of `dst`:
///
/// - `<stem>.rs`: shared types (fieldless enums and plain copyable structs).
/// - `<stem>_arena.rs`: the `#[repr(C)]` arena-allocated tree backed by [`Arena`](crate::Arena).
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
