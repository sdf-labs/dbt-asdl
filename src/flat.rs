use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::asdl::{self, BUILTIN_TYPES, Constructor, Field, Module, Type, TypeKind};
use crate::rust::{CodegenError, camel};

/// C99/C11 and C++17 header source for the `dbt-asdl` C ABI v3 runtime.
pub const ASDL_H: &str = include_str!("../include/dbt_asdl/asdl.h");

/// Writes `<include_dir>/dbt_asdl/asdl.h` and returns the file path.
///
/// Pass `include_dir` to the C or C++ compiler include path so that callers
/// can use `#include <dbt_asdl/asdl.h>`.
///
/// # Errors
///
/// If the function cannot create the directory or write the header file,
/// it returns an I/O error.
///
/// # Examples
///
/// ```
/// let include_dir = std::env::temp_dir().join(format!(
///     "dbt_asdl_c_doc_{}",
///     std::process::id()
/// ));
/// let header = dbt_asdl::codegen::c::write_runtime_header(&include_dir)?;
/// assert_eq!(header, include_dir.join("dbt_asdl/asdl.h"));
/// assert_eq!(std::fs::read_to_string(&header)?, dbt_asdl::codegen::c::ASDL_H);
/// std::fs::remove_dir_all(&include_dir)?;
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn write_c_runtime_header(include_dir: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let sub_dir = include_dir.as_ref().join("dbt_asdl");
    fs::create_dir_all(&sub_dir)?;
    let header_path = sub_dir.join("asdl.h");
    fs::write(&header_path, ASDL_H)?;
    Ok(header_path)
}

/// The C++17 header source for the host-side `Tree` wrapper of `FlatTree`.
pub const FLAT_RUNTIME_HPP: &str = include_str!("../include/dbt_asdl/flat_runtime.hpp");

/// Writes `<include_dir>/dbt_asdl/asdl.h` and `<include_dir>/dbt_asdl/flat_runtime.hpp`,
/// and returns the path to `flat_runtime.hpp`.
///
/// Pass `include_dir` to the C++ compiler include path so that C++ sources
/// can use `#include <dbt_asdl/flat_runtime.hpp>`.
///
/// # Errors
///
/// If the function cannot create the directory or write either header file,
/// it returns an I/O error.
///
/// # Examples
///
/// ```
/// let include_dir = std::env::temp_dir().join(format!(
///     "dbt_asdl_cpp_doc_{}",
///     std::process::id()
/// ));
/// let header = dbt_asdl::codegen::cpp::write_runtime_header(&include_dir)?;
/// assert_eq!(header, include_dir.join("dbt_asdl/flat_runtime.hpp"));
/// assert_eq!(std::fs::read_to_string(&header)?, dbt_asdl::codegen::cpp::FLAT_RUNTIME_HPP);
/// assert_eq!(
///     std::fs::read_to_string(include_dir.join("dbt_asdl/asdl.h"))?,
///     dbt_asdl::codegen::c::ASDL_H
/// );
/// std::fs::remove_dir_all(&include_dir)?;
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn write_runtime_header(include_dir: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    write_c_runtime_header(&include_dir)?;
    let sub_dir = include_dir.as_ref().join("dbt_asdl");
    let header_path = sub_dir.join("flat_runtime.hpp");
    fs::write(&header_path, FLAT_RUNTIME_HPP)?;
    Ok(header_path)
}

pub(crate) fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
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
    pub(crate) ctor_off: Option<usize>,
    pub(crate) plain: bool,
    pub(crate) copyable: bool,
    pub(crate) shared: bool,
    pub(crate) arena: bool,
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
                ctor_off: None,
                plain: false,
                copyable: false,
                shared: false,
                arena: false,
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
                    ctor_off: None,
                    plain: false,
                    copyable: false,
                    shared: false,
                    arena: false,
                }
            }
        }
    }

    pub(crate) fn compound(&self) -> bool {
        self.kind != FlatInfoKind::SimpleSum && !self.plain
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

    pub(crate) fn payload_has_lifetime(
        &self,
        ctor: &Constructor,
        infos: &HashMap<String, FlatTypeInfo>,
    ) -> bool {
        self.attributes.iter().chain(ctor.fields.iter()).any(|f| {
            f.seq
                || is_string_builtin(&f.ty)
                || infos.get(&f.ty).is_some_and(|info| {
                    info.compound() || info.arena || (f.opt && info.kind == FlatInfoKind::Product)
                })
        })
    }
}

fn is_string_builtin(ty: &str) -> bool {
    ty == "string" || ty == "identifier"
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

fn compute_value_semantics(order: &[String], infos: &mut HashMap<String, FlatTypeInfo>) {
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

    fn is_copyable(
        name: &str,
        infos: &HashMap<String, FlatTypeInfo>,
        visiting: &mut HashSet<String>,
    ) -> bool {
        let Some(info) = infos.get(name) else {
            return true;
        };
        if info.kind == FlatInfoKind::SimpleSum {
            return true;
        }
        if info.kind != FlatInfoKind::Product || visiting.contains(name) {
            return false;
        }
        visiting.insert(name.to_string());
        let ok = all_fields(info).iter().all(|f| {
            if f.seq {
                return false;
            }
            if f.opt || BUILTIN_TYPES.contains(&f.ty.as_str()) {
                return true;
            }
            is_copyable(&f.ty, infos, visiting)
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
            if f.seq || is_string_builtin(&f.ty) {
                return false;
            }
            let Some(t) = infos.get(&f.ty) else {
                return true;
            };
            if t.kind == FlatInfoKind::SimpleSum {
                return true;
            }
            if f.opt {
                return false;
            }
            is_shared(&f.ty, infos, visiting)
        });
        visiting.remove(name);
        ok
    }

    fn needs_arena(name: &str, infos: &HashMap<String, FlatTypeInfo>) -> bool {
        let info = &infos[name];
        if info.kind == FlatInfoKind::SimpleSum {
            return false;
        }
        if info.kind == FlatInfoKind::CompoundSum {
            return true;
        }
        for f in all_fields(info) {
            if f.seq || is_string_builtin(&f.ty) {
                return true;
            }
            if let Some(t) = infos.get(&f.ty)
                && t.kind != FlatInfoKind::SimpleSum
                && (f.opt || t.compound() || needs_arena(&f.ty, infos))
            {
                return true;
            }
        }
        false
    }

    for name in order {
        if infos[name].kind == FlatInfoKind::Product {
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

pub(crate) struct FlatLayout {
    pub(crate) types: Vec<String>,
    pub(crate) type_index: HashMap<String, usize>,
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
            infos,
        }
    }
}

fn validate(mod_node: &Module, infos: &HashMap<String, FlatTypeInfo>) -> Result<(), CodegenError> {
    for dfn in &mod_node.dfns {
        let mut fields: Vec<&Field> = dfn.value.attributes().iter().collect();
        match &dfn.value {
            TypeKind::Product(prod) => {
                if prod.fields.is_empty() && prod.attributes.is_empty() {
                    return Err(CodegenError(format!(
                        "{}: product must have at least one field or attribute",
                        dfn.name
                    )));
                }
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
            FlatInfoKind::CompoundSum if info.constructors.len() > u16::MAX as usize => {
                return Err(CodegenError(format!(
                    "{}: compound sum has {} constructors (maximum is {})",
                    info.name,
                    info.constructors.len(),
                    u16::MAX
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
    compute_value_semantics(&order, &mut infos);
    Ok(FlatLayout::build(mod_node, infos))
}

pub(crate) fn generate_flat_from_module(
    mod_node: &Module,
    input_name: &str,
    schema_hash: u64,
) -> Result<String, CodegenError> {
    let layout = analyze_flat(mod_node, input_name)?;
    crate::emission::render_rust_flat(mod_node, input_name, schema_hash, &layout)
}

/// Generates the flat C ABI metadata and `@stable` projection Rust file from an ASDL file.
///
/// The generator reads the ASDL specification at `src` and writes `dst` (for example,
/// `gen_flat.rs`). The generated file emits `ABI_VERSION`, `SCHEMA_HASH`, `SCHEMA`,
/// `ty::*`, `ArenaRoot` implementations, compound sum `*Tag` enums,
/// `@stable` safe projections, and `freeze_stable_layout()`.
///
/// This function returns the path of the generated file.
///
/// # Errors
///
/// If the generator cannot read `src` or write `dst`, this function returns an I/O error.
/// If the ASDL specification is invalid, this function returns a syntax or code-generation error.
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
/// assert_eq!(files, vec![dir.join("gen_flat.rs")]);
/// assert!(dir.join("gen_flat.rs").is_file());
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

    if let Some(parent) = dst.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, &generated)?;

    Ok(vec![dst.to_path_buf()])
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
/// header to `dst`. The header defines enum tags, C-compatible product and
/// sum structs, skew-tolerant node views, and fast-path root projections.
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
