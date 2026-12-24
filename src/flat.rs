use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::asdl::{self, BUILTIN_TYPES, Constructor, Field, Module, Type, TypeKind};
use crate::rust::{CodegenError, camel, uncamel};

pub(crate) fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeneratedFlat {
    pub(crate) flat: String,
    pub(crate) convert: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlatInfoKind {
    Product,
    SimpleSum,
    CompoundSum,
}

#[derive(Debug, Clone)]
pub(crate) struct FlatTypeInfo {
    pub(crate) name: String,
    pub(crate) rust: String,
    pub(crate) stable: bool,
    pub(crate) attributes: Vec<Field>,
    pub(crate) kind: FlatInfoKind,
    pub(crate) fields: Vec<Field>,
    pub(crate) constructors: Vec<Constructor>,
    pub(crate) type_index: Option<usize>,
    pub(crate) node_section: Option<usize>,
    pub(crate) seq_section: Option<usize>,
    pub(crate) ctor_off: Option<usize>,
    pub(crate) shared: bool,
}

impl FlatTypeInfo {
    fn from_dfn(dfn: &Type) -> Self {
        let name = dfn.name.clone();
        let rust = camel(&dfn.name);
        let stable = dfn.annotations.iter().any(|a| a == "stable");
        let attributes = dfn.value.attributes().to_vec();
        match &dfn.value {
            TypeKind::Product(prod) => Self {
                name,
                rust,
                stable,
                attributes,
                kind: FlatInfoKind::Product,
                fields: prod.fields.clone(),
                constructors: Vec::new(),
                type_index: None,
                node_section: None,
                seq_section: None,
                ctor_off: None,
                shared: false,
            },
            TypeKind::Sum(sum) => {
                let fieldless = sum.types.iter().all(|c| c.fields.is_empty());
                let kind = if fieldless {
                    FlatInfoKind::SimpleSum
                } else {
                    FlatInfoKind::CompoundSum
                };
                Self {
                    name,
                    rust,
                    stable,
                    attributes,
                    kind,
                    fields: Vec::new(),
                    constructors: sum.types.clone(),
                    type_index: None,
                    node_section: None,
                    seq_section: None,
                    ctor_off: None,
                    shared: false,
                }
            }
        }
    }

    pub(crate) fn ctor_has_record(&self, ctor: &Constructor) -> bool {
        !ctor.fields.is_empty() || !self.attributes.is_empty()
    }

    pub(crate) fn record_fields(&self, ctor: Option<&Constructor>) -> Vec<Field> {
        let mut out = self.attributes.clone();
        match ctor {
            Some(c) => out.extend(c.fields.iter().cloned()),
            None => out.extend(self.fields.iter().cloned()),
        }
        out
    }
}

fn all_fields(info: &FlatTypeInfo) -> Vec<Field> {
    let mut fields = Vec::new();
    fields.extend(info.attributes.iter().cloned());
    fields.extend(info.fields.iter().cloned());
    for c in &info.constructors {
        fields.extend(c.fields.iter().cloned());
    }
    fields
}

fn compute_shared(order: &[String], infos: &mut HashMap<String, FlatTypeInfo>) {
    fn is_plain(
        name: &str,
        infos: &HashMap<String, FlatTypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let Some(info) = infos.get(name) else {
            return false;
        };
        if info.kind != FlatInfoKind::Product || visiting.contains(name) {
            return false;
        }
        visiting.insert(name.to_string());
        let ok = all_fields(info).iter().all(|f| {
            let t = f.ty.as_str();
            if BUILTIN_TYPES.contains(&t) {
                return true;
            }
            if infos
                .get(t)
                .is_some_and(|ti| ti.kind == FlatInfoKind::SimpleSum)
            {
                return true;
            }
            is_plain(t, infos, visiting)
        });
        visiting.remove(name);
        ok
    }

    fn is_shared(
        name: &str,
        infos: &HashMap<String, FlatTypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let Some(info) = infos.get(name) else {
            return false;
        };
        if info.kind != FlatInfoKind::Product || visiting.contains(name) {
            return false;
        }
        visiting.insert(name.to_string());
        let ok = all_fields(info).iter().all(|f| {
            if f.seq || f.ty == "string" {
                return false;
            }
            let Some(t) = infos.get(&f.ty) else {
                return true;
            };
            if t.kind == FlatInfoKind::SimpleSum {
                return true;
            }
            is_shared(&f.ty, infos, visiting)
        });
        visiting.remove(name);
        ok
    }

    let mut shared_map = HashMap::new();
    for name in order {
        if infos[name].kind == FlatInfoKind::Product {
            let mut v1 = HashSet::new();
            let mut v2 = HashSet::new();
            let s = is_plain(name, infos, &mut v1) && is_shared(name, infos, &mut v2);
            shared_map.insert(name.clone(), s);
        }
    }
    for (name, s) in shared_map {
        if let Some(info) = infos.get_mut(&name) {
            info.shared = s;
        }
    }
}

pub(crate) struct FlatLayout {
    pub(crate) types: Vec<String>,
    pub(crate) type_index: HashMap<String, usize>,
    pub(crate) sections: Vec<(String, String)>,
    pub(crate) payload_section: HashMap<(String, usize), usize>,
    pub(crate) seq_pools: Vec<(String, String, usize)>,
    pub(crate) seq_pool_section: HashMap<String, usize>,
    pub(crate) infos: HashMap<String, FlatTypeInfo>,
}

impl FlatLayout {
    fn build(mod_node: &Module, mut infos: HashMap<String, FlatTypeInfo>) -> Self {
        let mut types: Vec<String> = BUILTIN_TYPES.iter().map(|&s| s.to_string()).collect();
        types.extend(mod_node.dfns.iter().map(|d| d.name.clone()));

        let type_index: HashMap<String, usize> = types
            .iter()
            .enumerate()
            .map(|(i, t)| (t.clone(), i))
            .collect();

        for (i, name) in types.iter().enumerate() {
            if let Some(info) = infos.get_mut(name) {
                info.type_index = Some(i);
            }
        }

        let mut seq_used = Vec::new();
        for d in &mod_node.dfns {
            for f in all_fields(&infos[&d.name]) {
                if f.seq && !seq_used.contains(&f.ty) {
                    seq_used.push(f.ty.clone());
                }
            }
        }

        let mut sections = vec![("strings".to_string(), "u8".to_string())];
        let mut payload_section = HashMap::new();
        let mut seq_pools = Vec::new();

        for d in &mod_node.dfns {
            let (kind, name, rust, constructors, has_records): (
                FlatInfoKind,
                String,
                String,
                Vec<Constructor>,
                Vec<bool>,
            ) = {
                let info = &infos[&d.name];
                let has_records = info
                    .constructors
                    .iter()
                    .map(|c| info.ctor_has_record(c))
                    .collect();
                (
                    info.kind,
                    info.name.clone(),
                    info.rust.clone(),
                    info.constructors.clone(),
                    has_records,
                )
            };

            if kind == FlatInfoKind::Product {
                let sec_idx = sections.len();
                if let Some(info) = infos.get_mut(&d.name) {
                    info.node_section = Some(sec_idx);
                }
                sections.push((format!("{name}_nodes"), rust));
            }

            if kind == FlatInfoKind::CompoundSum {
                for (tag, c) in constructors.iter().enumerate() {
                    if has_records[tag] {
                        payload_section.insert((name.clone(), tag), sections.len());
                        sections.push((
                            format!("{name}_{}", uncamel(&c.name)),
                            format!("{name}::{}", camel(&c.name)),
                        ));
                    }
                }
            }
        }

        for t in &types {
            if !seq_used.contains(t) {
                continue;
            }
            let elem = match t.as_str() {
                "bool" | "byte" => "u8".to_string(),
                "int" => "i32".to_string(),
                "long" => "i64".to_string(),
                "identifier" | "string" => "FlatStr".to_string(),
                _ if infos[t].kind == FlatInfoKind::SimpleSum => "u8".to_string(),
                _ => format!("{}Ref", infos[t].rust),
            };
            let idx = sections.len();
            sections.push((format!("{t}_seq"), elem.clone()));
            seq_pools.push((t.clone(), elem, idx));
            if let Some(info) = infos.get_mut(t) {
                info.seq_section = Some(idx);
            }
        }

        let seq_pool_section: HashMap<String, usize> = seq_pools
            .iter()
            .map(|(t, _, idx)| (t.clone(), *idx))
            .collect();

        let mut ctor_count = 0usize;
        for d in &mod_node.dfns {
            let info = infos.get_mut(&d.name).unwrap();
            if !matches!(info.kind, FlatInfoKind::SimpleSum | FlatInfoKind::CompoundSum) {
                continue;
            }
            info.ctor_off = Some(ctor_count);
            ctor_count += info.constructors.len();
        }

        Self {
            types,
            type_index,
            sections,
            payload_section,
            seq_pools,
            seq_pool_section,
            infos,
        }
    }
}

fn validate(mod_node: &Module, infos: &HashMap<String, FlatTypeInfo>) -> Result<(), CodegenError> {
    for dfn in &mod_node.dfns {
        let mut fields: Vec<&Field> = dfn.value.attributes().iter().collect();
        match &dfn.value {
            TypeKind::Product(prod) => {
                fields.extend(prod.fields.iter());
            }
            TypeKind::Sum(sum) => {
                if !sum.attributes.is_empty() && sum.types.iter().all(|c| c.fields.is_empty()) {
                    return Err(CodegenError(format!(
                        "{}: attributes on a field-less sum make no sense",
                        dfn.name
                    )));
                }
                for c in &sum.types {
                    fields.extend(c.fields.iter());
                }
            }
        }
        for f in fields {
            let Some(fname) = f.name.as_deref() else {
                return Err(CodegenError(format!(
                    "{}: fields must be named (got positional '{}')",
                    dfn.name, f.ty
                )));
            };
            if f.quantifiers.len() > 1 {
                return Err(CodegenError(format!(
                    "{}.{fname}: at most one quantifier (? or *) is supported",
                    dfn.name
                )));
            }
            if !BUILTIN_TYPES.contains(&f.ty.as_str()) && !infos.contains_key(&f.ty) {
                return Err(CodegenError(format!(
                    "unsupported field type '{}' (field '{fname}')",
                    f.ty
                )));
            }
        }
    }

    for dfn in &mod_node.dfns {
        let info = &infos[&dfn.name];
        match info.kind {
            FlatInfoKind::CompoundSum if info.constructors.len() > 0x100 => {
                return Err(CodegenError(format!(
                    "{}: too many constructors for an 8-bit packed tag",
                    info.name
                )));
            }
            FlatInfoKind::SimpleSum if info.constructors.len() > 0xFF => {
                return Err(CodegenError(format!(
                    "{}: a simple sum with > 255 constructors does not fit the u8 encoding",
                    info.name
                )));
            }
            _ => {}
        }
    }

    Ok(())
}

pub(crate) fn analyze_flat(
    mod_node: &Module,
    input_name: &str,
) -> Result<FlatLayout, CodegenError> {
    if asdl::check_with_builtins(mod_node, BUILTIN_TYPES).is_err() {
        return Err(CodegenError(format!("{input_name}: ASDL check failed")));
    }

    let order: Vec<String> = mod_node.dfns.iter().map(|d| d.name.clone()).collect();
    let mut infos: HashMap<String, FlatTypeInfo> = mod_node
        .dfns
        .iter()
        .map(|dfn| (dfn.name.clone(), FlatTypeInfo::from_dfn(dfn)))
        .collect();

    validate(mod_node, &infos)?;
    compute_shared(&order, &mut infos);
    Ok(FlatLayout::build(mod_node, infos))
}

pub(crate) fn generate_flat_from_module(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
) -> Result<GeneratedFlat, CodegenError> {
    let layout = analyze_flat(mod_node, input_name)?;
    crate::emission::render_rust_flat(mod_node, input_name, schema_hash, &layout)
}

/// Generates the flat `#[repr(C)]` Rust AST and arena-to-flat converter files from an ASDL file.
///
/// The generator reads the ASDL specification at `src` and writes two files
/// into the parent directory of `dst`:
///
/// - `dst` (for example, `gen_flat.rs`): `#[repr(C)]` record structs, typed node
///   reference newtypes, constructor tag enums, `TreeBuilder`, `@stable` typed
///   projections, layout freeze dump, and schema descriptor tables.
/// - `gen_convert.rs`: functions that convert an arena or owned AST (through the
///   read-only view API) into the flat boundary representation.
///
/// This function returns the paths of the two generated files.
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
/// let dir = std::env::temp_dir().join("dbt_asdl_flat_doctest");
/// fs::create_dir_all(&dir)?;
///
/// let spec = dir.join("sql.asdl");
/// fs::write(
///     &spec,
///     "module Sql { expr = Lit(int value) | Add(expr left, expr right)\n file = (expr* exprs) }",
/// )?;
///
/// let files = dbt_asdl::codegen::rust::generate_flat(&spec, dir.join("gen_flat.rs"))?;
/// assert_eq!(files.len(), 2);
/// assert!(dir.join("gen_flat.rs").is_file());
/// assert!(dir.join("gen_convert.rs").is_file());
///
/// fs::remove_dir_all(&dir)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn generate_flat(
    src: impl AsRef<Path>,
    dst: impl AsRef<Path>,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let src = src.as_ref();
    let dst = dst.as_ref();
    let input_name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("input.asdl");
    let raw_bytes = fs::read(src)?;
    let schema_hash = fnv1a64(&raw_bytes);
    let source = std::str::from_utf8(&raw_bytes)?;
    let mod_node = asdl::parse_str(source)?;
    let generated = generate_flat_from_module(&mod_node, input_name, schema_hash)?;

    let convert_path = dst.with_file_name("gen_convert.rs");
    fs::write(dst, &generated.flat)?;
    fs::write(&convert_path, &generated.convert)?;

    Ok(vec![dst.to_path_buf(), convert_path])
}

pub(crate) fn generate_cpp_flat_from_module(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
) -> Result<String, CodegenError> {
    let layout = analyze_flat(mod_node, input_name)?;
    crate::emission::render_cpp_flat(mod_node, input_name, schema_hash, &layout)
}

/// Generates the C++17 flat AST header from an ASDL file.
///
/// The generator reads the ASDL specification at `src` and writes the C++17
/// header to `dst`. The header defines node reference structs, enum tags,
/// record structs, and typed view projections for all types in the
/// specification.
///
/// # Errors
///
/// If the generator cannot read `src` or write `dst`, this function returns an
/// I/O error. If the ASDL specification is not valid, this function returns a
/// syntax or code-generation error.
///
/// # Examples
///
/// ```
/// use std::fs;
///
/// let dir = std::env::temp_dir().join("dbt_asdl_cpp_flat_doctest");
/// fs::create_dir_all(&dir)?;
///
/// let spec = dir.join("sql.asdl");
/// fs::write(
///     &spec,
///     "module Sql { expr = Lit(int value) | Add(expr left, expr right)\n file = (expr* exprs) }",
/// )?;
///
/// let files = dbt_asdl::codegen::cpp::generate_flat(&spec, dir.join("gen_flat.hpp"))?;
/// assert_eq!(files, vec![dir.join("gen_flat.hpp")]);
/// assert!(dir.join("gen_flat.hpp").is_file());
///
/// fs::remove_dir_all(&dir)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn generate_cpp_flat(
    src: impl AsRef<Path>,
    dst: impl AsRef<Path>,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let src = src.as_ref();
    let dst = dst.as_ref();
    let input_name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("input.asdl");
    let raw_bytes = fs::read(src)?;
    let schema_hash = fnv1a64(&raw_bytes);
    let source = std::str::from_utf8(&raw_bytes)?;
    let mod_node = asdl::parse_str(source)?;
    let generated = generate_cpp_flat_from_module(&mod_node, input_name, schema_hash)?;

    if let Some(parent) = dst.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, &generated)?;

    Ok(vec![dst.to_path_buf()])
}
