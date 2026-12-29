//! C ABI v3 overlay types for `cbindgen` header generation.
//!
//! This module defines the `#[repr(C)]` types and constants that `cbindgen`
//! exports to `include/dbt_asdl/asdl.h`. Compile-time assertions make sure
//! that every type matches the layout of its Rust runtime counterpart.

use std::ffi::c_char;
use std::mem::{align_of, offset_of, size_of};

use crate::{
    ArenaStr, FIELD_FLAG_ATTR, FlatCtorInfo, FlatDialect, FlatDialectBundle, FlatEnc,
    FlatFieldInfo, FlatName, FlatParseFn, FlatSchema, FlatTree, FlatTypeInfo, FlatTypeKind,
    NONE_I32, NONE_I64, NONE_U8, NONE_U16, OptBool, OptByte, OptInt, OptLong, OptPortRef, OptStr,
    PARSE_COPY_INPUT, PortRef, RUNTIME_ABI_VERSION, SEVERITY_ERROR, SEVERITY_NOTE,
    SEVERITY_WARNING, STATUS_ALLOC_LIMIT, STATUS_ERROR, STATUS_INVALID_INPUT, STATUS_INVALID_UTF8,
    STATUS_OK, STATUS_PANIC, TREE_FLAG_COPIED_INPUT, TYPE_FLAG_STABLE,
};

/// Current C ABI version for the `dbt-asdl` runtime.
pub const ASDL_RUNTIME_ABI_VERSION: u32 = 3;

/// Sentinel for an absent `uint16_t` index or size.
pub const ASDL_NONE_U16: u16 = 0xFFFF;
/// Sentinel for an absent `uint8_t` value.
pub const ASDL_NONE_U8: u8 = 0xFF;
/// Sentinel for an absent `int32_t` value (`INT32_MIN`).
pub const ASDL_NONE_I32: i32 = i32::MIN;
/// Sentinel for an absent `int64_t` value (`INT64_MIN`).
pub const ASDL_NONE_I64: i64 = i64::MIN;

/// Type flag that marks an ASDL type with the `@stable` annotation.
pub const ASDL_TYPE_FLAG_STABLE: u8 = 0x01;
/// Field flag that marks a field from an ASDL `attributes (...)` clause.
pub const ASDL_FIELD_FLAG_ATTR: u8 = 0x01;

/// Parse option flag that copies the input buffer into the tree arena.
pub const ASDL_PARSE_COPY_INPUT: u32 = 0x01;
/// Tree flag that indicates the tree owns an arena copy of its input buffer.
pub const ASDL_TREE_FLAG_COPIED_INPUT: u16 = 0x01;

/// Parse status for a valid parse result.
pub const ASDL_STATUS_OK: u32 = 0;
/// Parse status for a parse error, with or without a recovered tree.
pub const ASDL_STATUS_ERROR: u32 = 1;
/// Parse status when arena allocation exceeds `max_arena_bytes`.
pub const ASDL_STATUS_ALLOC_LIMIT: u32 = 2;
/// Parse status when the input buffer is not valid UTF-8.
pub const ASDL_STATUS_INVALID_UTF8: u32 = 3;
/// Parse status for an invalid input pointer or unknown parse options.
pub const ASDL_STATUS_INVALID_INPUT: u32 = 4;
/// Parse status when a parser panics across the C ABI boundary.
pub const ASDL_STATUS_PANIC: u32 = 5;

/// Diagnostic severity for an error.
pub const ASDL_SEVERITY_ERROR: u32 = 0;
/// Diagnostic severity for a warning.
pub const ASDL_SEVERITY_WARNING: u32 = 1;
/// Diagnostic severity for an informational note.
pub const ASDL_SEVERITY_NOTE: u32 = 2;

/// Non-owning UTF-8 byte slice without a NUL terminator.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlStr {
    /// Pointer to the first UTF-8 byte.
    pub ptr: *const c_char,
    /// Length of the slice in bytes.
    pub len: usize,
}

/// Optional UTF-8 byte slice.
///
/// A NULL `ptr` represents `None`. A non-NULL `ptr` with `len == 0`
/// represents an empty string.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlOptStr {
    /// Pointer to the first UTF-8 byte, or NULL for `None`.
    pub ptr: *const c_char,
    /// Length of the slice in bytes.
    pub len: usize,
}

/// Optional boolean value.
///
/// `0` is `false`, `1` is `true`, and `ASDL_NONE_U8` is `None`.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlOptBool {
    /// Raw encoded byte.
    pub value: u8,
}

/// Optional byte value.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlOptByte {
    /// `0` for `None`, or `1` for `Some`.
    pub is_some: u8,
    /// Payload byte when `is_some` is non-zero.
    pub value: u8,
}

/// Optional 32-bit signed integer.
///
/// `ASDL_NONE_I32` represents `None`.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlOptInt {
    /// Integer value, or `ASDL_NONE_I32` for `None`.
    pub value: i32,
}

/// Optional 64-bit signed integer.
///
/// `ASDL_NONE_I64` represents `None`.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlOptLong {
    /// Integer value, or `ASDL_NONE_I64` for `None`.
    pub value: i64,
}

/// Non-null opaque pointer to an unpinned child node inside a `@stable` record.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlPortRef {
    /// Non-null pointer to the target AST node in the tree arena.
    pub ptr: *const u8,
}

/// Optional opaque pointer to an unpinned child node inside a `@stable` record.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlOptPortRef {
    /// Pointer to the target AST node in the tree arena, or NULL for `None`.
    pub ptr: *const u8,
}

/// Interned UTF-8 name stored inside `AsdlSchema::strings`.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlName {
    /// Byte offset into `AsdlSchema::strings`.
    pub off: u16,
    /// Byte length of the name.
    pub len: u16,
}

/// Storage encoding of an AST field or sequence element (`ASDL_ENC_*`).
pub type AsdlEnc = u8;

/// 1-byte boolean (`0` or `1`).
pub const ASDL_ENC_BOOL: u8 = 0;
/// 1-byte unsigned integer (`uint8_t`).
pub const ASDL_ENC_BYTE: u8 = 1;
/// 4-byte signed integer (`int32_t`).
pub const ASDL_ENC_INT: u8 = 2;
/// 8-byte signed integer (`int64_t`).
pub const ASDL_ENC_LONG: u8 = 3;
/// 1-byte simple-sum discriminant (`uint8_t`).
pub const ASDL_ENC_SIMPLE_SUM: u8 = 4;
/// Borrowed UTF-8 slice (`AsdlStr`).
pub const ASDL_ENC_STR: u8 = 5;
/// Pointer to an arena-allocated child node (`const uint8_t *`).
pub const ASDL_ENC_NODE: u8 = 6;
/// Plain product stored inline at the field offset.
pub const ASDL_ENC_INLINE_NODE: u8 = 7;
/// Optional boolean (`AsdlOptBool`).
pub const ASDL_ENC_OPT_BOOL: u8 = 8;
/// Optional byte (`AsdlOptByte`).
pub const ASDL_ENC_OPT_BYTE: u8 = 9;
/// Optional 32-bit signed integer (`AsdlOptInt`).
pub const ASDL_ENC_OPT_INT: u8 = 10;
/// Optional 64-bit signed integer (`AsdlOptLong`).
pub const ASDL_ENC_OPT_LONG: u8 = 11;
/// Optional simple-sum discriminant (`ASDL_NONE_U8` for `None`).
pub const ASDL_ENC_OPT_SIMPLE_SUM: u8 = 12;
/// Optional UTF-8 slice (`AsdlOptStr`).
pub const ASDL_ENC_OPT_STR: u8 = 13;
/// Nullable pointer to a child node (`const uint8_t *`).
pub const ASDL_ENC_OPT_NODE: u8 = 14;
/// Inline-or-spilled `ArenaList` sequence.
pub const ASDL_ENC_SEQ: u8 = 15;

/// Classification of a type entry in `AsdlSchema::types` (`ASDL_TYPE_KIND_*`).
pub type AsdlTypeKind = u8;

/// Builtin scalar or string type.
pub const ASDL_TYPE_KIND_BUILTIN: u8 = 0;
/// Field-less sum type encoded as a `uint8_t` discriminant.
pub const ASDL_TYPE_KIND_SIMPLE_SUM: u8 = 1;
/// Product struct type.
pub const ASDL_TYPE_KIND_PRODUCT: u8 = 2;
/// Tagged union sum type.
pub const ASDL_TYPE_KIND_SUM: u8 = 3;

/// Descriptor for one field of a product or compound sum constructor.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlFieldInfo {
    /// Field name in `AsdlSchema::strings`.
    pub name: AsdlName,
    /// Byte offset of the field inside its owning record.
    pub offset: u16,
    /// Target type index in `AsdlSchema::types`.
    pub type_index: u16,
    /// Field storage encoding (`AsdlEnc`).
    pub enc: u8,
    /// Field flag bitmask (`ASDL_FIELD_FLAG_*`).
    pub flags: u8,
}

/// Descriptor for one constructor of a simple or compound sum type.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlCtorInfo {
    /// Constructor name in `AsdlSchema::strings`.
    pub name: AsdlName,
    /// Variant discriminant within the owning sum type.
    pub tag: u16,
    /// Owning sum type index in `AsdlSchema::types`.
    pub type_index: u16,
    /// Payload struct size in bytes, or `ASDL_NONE_U16` for bare variants.
    pub payload_size: u16,
    /// First field index in `AsdlSchema::fields`.
    pub field_off: u16,
    /// Number of fields in `AsdlSchema::fields`.
    pub field_count: u16,
}

/// Descriptor for one type in an ASDL schema.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlTypeInfo {
    /// Type name in `AsdlSchema::strings`.
    pub name: AsdlName,
    /// Type classification (`AsdlTypeKind`).
    pub kind: u8,
    /// Storage encoding when used as a field or sequence element (`AsdlEnc`).
    pub enc: u8,
    /// Product record size in bytes, or `0` for non-product types.
    pub record_size: u16,
    /// Product record alignment in bytes, or `0` for non-product types.
    pub record_align: u8,
    /// Type flag bitmask (`ASDL_TYPE_FLAG_*`).
    pub flags: u8,
    /// First constructor index in `AsdlSchema::ctors`.
    pub ctor_off: u16,
    /// Number of constructors in `AsdlSchema::ctors`.
    pub ctor_count: u16,
    /// First field index in `AsdlSchema::fields` for product types.
    pub field_off: u16,
    /// Number of fields in `AsdlSchema::fields` for product types.
    pub field_count: u16,
}

/// Static self-describing schema table embedded in every dialect library.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlSchema {
    /// Runtime C ABI version (`ASDL_RUNTIME_ABI_VERSION`).
    pub runtime_abi_version: u32,
    /// Schema `module ... version N` number.
    pub abi_version: u32,
    /// FNV-1a 64-bit hash of the source `.asdl` specification.
    pub schema_hash: u64,
    /// Byte length of `strings`.
    pub strings_len: u32,
    /// Number of entries in `types`.
    pub type_count: u16,
    /// Number of entries in `ctors`.
    pub ctor_count: u16,
    /// Number of entries in `fields`.
    pub field_count: u16,
    /// ASDL module name in `strings`.
    pub module_name: AsdlName,
    /// Reserved flag bits. Must be `0`.
    pub flags: u16,
    /// Concatenated UTF-8 string table for names.
    pub strings: *const c_char,
    /// Array of `type_count` type descriptors.
    pub types: *const AsdlTypeInfo,
    /// Array of `ctor_count` constructor descriptors.
    pub ctors: *const AsdlCtorInfo,
    /// Array of `field_count` field descriptors.
    pub fields: *const AsdlFieldInfo,
}

/// Source code location attached to a diagnostic.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlLocation {
    /// 1-based line number, or `ASDL_NONE_I32` when unknown.
    pub lineno: AsdlOptInt,
    /// 0-based column offset, or `ASDL_NONE_I32` when unknown.
    pub col_offset: AsdlOptInt,
    /// 0-based UTF-8 byte offset, or `ASDL_NONE_I64` when unknown.
    pub index: AsdlOptLong,
}

/// Inclusive source range attached to a diagnostic.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlSpan {
    /// Start location of the span.
    pub start: AsdlLocation,
    /// End location of the span.
    pub end: AsdlLocation,
}

/// Diagnostic message emitted during parsing.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlDiagnostic {
    /// UTF-8 message slice in the tree arena or static storage.
    pub message: AsdlStr,
    /// Source span, or all-NONE when unknown.
    pub span: AsdlSpan,
    /// Severity code (`ASDL_SEVERITY_*`).
    pub severity: u32,
    /// Dialect-specific numeric code, or `0`.
    pub code: u32,
}

/// Per-parse configuration passed to `AsdlParseFn`.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlParseOptions {
    /// Bitmask of `ASDL_PARSE_*` option flags.
    pub flags: u32,
    /// Reserved field. Must be `0`.
    pub reserved: u32,
    /// Maximum arena allocation in bytes, or `0` for no limit.
    pub max_arena_bytes: usize,
}

/// Parse session envelope returned by `AsdlParseFn`.
///
/// The tree owns its arena and diagnostics until the caller invokes
/// `asdl_tree_free`.
#[repr(C)]
pub struct AsdlTree {
    /// Parse status code (`ASDL_STATUS_*`).
    pub status: u32,
    /// Root type index in `schema->types`, or `ASDL_NONE_U16` when absent.
    pub root_type: u16,
    /// Bitmask of `ASDL_TREE_FLAG_*` flags.
    pub flags: u16,
    /// Arena pointer to the root AST node, or NULL when no tree exists.
    pub root_ptr: *const u8,
    /// Static schema descriptor for this tree.
    pub schema: *const AsdlSchema,
    /// Array of `diagnostic_count` diagnostics, or NULL when empty.
    pub diagnostics: *const AsdlDiagnostic,
    /// Number of entries in `diagnostics`.
    pub diagnostic_count: usize,
    /// Destructor callback that frees the tree and its arena.
    pub release: unsafe extern "C" fn(tree: *mut AsdlTree),
}

/// Function pointer type for parsing UTF-8 input into an `AsdlTree`.
///
/// Pass `NULL` for `options` to use default settings.
pub type AsdlParseFn = unsafe extern "C" fn(
    src: *const c_char,
    src_len: usize,
    options: *const AsdlParseOptions,
) -> *mut AsdlTree;

/// Descriptor exported by a dialect shared library.
#[repr(C)]
pub struct AsdlDialect {
    /// Dialect name.
    pub name: AsdlStr,
    /// Dialect version string.
    pub dialect_version: AsdlStr,
    /// Static schema descriptor for trees that `parse` produces.
    pub schema: *const AsdlSchema,
    /// Entry function that parses UTF-8 input.
    pub parse: AsdlParseFn,
}

/// Bundle of dialect descriptors exported by one shared library.
#[repr(C)]
pub struct AsdlDialectBundle {
    /// Runtime C ABI version (`ASDL_RUNTIME_ABI_VERSION`).
    pub runtime_abi_version: u32,
    /// Number of entries in `dialects`.
    pub count: u32,
    /// Array of `count` dialect descriptor pointers.
    pub dialects: *const *const AsdlDialect,
}

/// Cursor pointing to one AST node inside a live `AsdlTree`.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlNode {
    /// Owning tree envelope.
    pub tree: *const AsdlTree,
    /// Pointer to the node storage inside the tree arena.
    pub ptr: *const u8,
    /// Node type index in `tree->schema->types`.
    pub type_index: u16,
}

/// Resolved field table and record pointer for one product or sum node.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlNodeRecord {
    /// Pointer to the product or sum payload struct, or NULL for bare variants.
    pub record_ptr: *const u8,
    /// Pointer to the first field descriptor, or NULL when `field_count == 0`.
    pub fields: *const AsdlFieldInfo,
    /// Number of field descriptors at `fields`.
    pub field_count: u16,
    /// Active constructor descriptor for sum nodes, or NULL for products.
    pub ctor: *const AsdlCtorInfo,
}

/// Lazy view over an `ArenaList` sequence field.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlSeqView {
    /// Owning tree envelope.
    pub tree: *const AsdlTree,
    /// Pointer to the first element in inline or spilled storage.
    pub data_ptr: *const u8,
    /// Number of elements in the sequence.
    pub len: u32,
    /// Element type index in `tree->schema->types`.
    pub elem_type: u16,
}

/// Simple-sum discriminant paired with its schema type index.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlSimpleSumValue {
    /// Simple-sum type index in `AsdlSchema::types`.
    pub type_index: u16,
    /// Discriminant byte value.
    pub value: u8,
}

/// Discriminant for an introspected `AsdlValue` (`ASDL_VALUE_KIND_*`).
pub type AsdlValueKind = u8;

/// Absent optional value.
pub const ASDL_VALUE_KIND_NONE: u8 = 0;
/// Boolean value in `data.bool_val`.
pub const ASDL_VALUE_KIND_BOOL: u8 = 1;
/// Unsigned byte value in `data.byte_val`.
pub const ASDL_VALUE_KIND_BYTE: u8 = 2;
/// 32-bit signed integer in `data.int_val`.
pub const ASDL_VALUE_KIND_INT: u8 = 3;
/// 64-bit signed integer in `data.long_val`.
pub const ASDL_VALUE_KIND_LONG: u8 = 4;
/// Borrowed UTF-8 string slice in `data.str_val`.
pub const ASDL_VALUE_KIND_STR: u8 = 5;
/// Simple-sum value in `data.simple_sum`.
pub const ASDL_VALUE_KIND_SIMPLE_SUM: u8 = 6;
/// Child AST node cursor in `data.node`.
pub const ASDL_VALUE_KIND_NODE: u8 = 7;
/// Lazy sequence view in `data.seq`.
pub const ASDL_VALUE_KIND_SEQ: u8 = 8;

/// Payload union carried by `AsdlValue`.
#[repr(C)]
#[derive(Copy, Clone)]
pub union AsdlValueData {
    /// Valid when `kind == ASDL_VALUE_KIND_BOOL`.
    pub bool_val: bool,
    /// Valid when `kind == ASDL_VALUE_KIND_BYTE`.
    pub byte_val: u8,
    /// Valid when `kind == ASDL_VALUE_KIND_INT`.
    pub int_val: i32,
    /// Valid when `kind == ASDL_VALUE_KIND_LONG`.
    pub long_val: i64,
    /// Valid when `kind == ASDL_VALUE_KIND_STR`.
    pub str_val: AsdlStr,
    /// Valid when `kind == ASDL_VALUE_KIND_SIMPLE_SUM`.
    pub simple_sum: AsdlSimpleSumValue,
    /// Valid when `kind == ASDL_VALUE_KIND_NODE`.
    pub node: AsdlNode,
    /// Valid when `kind == ASDL_VALUE_KIND_SEQ`.
    pub seq: AsdlSeqView,
}

/// Tagged value returned by `asdl_read_field`, `asdl_node_field_*`, and `asdl_seq_get`.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct AsdlValue {
    /// Active payload tag.
    pub kind: AsdlValueKind,
    /// Payload union selected by `kind`.
    pub data: AsdlValueData,
}

/// Expected descriptor for one field of a `@stable` type or inline plain product.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlExpectedField {
    /// Expected ASDL field name.
    pub name: AsdlStr,
    /// Expected ASDL target type name.
    pub type_name: AsdlStr,
    /// Expected byte offset inside the owning record.
    pub offset: u16,
    /// Expected field storage encoding (`AsdlEnc`).
    pub enc: AsdlEnc,
    /// Expected field flag bitmask (`ASDL_FIELD_FLAG_*`).
    pub flags: u8,
    /// Expected sequence element type encoding when `enc == ASDL_ENC_SEQ`, or `ASDL_NONE_U8`.
    pub elem_enc: u8,
}

/// Expected descriptor for one constructor of a `@stable` sum or referenced simple sum.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlExpectedCtor {
    /// Expected PascalCase constructor name.
    pub name: AsdlStr,
    /// Expected variant discriminant tag.
    pub tag: u16,
    /// Expected payload struct size in bytes, or `ASDL_NONE_U16` for bare or simple-sum variants.
    pub payload_size: u16,
    /// Expected number of fields in `fields`.
    pub field_count: u16,
    /// Array of `field_count` expected fields, or NULL when `field_count == 0`.
    pub fields: *const AsdlExpectedField,
}

/// Expected descriptor for one `@stable` type, transitive inline product, or referenced simple sum.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AsdlExpectedType {
    /// Expected ASDL type name.
    pub name: AsdlStr,
    /// Expected type classification (`AsdlTypeKind`).
    pub kind: AsdlTypeKind,
    /// Expected storage encoding (`AsdlEnc`).
    pub enc: AsdlEnc,
    /// Expected product record size in bytes, or `0` for non-product types.
    pub record_size: u16,
    /// Expected product record alignment in bytes, or `0` for non-product types.
    pub record_align: u8,
    /// Required type flags (`ASDL_TYPE_FLAG_STABLE` for `@stable` types, or `0`).
    pub flags: u8,
    /// Expected constructor count for sum types, or `0` for products.
    pub ctor_count: u16,
    /// Expected field count for product types, or `0` for sums.
    pub field_count: u16,
    /// Array of `ctor_count` expected constructors, or NULL when `ctor_count == 0`.
    pub ctors: *const AsdlExpectedCtor,
    /// Array of `field_count` expected fields, or NULL when `field_count == 0`.
    pub fields: *const AsdlExpectedField,
}

const _: () = {
    assert!(ASDL_RUNTIME_ABI_VERSION == RUNTIME_ABI_VERSION);
    assert!(ASDL_NONE_U16 == NONE_U16);
    assert!(ASDL_NONE_U8 == NONE_U8);
    assert!(ASDL_NONE_I32 == NONE_I32);
    assert!(ASDL_NONE_I64 == NONE_I64);
    assert!(ASDL_TYPE_FLAG_STABLE == TYPE_FLAG_STABLE);
    assert!(ASDL_FIELD_FLAG_ATTR == FIELD_FLAG_ATTR);
    assert!(ASDL_PARSE_COPY_INPUT == PARSE_COPY_INPUT);
    assert!(ASDL_TREE_FLAG_COPIED_INPUT == TREE_FLAG_COPIED_INPUT);
    assert!(ASDL_STATUS_OK == STATUS_OK);
    assert!(ASDL_STATUS_ERROR == STATUS_ERROR);
    assert!(ASDL_STATUS_ALLOC_LIMIT == STATUS_ALLOC_LIMIT);
    assert!(ASDL_STATUS_INVALID_UTF8 == STATUS_INVALID_UTF8);
    assert!(ASDL_STATUS_INVALID_INPUT == STATUS_INVALID_INPUT);
    assert!(ASDL_STATUS_PANIC == STATUS_PANIC);
    assert!(ASDL_SEVERITY_ERROR == SEVERITY_ERROR);
    assert!(ASDL_SEVERITY_WARNING == SEVERITY_WARNING);
    assert!(ASDL_SEVERITY_NOTE == SEVERITY_NOTE);

    assert!(size_of::<AsdlStr>() == size_of::<ArenaStr<'static>>());
    assert!(align_of::<AsdlStr>() == align_of::<ArenaStr<'static>>());
    assert!(size_of::<AsdlStr>() == size_of::<crate::AsdlStr>());
    assert!(align_of::<AsdlStr>() == align_of::<crate::AsdlStr>());
    assert!(offset_of!(AsdlStr, ptr) == offset_of!(crate::AsdlStr, ptr));
    assert!(offset_of!(AsdlStr, len) == offset_of!(crate::AsdlStr, len));

    assert!(size_of::<AsdlOptStr>() == size_of::<OptStr<'static>>());
    assert!(align_of::<AsdlOptStr>() == align_of::<OptStr<'static>>());

    assert!(size_of::<AsdlOptBool>() == size_of::<OptBool>());
    assert!(align_of::<AsdlOptBool>() == align_of::<OptBool>());
    assert!(offset_of!(AsdlOptBool, value) == offset_of!(OptBool, value));

    assert!(size_of::<AsdlOptByte>() == size_of::<OptByte>());
    assert!(align_of::<AsdlOptByte>() == align_of::<OptByte>());
    assert!(offset_of!(AsdlOptByte, is_some) == offset_of!(OptByte, is_some));
    assert!(offset_of!(AsdlOptByte, value) == offset_of!(OptByte, value));

    assert!(size_of::<AsdlOptInt>() == size_of::<OptInt>());
    assert!(align_of::<AsdlOptInt>() == align_of::<OptInt>());
    assert!(offset_of!(AsdlOptInt, value) == offset_of!(OptInt, value));

    assert!(size_of::<AsdlOptLong>() == size_of::<OptLong>());
    assert!(align_of::<AsdlOptLong>() == align_of::<OptLong>());
    assert!(offset_of!(AsdlOptLong, value) == offset_of!(OptLong, value));

    assert!(size_of::<AsdlPortRef>() == size_of::<PortRef<'static>>());
    assert!(align_of::<AsdlPortRef>() == align_of::<PortRef<'static>>());

    assert!(size_of::<AsdlOptPortRef>() == size_of::<OptPortRef<'static>>());
    assert!(align_of::<AsdlOptPortRef>() == align_of::<OptPortRef<'static>>());

    assert!(size_of::<AsdlName>() == 4);
    assert!(align_of::<AsdlName>() == 2);
    assert!(size_of::<AsdlName>() == size_of::<FlatName>());
    assert!(align_of::<AsdlName>() == align_of::<FlatName>());
    assert!(offset_of!(AsdlName, off) == offset_of!(FlatName, off));
    assert!(offset_of!(AsdlName, len) == offset_of!(FlatName, len));

    assert!(size_of::<AsdlEnc>() == size_of::<FlatEnc>());
    assert!(align_of::<AsdlEnc>() == align_of::<FlatEnc>());
    assert!(ASDL_ENC_BOOL == FlatEnc::Bool as u8);
    assert!(ASDL_ENC_BYTE == FlatEnc::Byte as u8);
    assert!(ASDL_ENC_INT == FlatEnc::Int as u8);
    assert!(ASDL_ENC_LONG == FlatEnc::Long as u8);
    assert!(ASDL_ENC_SIMPLE_SUM == FlatEnc::SimpleSum as u8);
    assert!(ASDL_ENC_STR == FlatEnc::Str as u8);
    assert!(ASDL_ENC_NODE == FlatEnc::Node as u8);
    assert!(ASDL_ENC_INLINE_NODE == FlatEnc::InlineNode as u8);
    assert!(ASDL_ENC_OPT_BOOL == FlatEnc::OptBool as u8);
    assert!(ASDL_ENC_OPT_BYTE == FlatEnc::OptByte as u8);
    assert!(ASDL_ENC_OPT_INT == FlatEnc::OptInt as u8);
    assert!(ASDL_ENC_OPT_LONG == FlatEnc::OptLong as u8);
    assert!(ASDL_ENC_OPT_SIMPLE_SUM == FlatEnc::OptSimpleSum as u8);
    assert!(ASDL_ENC_OPT_STR == FlatEnc::OptStr as u8);
    assert!(ASDL_ENC_OPT_NODE == FlatEnc::OptNode as u8);
    assert!(ASDL_ENC_SEQ == FlatEnc::Seq as u8);

    assert!(size_of::<AsdlTypeKind>() == size_of::<FlatTypeKind>());
    assert!(align_of::<AsdlTypeKind>() == align_of::<FlatTypeKind>());
    assert!(ASDL_TYPE_KIND_BUILTIN == FlatTypeKind::Builtin as u8);
    assert!(ASDL_TYPE_KIND_SIMPLE_SUM == FlatTypeKind::SimpleSum as u8);
    assert!(ASDL_TYPE_KIND_PRODUCT == FlatTypeKind::Product as u8);
    assert!(ASDL_TYPE_KIND_SUM == FlatTypeKind::Sum as u8);

    assert!(size_of::<AsdlValueKind>() == 1);
    assert!(align_of::<AsdlValueKind>() == 1);

    assert!(size_of::<AsdlFieldInfo>() == 10);
    assert!(align_of::<AsdlFieldInfo>() == 2);
    assert!(size_of::<AsdlFieldInfo>() == size_of::<FlatFieldInfo>());
    assert!(align_of::<AsdlFieldInfo>() == align_of::<FlatFieldInfo>());
    assert!(offset_of!(AsdlFieldInfo, name) == offset_of!(FlatFieldInfo, name));
    assert!(offset_of!(AsdlFieldInfo, offset) == offset_of!(FlatFieldInfo, offset));
    assert!(offset_of!(AsdlFieldInfo, type_index) == offset_of!(FlatFieldInfo, type_index));
    assert!(offset_of!(AsdlFieldInfo, enc) == offset_of!(FlatFieldInfo, enc));
    assert!(offset_of!(AsdlFieldInfo, flags) == offset_of!(FlatFieldInfo, flags));

    assert!(size_of::<AsdlCtorInfo>() == 14);
    assert!(align_of::<AsdlCtorInfo>() == 2);
    assert!(size_of::<AsdlCtorInfo>() == size_of::<FlatCtorInfo>());
    assert!(align_of::<AsdlCtorInfo>() == align_of::<FlatCtorInfo>());
    assert!(offset_of!(AsdlCtorInfo, name) == offset_of!(FlatCtorInfo, name));
    assert!(offset_of!(AsdlCtorInfo, tag) == offset_of!(FlatCtorInfo, tag));
    assert!(offset_of!(AsdlCtorInfo, type_index) == offset_of!(FlatCtorInfo, type_index));
    assert!(offset_of!(AsdlCtorInfo, payload_size) == offset_of!(FlatCtorInfo, payload_size));
    assert!(offset_of!(AsdlCtorInfo, field_off) == offset_of!(FlatCtorInfo, field_off));
    assert!(offset_of!(AsdlCtorInfo, field_count) == offset_of!(FlatCtorInfo, field_count));

    assert!(size_of::<AsdlTypeInfo>() == 18);
    assert!(align_of::<AsdlTypeInfo>() == 2);
    assert!(size_of::<AsdlTypeInfo>() == size_of::<FlatTypeInfo>());
    assert!(align_of::<AsdlTypeInfo>() == align_of::<FlatTypeInfo>());
    assert!(offset_of!(AsdlTypeInfo, name) == offset_of!(FlatTypeInfo, name));
    assert!(offset_of!(AsdlTypeInfo, kind) == offset_of!(FlatTypeInfo, kind));
    assert!(offset_of!(AsdlTypeInfo, enc) == offset_of!(FlatTypeInfo, enc));
    assert!(offset_of!(AsdlTypeInfo, record_size) == offset_of!(FlatTypeInfo, record_size));
    assert!(offset_of!(AsdlTypeInfo, record_align) == offset_of!(FlatTypeInfo, record_align));
    assert!(offset_of!(AsdlTypeInfo, flags) == offset_of!(FlatTypeInfo, flags));
    assert!(offset_of!(AsdlTypeInfo, ctor_off) == offset_of!(FlatTypeInfo, ctor_off));
    assert!(offset_of!(AsdlTypeInfo, ctor_count) == offset_of!(FlatTypeInfo, ctor_count));
    assert!(offset_of!(AsdlTypeInfo, field_off) == offset_of!(FlatTypeInfo, field_off));
    assert!(offset_of!(AsdlTypeInfo, field_count) == offset_of!(FlatTypeInfo, field_count));

    assert!(size_of::<AsdlSchema>() == size_of::<FlatSchema>());
    assert!(align_of::<AsdlSchema>() == align_of::<FlatSchema>());
    assert!(
        offset_of!(AsdlSchema, runtime_abi_version) == offset_of!(FlatSchema, runtime_abi_version)
    );
    assert!(offset_of!(AsdlSchema, abi_version) == offset_of!(FlatSchema, abi_version));
    assert!(offset_of!(AsdlSchema, schema_hash) == offset_of!(FlatSchema, schema_hash));
    assert!(offset_of!(AsdlSchema, strings_len) == offset_of!(FlatSchema, strings_len));
    assert!(offset_of!(AsdlSchema, type_count) == offset_of!(FlatSchema, type_count));
    assert!(offset_of!(AsdlSchema, ctor_count) == offset_of!(FlatSchema, ctor_count));
    assert!(offset_of!(AsdlSchema, field_count) == offset_of!(FlatSchema, field_count));
    assert!(offset_of!(AsdlSchema, module_name) == offset_of!(FlatSchema, module_name));
    assert!(offset_of!(AsdlSchema, flags) == offset_of!(FlatSchema, flags));
    assert!(offset_of!(AsdlSchema, strings) == offset_of!(FlatSchema, strings));
    assert!(offset_of!(AsdlSchema, types) == offset_of!(FlatSchema, types));
    assert!(offset_of!(AsdlSchema, ctors) == offset_of!(FlatSchema, ctors));
    assert!(offset_of!(AsdlSchema, fields) == offset_of!(FlatSchema, fields));

    assert!(size_of::<AsdlLocation>() == 16);
    assert!(align_of::<AsdlLocation>() == align_of::<AsdlOptLong>());
    assert!(size_of::<AsdlLocation>() == size_of::<crate::AsdlLocation>());
    assert!(align_of::<AsdlLocation>() == align_of::<crate::AsdlLocation>());
    assert!(offset_of!(AsdlLocation, lineno) == offset_of!(crate::AsdlLocation, lineno));
    assert!(offset_of!(AsdlLocation, col_offset) == offset_of!(crate::AsdlLocation, col_offset));
    assert!(offset_of!(AsdlLocation, index) == offset_of!(crate::AsdlLocation, index));

    assert!(size_of::<AsdlSpan>() == 32);
    assert!(align_of::<AsdlSpan>() == align_of::<AsdlOptLong>());
    assert!(size_of::<AsdlSpan>() == size_of::<crate::AsdlSpan>());
    assert!(align_of::<AsdlSpan>() == align_of::<crate::AsdlSpan>());
    assert!(offset_of!(AsdlSpan, start) == offset_of!(crate::AsdlSpan, start));
    assert!(offset_of!(AsdlSpan, end) == offset_of!(crate::AsdlSpan, end));

    assert!(size_of::<AsdlDiagnostic>() == size_of::<crate::AsdlDiagnostic>());
    assert!(align_of::<AsdlDiagnostic>() == align_of::<crate::AsdlDiagnostic>());
    assert!(offset_of!(AsdlDiagnostic, message) == offset_of!(crate::AsdlDiagnostic, message));
    assert!(offset_of!(AsdlDiagnostic, span) == offset_of!(crate::AsdlDiagnostic, span));
    assert!(offset_of!(AsdlDiagnostic, severity) == offset_of!(crate::AsdlDiagnostic, severity));
    assert!(offset_of!(AsdlDiagnostic, code) == offset_of!(crate::AsdlDiagnostic, code));

    assert!(size_of::<AsdlParseOptions>() == size_of::<crate::AsdlParseOptions>());
    assert!(align_of::<AsdlParseOptions>() == align_of::<crate::AsdlParseOptions>());
    assert!(offset_of!(AsdlParseOptions, flags) == offset_of!(crate::AsdlParseOptions, flags));
    assert!(
        offset_of!(AsdlParseOptions, reserved) == offset_of!(crate::AsdlParseOptions, reserved)
    );
    assert!(
        offset_of!(AsdlParseOptions, max_arena_bytes)
            == offset_of!(crate::AsdlParseOptions, max_arena_bytes)
    );

    assert!(size_of::<AsdlTree>() == size_of::<FlatTree>());
    assert!(align_of::<AsdlTree>() == align_of::<FlatTree>());
    assert!(offset_of!(AsdlTree, status) == offset_of!(FlatTree, status));
    assert!(offset_of!(AsdlTree, root_type) == offset_of!(FlatTree, root_type));
    assert!(offset_of!(AsdlTree, flags) == offset_of!(FlatTree, flags));
    assert!(offset_of!(AsdlTree, root_ptr) == offset_of!(FlatTree, root_ptr));
    assert!(offset_of!(AsdlTree, schema) == offset_of!(FlatTree, schema));
    assert!(offset_of!(AsdlTree, diagnostics) == offset_of!(FlatTree, diagnostics));
    assert!(offset_of!(AsdlTree, diagnostic_count) == offset_of!(FlatTree, diagnostic_count));
    assert!(offset_of!(AsdlTree, release) == offset_of!(FlatTree, release));

    assert!(size_of::<AsdlParseFn>() == size_of::<FlatParseFn>());
    assert!(align_of::<AsdlParseFn>() == align_of::<FlatParseFn>());

    assert!(size_of::<AsdlDialect>() == size_of::<FlatDialect>());
    assert!(align_of::<AsdlDialect>() == align_of::<FlatDialect>());
    assert!(offset_of!(AsdlDialect, name) == offset_of!(FlatDialect, name));
    assert!(offset_of!(AsdlDialect, dialect_version) == offset_of!(FlatDialect, dialect_version));
    assert!(offset_of!(AsdlDialect, schema) == offset_of!(FlatDialect, schema));
    assert!(offset_of!(AsdlDialect, parse) == offset_of!(FlatDialect, parse));

    assert!(size_of::<AsdlDialectBundle>() == size_of::<FlatDialectBundle>());
    assert!(align_of::<AsdlDialectBundle>() == align_of::<FlatDialectBundle>());
    assert!(
        offset_of!(AsdlDialectBundle, runtime_abi_version)
            == offset_of!(FlatDialectBundle, runtime_abi_version)
    );
    assert!(offset_of!(AsdlDialectBundle, count) == offset_of!(FlatDialectBundle, count));
    assert!(offset_of!(AsdlDialectBundle, dialects) == offset_of!(FlatDialectBundle, dialects));

    assert!(size_of::<AsdlExpectedField>() == size_of::<crate::AsdlExpectedField>());
    assert!(align_of::<AsdlExpectedField>() == align_of::<crate::AsdlExpectedField>());
    assert!(offset_of!(AsdlExpectedField, name) == offset_of!(crate::AsdlExpectedField, name));
    assert!(
        offset_of!(AsdlExpectedField, type_name) == offset_of!(crate::AsdlExpectedField, type_name)
    );
    assert!(offset_of!(AsdlExpectedField, offset) == offset_of!(crate::AsdlExpectedField, offset));
    assert!(offset_of!(AsdlExpectedField, enc) == offset_of!(crate::AsdlExpectedField, enc));
    assert!(offset_of!(AsdlExpectedField, flags) == offset_of!(crate::AsdlExpectedField, flags));
    assert!(
        offset_of!(AsdlExpectedField, elem_enc) == offset_of!(crate::AsdlExpectedField, elem_enc)
    );

    assert!(size_of::<AsdlExpectedCtor>() == size_of::<crate::AsdlExpectedCtor>());
    assert!(align_of::<AsdlExpectedCtor>() == align_of::<crate::AsdlExpectedCtor>());
    assert!(offset_of!(AsdlExpectedCtor, name) == offset_of!(crate::AsdlExpectedCtor, name));
    assert!(offset_of!(AsdlExpectedCtor, tag) == offset_of!(crate::AsdlExpectedCtor, tag));
    assert!(
        offset_of!(AsdlExpectedCtor, payload_size)
            == offset_of!(crate::AsdlExpectedCtor, payload_size)
    );
    assert!(
        offset_of!(AsdlExpectedCtor, field_count)
            == offset_of!(crate::AsdlExpectedCtor, field_count)
    );
    assert!(offset_of!(AsdlExpectedCtor, fields) == offset_of!(crate::AsdlExpectedCtor, fields));

    assert!(size_of::<AsdlExpectedType>() == size_of::<crate::AsdlExpectedType>());
    assert!(align_of::<AsdlExpectedType>() == align_of::<crate::AsdlExpectedType>());
    assert!(offset_of!(AsdlExpectedType, name) == offset_of!(crate::AsdlExpectedType, name));
    assert!(offset_of!(AsdlExpectedType, kind) == offset_of!(crate::AsdlExpectedType, kind));
    assert!(offset_of!(AsdlExpectedType, enc) == offset_of!(crate::AsdlExpectedType, enc));
    assert!(
        offset_of!(AsdlExpectedType, record_size)
            == offset_of!(crate::AsdlExpectedType, record_size)
    );
    assert!(
        offset_of!(AsdlExpectedType, record_align)
            == offset_of!(crate::AsdlExpectedType, record_align)
    );
    assert!(offset_of!(AsdlExpectedType, flags) == offset_of!(crate::AsdlExpectedType, flags));
    assert!(
        offset_of!(AsdlExpectedType, ctor_count) == offset_of!(crate::AsdlExpectedType, ctor_count)
    );
    assert!(
        offset_of!(AsdlExpectedType, field_count)
            == offset_of!(crate::AsdlExpectedType, field_count)
    );
    assert!(offset_of!(AsdlExpectedType, ctors) == offset_of!(crate::AsdlExpectedType, ctors));
    assert!(offset_of!(AsdlExpectedType, fields) == offset_of!(crate::AsdlExpectedType, fields));
};
