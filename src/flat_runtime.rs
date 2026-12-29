use std::fmt::Write as _;
use std::marker::PhantomData;
use std::ptr::NonNull;

use std::ptr;

use crate::arena::{Arena, ArenaAllocLimit, ArenaStr, OptStr};
use crate::sexpr::{Sexpr, write_escaped};

/// Layout version of the `dbt-asdl` boundary descriptor and tree structs
/// (`FlatDialect`, `FlatSchema`, `FlatTree`, `ArenaStr`, `OptStr`, `ArenaList`,
/// and `Opt*`). Checked at load time before any schema table or
/// schema-specific `abi_version` is read.
pub const RUNTIME_ABI_VERSION: u32 = 3;

/// The `None` sentinel for 16-bit schema table indices and bare constructor payload sizes.
pub const NONE_U16: u16 = u16::MAX;
/// The `None` sentinel for [`OptBool`] and optional simple-sum values.
pub const NONE_U8: u8 = u8::MAX;
/// The `None` sentinel for [`OptInt`].
pub const NONE_I32: i32 = i32::MIN;
/// The `None` sentinel for [`OptLong`].
pub const NONE_I64: i64 = i64::MIN;

/// Flag on [`FlatTypeInfo::flags`] that marks an `@stable` ASDL type.
pub const TYPE_FLAG_STABLE: u8 = 0x01;
/// Flag on [`FlatFieldInfo::flags`] that marks an ASDL `attributes (...)` field.
pub const FIELD_FLAG_ATTR: u8 = 0x01;

/// Flag on [`AsdlParseOptions::flags`] that copies the input buffer into the tree arena.
pub const PARSE_COPY_INPUT: u32 = 0x01;
/// Flag on [`FlatTree::flags`] that indicates the tree arena owns a copy of the input buffer.
pub const TREE_FLAG_COPIED_INPUT: u16 = 0x01;

/// Parse status code for a valid parse (with zero or more warnings or notes).
pub const STATUS_OK: u32 = 0;
/// Parse status code for a syntax or semantic parse error (with or without a partial tree).
pub const STATUS_ERROR: u32 = 1;
/// Parse status code returned when a parse exceeds [`AsdlParseOptions::max_arena_bytes`].
pub const STATUS_ALLOC_LIMIT: u32 = 2;
/// Parse status code returned when input bytes are not valid UTF-8.
pub const STATUS_INVALID_UTF8: u32 = 3;
/// Parse status code returned when FFI arguments or parse options are invalid.
pub const STATUS_INVALID_INPUT: u32 = 4;
/// Parse status code returned when a parser panics across the FFI boundary.
pub const STATUS_PANIC: u32 = 5;

/// Diagnostic severity code for an error.
pub const SEVERITY_ERROR: u32 = 0;
/// Diagnostic severity code for a warning.
pub const SEVERITY_WARNING: u32 = 1;
/// Diagnostic severity code for an informational note.
pub const SEVERITY_NOTE: u32 = 2;

/// Status of a parse session in [`FlatTree::status`].
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParseStatus {
    /// Parse succeeded. Diagnostics can still contain warnings or notes.
    Ok = STATUS_OK,
    /// Parse failed with one or more diagnostics. A partial root node can still be present.
    Error = STATUS_ERROR,
    /// Parse exceeded the configured `max_arena_bytes` limit.
    AllocLimit = STATUS_ALLOC_LIMIT,
    /// Input bytes were not valid UTF-8.
    InvalidUtf8 = STATUS_INVALID_UTF8,
    /// Input pointer or parse options were invalid.
    InvalidInput = STATUS_INVALID_INPUT,
    /// Parser panicked and was caught at the C ABI boundary.
    Panic = STATUS_PANIC,
}

impl ParseStatus {
    /// Converts a raw `u32` status code into a [`ParseStatus`], or `None` if unknown.
    #[inline]
    pub const fn from_u32(v: u32) -> Option<Self> {
        match v {
            STATUS_OK => Some(Self::Ok),
            STATUS_ERROR => Some(Self::Error),
            STATUS_ALLOC_LIMIT => Some(Self::AllocLimit),
            STATUS_INVALID_UTF8 => Some(Self::InvalidUtf8),
            STATUS_INVALID_INPUT => Some(Self::InvalidInput),
            STATUS_PANIC => Some(Self::Panic),
            _ => None,
        }
    }
}

impl std::fmt::Display for ParseStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ok => write!(f, "ok"),
            Self::Error => write!(f, "parse error"),
            Self::AllocLimit => write!(f, "arena allocation limit exceeded"),
            Self::InvalidUtf8 => write!(f, "input is not UTF-8"),
            Self::InvalidInput => write!(f, "invalid parse input"),
            Self::Panic => write!(f, "panic in parse"),
        }
    }
}

/// Severity level of an [`AsdlDiagnostic`] or [`Diagnostic`].
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagnosticSeverity {
    /// Fatal or recoverable parse error.
    Error = SEVERITY_ERROR,
    /// Non-fatal parse warning.
    Warning = SEVERITY_WARNING,
    /// Supplemental diagnostic note.
    Note = SEVERITY_NOTE,
}

impl DiagnosticSeverity {
    /// Converts a raw `u32` severity code into a [`DiagnosticSeverity`], or `None` if unknown.
    #[inline]
    pub const fn from_u32(v: u32) -> Option<Self> {
        match v {
            SEVERITY_ERROR => Some(Self::Error),
            SEVERITY_WARNING => Some(Self::Warning),
            SEVERITY_NOTE => Some(Self::Note),
            _ => None,
        }
    }
}

impl std::fmt::Display for DiagnosticSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Error => write!(f, "error"),
            Self::Warning => write!(f, "warning"),
            Self::Note => write!(f, "note"),
        }
    }
}

/// Raw C ABI UTF-8 string slice (`{ ptr, len }`).
///
/// The layout matches [`ArenaStr`] and C `AsdlStr`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsdlStr {
    /// Pointer to UTF-8 bytes. When `len` is `0`, the pointer is not dereferenced.
    pub ptr: *const u8,
    /// Byte length of the UTF-8 string.
    pub len: usize,
}

impl AsdlStr {
    /// Empty string slice with a valid non-null pointer.
    pub const EMPTY: Self = Self {
        ptr: ptr::dangling(),
        len: 0,
    };

    /// Creates an [`AsdlStr`] from a static string slice.
    #[inline]
    pub const fn from_static(s: &'static str) -> Self {
        Self {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    /// Creates an [`AsdlStr`] from an [`ArenaStr`].
    #[inline]
    pub const fn from_arena(s: ArenaStr<'_>) -> Self {
        let slice = s.as_str();
        Self {
            ptr: slice.as_ptr(),
            len: slice.len(),
        }
    }

    /// Creates an [`AsdlStr`] from a raw byte pointer and byte length.
    #[inline]
    pub const fn from_raw_parts(ptr: *const u8, len: usize) -> Self {
        Self { ptr, len }
    }

    /// Returns the UTF-8 string slice.
    ///
    /// # Safety
    /// If `self.len > 0`, `self.ptr` must point to `self.len` valid UTF-8 bytes alive for `'a`.
    #[inline]
    pub const unsafe fn as_str<'a>(self) -> &'a str {
        if self.len == 0 {
            return "";
        }
        let bytes = unsafe { std::slice::from_raw_parts(self.ptr, self.len) };
        unsafe { std::str::from_utf8_unchecked(bytes) }
    }
}

// SAFETY: `AsdlStr` stores an immutable pointer; dereferencing requires `unsafe`.
unsafe impl Send for AsdlStr {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for AsdlStr {}

/// Source position for a diagnostic.
///
/// Uses 1-based `lineno`, 0-based `col_offset`, and 0-based UTF-8 byte `index`.
/// Each field holds its `NONE` sentinel when unknown.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AsdlLocation {
    /// 1-based line number, or [`OptInt::NONE`] when unknown.
    pub lineno: OptInt,
    /// 0-based column offset, or [`OptInt::NONE`] when unknown.
    pub col_offset: OptInt,
    /// 0-based UTF-8 byte index, or [`OptLong::NONE`] when unknown.
    pub index: OptLong,
}

impl AsdlLocation {
    /// Location with all coordinates set to `NONE`.
    pub const UNKNOWN: Self = Self {
        lineno: OptInt::NONE,
        col_offset: OptInt::NONE,
        index: OptLong::NONE,
    };

    /// Creates a location from optional line, column, and byte-index fields.
    #[inline]
    pub const fn new(lineno: OptInt, col_offset: OptInt, index: OptLong) -> Self {
        Self {
            lineno,
            col_offset,
            index,
        }
    }
}

/// Inclusive source span `[start, end]` for a diagnostic.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AsdlSpan {
    /// Inclusive start location.
    pub start: AsdlLocation,
    /// Inclusive end location.
    pub end: AsdlLocation,
}

impl AsdlSpan {
    /// Span with both endpoints set to [`AsdlLocation::UNKNOWN`].
    pub const UNKNOWN: Self = Self {
        start: AsdlLocation::UNKNOWN,
        end: AsdlLocation::UNKNOWN,
    };

    /// Creates a span from inclusive start and end locations.
    #[inline]
    pub const fn new(start: AsdlLocation, end: AsdlLocation) -> Self {
        Self { start, end }
    }
}

/// C ABI diagnostic entry attached to a [`FlatTree`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsdlDiagnostic {
    /// UTF-8 message slice in the tree arena or static storage.
    pub message: AsdlStr,
    /// Source range, or [`AsdlSpan::UNKNOWN`] when unknown.
    pub span: AsdlSpan,
    /// Severity code (`SEVERITY_ERROR`, `SEVERITY_WARNING`, or `SEVERITY_NOTE`).
    pub severity: u32,
    /// Dialect-specific numeric diagnostic code, or `0`.
    pub code: u32,
}

impl AsdlDiagnostic {
    /// Empty placeholder diagnostic with static empty message and unknown span.
    pub const EMPTY: Self = Self {
        message: AsdlStr::EMPTY,
        span: AsdlSpan::UNKNOWN,
        severity: SEVERITY_ERROR,
        code: 0,
    };

    /// Creates an error diagnostic backed by a static string slice.
    #[inline]
    pub const fn static_error(message: &'static str, span: AsdlSpan, code: u32) -> Self {
        Self {
            message: AsdlStr::from_static(message),
            span,
            severity: SEVERITY_ERROR,
            code,
        }
    }

    /// Returns the diagnostic message string.
    ///
    /// # Safety
    /// The backing storage of `self.message` must remain valid for `'a`.
    #[inline]
    pub const unsafe fn message_str<'a>(&self) -> &'a str {
        unsafe { self.message.as_str() }
    }
}

/// Owned diagnostic value for Rust parser producers and host error reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Human-readable UTF-8 diagnostic message.
    pub message: String,
    /// Source range, or [`AsdlSpan::UNKNOWN`] when unknown.
    pub span: AsdlSpan,
    /// Severity level of the diagnostic.
    pub severity: DiagnosticSeverity,
    /// Dialect-specific numeric code, or `0`.
    pub code: u32,
}

impl Diagnostic {
    /// Creates an error diagnostic with an unknown span and code `0`.
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: AsdlSpan::UNKNOWN,
            severity: DiagnosticSeverity::Error,
            code: 0,
        }
    }

    /// Creates a warning diagnostic with an unknown span and code `0`.
    pub fn warning(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: AsdlSpan::UNKNOWN,
            severity: DiagnosticSeverity::Warning,
            code: 0,
        }
    }

    /// Creates a note diagnostic with an unknown span and code `0`.
    pub fn note(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: AsdlSpan::UNKNOWN,
            severity: DiagnosticSeverity::Note,
            code: 0,
        }
    }

    /// Sets the source span of this diagnostic.
    #[inline]
    pub const fn with_span(mut self, span: AsdlSpan) -> Self {
        self.span = span;
        self
    }

    /// Sets the dialect-specific numeric code of this diagnostic.
    #[inline]
    pub const fn with_code(mut self, code: u32) -> Self {
        self.code = code;
        self
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Borrowed diagnostic view tied to the lifetime of a [`Tree`] or [`TreeView`].
#[derive(Clone, Copy)]
pub struct DiagnosticRef<'t> {
    raw: &'t AsdlDiagnostic,
}

impl<'t> DiagnosticRef<'t> {
    /// Returns the UTF-8 diagnostic message.
    #[inline]
    pub fn message(self) -> &'t str {
        unsafe { self.raw.message.as_str() }
    }

    /// Returns the diagnostic source span.
    #[inline]
    pub const fn span(self) -> AsdlSpan {
        self.raw.span
    }

    /// Returns the decoded severity, falling back to [`DiagnosticSeverity::Error`] if unknown.
    #[inline]
    pub const fn severity(self) -> DiagnosticSeverity {
        match DiagnosticSeverity::from_u32(self.raw.severity) {
            Some(s) => s,
            None => DiagnosticSeverity::Error,
        }
    }

    /// Returns the raw `u32` severity code.
    #[inline]
    pub const fn raw_severity(self) -> u32 {
        self.raw.severity
    }

    /// Returns the dialect-specific numeric code, or `0`.
    #[inline]
    pub const fn code(self) -> u32 {
        self.raw.code
    }

    /// Copies this diagnostic into an owned [`Diagnostic`].
    pub fn to_owned(self) -> Diagnostic {
        Diagnostic {
            message: self.message().to_string(),
            span: self.span(),
            severity: self.severity(),
            code: self.code(),
        }
    }
}

impl PartialEq for DiagnosticRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.message() == other.message()
            && self.span() == other.span()
            && self.raw_severity() == other.raw_severity()
            && self.code() == other.code()
    }
}

impl Eq for DiagnosticRef<'_> {}

impl std::fmt::Debug for DiagnosticRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiagnosticRef")
            .field("message", &self.message())
            .field("span", &self.span())
            .field("severity", &self.severity())
            .field("code", &self.code())
            .finish()
    }
}

impl std::fmt::Display for DiagnosticRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// Borrowed slice of diagnostics attached to a [`Tree`] or [`TreeView`].
#[derive(Clone, Copy)]
pub struct Diagnostics<'t> {
    slice: &'t [AsdlDiagnostic],
}

impl<'t> Diagnostics<'t> {
    /// Returns the number of diagnostics.
    #[inline]
    pub const fn len(self) -> usize {
        self.slice.len()
    }

    /// Returns `true` if no diagnostics are present.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.slice.is_empty()
    }

    /// Returns the `i`th diagnostic, or `None` if out of bounds.
    #[inline]
    pub fn get(self, i: usize) -> Option<DiagnosticRef<'t>> {
        self.slice.get(i).map(|raw| DiagnosticRef { raw })
    }

    /// Iterates over all diagnostics in order.
    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = DiagnosticRef<'t>> {
        self.slice.iter().map(|raw| DiagnosticRef { raw })
    }

    /// Returns the underlying raw [`AsdlDiagnostic`] slice.
    #[inline]
    pub const fn as_raw_slice(self) -> &'t [AsdlDiagnostic] {
        self.slice
    }
}

impl<'t> IntoIterator for Diagnostics<'t> {
    type Item = DiagnosticRef<'t>;
    type IntoIter = std::iter::Map<
        std::slice::Iter<'t, AsdlDiagnostic>,
        fn(&'t AsdlDiagnostic) -> DiagnosticRef<'t>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        fn wrap<'t>(raw: &'t AsdlDiagnostic) -> DiagnosticRef<'t> {
            DiagnosticRef { raw }
        }
        self.slice.iter().map(wrap)
    }
}

impl std::fmt::Debug for Diagnostics<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// C ABI options passed to [`FlatParseFn`] and [`parse_entry`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AsdlParseOptions {
    /// Bitmask of parse flags, such as [`PARSE_COPY_INPUT`].
    pub flags: u32,
    /// Reserved for future use; must be `0`.
    pub reserved: u32,
    /// Maximum total arena bytes allowed for one parse, or `0` for unlimited.
    pub max_arena_bytes: usize,
}

/// Alias for [`AsdlParseOptions`].
pub type ParseOptions = AsdlParseOptions;

impl AsdlParseOptions {
    /// Creates default parse options (zero-copy input, unlimited arena).
    #[inline]
    pub const fn new() -> Self {
        Self {
            flags: 0,
            reserved: 0,
            max_arena_bytes: 0,
        }
    }

    /// Sets or clears [`PARSE_COPY_INPUT`].
    #[inline]
    pub const fn with_copy_input(mut self, copy: bool) -> Self {
        if copy {
            self.flags |= PARSE_COPY_INPUT;
        } else {
            self.flags &= !PARSE_COPY_INPUT;
        }
        self
    }

    /// Sets the per-parse arena byte limit (`0` disables the limit).
    #[inline]
    pub const fn with_max_arena_bytes(mut self, limit: usize) -> Self {
        self.max_arena_bytes = limit;
        self
    }

    /// Returns `true` if [`PARSE_COPY_INPUT`] is set.
    #[inline]
    pub const fn copy_input(self) -> bool {
        (self.flags & PARSE_COPY_INPUT) != 0
    }
}

/// Structured parse failure returned by fallible dialect parse helpers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Parse status reported by the dialect library.
    pub status: ParseStatus,
    /// Diagnostics reported by the parse session.
    pub diagnostics: Vec<Diagnostic>,
}

impl ParseError {
    /// Returns the parse status.
    #[inline]
    pub const fn status(&self) -> ParseStatus {
        self.status
    }

    /// Returns all diagnostics from this failed parse.
    #[inline]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Returns the first diagnostic message, or a default status label if none exist.
    pub fn message(&self) -> &str {
        self.diagnostics
            .first()
            .map(|d| d.message.as_str())
            .unwrap_or_else(|| match self.status {
                ParseStatus::Ok => "ok",
                ParseStatus::Error => "parse error",
                ParseStatus::AllocLimit => "arena allocation limit exceeded",
                ParseStatus::InvalidUtf8 => "input is not UTF-8",
                ParseStatus::InvalidInput => "invalid parse input",
                ParseStatus::Panic => "panic in parse",
            })
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.diagnostics.is_empty() {
            return write!(f, "{}", self.status);
        }
        for (i, d) in self.diagnostics.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            f.write_str(&d.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}

/// Conversion from an error value into diagnostics for [`ArenaParseFn`].
pub trait IntoDiagnostics {
    /// Converts this value into one or more [`Diagnostic`] entries.
    fn into_diagnostics(self) -> Vec<Diagnostic>;
}

impl IntoDiagnostics for String {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        vec![Diagnostic::error(self)]
    }
}

impl IntoDiagnostics for &'static str {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        vec![Diagnostic::error(self)]
    }
}

impl IntoDiagnostics for Diagnostic {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        vec![self]
    }
}

impl IntoDiagnostics for Vec<Diagnostic> {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        self
    }
}

/// Full parse output for parsers that emit warnings or error-recovered partial trees.
#[derive(Debug)]
pub struct ParseOutput<'a, R> {
    /// Parse status (`ParseStatus::Ok` or `ParseStatus::Error`).
    pub status: ParseStatus,
    /// Root node produced by the parser, or `None` when no tree was built.
    pub root: Option<R>,
    /// Diagnostics emitted during parsing.
    pub diagnostics: Vec<Diagnostic>,
    _marker: PhantomData<&'a ()>,
}

impl<'a, R> ParseOutput<'a, R> {
    /// Creates a clean parse output with `root` and no diagnostics.
    #[inline]
    pub fn ok(root: R) -> Self {
        Self {
            status: ParseStatus::Ok,
            root: Some(root),
            diagnostics: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// Creates a successful parse output with `root` and non-fatal diagnostics.
    #[inline]
    pub fn with_warnings(root: R, diagnostics: impl IntoDiagnostics) -> Self {
        Self {
            status: ParseStatus::Ok,
            root: Some(root),
            diagnostics: diagnostics.into_diagnostics(),
            _marker: PhantomData,
        }
    }

    /// Creates an error-recovered parse output with a partial `root` and error diagnostics.
    #[inline]
    pub fn partial(root: R, diagnostics: impl IntoDiagnostics) -> Self {
        Self {
            status: ParseStatus::Error,
            root: Some(root),
            diagnostics: diagnostics.into_diagnostics(),
            _marker: PhantomData,
        }
    }

    /// Creates a failed parse output with no tree and one or more diagnostics.
    #[inline]
    pub fn error(diagnostics: impl IntoDiagnostics) -> Self {
        Self {
            status: ParseStatus::Error,
            root: None,
            diagnostics: diagnostics.into_diagnostics(),
            _marker: PhantomData,
        }
    }
}

/// Conversion from a parser return value into raw parse session fields for [`ArenaParseFn`].
pub trait IntoParseOutput<'a> {
    /// Static schema descriptor of the AST root type.
    const SCHEMA: &'static FlatSchema;
    /// Root type index in `SCHEMA`.
    const ROOT_TYPE: u16;

    /// Converts this parser return value into `(status, optional_root_ptr, diagnostics)`.
    fn into_parse_output(self) -> (ParseStatus, Option<*const u8>, Vec<Diagnostic>);
}

impl<'a, R, E> IntoParseOutput<'a> for Result<R, E>
where
    R: ArenaRootRef<'a>,
    E: IntoDiagnostics,
{
    const SCHEMA: &'static FlatSchema = R::SCHEMA;
    const ROOT_TYPE: u16 = R::TYPE_INDEX;

    #[inline]
    fn into_parse_output(self) -> (ParseStatus, Option<*const u8>, Vec<Diagnostic>) {
        match self {
            Ok(root) => (ParseStatus::Ok, Some(root.into_root_ptr()), Vec::new()),
            Err(err) => (ParseStatus::Error, None, err.into_diagnostics()),
        }
    }
}

impl<'a, R> IntoParseOutput<'a> for ParseOutput<'a, R>
where
    R: ArenaRootRef<'a>,
{
    const SCHEMA: &'static FlatSchema = R::SCHEMA;
    const ROOT_TYPE: u16 = R::TYPE_INDEX;

    #[inline]
    fn into_parse_output(self) -> (ParseStatus, Option<*const u8>, Vec<Diagnostic>) {
        (self.status, self.root.map(ArenaRootRef::into_root_ptr), self.diagnostics)
    }
}

// ---------------------------------------------------------------------------
// Scalar and small-record boundary types
// ---------------------------------------------------------------------------

/// Optional boolean value in the flat C ABI layout.
#[repr(transparent)]
#[derive(Clone, Copy, Eq)]
pub struct OptBool {
    /// Encoded boolean value (`0` for `false`, `1` for `true`, or [`NONE_U8`] for `None`).
    pub value: u8,
}

impl OptBool {
    /// The `None` sentinel for an optional boolean field.
    pub const NONE: Self = OptBool { value: NONE_U8 };

    /// Wraps `value` as a present optional boolean.
    #[inline]
    pub const fn some(value: bool) -> Self {
        OptBool { value: value as u8 }
    }

    /// Returns `true` if this value holds the `None` sentinel.
    #[inline]
    pub const fn is_none(self) -> bool {
        self.value == NONE_U8
    }

    /// Returns `true` if a boolean value is present.
    #[inline]
    pub const fn is_some(self) -> bool {
        self.value != NONE_U8
    }

    /// Returns `Some(bool)` when present, or `None` when absent.
    #[inline]
    pub const fn get(self) -> Option<bool> {
        if self.value == NONE_U8 {
            None
        } else {
            Some(self.value != 0)
        }
    }
}

impl Default for OptBool {
    #[inline]
    fn default() -> Self {
        Self::NONE
    }
}

impl PartialEq for OptBool {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl std::hash::Hash for OptBool {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.get().hash(state);
    }
}

impl std::fmt::Debug for OptBool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.get(), f)
    }
}

impl From<Option<bool>> for OptBool {
    #[inline]
    fn from(v: Option<bool>) -> Self {
        match v {
            Some(value) => Self::some(value),
            None => Self::NONE,
        }
    }
}

impl Sexpr for OptBool {
    fn write_sexpr(&self, out: &mut String) {
        self.get().write_sexpr(out);
    }
}

/// Optional byte (`u8`) value in the flat C ABI layout.
#[repr(C)]
#[derive(Clone, Copy, Eq)]
pub struct OptByte {
    /// Non-zero when a byte value is present, or `0` for `None`.
    pub is_some: u8,
    /// Byte payload when `is_some` is not zero.
    pub value: u8,
}

impl OptByte {
    /// The `None` value for an optional byte field.
    pub const NONE: Self = OptByte {
        is_some: 0,
        value: 0,
    };

    /// Wraps `value` as a present optional byte.
    #[inline]
    pub const fn some(value: u8) -> Self {
        OptByte { is_some: 1, value }
    }

    /// Returns `true` if this value is `None`.
    #[inline]
    pub const fn is_none(self) -> bool {
        self.is_some == 0
    }

    /// Returns `true` if a byte value is present.
    #[inline]
    pub const fn is_some(self) -> bool {
        self.is_some != 0
    }

    /// Returns `Some(value)` when `is_some` is not zero, or `None` when zero.
    #[inline]
    pub const fn get(self) -> Option<u8> {
        if self.is_some == 0 {
            None
        } else {
            Some(self.value)
        }
    }
}

impl Default for OptByte {
    #[inline]
    fn default() -> Self {
        Self::NONE
    }
}

impl PartialEq for OptByte {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl std::hash::Hash for OptByte {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.get().hash(state);
    }
}

impl std::fmt::Debug for OptByte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.get(), f)
    }
}

impl From<Option<u8>> for OptByte {
    #[inline]
    fn from(v: Option<u8>) -> Self {
        match v {
            Some(value) => Self::some(value),
            None => Self::NONE,
        }
    }
}

impl Sexpr for OptByte {
    fn write_sexpr(&self, out: &mut String) {
        self.get().write_sexpr(out);
    }
}

/// Optional 32-bit signed integer (`i32`) value in the flat C ABI layout.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct OptInt {
    /// Integer payload, or [`NONE_I32`] for `None`.
    pub value: i32,
}

/// Optional 64-bit signed integer (`i64`) value in the flat C ABI layout.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct OptLong {
    /// 64-bit integer payload, or [`NONE_I64`] for `None`.
    pub value: i64,
}

macro_rules! opt_scalar {
    ($t:ident, $v:ty, $none:ident) => {
        impl $t {
            /// The `None` sentinel for this optional scalar type.
            pub const NONE: Self = $t { value: $none };

            /// Wraps `value` as a present optional scalar.
            #[inline]
            pub const fn some(value: $v) -> Self {
                debug_assert!(value != $none, "value collides with NONE sentinel");
                $t { value }
            }

            /// Returns `true` if this value holds the `None` sentinel.
            #[inline]
            pub const fn is_none(self) -> bool {
                self.value == $none
            }

            /// Returns `true` if a value is present.
            #[inline]
            pub const fn is_some(self) -> bool {
                self.value != $none
            }

            /// Returns `Some(value)` when present, or `None` when absent.
            #[inline]
            pub const fn get(self) -> Option<$v> {
                if self.value == $none {
                    None
                } else {
                    Some(self.value)
                }
            }
        }

        impl Default for $t {
            #[inline]
            fn default() -> Self {
                Self::NONE
            }
        }

        impl From<Option<$v>> for $t {
            #[inline]
            fn from(v: Option<$v>) -> Self {
                match v {
                    Some(value) => Self::some(value),
                    None => Self::NONE,
                }
            }
        }

        impl std::fmt::Debug for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Debug::fmt(&self.get(), f)
            }
        }

        impl Sexpr for $t {
            fn write_sexpr(&self, out: &mut String) {
                self.get().write_sexpr(out);
            }
        }
    };
}

opt_scalar!(OptInt, i32, NONE_I32);
opt_scalar!(OptLong, i64, NONE_I64);

/// Marker trait for `#[repr(u8)]` ASDL simple sum enums.
pub trait SimpleSum: Copy + Eq {
    /// Converts this variant into its `u8` discriminant (`0..255`).
    fn into_u8(self) -> u8;

    /// Converts a `u8` discriminant back into a variant, or returns `None` if invalid.
    fn from_u8(v: u8) -> Option<Self>;
}

/// Optional 1-byte wrapper for a `#[repr(u8)]` [`SimpleSum`] enum.
///
/// Stores [`NONE_U8`] (`0xFF`) for `None`, and the variant discriminant `0..254` for `Some`.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct OptEnum<T: SimpleSum> {
    raw: u8,
    _marker: PhantomData<T>,
}

impl<T: SimpleSum> OptEnum<T> {
    /// The `None` sentinel for an optional simple sum field.
    pub const NONE: Self = Self {
        raw: NONE_U8,
        _marker: PhantomData,
    };

    /// Wraps `value` as a present optional simple sum.
    #[inline]
    pub fn some(value: T) -> Self {
        let raw = value.into_u8();
        debug_assert_ne!(raw, NONE_U8, "simple sum discriminant collides with NONE_U8");
        Self {
            raw,
            _marker: PhantomData,
        }
    }

    /// Returns `true` if this value holds the `None` sentinel.
    #[inline]
    pub const fn is_none(self) -> bool {
        self.raw == NONE_U8
    }

    /// Returns `true` if a variant is present.
    #[inline]
    pub const fn is_some(self) -> bool {
        self.raw != NONE_U8
    }

    /// Returns `Some(variant)` when present, or `None` when absent.
    #[inline]
    pub fn get(self) -> Option<T> {
        if self.raw == NONE_U8 {
            None
        } else {
            T::from_u8(self.raw)
        }
    }

    /// Returns the encoded discriminant byte, or [`NONE_U8`] for `None`.
    #[inline]
    pub const fn raw(self) -> u8 {
        self.raw
    }
}

impl<T: SimpleSum> Default for OptEnum<T> {
    #[inline]
    fn default() -> Self {
        Self::NONE
    }
}

impl<T: SimpleSum> From<Option<T>> for OptEnum<T> {
    #[inline]
    fn from(value: Option<T>) -> Self {
        match value {
            Some(v) => Self::some(v),
            None => Self::NONE,
        }
    }
}

impl<T: SimpleSum + std::fmt::Debug> std::fmt::Debug for OptEnum<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.get(), f)
    }
}

impl<T: SimpleSum + Sexpr> Sexpr for OptEnum<T> {
    fn write_sexpr(&self, out: &mut String) {
        self.get().write_sexpr(out);
    }
}

/// Marker trait naming the ASDL target type of a [`PortRef`] or [`OptPortRef`].
pub trait PortTarget {
    /// ASDL type name (for example `"expr"` or `"data_type"`).
    const TYPE_NAME: &'static str;
    /// Dense slot index in the generated port table.
    const INDEX: usize;
}

/// Opaque non-null pointer to a child AST node of target type `T` across a `@stable` boundary.
///
/// Convert this value to a [`Node`] cursor with [`Tree::port_node`] or [`TreeView::port_node`].
#[repr(transparent)]
pub struct PortRef<'t, T: ?Sized = ()> {
    ptr: NonNull<u8>,
    _marker: PhantomData<(&'t (), *const T)>,
}

// SAFETY: `PortRef<'t, T>` is an immutable pointer into a frozen tree alive for `'t`.
unsafe impl<T: ?Sized> Send for PortRef<'_, T> {}
// SAFETY: See the `Send` implementation.
unsafe impl<T: ?Sized> Sync for PortRef<'_, T> {}

impl<T: ?Sized> Clone for PortRef<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for PortRef<'_, T> {}

impl<T: ?Sized> PartialEq for PortRef<'_, T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.ptr == other.ptr
    }
}

impl<T: ?Sized> Eq for PortRef<'_, T> {}

impl<T: ?Sized> std::hash::Hash for PortRef<'_, T> {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.ptr.hash(state);
    }
}

impl<'t, T: ?Sized> PortRef<'t, T> {
    /// Returns the raw address of the referenced node.
    #[inline]
    pub const fn as_ptr(self) -> *const u8 {
        self.ptr.as_ptr().cast_const()
    }
}

impl<T: ?Sized> std::fmt::Debug for PortRef<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PortRef").field(&self.ptr).finish()
    }
}

/// Optional opaque pointer to a child AST node of target type `T` across a `@stable` boundary.
///
/// A null pointer represents `None`. Convert this value to `Option<Node>` with
/// [`Tree::opt_port_node`] or [`TreeView::opt_port_node`].
#[repr(transparent)]
pub struct OptPortRef<'t, T: ?Sized = ()> {
    ptr: *const u8,
    _marker: PhantomData<(Option<&'t ()>, *const T)>,
}

// SAFETY: `OptPortRef<'t, T>` is an immutable optional pointer into a frozen tree alive for `'t`.
unsafe impl<T: ?Sized> Send for OptPortRef<'_, T> {}
// SAFETY: See the `Send` implementation.
unsafe impl<T: ?Sized> Sync for OptPortRef<'_, T> {}

impl<T: ?Sized> Clone for OptPortRef<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for OptPortRef<'_, T> {}

impl<T: ?Sized> PartialEq for OptPortRef<'_, T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.ptr == other.ptr
    }
}

impl<T: ?Sized> Eq for OptPortRef<'_, T> {}

impl<T: ?Sized> std::hash::Hash for OptPortRef<'_, T> {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.ptr.hash(state);
    }
}

impl<'t, T: ?Sized> OptPortRef<'t, T> {
    /// The absent (`None`) port reference.
    pub const NONE: Self = Self {
        ptr: ptr::null(),
        _marker: PhantomData,
    };

    /// Returns `true` if this port reference is `None`.
    #[inline]
    pub const fn is_none(self) -> bool {
        self.ptr.is_null()
    }

    /// Returns `true` if this port reference is `Some`.
    #[inline]
    pub const fn is_some(self) -> bool {
        !self.ptr.is_null()
    }

    /// Returns `Some(PortRef)` when present, or `None` when null.
    #[inline]
    pub const fn get(self) -> Option<PortRef<'t, T>> {
        match NonNull::new(self.ptr.cast_mut()) {
            Some(ptr) => Some(PortRef {
                ptr,
                _marker: PhantomData,
            }),
            None => None,
        }
    }

    /// Returns the raw pointer, or null when `None`.
    #[inline]
    pub const fn as_ptr(self) -> *const u8 {
        self.ptr
    }
}

impl<T: ?Sized> Default for OptPortRef<'_, T> {
    #[inline]
    fn default() -> Self {
        Self::NONE
    }
}

impl<T: ?Sized> std::fmt::Debug for OptPortRef<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.get(), f)
    }
}

// ---------------------------------------------------------------------------
// Descriptor types: dialect metadata and runtime schema-as-data
// ---------------------------------------------------------------------------

/// A string slice in the schema string table (`FlatSchema::strings`), stored as `{off, len}`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatName {
    /// Byte offset into `FlatSchema::strings`.
    pub off: u16,
    /// Byte length of the UTF-8 string.
    pub len: u16,
}

/// Encoding descriptor for fields and sequence elements.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatEnc {
    /// A `bool` byte (`0` or `1`).
    Bool = 0,
    /// A `u8` byte value.
    Byte = 1,
    /// An `i32` integer value.
    Int = 2,
    /// An `i64` integer value.
    Long = 3,
    /// A `u8` discriminant of the simple sum `type_index`.
    SimpleSum = 4,
    /// An [`ArenaStr`] slice.
    Str = 5,
    /// A non-null thin pointer (`&'a T`) to a product or compound sum node.
    Node = 6,
    /// A plain product embedded inline by value at `base + offset`.
    InlineNode = 7,
    /// An [`OptBool`].
    OptBool = 8,
    /// An [`OptByte`].
    OptByte = 9,
    /// An [`OptInt`].
    OptInt = 10,
    /// An [`OptLong`].
    OptLong = 11,
    /// An [`OptEnum`] byte (`NONE_U8` for `None`).
    OptSimpleSum = 12,
    /// An [`OptStr`] slice (null pointer for `None`).
    OptStr = 13,
    /// A nullable thin pointer (`Option<&'a T>`) to a product or compound sum node.
    OptNode = 14,
    /// An [`ArenaList`](crate::ArenaList) of the element type `type_index`.
    Seq = 15,
}

impl FlatEnc {
    /// Converts a raw `u8` byte into a [`FlatEnc`], or `None` if unknown.
    pub fn from_u8(v: u8) -> Option<FlatEnc> {
        Some(match v {
            0 => FlatEnc::Bool,
            1 => FlatEnc::Byte,
            2 => FlatEnc::Int,
            3 => FlatEnc::Long,
            4 => FlatEnc::SimpleSum,
            5 => FlatEnc::Str,
            6 => FlatEnc::Node,
            7 => FlatEnc::InlineNode,
            8 => FlatEnc::OptBool,
            9 => FlatEnc::OptByte,
            10 => FlatEnc::OptInt,
            11 => FlatEnc::OptLong,
            12 => FlatEnc::OptSimpleSum,
            13 => FlatEnc::OptStr,
            14 => FlatEnc::OptNode,
            15 => FlatEnc::Seq,
            _ => return None,
        })
    }
}

/// The kind of a schema type, stored as `u8` like [`FlatEnc`].
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatTypeKind {
    /// A builtin scalar or text type: `bool`, `byte`, `int`, `long`, `identifier`, `string`.
    Builtin = 0,
    /// A sum whose constructors are all fieldless.
    SimpleSum = 1,
    /// A product type.
    Product = 2,
    /// A sum with at least one payload-carrying constructor.
    Sum = 3,
}

impl FlatTypeKind {
    /// Converts a raw `u8` byte into a [`FlatTypeKind`], or `None` if unknown.
    pub fn from_u8(v: u8) -> Option<FlatTypeKind> {
        Some(match v {
            0 => FlatTypeKind::Builtin,
            1 => FlatTypeKind::SimpleSum,
            2 => FlatTypeKind::Product,
            3 => FlatTypeKind::Sum,
            _ => return None,
        })
    }
}

/// One field of a constructor payload or product record.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatFieldInfo {
    /// Field name in the ASDL specification.
    pub name: FlatName,
    /// Byte offset of the field within its record.
    pub offset: u16,
    /// Type index in `FlatSchema::types` for every field encoding, including builtins.
    pub type_index: u16,
    /// A [`FlatEnc`] value.
    pub enc: u8,
    /// Bitmask of field flags ([`FIELD_FLAG_ATTR`] for ASDL `attributes (...)` fields).
    pub flags: u8,
}

impl FlatFieldInfo {
    /// Returns `true` if this field was declared in an ASDL `attributes (...)` clause.
    #[inline]
    pub const fn is_attr(self) -> bool {
        (self.flags & FIELD_FLAG_ATTR) != 0
    }
}

/// One constructor of a sum (compound or simple).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatCtorInfo {
    /// Constructor name in the ASDL specification.
    pub name: FlatName,
    /// Tag value within its sum.
    pub tag: u16,
    /// Owning sum index in the type table.
    pub type_index: u16,
    /// Byte size of the constructor payload struct, or [`NONE_U16`] for bare and simple-sum variants.
    pub payload_size: u16,
    /// Start index in `FlatSchema::fields` for this constructor.
    pub field_off: u16,
    /// Number of fields for this constructor.
    pub field_count: u16,
}

/// One type of the schema.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatTypeInfo {
    /// Type name in the ASDL specification.
    pub name: FlatName,
    /// A [`FlatTypeKind`] value.
    pub kind: u8,
    /// The [`FlatEnc`] of a value of this type when it appears as a field or sequence element.
    pub enc: u8,
    /// Byte size of the product record, or `0` for non-product types.
    pub record_size: u16,
    /// Byte alignment of the product record, or `0` for non-product types.
    pub record_align: u8,
    /// Bitmask of type flags ([`TYPE_FLAG_STABLE`] for `@stable` types).
    pub flags: u8,
    /// Start index in `FlatSchema::ctors` for sum types, or `0` otherwise.
    pub ctor_off: u16,
    /// Number of constructors for sum types, or `0` for products and builtins.
    pub ctor_count: u16,
    /// Start index in `FlatSchema::fields` for product types, or `0` otherwise.
    pub field_off: u16,
    /// Number of fields for product types, or `0` otherwise.
    pub field_count: u16,
}

impl FlatTypeInfo {
    /// Returns `true` if this type is annotated with `@stable`.
    #[inline]
    pub const fn is_stable(self) -> bool {
        (self.flags & TYPE_FLAG_STABLE) != 0
    }
}

/// The schema of an exported ASDL tree.
///
/// Embedded as static data on the dialect library side so the host can inspect
/// trees through [`Tree`] and [`Node`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FlatSchema {
    /// Layout version of the `dbt-asdl` boundary descriptors ([`RUNTIME_ABI_VERSION`]).
    pub runtime_abi_version: u32,
    /// Schema ABI version from the `.asdl` specification (`ABI_VERSION`).
    pub abi_version: u32,
    /// 64-bit FNV-1a hash of the source `.asdl` bytes.
    pub schema_hash: u64,
    /// Byte length of `strings`.
    pub strings_len: u32,
    /// Number of entries in `types`.
    pub type_count: u16,
    /// Number of entries in `ctors`.
    pub ctor_count: u16,
    /// Number of entries in `fields`.
    pub field_count: u16,
    /// ASDL module name (`module <Name>`), interned in `strings`.
    pub module_name: FlatName,
    /// Reserved schema flags; must be `0`.
    pub flags: u16,
    /// Pointer to the schema static UTF-8 string pool.
    pub strings: *const u8,
    /// Pointer to the schema type descriptor table.
    pub types: *const FlatTypeInfo,
    /// Pointer to the schema constructor descriptor table.
    pub ctors: *const FlatCtorInfo,
    /// Pointer to the schema field descriptor table.
    pub fields: *const FlatFieldInfo,
}

impl FlatSchema {
    /// Resolves `name` to a string slice in this schema string pool.
    ///
    /// # Safety
    /// This schema must have passed [`validate_schema`], and `name` must be in bounds of
    /// `self.strings`.
    pub unsafe fn resolve_name(&self, name: FlatName) -> &str {
        if name.len == 0 {
            return "";
        }
        unsafe {
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(
                self.strings.add(name.off as usize),
                name.len as usize,
            ))
        }
    }

    /// Resolves `self.module_name` in this schema string pool.
    ///
    /// # Safety
    /// This schema must have passed [`validate_schema`].
    pub unsafe fn module_name(&self) -> &str {
        unsafe { self.resolve_name(self.module_name) }
    }
}

/// A parsed arena tree envelope exported across the C ABI.
#[repr(C)]
pub struct FlatTree {
    /// Parse session status code (`STATUS_*`).
    pub status: u32,
    /// Type index of the root node in `schema.types`, or [`NONE_U16`] when no tree was built.
    pub root_type: u16,
    /// Bitmask of tree flags ([`TREE_FLAG_COPIED_INPUT`]).
    pub flags: u16,
    /// Direct pointer to the root node record in the arena, or null when no tree was built.
    pub root_ptr: *const u8,
    /// Pointer to the static schema descriptor of the library.
    pub schema: *const FlatSchema,
    /// Pointer to `diagnostic_count` [`AsdlDiagnostic`] entries, or null when `diagnostic_count == 0`.
    pub diagnostics: *const AsdlDiagnostic,
    /// Number of diagnostic entries attached to this parse session.
    pub diagnostic_count: usize,
    /// Library-side destructor that frees this envelope and its arena.
    pub release: unsafe extern "C" fn(*mut FlatTree),
}

#[repr(C)]
pub(crate) struct ArenaTreeOwner {
    pub flat: FlatTree,
    pub arena: Option<Arena>,
    pub inline_diag: AsdlDiagnostic,
}

const _: () = assert!(std::mem::offset_of!(ArenaTreeOwner, flat) == 0);

unsafe extern "C" fn release_arena_tree(tree: *mut FlatTree) {
    if !tree.is_null() {
        // SAFETY: `tree` comes from `Box::into_raw(Box::new(ArenaTreeOwner { ... }))`
        // and `flat` is at offset 0 of `ArenaTreeOwner`.
        unsafe {
            drop(Box::from_raw(tree.cast::<ArenaTreeOwner>()));
        }
    }
}

/// Marker trait implemented by generated code for every product and compound sum root type.
///
/// # Safety
/// `TYPE_INDEX` and `SCHEMA` must describe the exact `#[repr(C)]` layout of `Self`, and
/// `ref_to_ptr` / `ptr_to_ref` must round-trip valid pointers to `Self`.
pub unsafe trait ArenaRoot {
    /// Borrowed root reference type with lifetime `'a` (for example `arena::FileRef<'a>`).
    type Ref<'a>: Copy;
    /// Type index of this root in `SCHEMA`.
    const TYPE_INDEX: u16;
    /// Static schema descriptor for this generated AST.
    const SCHEMA: &'static FlatSchema;
    /// Converts a root reference into a raw pointer for [`FlatTree::root_ptr`].
    fn ref_to_ptr(r: Self::Ref<'_>) -> *const u8;
    /// Reconstructs a root reference from a validated [`FlatTree::root_ptr`].
    ///
    /// # Safety
    /// `ptr` must point to a valid, properly aligned value of this root type alive for `'t`.
    unsafe fn ptr_to_ref<'t>(ptr: *const u8) -> Self::Ref<'t>;
}

/// Reference to an [`ArenaRoot`] value returned by an exported parser function.
///
/// # Safety
/// `TYPE_INDEX` and `SCHEMA` must match the node addressed by `into_root_ptr`.
pub unsafe trait ArenaRootRef<'a> {
    /// Type index of the referenced root in `SCHEMA`.
    const TYPE_INDEX: u16;
    /// Static schema descriptor for this generated AST.
    const SCHEMA: &'static FlatSchema;
    /// Converts this reference into a raw pointer for [`FlatTree::root_ptr`].
    fn into_root_ptr(self) -> *const u8;
}

// SAFETY: `T: ArenaRoot` guarantees the layout, `TYPE_INDEX`, and `SCHEMA`.
unsafe impl<'a, T: ArenaRoot + 'a> ArenaRootRef<'a> for &'a T {
    const TYPE_INDEX: u16 = T::TYPE_INDEX;
    const SCHEMA: &'static FlatSchema = T::SCHEMA;

    #[inline]
    fn into_root_ptr(self) -> *const u8 {
        ptr::from_ref(self).cast::<u8>()
    }
}

// SAFETY: `T: ArenaRoot` guarantees the layout, `TYPE_INDEX`, and `SCHEMA`.
unsafe impl<'a, T: ArenaRoot + 'a> ArenaRootRef<'a> for &'a mut T {
    const TYPE_INDEX: u16 = T::TYPE_INDEX;
    const SCHEMA: &'static FlatSchema = T::SCHEMA;

    #[inline]
    fn into_root_ptr(self) -> *const u8 {
        ptr::from_ref(self).cast::<u8>()
    }
}

/// Higher-ranked parser callback accepted by [`parse_entry`] and [`crate::export_sql_dialect!`].
pub trait ArenaParseFn<'a> {
    /// Static schema descriptor of the AST root type produced by this parser.
    const SCHEMA: &'static FlatSchema;

    /// Parses `sql` into `arena` and returns `(status, root_ptr, root_type, diagnostics)`.
    fn call_parse(
        self,
        arena: &'a Arena,
        sql: &'a str,
    ) -> (ParseStatus, Option<*const u8>, u16, Vec<Diagnostic>);
}

impl<'a, F, Out> ArenaParseFn<'a> for F
where
    F: FnOnce(&'a Arena, &'a str) -> Out,
    Out: IntoParseOutput<'a>,
{
    const SCHEMA: &'static FlatSchema = Out::SCHEMA;

    #[inline]
    fn call_parse(
        self,
        arena: &'a Arena,
        sql: &'a str,
    ) -> (ParseStatus, Option<*const u8>, u16, Vec<Diagnostic>) {
        let (status, root_ptr, diagnostics) = self(arena, sql).into_parse_output();
        (status, root_ptr, Out::ROOT_TYPE, diagnostics)
    }
}

/// Loaded dialect library descriptor containing metadata and the parse entry point.
#[repr(C)]
pub struct FlatDialect {
    /// Dialect identifier name in static UTF-8 storage.
    pub name: AsdlStr,
    /// Dialect library version string in static UTF-8 storage.
    pub dialect_version: AsdlStr,
    /// Pointer to the static schema descriptor of the library.
    pub schema: *const FlatSchema,
    /// Synchronous parse entry point of the dialect library.
    pub parse: FlatParseFn,
}

impl FlatDialect {
    /// Returns the dialect identifier name.
    pub fn name(&self) -> &str {
        unsafe { self.name.as_str() }
    }

    /// Returns the dialect library version string.
    pub fn dialect_version(&self) -> &str {
        unsafe { self.dialect_version.as_str() }
    }
}

/// Bundle of dialect descriptors exported under one C symbol for dynamic discovery.
#[repr(C)]
pub struct FlatDialectBundle {
    /// Layout version of the `dbt-asdl` boundary descriptors ([`RUNTIME_ABI_VERSION`]).
    pub runtime_abi_version: u32,
    /// Number of entries in `dialects`.
    pub count: u32,
    /// Pointer to `count` static [`FlatDialect`] descriptor pointers.
    pub dialects: *const *const FlatDialect,
}

impl FlatDialectBundle {
    /// Returns the raw slice of dialect descriptor pointers.
    ///
    /// # Safety
    /// If `self.count > 0`, `self.dialects` must point to `self.count` valid descriptor pointers.
    pub unsafe fn dialects_slice(&self) -> &[*const FlatDialect] {
        if self.count == 0 || self.dialects.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.dialects, self.count as usize) }
        }
    }

    /// Looks up a dialect descriptor by identifier `name`.
    ///
    /// Returns `None` if `runtime_abi_version` does not match [`RUNTIME_ABI_VERSION`] or if
    /// no dialect matches `name`.
    ///
    /// # Safety
    /// Every non-null entry in `self.dialects` must point to a valid [`FlatDialect`].
    pub unsafe fn lookup(&self, name: &str) -> Option<&FlatDialect> {
        if self.runtime_abi_version != RUNTIME_ABI_VERSION {
            return None;
        }
        for &ptr in unsafe { self.dialects_slice() } {
            if !ptr.is_null() {
                let d = unsafe { &*ptr };
                if d.name() == name {
                    return Some(d);
                }
            }
        }
        None
    }
}

/// Exported C ABI parse entry point.
///
/// Reads `src[..src_len]` synchronously and returns a non-null [`FlatTree`] session envelope.
/// When `options` is null, defaults apply (zero-copy input borrowing, unlimited arena).
/// If `options` sets [`PARSE_COPY_INPUT`], the returned tree owns a copy of `src` in its arena.
/// Otherwise, the caller must keep `src` valid and unchanged until `release(tree)` returns.
pub type FlatParseFn = unsafe extern "C" fn(
    src: *const u8,
    src_len: usize,
    options: *const AsdlParseOptions,
) -> *mut FlatTree;

// SAFETY: Descriptor tables are static rodata in a load-once library.
unsafe impl Sync for FlatSchema {}
// SAFETY: See the `FlatSchema` implementation.
unsafe impl Sync for FlatDialect {}
// SAFETY: See the `FlatSchema` implementation.
unsafe impl Send for FlatDialectBundle {}
// SAFETY: See the `FlatSchema` implementation.
unsafe impl Sync for FlatDialectBundle {}

/// Expected descriptor for one field of a `@stable` type or inline plain product.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsdlExpectedField {
    /// Expected ASDL field name.
    pub name: AsdlStr,
    /// Expected ASDL target type name.
    pub type_name: AsdlStr,
    /// Expected byte offset inside the owning record.
    pub offset: u16,
    /// Expected field storage encoding ([`FlatEnc`]).
    pub enc: u8,
    /// Expected field flag bitmask ([`FIELD_FLAG_ATTR`] or `0`).
    pub flags: u8,
    /// Expected element type encoding when `enc` is [`FlatEnc::Seq`], or [`NONE_U8`].
    pub elem_enc: u8,
}

// SAFETY: `AsdlExpectedField` holds immutable static descriptor pointers.
unsafe impl Send for AsdlExpectedField {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for AsdlExpectedField {}

/// Expected descriptor for one constructor of a `@stable` sum or referenced simple sum.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsdlExpectedCtor {
    /// Expected PascalCase constructor name.
    pub name: AsdlStr,
    /// Expected variant discriminant tag.
    pub tag: u16,
    /// Expected payload size in bytes, or [`NONE_U16`] for bare or simple-sum variants.
    pub payload_size: u16,
    /// Expected number of fields in `fields`.
    pub field_count: u16,
    /// Pointer to `field_count` expected fields, or null when `field_count` is `0`.
    pub fields: *const AsdlExpectedField,
}

// SAFETY: `AsdlExpectedCtor` holds immutable static descriptor pointers.
unsafe impl Send for AsdlExpectedCtor {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for AsdlExpectedCtor {}

/// Expected descriptor for one `@stable` type, transitive inline product, or referenced simple sum.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsdlExpectedType {
    /// Expected ASDL type name.
    pub name: AsdlStr,
    /// Expected type kind ([`FlatTypeKind`]).
    pub kind: u8,
    /// Expected type encoding ([`FlatEnc`]).
    pub enc: u8,
    /// Expected product record size in bytes, or `0` for non-product types.
    pub record_size: u16,
    /// Expected product record alignment in bytes, or `0` for non-product types.
    pub record_align: u8,
    /// Required type flags ([`TYPE_FLAG_STABLE`] for `@stable` types, or `0`).
    pub flags: u8,
    /// Expected constructor count for sum types, or `0` for products.
    pub ctor_count: u16,
    /// Expected field count for product types, or `0` for sums.
    pub field_count: u16,
    /// Pointer to `ctor_count` expected constructors, or null when `ctor_count` is `0`.
    pub ctors: *const AsdlExpectedCtor,
    /// Pointer to `field_count` expected fields, or null when `field_count` is `0`.
    pub fields: *const AsdlExpectedField,
}

// SAFETY: `AsdlExpectedType` holds immutable static descriptor pointers.
unsafe impl Send for AsdlExpectedType {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for AsdlExpectedType {}

/// Static `@stable` subset contract emitted by a generated flat module.
#[derive(Clone, Copy, Debug)]
pub struct StableSpec<const N: usize> {
    /// Schema ABI version expected by the generated `@stable` projections.
    pub abi_version: u32,
    /// Expected descriptors for `@stable` types, inline plain products, and referenced simple sums.
    pub expected_types: &'static [AsdlExpectedType],
    /// Target ASDL type names for the generated `port` slots (`0..N`).
    pub port_type_names: &'static [AsdlStr; N],
}

/// Load-time binding table that maps dense port slots (`0..N`) to producer `type_index` values.
///
/// Use [`Tree::port_node_bound`] or [`TreeView::port_node_bound`] for `O(1)` [`PortRef`] resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortTable<const N: usize> {
    abi_version: u32,
    schema_hash: u64,
    indices: [u16; N],
}

impl<const N: usize> PortTable<N> {
    /// Validates `schema` against `spec` and resolves all port target type names once.
    ///
    /// # Safety
    /// `schema` must point to a valid [`FlatSchema`] whose pointers match its table counts.
    pub unsafe fn bind(schema: &FlatSchema, spec: &StableSpec<N>) -> Result<Self, String> {
        unsafe { validate_schema(schema, spec.abi_version)? };
        unsafe { validate_expected_types(schema, spec.expected_types)? };
        let mut indices = [0u16; N];
        unsafe { resolve_type_names(schema, spec.port_type_names, &mut indices)? };
        let types = unsafe { table(schema.types, schema.type_count as u32) };
        for (slot, &ty) in indices.iter().enumerate() {
            let kind = FlatTypeKind::from_u8(types[ty as usize].kind);
            if !matches!(kind, Some(FlatTypeKind::Product | FlatTypeKind::Sum)) {
                let name = unsafe { asdl_str_checked(spec.port_type_names[slot], "port target") }
                    .unwrap_or("<invalid>");
                return Err(format!("port target `{name}` is not a product or sum type"));
            }
        }
        Ok(Self {
            abi_version: schema.abi_version,
            schema_hash: schema.schema_hash,
            indices,
        })
    }

    /// Returns the number of bound port slots.
    #[inline]
    pub const fn len(&self) -> usize {
        N
    }

    /// Returns `true` when this table has no port slots.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        N == 0
    }

    /// Returns the schema ABI version that this table bound against.
    #[inline]
    pub const fn abi_version(&self) -> u32 {
        self.abi_version
    }

    /// Returns the schema hash that this table bound against.
    #[inline]
    pub const fn schema_hash(&self) -> u64 {
        self.schema_hash
    }

    /// Returns the resolved producer `type_index` array.
    #[inline]
    pub const fn as_slice(&self) -> &[u16; N] {
        &self.indices
    }

    /// Returns the bound producer `type_index` for `T`, or `None` if `T::INDEX >= N`.
    #[inline]
    pub fn type_index<T: PortTarget>(&self) -> Option<u16> {
        self.indices.get(T::INDEX).copied()
    }
}

impl<const N: usize> std::ops::Index<usize> for PortTable<N> {
    type Output = u16;

    #[inline]
    fn index(&self, index: usize) -> &Self::Output {
        &self.indices[index]
    }
}

// ---------------------------------------------------------------------------
// Host-side introspection
// ---------------------------------------------------------------------------

/// Reason a tree or dialect descriptor was refused at the boundary.
#[derive(Debug, PartialEq, Eq)]
pub enum AbiError {
    /// `runtime_abi_version` does not match [`RUNTIME_ABI_VERSION`].
    RuntimeAbiVersion {
        /// Runtime ABI version reported by the library or tree.
        found: u32,
        /// Runtime ABI version expected by this `dbt-asdl` build.
        expected: u32,
    },
    /// Schema `abi_version` does not match the host expected `ABI_VERSION`.
    AbiVersion {
        /// Schema ABI version reported by the library or tree.
        found: u32,
        /// Schema ABI version expected by the host.
        expected: u32,
    },
    /// The `*mut FlatTree` pointer or its root node pointer was null.
    NullTree,
    /// The `*const FlatSchema` pointer was null.
    NullSchema,
    /// A non-null `root_ptr` carried an out-of-range or non-node `root_type`.
    InvalidRootType {
        /// Root type index reported by the tree.
        root_type: u16,
        /// Number of types in the attached schema.
        type_count: u16,
    },
}

impl std::fmt::Display for AbiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AbiError::RuntimeAbiVersion { found, expected } => write!(
                f,
                "unsupported dbt-asdl runtime ABI version {found} (this host expects {expected})"
            ),
            AbiError::AbiVersion { found, expected } => {
                write!(f, "unsupported schema ABI version {found} (this host expects {expected})")
            }
            AbiError::NullTree => write!(f, "null tree"),
            AbiError::NullSchema => write!(f, "null schema"),
            AbiError::InvalidRootType {
                root_type,
                type_count,
            } => write!(f, "invalid root type index {root_type} (schema has {type_count} types)"),
        }
    }
}

impl std::error::Error for AbiError {}

/// Validates a dialect library schema descriptor once at load time.
///
/// Every `kind` and `enc` byte must decode, every product must report a non-zero
/// `record_size` and power-of-two `record_align`, and every table index must be
/// in range.
///
/// # Safety
/// `schema` must point to a valid [`FlatSchema`] whose `runtime_abi_version`
/// matches [`RUNTIME_ABI_VERSION`].
pub unsafe fn validate_schema(schema: &FlatSchema, abi_version: u32) -> Result<(), String> {
    if schema.runtime_abi_version != RUNTIME_ABI_VERSION {
        return Err(format!(
            "schema runtime_abi_version {} does not match host RUNTIME_ABI_VERSION {RUNTIME_ABI_VERSION}",
            schema.runtime_abi_version
        ));
    }
    if schema.abi_version != abi_version {
        return Err(format!(
            "schema abi_version {} does not match host abi_version {abi_version}",
            schema.abi_version
        ));
    }
    if schema.flags != 0 {
        return Err(format!("schema has unknown flags {:#x}", schema.flags));
    }
    if schema.strings_len > 0 && schema.strings.is_null() {
        return Err("null string table".to_string());
    }
    if schema.type_count > 0 && schema.types.is_null() {
        return Err("null type table".to_string());
    }
    if schema.ctor_count > 0 && schema.ctors.is_null() {
        return Err("null constructor table".to_string());
    }
    if schema.field_count > 0 && schema.fields.is_null() {
        return Err("null field table".to_string());
    }
    let strings = unsafe { table(schema.strings, schema.strings_len) };
    let types = unsafe { table(schema.types, schema.type_count as u32) };
    let ctors = unsafe { table(schema.ctors, schema.ctor_count as u32) };
    let fields = unsafe { table(schema.fields, schema.field_count as u32) };
    let _module_name = validate_name(strings, schema.module_name, "schema module_name")?;
    for (i, t) in types.iter().enumerate() {
        let name = validate_name(strings, t.name, &format!("type[{i}]"))?;
        let kind = FlatTypeKind::from_u8(t.kind)
            .ok_or_else(|| format!("type {name}: unknown kind {}", t.kind))?;
        let enc = FlatEnc::from_u8(t.enc)
            .ok_or_else(|| format!("type {name}: unknown encoding {}", t.enc))?;
        let enc_ok = matches!(
            (kind, enc),
            (FlatTypeKind::Product, FlatEnc::InlineNode | FlatEnc::Node)
                | (FlatTypeKind::Sum, FlatEnc::Node)
                | (FlatTypeKind::SimpleSum, FlatEnc::SimpleSum)
                | (
                    FlatTypeKind::Builtin,
                    FlatEnc::Bool | FlatEnc::Byte | FlatEnc::Int | FlatEnc::Long | FlatEnc::Str,
                )
        );
        if !enc_ok {
            return Err(format!("type {name}: kind {kind:?} with encoding {enc:?}"));
        }
        if (t.flags & !TYPE_FLAG_STABLE) != 0 {
            return Err(format!("type {name}: unknown flags {:#x}", t.flags));
        }
        if kind == FlatTypeKind::Builtin && t.is_stable() {
            return Err(format!("type {name}: builtin cannot be marked @stable"));
        }
        if kind == FlatTypeKind::Product {
            if t.record_size == 0 {
                return Err(format!("type {name}: product has zero record_size"));
            }
            if t.record_align == 0 || !t.record_align.is_power_of_two() {
                return Err(format!(
                    "type {name}: product has invalid record_align {}",
                    t.record_align
                ));
            }
            validate_field_range(
                name,
                strings,
                types,
                fields,
                t.field_off,
                t.field_count,
                schema.type_count,
                Some(t.record_size),
            )?;
        }
        if kind == FlatTypeKind::SimpleSum || kind == FlatTypeKind::Sum {
            if (t.ctor_off as u32) + (t.ctor_count as u32) > (schema.ctor_count as u32) {
                return Err(format!("type {name}: constructor range out of bounds"));
            }
            for j in 0..t.ctor_count {
                let c = &ctors[(t.ctor_off + j) as usize];
                let cname = validate_name(strings, c.name, &format!("type {name} ctor[{j}]"))?;
                if c.type_index != i as u16 {
                    return Err(format!("constructor {cname}: lists owning type {}", c.type_index));
                }
                if c.tag != j {
                    return Err(format!("constructor {cname}: tag {} != its position {j}", c.tag));
                }
                let owner_size = if kind == FlatTypeKind::SimpleSum {
                    if c.field_count != 0 {
                        return Err(format!(
                            "constructor {cname}: simple sum constructor has fields"
                        ));
                    }
                    if c.payload_size != NONE_U16 {
                        return Err(format!(
                            "constructor {cname}: simple sum constructor has payload_size"
                        ));
                    }
                    None
                } else {
                    if c.payload_size == 0 {
                        return Err(format!("constructor {cname}: has zero payload_size"));
                    }
                    if c.field_count > 0 && c.payload_size == NONE_U16 {
                        return Err(format!(
                            "constructor {cname}: has fields without payload_size"
                        ));
                    }
                    if c.field_count == 0 && c.payload_size != NONE_U16 {
                        return Err(format!(
                            "constructor {cname}: bare constructor has payload_size"
                        ));
                    }
                    (c.payload_size != NONE_U16).then_some(c.payload_size)
                };
                validate_field_range(
                    cname,
                    strings,
                    types,
                    fields,
                    c.field_off,
                    c.field_count,
                    schema.type_count,
                    owner_size,
                )?;
            }
        }
    }
    Ok(())
}

unsafe fn table<'a, T>(ptr: *const T, len: u32) -> &'a [T] {
    if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len as usize) }
    }
}

fn validate_name<'a>(strings: &'a [u8], name: FlatName, what: &str) -> Result<&'a str, String> {
    let start = name.off as usize;
    let end = start + name.len as usize;
    let bytes = strings
        .get(start..end)
        .ok_or_else(|| format!("{what}: name range {start}..{end} out of bounds"))?;
    std::str::from_utf8(bytes).map_err(|e| format!("{what}: name is not valid UTF-8: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn validate_field_range(
    owner: &str,
    strings: &[u8],
    types: &[FlatTypeInfo],
    fields: &[FlatFieldInfo],
    field_off: u16,
    field_count: u16,
    type_count: u16,
    owner_size: Option<u16>,
) -> Result<(), String> {
    let start = field_off as usize;
    let end = start + field_count as usize;
    let owner_fields = fields
        .get(start..end)
        .ok_or_else(|| format!("{owner}: field range {start}..{end} out of bounds"))?;
    for f in owner_fields {
        let fname = validate_name(strings, f.name, owner)?;
        let enc = FlatEnc::from_u8(f.enc)
            .ok_or_else(|| format!("{owner}.{fname}: unknown encoding {}", f.enc))?;
        if let Some(size) = owner_size
            && f.offset >= size
        {
            return Err(format!(
                "{owner}.{fname}: field offset {} exceeds owner size {size}",
                f.offset
            ));
        }
        if (f.flags & !FIELD_FLAG_ATTR) != 0 {
            return Err(format!("{owner}.{fname}: unknown flags {:#x}", f.flags));
        }
        if f.type_index >= type_count {
            return Err(format!("{owner}.{fname}: type index {} out of range", f.type_index));
        }
        let target = &types[f.type_index as usize];
        let target_kind = FlatTypeKind::from_u8(target.kind);
        let target_enc = FlatEnc::from_u8(target.enc);
        let target_ok = match enc {
            FlatEnc::Bool | FlatEnc::OptBool => {
                target_kind == Some(FlatTypeKind::Builtin) && target_enc == Some(FlatEnc::Bool)
            }
            FlatEnc::Byte | FlatEnc::OptByte => {
                target_kind == Some(FlatTypeKind::Builtin) && target_enc == Some(FlatEnc::Byte)
            }
            FlatEnc::Int | FlatEnc::OptInt => {
                target_kind == Some(FlatTypeKind::Builtin) && target_enc == Some(FlatEnc::Int)
            }
            FlatEnc::Long | FlatEnc::OptLong => {
                target_kind == Some(FlatTypeKind::Builtin) && target_enc == Some(FlatEnc::Long)
            }
            FlatEnc::Str | FlatEnc::OptStr => {
                target_kind == Some(FlatTypeKind::Builtin) && target_enc == Some(FlatEnc::Str)
            }
            FlatEnc::InlineNode => target_kind == Some(FlatTypeKind::Product),
            FlatEnc::SimpleSum | FlatEnc::OptSimpleSum => {
                target_kind == Some(FlatTypeKind::SimpleSum)
            }
            FlatEnc::Node | FlatEnc::OptNode => {
                matches!(target_kind, Some(FlatTypeKind::Product | FlatTypeKind::Sum))
            }
            FlatEnc::Seq => target_kind.is_some() && target_enc.is_some(),
        };
        if !target_ok {
            return Err(format!(
                "{owner}.{fname}: encoding {enc:?} targets incompatible type index {}",
                f.type_index
            ));
        }
    }
    Ok(())
}

unsafe fn asdl_str_checked<'a>(s: AsdlStr, what: &str) -> Result<&'a str, String> {
    if s.len == 0 {
        return Ok("");
    }
    if s.ptr.is_null() {
        return Err(format!("{what}: null string pointer"));
    }
    let bytes = unsafe { std::slice::from_raw_parts(s.ptr, s.len) };
    std::str::from_utf8(bytes).map_err(|e| format!("{what}: string is not valid UTF-8: {e}"))
}

fn validate_expected_fields(
    owner: &str,
    strings: &[u8],
    types: &[FlatTypeInfo],
    fields: &[FlatFieldInfo],
    field_off: u16,
    field_count: u16,
    expected_fields: &[AsdlExpectedField],
) -> Result<(), String> {
    if field_count as usize != expected_fields.len() {
        return Err(format!(
            "{owner}: expected {} fields, schema has {field_count}",
            expected_fields.len()
        ));
    }
    let start = field_off as usize;
    let end = start + field_count as usize;
    let actual_fields = fields
        .get(start..end)
        .ok_or_else(|| format!("{owner}: field range {start}..{end} out of bounds"))?;
    for (k, (actual, expected)) in actual_fields.iter().zip(expected_fields.iter()).enumerate() {
        let ef_name = unsafe { asdl_str_checked(expected.name, &format!("{owner} field[{k}]")) }?;
        let ef_type_name = unsafe {
            asdl_str_checked(expected.type_name, &format!("{owner}.{ef_name} target type"))
        }?;
        let actual_name = validate_name(strings, actual.name, owner)?;
        if actual_name != ef_name {
            return Err(format!(
                "{owner}: expected field[{k}] `{ef_name}`, schema has `{actual_name}`"
            ));
        }
        if actual.offset != expected.offset {
            return Err(format!(
                "{owner}.{ef_name}: expected offset {}, schema has {}",
                expected.offset, actual.offset
            ));
        }
        if actual.enc != expected.enc {
            return Err(format!(
                "{owner}.{ef_name}: expected encoding {}, schema has {}",
                expected.enc, actual.enc
            ));
        }
        if actual.flags != expected.flags {
            return Err(format!(
                "{owner}.{ef_name}: expected flags {:#x}, schema has {:#x}",
                expected.flags, actual.flags
            ));
        }
        let target = types.get(actual.type_index as usize).ok_or_else(|| {
            format!("{owner}.{ef_name}: type index {} out of range", actual.type_index)
        })?;
        let target_name = validate_name(strings, target.name, &format!("{owner}.{ef_name}"))?;
        if target_name != ef_type_name {
            return Err(format!(
                "{owner}.{ef_name}: expected target type `{ef_type_name}`, schema has `{target_name}`"
            ));
        }
        if expected.enc == FlatEnc::Seq as u8 && target.enc != expected.elem_enc {
            return Err(format!(
                "{owner}.{ef_name}: expected sequence element encoding {}, schema has {}",
                expected.elem_enc, target.enc
            ));
        }
    }
    Ok(())
}

/// Validates that `schema` matches every expected `@stable` type, inline product, and simple sum.
///
/// # Safety
/// `schema` and all non-null array pointers in `expected` must be valid for their declared counts.
pub unsafe fn validate_expected_types(
    schema: &FlatSchema,
    expected: &[AsdlExpectedType],
) -> Result<(), String> {
    if expected.is_empty() {
        return Ok(());
    }
    if schema.strings_len > 0 && schema.strings.is_null() {
        return Err("null string table".to_string());
    }
    if schema.type_count > 0 && schema.types.is_null() {
        return Err("null type table".to_string());
    }
    if schema.ctor_count > 0 && schema.ctors.is_null() {
        return Err("null constructor table".to_string());
    }
    if schema.field_count > 0 && schema.fields.is_null() {
        return Err("null field table".to_string());
    }
    let strings = unsafe { table(schema.strings, schema.strings_len) };
    let types = unsafe { table(schema.types, schema.type_count as u32) };
    let ctors = unsafe { table(schema.ctors, schema.ctor_count as u32) };
    let fields = unsafe { table(schema.fields, schema.field_count as u32) };

    for (i, et) in expected.iter().enumerate() {
        let et_name = unsafe { asdl_str_checked(et.name, &format!("expected_types[{i}]")) }?;
        if (et.flags & !TYPE_FLAG_STABLE) != 0 {
            return Err(format!("expected type `{et_name}`: unknown flags {:#x}", et.flags));
        }
        let Some(t) = types.iter().find(|t| {
            validate_name(strings, t.name, "type")
                .map(|n| n == et_name)
                .unwrap_or(false)
        }) else {
            return Err(format!("expected type `{et_name}` not found in schema"));
        };
        if t.kind != et.kind {
            return Err(format!(
                "type `{et_name}`: expected kind {}, schema has {}",
                et.kind, t.kind
            ));
        }
        if t.enc != et.enc {
            return Err(format!(
                "type `{et_name}`: expected encoding {}, schema has {}",
                et.enc, t.enc
            ));
        }
        if (t.flags & et.flags) != et.flags {
            return Err(format!(
                "type `{et_name}`: expected flags {:#x}, schema has {:#x}",
                et.flags, t.flags
            ));
        }
        match FlatTypeKind::from_u8(et.kind) {
            Some(FlatTypeKind::Product) => {
                if et.ctor_count != 0 {
                    return Err(format!("type `{et_name}`: expected product has constructors"));
                }
                if t.record_size != et.record_size {
                    return Err(format!(
                        "type `{et_name}`: expected record_size {}, schema has {}",
                        et.record_size, t.record_size
                    ));
                }
                if t.record_align != et.record_align {
                    return Err(format!(
                        "type `{et_name}`: expected record_align {}, schema has {}",
                        et.record_align, t.record_align
                    ));
                }
                if et.field_count > 0 && et.fields.is_null() {
                    return Err(format!("type `{et_name}`: null expected field table"));
                }
                let expected_fields = unsafe { table(et.fields, et.field_count as u32) };
                validate_expected_fields(
                    et_name,
                    strings,
                    types,
                    fields,
                    t.field_off,
                    t.field_count,
                    expected_fields,
                )?;
            }
            Some(FlatTypeKind::SimpleSum | FlatTypeKind::Sum) => {
                if et.field_count != 0 {
                    return Err(format!("type `{et_name}`: expected sum has product fields"));
                }
                if t.ctor_count != et.ctor_count {
                    return Err(format!(
                        "type `{et_name}`: expected {} constructors, schema has {}",
                        et.ctor_count, t.ctor_count
                    ));
                }
                if et.ctor_count > 0 && et.ctors.is_null() {
                    return Err(format!("type `{et_name}`: null expected constructor table"));
                }
                let expected_ctors = unsafe { table(et.ctors, et.ctor_count as u32) };
                let c_start = t.ctor_off as usize;
                let c_end = c_start + t.ctor_count as usize;
                let actual_ctors = ctors
                    .get(c_start..c_end)
                    .ok_or_else(|| format!("type `{et_name}`: constructor range out of bounds"))?;
                for (j, (actual, ec)) in actual_ctors.iter().zip(expected_ctors.iter()).enumerate()
                {
                    let ec_name = unsafe {
                        asdl_str_checked(ec.name, &format!("type `{et_name}` ctor[{j}]"))
                    }?;
                    let actual_name = validate_name(
                        strings,
                        actual.name,
                        &format!("type `{et_name}` ctor[{j}]"),
                    )?;
                    if actual_name != ec_name {
                        return Err(format!(
                            "type `{et_name}`: expected constructor[{j}] `{ec_name}`, schema has `{actual_name}`"
                        ));
                    }
                    if actual.tag != ec.tag {
                        return Err(format!(
                            "type `{et_name}`.{ec_name}: expected tag {}, schema has {}",
                            ec.tag, actual.tag
                        ));
                    }
                    if actual.payload_size != ec.payload_size {
                        return Err(format!(
                            "type `{et_name}`.{ec_name}: expected payload_size {}, schema has {}",
                            ec.payload_size, actual.payload_size
                        ));
                    }
                    if actual.field_count != ec.field_count {
                        return Err(format!(
                            "type `{et_name}`.{ec_name}: expected {} fields, schema has {}",
                            ec.field_count, actual.field_count
                        ));
                    }
                    if et.kind == FlatTypeKind::Sum as u8 {
                        if ec.field_count > 0 && ec.fields.is_null() {
                            return Err(format!(
                                "type `{et_name}`.{ec_name}: null expected field table"
                            ));
                        }
                        let expected_fields = unsafe { table(ec.fields, ec.field_count as u32) };
                        let owner = format!("{et_name}.{ec_name}");
                        validate_expected_fields(
                            &owner,
                            strings,
                            types,
                            fields,
                            actual.field_off,
                            actual.field_count,
                            expected_fields,
                        )?;
                    }
                }
            }
            _ => {
                return Err(format!("expected type `{et_name}`: unsupported kind {}", et.kind));
            }
        }
    }
    Ok(())
}

/// Resolves an array of ASDL type names against `schema` into producer `type_index` values.
///
/// # Safety
/// `schema` and every non-empty string in `names` must point to valid memory.
pub unsafe fn resolve_type_names(
    schema: &FlatSchema,
    names: &[AsdlStr],
    out_indices: &mut [u16],
) -> Result<(), String> {
    if names.len() != out_indices.len() {
        return Err(format!(
            "output buffer length {} does not match type name count {}",
            out_indices.len(),
            names.len()
        ));
    }
    if names.is_empty() {
        return Ok(());
    }
    if schema.strings_len > 0 && schema.strings.is_null() {
        return Err("null string table".to_string());
    }
    if schema.type_count > 0 && schema.types.is_null() {
        return Err("null type table".to_string());
    }
    let strings = unsafe { table(schema.strings, schema.strings_len) };
    let types = unsafe { table(schema.types, schema.type_count as u32) };
    for (i, &raw_name) in names.iter().enumerate() {
        let name = unsafe { asdl_str_checked(raw_name, &format!("type_names[{i}]")) }?;
        let Some(idx) = types.iter().position(|t| {
            validate_name(strings, t.name, "type")
                .map(|n| n == name)
                .unwrap_or(false)
        }) else {
            return Err(format!("type `{name}` not found in schema"));
        };
        out_indices[i] = idx as u16;
    }
    Ok(())
}

#[inline]
const fn align_up(offset: usize, align: usize) -> usize {
    debug_assert!(align.is_power_of_two());
    (offset + align - 1) & !(align - 1)
}

impl FlatTree {
    fn schema(&self) -> &FlatSchema {
        unsafe { &*self.schema }
    }

    fn types(&self) -> &[FlatTypeInfo] {
        let s = self.schema();
        unsafe { table(s.types, s.type_count as u32) }
    }

    fn ctors(&self) -> &[FlatCtorInfo] {
        let s = self.schema();
        unsafe { table(s.ctors, s.ctor_count as u32) }
    }

    fn fields(&self) -> &[FlatFieldInfo] {
        let s = self.schema();
        unsafe { table(s.fields, s.field_count as u32) }
    }

    fn type_info(&self, ty: u16) -> &FlatTypeInfo {
        &self.types()[ty as usize]
    }

    fn resolve_name(&self, name: FlatName) -> &str {
        unsafe { self.schema().resolve_name(name) }
    }

    fn simple_variant_name(&self, ty: u16, tag: u8) -> Option<&str> {
        let t = self.types().get(ty as usize)?;
        if FlatTypeKind::from_u8(t.kind) != Some(FlatTypeKind::SimpleSum) {
            return None;
        }
        if (tag as u16) >= t.ctor_count {
            return None;
        }
        let ctor = self.ctors().get(t.ctor_off as usize + tag as usize)?;
        Some(self.resolve_name(ctor.name))
    }

    fn elem_layout(&self, elem_ty: u16) -> (usize, usize) {
        let t = self.type_info(elem_ty);
        let enc = FlatEnc::from_u8(t.enc).expect("schema and host ABI agree (handshake)");
        match enc {
            FlatEnc::InlineNode => (t.record_size as usize, t.record_align as usize),
            FlatEnc::Node => (std::mem::size_of::<*const u8>(), std::mem::align_of::<*const u8>()),
            FlatEnc::Str => (
                std::mem::size_of::<ArenaStr<'static>>(),
                std::mem::align_of::<ArenaStr<'static>>(),
            ),
            FlatEnc::Bool | FlatEnc::Byte | FlatEnc::SimpleSum => (1, 1),
            FlatEnc::Int => (std::mem::size_of::<i32>(), std::mem::align_of::<i32>()),
            FlatEnc::Long => (std::mem::size_of::<i64>(), std::mem::align_of::<i64>()),
            _ => unreachable!("sequence element encodings are never optional or seq"),
        }
    }

    fn node_record(
        &self,
        ty: u16,
        ptr: NonNull<u8>,
    ) -> (*const u8, &[FlatFieldInfo], Option<&FlatCtorInfo>) {
        let t = self.type_info(ty);
        let all_fields = self.fields();
        match FlatTypeKind::from_u8(t.kind) {
            Some(FlatTypeKind::Product) => {
                let start = t.field_off as usize;
                let fields = &all_fields[start..start + t.field_count as usize];
                (ptr.as_ptr().cast_const(), fields, None)
            }
            Some(FlatTypeKind::Sum) => {
                let base = ptr.as_ptr().cast_const();
                let tag = unsafe { base.cast::<u16>().read() };
                let ctor = &self.ctors()[t.ctor_off as usize + tag as usize];
                if ctor.payload_size == NONE_U16 {
                    return (ptr::null(), &[], Some(ctor));
                }
                let payload_ptr = unsafe {
                    base.add(std::mem::size_of::<*const u8>())
                        .cast::<*const u8>()
                        .read()
                };
                let start = ctor.field_off as usize;
                let fields = &all_fields[start..start + ctor.field_count as usize];
                (payload_ptr, fields, Some(ctor))
            }
            _ => (ptr::null(), &[], None),
        }
    }

    fn read_field(&self, base: *const u8, f: &FlatFieldInfo) -> Value<'_> {
        let raw = NonNull::from(self);
        let p = unsafe { base.add(f.offset as usize) };
        let enc = FlatEnc::from_u8(f.enc).expect("schema and host ABI agree (handshake)");
        match enc {
            FlatEnc::Bool => Value::Bool(unsafe { p.cast::<u8>().read() } != 0),
            FlatEnc::Byte => Value::Byte(unsafe { p.cast::<u8>().read() }),
            FlatEnc::Int => Value::Int(unsafe { p.cast::<i32>().read() }),
            FlatEnc::Long => Value::Long(unsafe { p.cast::<i64>().read() }),
            FlatEnc::SimpleSum => Value::SimpleSum(f.type_index, unsafe { p.cast::<u8>().read() }),
            FlatEnc::Str => {
                let s = unsafe { p.cast::<ArenaStr<'_>>().read() };
                Value::Str(s.as_str())
            }
            FlatEnc::Node => {
                let child = unsafe { p.cast::<*const u8>().read() };
                let child_ptr = unsafe { NonNull::new_unchecked(child.cast_mut()) };
                Value::Node(Node::new(raw, child_ptr, f.type_index))
            }
            FlatEnc::InlineNode => {
                let child_ptr = unsafe { NonNull::new_unchecked(p.cast_mut()) };
                Value::Node(Node::new(raw, child_ptr, f.type_index))
            }
            FlatEnc::OptBool => match unsafe { p.cast::<OptBool>().read() }.get() {
                Some(v) => Value::Bool(v),
                None => Value::None,
            },
            FlatEnc::OptByte => match unsafe { p.cast::<OptByte>().read() }.get() {
                Some(v) => Value::Byte(v),
                None => Value::None,
            },
            FlatEnc::OptInt => match unsafe { p.cast::<OptInt>().read() }.get() {
                Some(v) => Value::Int(v),
                None => Value::None,
            },
            FlatEnc::OptLong => match unsafe { p.cast::<OptLong>().read() }.get() {
                Some(v) => Value::Long(v),
                None => Value::None,
            },
            FlatEnc::OptSimpleSum => {
                let v = unsafe { p.cast::<u8>().read() };
                if v == NONE_U8 {
                    Value::None
                } else {
                    Value::SimpleSum(f.type_index, v)
                }
            }
            FlatEnc::OptStr => {
                let s = unsafe { p.cast::<OptStr<'_>>().read() };
                match s.as_str() {
                    Some(s) => Value::Str(s),
                    None => Value::None,
                }
            }
            FlatEnc::OptNode => {
                let child = unsafe { p.cast::<*const u8>().read() };
                match NonNull::new(child.cast_mut()) {
                    Some(child_ptr) => Value::Node(Node::new(raw, child_ptr, f.type_index)),
                    None => Value::None,
                }
            }
            FlatEnc::Seq => {
                let len = unsafe { p.cast::<u32>().read() };
                let cap = unsafe { p.add(4).cast::<u32>().read() };
                let (_, elem_align) = self.elem_layout(f.type_index);
                let storage_align = std::mem::align_of::<*const u8>().max(elem_align);
                let storage_off = align_up(8, storage_align);
                let storage_ptr = unsafe { p.add(storage_off) };
                let data_ptr = if cap == 0 {
                    storage_ptr
                } else {
                    unsafe { storage_ptr.cast::<*const u8>().read() }
                };
                Value::Seq(SeqView::new(raw, data_ptr, len, f.type_index))
            }
        }
    }
}

struct OwnedSource {
    ptr: NonNull<u8>,
    len: usize,
    cap: usize,
}

impl OwnedSource {
    fn from_string(sql: String) -> Self {
        let mut s = std::mem::ManuallyDrop::new(sql);
        // SAFETY: `String::as_mut_ptr` is always non-null.
        let ptr = unsafe { NonNull::new_unchecked(s.as_mut_ptr()) };
        Self {
            ptr,
            len: s.len(),
            cap: s.capacity(),
        }
    }

    fn as_str(&self) -> &str {
        // SAFETY: `ptr`, `len`, and `cap` came from a valid UTF-8 `String` that stays immutable.
        let bytes = unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) };
        unsafe { std::str::from_utf8_unchecked(bytes) }
    }
}

impl Drop for OwnedSource {
    fn drop(&mut self) {
        // SAFETY: Reconstructs the exact `String` decomposed by `OwnedSource::from_string`.
        unsafe {
            drop(String::from_raw_parts(self.ptr.as_ptr(), self.len, self.cap));
        }
    }
}

fn build_raw_tree<R, E>(
    src: &str,
    f: impl for<'a> FnOnce(&'a Arena, &'a str) -> Result<R::Ref<'a>, E>,
) -> Result<NonNull<FlatTree>, E>
where
    R: ArenaRoot,
{
    let arena = Arena::new();
    let root_ptr = {
        let root_ref = f(&arena, src)?;
        R::ref_to_ptr(root_ref)
    };
    let owner = Box::new(ArenaTreeOwner {
        flat: FlatTree {
            status: STATUS_OK,
            root_type: R::TYPE_INDEX,
            flags: 0,
            root_ptr,
            schema: R::SCHEMA,
            diagnostics: ptr::null(),
            diagnostic_count: 0,
            release: release_arena_tree,
        },
        arena: Some(arena),
        inline_diag: AsdlDiagnostic::EMPTY,
    });
    // SAFETY: `Box::into_raw` always returns a non-null pointer.
    Ok(unsafe { NonNull::new_unchecked(Box::into_raw(owner).cast::<FlatTree>()) })
}

/// Owned flat arena tree under host management.
///
/// The tree can borrow UTF-8 string slices from the input source for lifetime `'src`.
/// Dropping this value releases the arena in `O(1)` through `FlatTree::release`, then
/// frees any owned input buffer held by `parse_owned` or `try_build_owned`.
pub struct Tree<'src> {
    raw: NonNull<FlatTree>,
    _owned_src: Option<OwnedSource>,
    _marker: PhantomData<&'src str>,
}

// SAFETY: A frozen `Tree` exposes only immutable reads until `Drop` takes `&mut self`.
unsafe impl Send for Tree<'_> {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for Tree<'_> {}

impl<'src> Tree<'src> {
    /// Takes ownership of a dialect-produced [`FlatTree`].
    ///
    /// # Safety
    /// `raw` must be a valid `*mut FlatTree` produced by a library whose schema
    /// passed the load handshake, and any borrowed input slice must stay valid for `'src`.
    pub unsafe fn from_raw(raw: *mut FlatTree) -> Result<Tree<'src>, AbiError> {
        let Some(raw) = NonNull::new(raw) else {
            return Err(AbiError::NullTree);
        };
        let schema = unsafe { (*raw.as_ptr()).schema };
        if schema.is_null() {
            return Err(AbiError::NullSchema);
        }
        let runtime_abi = unsafe { (*schema).runtime_abi_version };
        if runtime_abi != RUNTIME_ABI_VERSION {
            return Err(AbiError::RuntimeAbiVersion {
                found: runtime_abi,
                expected: RUNTIME_ABI_VERSION,
            });
        }
        let status = unsafe { (*raw.as_ptr()).status };
        let root_ptr = unsafe { (*raw.as_ptr()).root_ptr };
        if status == STATUS_OK && root_ptr.is_null() {
            return Err(AbiError::NullTree);
        }
        let diag_count = unsafe { (*raw.as_ptr()).diagnostic_count };
        let diags = unsafe { (*raw.as_ptr()).diagnostics };
        if diag_count > 0 && diags.is_null() {
            return Err(AbiError::NullTree);
        }
        if !root_ptr.is_null() {
            let root_type = unsafe { (*raw.as_ptr()).root_type };
            let type_count = unsafe { (*schema).type_count };
            let types = unsafe { (*schema).types };
            if root_type >= type_count || types.is_null() {
                return Err(AbiError::InvalidRootType {
                    root_type,
                    type_count,
                });
            }
            let kind = FlatTypeKind::from_u8(unsafe { (*types.add(root_type as usize)).kind });
            if !matches!(kind, Some(FlatTypeKind::Product | FlatTypeKind::Sum)) {
                return Err(AbiError::InvalidRootType {
                    root_type,
                    type_count,
                });
            }
        }
        Ok(Tree {
            raw,
            _owned_src: None,
            _marker: PhantomData,
        })
    }

    /// Builds a [`Tree`] in place from `src` using a fresh [`Arena`].
    ///
    /// The returned tree borrows `src` for `'src` and cannot outlive it.
    ///
    /// ```compile_fail
    /// use dbt_asdl::{Arena, ArenaRoot, FlatSchema, Tree};
    ///
    /// fn dangling<R: ArenaRoot>(f: fn(&Arena, &str) -> R::Ref<'_>) -> Tree<'static> {
    ///     let sql = String::from("SELECT 1");
    ///     Tree::build::<R>(&sql, f)
    /// }
    /// ```
    ///
    /// A builder closure cannot borrow a short-lived local string into the tree.
    ///
    /// ```compile_fail
    /// use dbt_asdl::{Arena, ArenaRoot, ArenaStr, Tree};
    ///
    /// fn escape_local<R: ArenaRoot>(
    ///     make: impl for<'a> FnOnce(&'a Arena, ArenaStr<'a>) -> R::Ref<'a>,
    /// ) {
    ///     let local = String::from("short");
    ///     let _tree: Tree<'static> = Tree::build::<R>("src", |arena, _sql| {
    ///         make(arena, ArenaStr::from_str(&local))
    ///     });
    /// }
    /// ```
    pub fn build<R: ArenaRoot>(
        src: &'src str,
        f: impl for<'a> FnOnce(&'a Arena, &'a str) -> R::Ref<'a>,
    ) -> Tree<'src> {
        let Ok(tree) =
            Self::try_build::<R, std::convert::Infallible>(src, |arena, s| Ok(f(arena, s)));
        tree
    }

    /// Builds a [`Tree`] in place from `src`, propagating errors from `f`.
    pub fn try_build<R: ArenaRoot, E>(
        src: &'src str,
        f: impl for<'a> FnOnce(&'a Arena, &'a str) -> Result<R::Ref<'a>, E>,
    ) -> Result<Tree<'src>, E> {
        let raw = build_raw_tree::<R, E>(src, f)?;
        Ok(Tree {
            raw,
            _owned_src: None,
            _marker: PhantomData,
        })
    }

    /// Returns a lightweight [`TreeView`] handle for this tree.
    #[inline]
    pub fn view(&self) -> TreeView<'_> {
        TreeView {
            raw: self.raw,
            _marker: PhantomData,
        }
    }

    /// Returns the `dbt-asdl` runtime ABI version from the schema header.
    #[inline]
    pub fn runtime_abi_version(&self) -> u32 {
        self.view().runtime_abi_version()
    }

    /// Returns the schema ABI version from the schema header.
    #[inline]
    pub fn abi_version(&self) -> u32 {
        self.view().abi_version()
    }

    /// Returns the 64-bit FNV-1a schema hash from the schema header.
    #[inline]
    pub fn schema_hash(&self) -> u64 {
        self.view().schema_hash()
    }

    /// Returns the parse session status decoded into [`ParseStatus`].
    #[inline]
    pub fn status(&self) -> ParseStatus {
        self.view().status()
    }

    /// Returns the raw `u32` parse status code.
    #[inline]
    pub fn raw_status(&self) -> u32 {
        self.view().raw_status()
    }

    /// Returns `true` if `status()` is [`ParseStatus::Ok`].
    #[inline]
    pub fn is_ok(&self) -> bool {
        self.view().is_ok()
    }

    /// Returns `true` if this parse session produced a root node.
    #[inline]
    pub fn has_root(&self) -> bool {
        self.view().has_root()
    }

    /// Returns `true` if the input buffer was copied into the tree arena.
    #[inline]
    pub fn has_copied_input(&self) -> bool {
        self.view().has_copied_input()
    }

    /// Returns the static schema descriptor attached to this tree.
    #[inline]
    pub fn schema(&self) -> &FlatSchema {
        self.view().schema()
    }

    /// Returns the ASDL module name from the schema descriptor.
    #[inline]
    pub fn module_name(&self) -> &str {
        self.view().module_name()
    }

    /// Returns all diagnostics attached to this parse session.
    #[inline]
    pub fn diagnostics(&self) -> Diagnostics<'_> {
        self.view().diagnostics()
    }

    /// Returns the root node cursor, or `None` when the parse produced no tree.
    #[inline]
    pub fn try_root(&self) -> Option<Node<'_>> {
        self.view().try_root()
    }
    /// Resolves a [`FlatName`] in this tree schema string pool.
    #[inline]
    pub fn resolve_name(&self, name: FlatName) -> &str {
        self.view().resolve_name(name)
    }

    /// Returns the root node cursor of this tree.
    #[inline]
    pub fn root(&self) -> Node<'_> {
        self.view().root()
    }

    /// Projects the root directly to `R::Ref<'t>` in `O(1)` when the schema hash and root type match.
    #[inline]
    pub fn as_root<'t, R: ArenaRoot>(&'t self) -> Option<R::Ref<'t>> {
        self.view().as_root::<R>()
    }

    /// Returns the type index for `name`, or `None` if absent.
    #[inline]
    pub fn type_by_name(&self, name: &str) -> Option<u16> {
        self.view().type_by_name(name)
    }

    /// Returns the global constructor index for `ctor_name`, or `None` if absent.
    #[inline]
    pub fn kind_by_name(&self, ctor_name: &str) -> Option<u32> {
        self.view().kind_by_name(ctor_name)
    }

    /// Returns the variant name of a simple-sum value.
    #[inline]
    pub fn simple_variant_name(&self, ty: u16, tag: u8) -> Option<&str> {
        self.view().simple_variant_name(ty, tag)
    }

    /// Returns the raw [`FlatTree`] pointer without releasing ownership.
    #[inline]
    pub fn as_raw(&self) -> *const FlatTree {
        self.raw.as_ptr().cast_const()
    }

    /// Consumes this tree and returns the raw `*mut FlatTree` for FFI ownership transfer.
    ///
    /// If this tree owns an input `String` buffer (from `build_owned`, `try_build_owned`,
    /// or `Dialect::parse_owned`), returns `Err(self)` because releasing the raw `FlatTree`
    /// alone would not free that buffer.
    #[inline]
    pub fn into_raw(self) -> Result<*mut FlatTree, Self> {
        if self._owned_src.is_some() {
            return Err(self);
        }
        let this = std::mem::ManuallyDrop::new(self);
        Ok(this.raw.as_ptr())
    }

    /// Converts a typed [`PortRef`] into a [`Node`] cursor.
    ///
    /// # Safety
    /// `port` must originate from a node belonging to this tree.
    #[inline]
    pub unsafe fn port_node<'t, T: PortTarget>(&'t self, port: PortRef<'t, T>) -> Option<Node<'t>> {
        unsafe { self.view().port_node(port) }
    }

    /// Converts a typed [`OptPortRef`] into a [`Node`] cursor.
    ///
    /// # Safety
    /// If present, `port` must originate from a node belonging to this tree.
    #[inline]
    pub unsafe fn opt_port_node<'t, T: PortTarget>(
        &'t self,
        port: OptPortRef<'t, T>,
    ) -> Option<Node<'t>> {
        unsafe { self.view().opt_port_node(port) }
    }

    /// Validates this tree schema against `spec` and builds an `O(1)` [`PortTable`].
    #[inline]
    pub fn bind<const N: usize>(&self, spec: &StableSpec<N>) -> Result<PortTable<N>, String> {
        self.view().bind(spec)
    }

    /// Resolves a typed [`PortRef`] into a [`Node`] cursor in `O(1)` using a bound [`PortTable`].
    ///
    /// # Safety
    /// `port` must originate from a node belonging to this tree.
    #[inline]
    pub unsafe fn port_node_bound<'t, const N: usize, T: PortTarget>(
        &'t self,
        ports: &PortTable<N>,
        port: PortRef<'t, T>,
    ) -> Option<Node<'t>> {
        unsafe { self.view().port_node_bound(ports, port) }
    }

    /// Resolves a typed [`OptPortRef`] into a [`Node`] cursor in `O(1)` using a bound [`PortTable`].
    ///
    /// # Safety
    /// If present, `port` must originate from a node belonging to this tree.
    #[inline]
    pub unsafe fn opt_port_node_bound<'t, const N: usize, T: PortTarget>(
        &'t self,
        ports: &PortTable<N>,
        port: OptPortRef<'t, T>,
    ) -> Option<Node<'t>> {
        unsafe { self.view().opt_port_node_bound(ports, port) }
    }

    /// Formats the tree as a canonical S-expression.
    pub fn to_sexpr(&self) -> String {
        self.view().to_sexpr()
    }
}

impl Tree<'static> {
    /// Builds a `'static` [`Tree`] that owns `src` without copying its bytes.
    pub fn build_owned<R: ArenaRoot>(
        src: String,
        f: impl for<'a> FnOnce(&'a Arena, &'a str) -> R::Ref<'a>,
    ) -> Tree<'static> {
        let Ok(tree) =
            Self::try_build_owned::<R, std::convert::Infallible>(src, |arena, s| Ok(f(arena, s)));
        tree
    }

    /// Builds a `'static` [`Tree`] that owns `src` without copying its bytes, propagating errors.
    pub fn try_build_owned<R: ArenaRoot, E>(
        src: String,
        f: impl for<'a> FnOnce(&'a Arena, &'a str) -> Result<R::Ref<'a>, E>,
    ) -> Result<Tree<'static>, E> {
        let owned_src = OwnedSource::from_string(src);
        let raw = build_raw_tree::<R, E>(owned_src.as_str(), f)?;
        Ok(Tree {
            raw,
            _owned_src: Some(owned_src),
            _marker: PhantomData,
        })
    }
}

impl std::fmt::Debug for Tree<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("raw", &self.raw)
            .field("owned_src", &self._owned_src.is_some())
            .finish()
    }
}

impl Drop for Tree<'_> {
    fn drop(&mut self) {
        let raw = self.raw.as_ptr();
        // SAFETY: Releases the arena tree before `self._owned_src` drops automatically.
        unsafe { ((*raw).release)(raw) }
    }
}

/// Non-owning read-only handle to a [`Tree`].
#[derive(Clone, Copy)]
pub struct TreeView<'t> {
    raw: NonNull<FlatTree>,
    _marker: PhantomData<&'t FlatTree>,
}

// SAFETY: `TreeView<'t>` only reads immutable frozen tree memory alive for `'t`.
unsafe impl Send for TreeView<'_> {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for TreeView<'_> {}

impl<'t> TreeView<'t> {
    fn flat(self) -> &'t FlatTree {
        unsafe { self.raw.as_ref() }
    }

    /// Returns the `dbt-asdl` runtime ABI version from the schema header.
    pub fn runtime_abi_version(self) -> u32 {
        self.flat().schema().runtime_abi_version
    }

    /// Returns the schema ABI version from the schema header.
    pub fn abi_version(self) -> u32 {
        self.flat().schema().abi_version
    }

    /// Returns the 64-bit FNV-1a schema hash from the schema header.
    pub fn schema_hash(self) -> u64 {
        self.flat().schema().schema_hash
    }

    /// Resolves a [`FlatName`] in this tree schema string pool.
    pub fn resolve_name(self, name: FlatName) -> &'t str {
        self.flat().resolve_name(name)
    }

    /// Returns the parse session status decoded into [`ParseStatus`].
    #[inline]
    pub fn status(self) -> ParseStatus {
        ParseStatus::from_u32(self.flat().status).unwrap_or(ParseStatus::Error)
    }

    /// Returns the raw `u32` parse status code.
    #[inline]
    pub fn raw_status(self) -> u32 {
        self.flat().status
    }

    /// Returns `true` if `status()` is [`ParseStatus::Ok`].
    #[inline]
    pub fn is_ok(self) -> bool {
        self.flat().status == STATUS_OK
    }

    /// Returns `true` if this parse session produced a root node.
    #[inline]
    pub fn has_root(self) -> bool {
        !self.flat().root_ptr.is_null()
    }

    /// Returns `true` if the input buffer was copied into the tree arena.
    #[inline]
    pub fn has_copied_input(self) -> bool {
        (self.flat().flags & TREE_FLAG_COPIED_INPUT) != 0
    }

    /// Returns the static schema descriptor attached to this tree.
    #[inline]
    pub fn schema(self) -> &'t FlatSchema {
        self.flat().schema()
    }

    /// Returns the ASDL module name from the schema descriptor.
    #[inline]
    pub fn module_name(self) -> &'t str {
        unsafe { self.flat().schema().module_name() }
    }

    /// Returns all diagnostics attached to this parse session.
    #[inline]
    pub fn diagnostics(self) -> Diagnostics<'t> {
        let flat = self.flat();
        let slice = if flat.diagnostic_count == 0 || flat.diagnostics.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(flat.diagnostics, flat.diagnostic_count) }
        };
        Diagnostics { slice }
    }

    /// Returns the root node cursor, or `None` when the parse produced no tree.
    #[inline]
    pub fn try_root(self) -> Option<Node<'t>> {
        let flat = self.flat();
        let ptr = NonNull::new(flat.root_ptr.cast_mut())?;
        Some(Node::new(self.raw, ptr, flat.root_type))
    }

    /// Returns the root node cursor of this tree.
    ///
    /// # Panics
    /// Panics if the parse session produced no root node. Use [`TreeView::try_root`] for
    /// sessions that can fail without a tree.
    pub fn root(self) -> Node<'t> {
        self.try_root().expect("tree has no root node")
    }

    /// Projects the root directly to `R::Ref<'t>` in `O(1)` when the schema hash and root type match.
    pub fn as_root<R: ArenaRoot>(self) -> Option<R::Ref<'t>> {
        let flat = self.flat();
        let schema = flat.schema();
        if schema.runtime_abi_version != R::SCHEMA.runtime_abi_version
            || schema.abi_version != R::SCHEMA.abi_version
            || schema.schema_hash != R::SCHEMA.schema_hash
            || flat.root_type != R::TYPE_INDEX
            || flat.root_ptr.is_null()
        {
            return None;
        }
        // SAFETY: Schema hash and root type match `R`, and `flat.root_ptr` is alive for `'t`.
        Some(unsafe { R::ptr_to_ref(flat.root_ptr) })
    }

    /// Returns the type index for `name`, or `None` if absent.
    pub fn type_by_name(self, name: &str) -> Option<u16> {
        let flat = self.flat();
        flat.types()
            .iter()
            .position(|t| flat.resolve_name(t.name) == name)
            .map(|i| i as u16)
    }

    /// Returns the global constructor index for `ctor_name`, or `None` if absent.
    pub fn kind_by_name(self, ctor_name: &str) -> Option<u32> {
        let flat = self.flat();
        flat.ctors()
            .iter()
            .position(|c| flat.resolve_name(c.name) == ctor_name)
            .map(|i| i as u32)
    }

    /// Returns the variant name of a simple-sum value.
    pub fn simple_variant_name(self, ty: u16, tag: u8) -> Option<&'t str> {
        self.flat().simple_variant_name(ty, tag)
    }

    /// Returns the raw [`FlatTree`] pointer for FFI consumers.
    #[inline]
    pub fn as_raw(self) -> *const FlatTree {
        self.raw.as_ptr().cast_const()
    }

    /// Converts a typed [`PortRef`] into a [`Node`] cursor.
    ///
    /// # Safety
    /// `port` must originate from a node belonging to this tree.
    pub unsafe fn port_node<T: PortTarget>(self, port: PortRef<'t, T>) -> Option<Node<'t>> {
        let ty = self.type_by_name(T::TYPE_NAME)?;
        let kind = FlatTypeKind::from_u8(self.flat().type_info(ty).kind)?;
        if !matches!(kind, FlatTypeKind::Product | FlatTypeKind::Sum) {
            return None;
        }
        Some(Node::new(self.raw, port.ptr, ty))
    }

    /// Converts a typed [`OptPortRef`] into a [`Node`] cursor.
    ///
    /// # Safety
    /// If present, `port` must originate from a node belonging to this tree.
    pub unsafe fn opt_port_node<T: PortTarget>(self, port: OptPortRef<'t, T>) -> Option<Node<'t>> {
        unsafe { self.port_node(port.get()?) }
    }

    /// Validates this tree schema against `spec` and builds an `O(1)` [`PortTable`].
    #[inline]
    pub fn bind<const N: usize>(self, spec: &StableSpec<N>) -> Result<PortTable<N>, String> {
        // SAFETY: `TreeView` holds a schema validated at tree construction or load time.
        unsafe { PortTable::bind(self.schema(), spec) }
    }

    /// Resolves a typed [`PortRef`] into a [`Node`] cursor in `O(1)` using a bound [`PortTable`].
    ///
    /// # Safety
    /// `port` must originate from a node belonging to this tree.
    #[inline]
    pub unsafe fn port_node_bound<const N: usize, T: PortTarget>(
        self,
        ports: &PortTable<N>,
        port: PortRef<'t, T>,
    ) -> Option<Node<'t>> {
        let flat = self.flat();
        let schema = flat.schema();
        if schema.abi_version != ports.abi_version || schema.schema_hash != ports.schema_hash {
            return None;
        }
        let ty = *ports.indices.get(T::INDEX)?;
        let t = flat.types().get(ty as usize)?;
        let kind = FlatTypeKind::from_u8(t.kind)?;
        if !matches!(kind, FlatTypeKind::Product | FlatTypeKind::Sum) {
            return None;
        }
        Some(Node::new(self.raw, port.ptr, ty))
    }

    /// Resolves a typed [`OptPortRef`] into a [`Node`] cursor in `O(1)` using a bound [`PortTable`].
    ///
    /// # Safety
    /// If present, `port` must originate from a node belonging to this tree.
    #[inline]
    pub unsafe fn opt_port_node_bound<const N: usize, T: PortTarget>(
        self,
        ports: &PortTable<N>,
        port: OptPortRef<'t, T>,
    ) -> Option<Node<'t>> {
        unsafe { self.port_node_bound(ports, port.get()?) }
    }

    fn sum_tag(self, ty: u16, ptr: NonNull<u8>) -> Option<u16> {
        let t = self.flat().type_info(ty);
        if FlatTypeKind::from_u8(t.kind) != Some(FlatTypeKind::Sum) {
            return None;
        }
        Some(unsafe { ptr.as_ptr().cast::<u16>().read() })
    }

    fn product_ptr(self, ty: u16, ptr: NonNull<u8>) -> Option<(*const u8, usize)> {
        let t = self.flat().type_info(ty);
        if FlatTypeKind::from_u8(t.kind) != Some(FlatTypeKind::Product) {
            return None;
        }
        Some((ptr.as_ptr().cast_const(), t.record_size as usize))
    }

    fn payload_ptr(self, ty: u16, ptr: NonNull<u8>, tag: u16) -> Option<(*const u8, usize)> {
        let flat = self.flat();
        let t = flat.type_info(ty);
        if FlatTypeKind::from_u8(t.kind) != Some(FlatTypeKind::Sum) {
            return None;
        }
        let base = ptr.as_ptr().cast_const();
        let node_tag = unsafe { base.cast::<u16>().read() };
        if node_tag != tag || tag >= t.ctor_count {
            return None;
        }
        let ctor = &flat.ctors()[t.ctor_off as usize + tag as usize];
        if ctor.payload_size == NONE_U16 {
            return None;
        }
        let payload_ptr = unsafe {
            base.add(std::mem::size_of::<*const u8>())
                .cast::<*const u8>()
                .read()
        };
        if payload_ptr.is_null() {
            return None;
        }
        Some((payload_ptr, ctor.payload_size as usize))
    }

    /// Formats the tree as a canonical S-expression.
    pub fn to_sexpr(self) -> String {
        let Some(root) = self.try_root() else {
            return String::new();
        };
        let mut out = String::new();
        write_node(root, &mut out);
        out
    }
}

/// By-value introspection cursor into a [`Tree`].
#[derive(Clone, Copy)]
pub struct Node<'t> {
    raw: NonNull<FlatTree>,
    ptr: NonNull<u8>,
    ty: u16,
    _marker: PhantomData<&'t FlatTree>,
}

// SAFETY: `Node<'t>` only reads immutable frozen tree memory alive for `'t`.
unsafe impl Send for Node<'_> {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for Node<'_> {}

impl<'t> Node<'t> {
    fn new(raw: NonNull<FlatTree>, ptr: NonNull<u8>, ty: u16) -> Self {
        Node {
            raw,
            ptr,
            ty,
            _marker: PhantomData,
        }
    }

    fn flat(&self) -> &'t FlatTree {
        unsafe { self.raw.as_ref() }
    }

    /// Returns a [`TreeView`] handle for the tree that owns this node.
    #[inline]
    pub fn tree(&self) -> TreeView<'t> {
        TreeView {
            raw: self.raw,
            _marker: PhantomData,
        }
    }

    /// Returns the node type index in the schema.
    #[inline]
    pub fn type_index(&self) -> u16 {
        self.ty
    }

    /// Returns the raw address of this node in the arena.
    #[inline]
    pub fn as_ptr(&self) -> *const u8 {
        self.ptr.as_ptr().cast_const()
    }

    /// Returns the node type name (`expr`, `struct_field`, and similar).
    pub fn type_name(&self) -> &'t str {
        let flat = self.flat();
        flat.resolve_name(flat.type_info(self.ty).name)
    }

    /// Returns the constructor name for sum nodes, or `None` for products.
    pub fn kind(&self) -> Option<&'t str> {
        let flat = self.flat();
        let (_, _, ctor) = flat.node_record(self.ty, self.ptr);
        ctor.map(|c| flat.resolve_name(c.name))
    }

    /// Returns the global constructor index for sum nodes, or `None` for products.
    pub fn kind_id(&self) -> Option<u32> {
        let t = self.flat().type_info(self.ty);
        if FlatTypeKind::from_u8(t.kind) != Some(FlatTypeKind::Sum) {
            return None;
        }
        let tag = unsafe { self.ptr.as_ptr().cast::<u16>().read() };
        Some(t.ctor_off as u32 + tag as u32)
    }

    /// Returns the constructor tag for compound sum nodes, or `None` for products.
    #[inline]
    pub fn sum_tag(&self) -> Option<u16> {
        self.tree().sum_tag(self.ty, self.ptr)
    }

    /// Returns `(record_ptr, record_size)` when this node is a product.
    #[inline]
    pub fn product_ptr(&self) -> Option<(*const u8, usize)> {
        self.tree().product_ptr(self.ty, self.ptr)
    }

    /// Returns `(payload_ptr, payload_size)` when this node is a sum with tag `tag`.
    #[inline]
    pub fn payload_ptr(&self, tag: u16) -> Option<(*const u8, usize)> {
        self.tree().payload_ptr(self.ty, self.ptr, tag)
    }

    /// Returns the field descriptors for this node record.
    pub fn fields(&self) -> &'t [FlatFieldInfo] {
        let (_, fields, _) = self.flat().node_record(self.ty, self.ptr);
        fields
    }

    /// Returns the value of the field named `name`, or `None` if absent.
    pub fn field(&self, name: &str) -> Option<Value<'t>> {
        let flat = self.flat();
        let (base, fields, _) = flat.node_record(self.ty, self.ptr);
        let f = fields.iter().find(|f| flat.resolve_name(f.name) == name)?;
        Some(flat.read_field(base, f))
    }

    /// Returns the `i`th field value, or `None` if out of range.
    pub fn field_at(&self, i: usize) -> Option<Value<'t>> {
        let flat = self.flat();
        let (base, fields, _) = flat.node_record(self.ty, self.ptr);
        let f = fields.get(i)?;
        Some(flat.read_field(base, f))
    }
}

/// Field value read through runtime introspection.
pub enum Value<'t> {
    /// An optional field holding `None`.
    None,
    /// A boolean value.
    Bool(bool),
    /// A byte (`u8`) value.
    Byte(u8),
    /// A 32-bit signed integer (`i32`) value.
    Int(i32),
    /// A 64-bit signed integer (`i64`) value.
    Long(i64),
    /// A borrowed UTF-8 string slice from the input buffer or arena.
    Str(&'t str),
    /// A simple-sum value `(type_index, tag)`.
    SimpleSum(u16, u8),
    /// A child AST node cursor.
    Node(Node<'t>),
    /// A lazy view over a sequence field.
    Seq(SeqView<'t>),
}

/// Lazy view over the elements of an [`ArenaList`](crate::ArenaList) field.
#[derive(Clone, Copy)]
pub struct SeqView<'t> {
    raw: NonNull<FlatTree>,
    data_ptr: *const u8,
    len: u32,
    elem_ty: u16,
    _marker: PhantomData<&'t FlatTree>,
}

// SAFETY: `SeqView<'t>` only reads immutable frozen sequence memory alive for `'t`.
unsafe impl Send for SeqView<'_> {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for SeqView<'_> {}

impl<'t> SeqView<'t> {
    fn new(raw: NonNull<FlatTree>, data_ptr: *const u8, len: u32, elem_ty: u16) -> Self {
        SeqView {
            raw,
            data_ptr,
            len,
            elem_ty,
            _marker: PhantomData,
        }
    }

    fn flat(&self) -> &'t FlatTree {
        unsafe { self.raw.as_ref() }
    }

    /// Returns the number of elements in the sequence.
    #[inline]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Returns `true` if the sequence contains no elements.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the element type index in the schema.
    #[inline]
    pub fn elem_type(&self) -> u16 {
        self.elem_ty
    }

    /// Returns the `i`th element, or `None` if out of bounds.
    pub fn get(&self, i: usize) -> Option<Value<'t>> {
        if i >= self.len as usize {
            return None;
        }
        let flat = self.flat();
        let (stride, _) = flat.elem_layout(self.elem_ty);
        let p = unsafe { self.data_ptr.add(i * stride) };
        let enc = FlatEnc::from_u8(flat.type_info(self.elem_ty).enc)
            .expect("schema and host ABI agree (handshake)");
        Some(match enc {
            FlatEnc::Str => {
                let s = unsafe { p.cast::<ArenaStr<'_>>().read() };
                Value::Str(s.as_str())
            }
            FlatEnc::SimpleSum => Value::SimpleSum(self.elem_ty, unsafe { p.cast::<u8>().read() }),
            FlatEnc::Int => Value::Int(unsafe { p.cast::<i32>().read() }),
            FlatEnc::Long => Value::Long(unsafe { p.cast::<i64>().read() }),
            FlatEnc::Bool => Value::Bool(unsafe { p.cast::<u8>().read() } != 0),
            FlatEnc::Byte => Value::Byte(unsafe { p.cast::<u8>().read() }),
            FlatEnc::InlineNode => {
                let ptr = unsafe { NonNull::new_unchecked(p.cast_mut()) };
                Value::Node(Node::new(self.raw, ptr, self.elem_ty))
            }
            FlatEnc::Node => {
                let child = unsafe { p.cast::<*const u8>().read() };
                let ptr = unsafe { NonNull::new_unchecked(child.cast_mut()) };
                Value::Node(Node::new(self.raw, ptr, self.elem_ty))
            }
            _ => unreachable!("element encodings are never optional"),
        })
    }

    /// Iterates over all elements in the sequence.
    pub fn iter(&self) -> impl Iterator<Item = Value<'t>> {
        let len = self.len();
        (0..len).map(move |i| self.get(i).expect("in bounds"))
    }
}

// ---------------------------------------------------------------------------
// Dialect-library export trampoline
// ---------------------------------------------------------------------------

fn alloc_inline_error_tree(
    schema: &'static FlatSchema,
    status: u32,
    flags: u16,
    diag: AsdlDiagnostic,
) -> *mut FlatTree {
    let raw = Box::into_raw(Box::new(ArenaTreeOwner {
        flat: FlatTree {
            status,
            root_type: NONE_U16,
            flags,
            root_ptr: ptr::null(),
            schema,
            diagnostics: ptr::null(),
            diagnostic_count: 1,
            release: release_arena_tree,
        },
        arena: None,
        inline_diag: diag,
    }));
    // SAFETY: `raw` is uniquely owned and `inline_diag` lives at a stable heap address inside it.
    unsafe {
        (*raw).flat.diagnostics = &raw const (*raw).inline_diag;
    }
    raw.cast::<FlatTree>()
}

fn alloc_arena_diagnostics(
    arena: &Arena,
    diagnostics: &[Diagnostic],
) -> (*const AsdlDiagnostic, usize) {
    if diagnostics.is_empty() {
        return (ptr::null(), 0);
    }
    arena.set_allocation_limit(None);
    let mut raw_diags = Vec::with_capacity(diagnostics.len());
    for d in diagnostics {
        let msg = if d.message.is_empty() {
            AsdlStr::EMPTY
        } else {
            AsdlStr::from_arena(arena.alloc_str(&d.message))
        };
        raw_diags.push(AsdlDiagnostic {
            message: msg,
            span: d.span,
            severity: d.severity as u32,
            code: d.code,
        });
    }
    let slice = arena.alloc_slice_copy(&raw_diags);
    (slice.as_ptr(), slice.len())
}

/// Runs a dialect parser across the C ABI boundary without unwinding.
///
/// Validates `options` and `src[..src_len]`, optionally copies the input into the arena when
/// [`PARSE_COPY_INPUT`] is set, enforces `max_arena_bytes` on the arena, invokes
/// `parse` inside `catch_unwind`, and always returns a non-null [`FlatTree`] session envelope.
///
/// If the target uses `panic = "abort"` (for example, `wasm32` targets), `catch_unwind` cannot
/// catch a panic. On these targets, a panic in `parse` or an arena allocation over
/// `max_arena_bytes` aborts the program.
///
/// # Safety
/// If `src_len > 0`, `src` must point to `src_len` readable bytes. Unless `options` sets
/// [`PARSE_COPY_INPUT`], `src` must remain valid until `release` is called on the returned
/// [`FlatTree`]. If `options` is non-null, it must point to a valid [`AsdlParseOptions`].
pub unsafe fn parse_entry<F>(
    parse: F,
    src: *const u8,
    src_len: usize,
    options: *const AsdlParseOptions,
) -> *mut FlatTree
where
    F: for<'a> ArenaParseFn<'a>,
{
    let schema = <F as ArenaParseFn<'static>>::SCHEMA;
    let opts = if options.is_null() {
        AsdlParseOptions::new()
    } else {
        unsafe { *options }
    };
    if (opts.flags & !PARSE_COPY_INPUT) != 0 {
        return alloc_inline_error_tree(
            schema,
            STATUS_INVALID_INPUT,
            0,
            AsdlDiagnostic::static_error("unknown parse option flags", AsdlSpan::UNKNOWN, 0),
        );
    }
    if opts.reserved != 0 {
        return alloc_inline_error_tree(
            schema,
            STATUS_INVALID_INPUT,
            0,
            AsdlDiagnostic::static_error(
                "non-zero reserved field in parse options",
                AsdlSpan::UNKNOWN,
                0,
            ),
        );
    }
    let bytes = if src_len == 0 {
        &[][..]
    } else if src.is_null() {
        return alloc_inline_error_tree(
            schema,
            STATUS_INVALID_INPUT,
            0,
            AsdlDiagnostic::static_error(
                "null input pointer with non-zero length",
                AsdlSpan::UNKNOWN,
                0,
            ),
        );
    } else {
        unsafe { std::slice::from_raw_parts(src, src_len) }
    };
    let sql = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => {
            let pos = e.valid_up_to() as i64;
            let loc = AsdlLocation::new(OptInt::NONE, OptInt::NONE, OptLong::some(pos));
            return alloc_inline_error_tree(
                schema,
                STATUS_INVALID_UTF8,
                0,
                AsdlDiagnostic::static_error("input is not UTF-8", AsdlSpan::new(loc, loc), 0),
            );
        }
    };

    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let arena = if opts.max_arena_bytes > 0 {
            Arena::with_silent_limit(opts.max_arena_bytes)
        } else {
            Arena::new()
        };
        let mut tree_flags: u16 = 0;
        let parse_sql = if opts.copy_input() {
            tree_flags |= TREE_FLAG_COPIED_INPUT;
            arena.alloc_str(sql).as_str()
        } else {
            sql
        };
        let (mut status, root_ptr, root_type, diagnostics) = parse.call_parse(&arena, parse_sql);
        if status == ParseStatus::Ok && root_ptr.is_none() {
            status = ParseStatus::Error;
        }
        if let Some(rp) = root_ptr {
            if status != ParseStatus::Ok && diagnostics.is_empty() {
                let raw = Box::into_raw(Box::new(ArenaTreeOwner {
                    flat: FlatTree {
                        status: status as u32,
                        root_type,
                        flags: tree_flags,
                        root_ptr: rp,
                        schema,
                        diagnostics: ptr::null(),
                        diagnostic_count: 1,
                        release: release_arena_tree,
                    },
                    arena: Some(arena),
                    inline_diag: AsdlDiagnostic::static_error("parse error", AsdlSpan::UNKNOWN, 0),
                }));
                unsafe {
                    (*raw).flat.diagnostics = &raw const (*raw).inline_diag;
                }
                return raw.cast::<FlatTree>();
            }
            let (diag_ptr, diag_count) = alloc_arena_diagnostics(&arena, &diagnostics);
            let owner = Box::new(ArenaTreeOwner {
                flat: FlatTree {
                    status: status as u32,
                    root_type,
                    flags: tree_flags,
                    root_ptr: rp,
                    schema,
                    diagnostics: diag_ptr,
                    diagnostic_count: diag_count,
                    release: release_arena_tree,
                },
                arena: Some(arena),
                inline_diag: AsdlDiagnostic::EMPTY,
            });
            Box::into_raw(owner).cast::<FlatTree>()
        } else {
            drop(arena);
            if diagnostics.is_empty() {
                return alloc_inline_error_tree(
                    schema,
                    status as u32,
                    tree_flags,
                    AsdlDiagnostic::static_error("parse error", AsdlSpan::UNKNOWN, 0),
                );
            }
            let msg_bytes: usize = diagnostics.iter().map(|d| d.message.len()).sum();
            let cap = msg_bytes + diagnostics.len() * std::mem::size_of::<AsdlDiagnostic>() + 64;
            let diag_arena = Arena::with_capacity(cap);
            let (diag_ptr, diag_count) = alloc_arena_diagnostics(&diag_arena, &diagnostics);
            let owner = Box::new(ArenaTreeOwner {
                flat: FlatTree {
                    status: status as u32,
                    root_type: NONE_U16,
                    flags: tree_flags,
                    root_ptr: ptr::null(),
                    schema,
                    diagnostics: diag_ptr,
                    diagnostic_count: diag_count,
                    release: release_arena_tree,
                },
                arena: Some(diag_arena),
                inline_diag: AsdlDiagnostic::EMPTY,
            });
            Box::into_raw(owner).cast::<FlatTree>()
        }
    }));

    match run {
        Ok(tree) => tree,
        Err(payload) => {
            if payload.is::<ArenaAllocLimit>() {
                alloc_inline_error_tree(
                    schema,
                    STATUS_ALLOC_LIMIT,
                    0,
                    AsdlDiagnostic::static_error(
                        "arena allocation limit exceeded",
                        AsdlSpan::UNKNOWN,
                        0,
                    ),
                )
            } else {
                alloc_inline_error_tree(
                    schema,
                    STATUS_PANIC,
                    0,
                    AsdlDiagnostic::static_error("panic in parse", AsdlSpan::UNKNOWN, 0),
                )
            }
        }
    }
}

/// Exports a dialect library descriptor under a per-dialect C symbol.
///
/// ```ignore
/// export_sql_dialect!(sql_dialect_snowflake, "snowflake", "1.0.0", parse);
/// ```
///
/// Expands to a `static` [`FlatDialect`] and
/// `pub extern "C" fn sql_dialect_snowflake() -> *const FlatDialect`. The
/// `parse` argument is a higher-ranked function returning `Result<R, E>` (with
/// `E: IntoDiagnostics`) or [`ParseOutput`].
#[macro_export]
macro_rules! export_sql_dialect {
    ($entry:ident, $name:expr, $version:expr, $parse:expr) => {
        /// The dialect descriptor entry point.
        #[unsafe(no_mangle)]
        pub extern "C" fn $entry() -> *const $crate::FlatDialect {
            static DIALECT: $crate::FlatDialect = $crate::FlatDialect {
                name: $crate::AsdlStr::from_static($name),
                dialect_version: $crate::AsdlStr::from_static($version),
                schema: &SCHEMA,
                parse: {
                    unsafe extern "C" fn wrapped(
                        src: *const u8,
                        src_len: usize,
                        options: *const $crate::AsdlParseOptions,
                    ) -> *mut $crate::FlatTree {
                        let parse = $parse;
                        unsafe { $crate::parse_entry(parse, src, src_len, options) }
                    }
                    wrapped
                },
            };
            &DIALECT
        }
    };
}

/// Exports a [`FlatDialectBundle`] discovery entry point listing multiple dialect functions.
///
/// ```ignore
/// export_sql_dialects!(sql_dialects, [sql_dialect_mini, legacy::sql_dialect_legacy]);
/// ```
#[macro_export]
macro_rules! export_sql_dialects {
    ($entry:ident, [$($dialect_fn:path),* $(,)?]) => {
        /// The dialect bundle discovery entry point.
        #[unsafe(no_mangle)]
        pub extern "C" fn $entry() -> *const $crate::FlatDialectBundle {
            const N: usize = <[()]>::len(&[$({ let _ = stringify!($dialect_fn); }),*]);
            struct PtrTable<const LEN: usize>([*const $crate::FlatDialect; LEN]);
            // SAFETY: Entries point to static `FlatDialect` descriptors.
            unsafe impl<const LEN: usize> Send for PtrTable<LEN> {}
            unsafe impl<const LEN: usize> Sync for PtrTable<LEN> {}

            static PTRS: std::sync::OnceLock<PtrTable<N>> = std::sync::OnceLock::new();
            static BUNDLE: std::sync::OnceLock<$crate::FlatDialectBundle> =
                std::sync::OnceLock::new();

            BUNDLE.get_or_init(|| {
                let table = PTRS.get_or_init(|| PtrTable([$($dialect_fn(),)*]));
                let dialects = if N == 0 {
                    std::ptr::null()
                } else {
                    table.0.as_ptr()
                };
                $crate::FlatDialectBundle {
                    runtime_abi_version: $crate::RUNTIME_ABI_VERSION,
                    count: N as u32,
                    dialects,
                }
            })
        }
    };
}

fn camel_sexpr(name: &str) -> String {
    name.split('_')
        .map(|p| p[..1].to_uppercase() + &p[1..])
        .collect()
}

fn write_node(node: Node, out: &mut String) {
    let is_sum = node.kind().is_some();
    let name_owned;
    let name = match node.kind() {
        Some(ctor) => ctor,
        None => {
            name_owned = camel_sexpr(node.type_name());
            &name_owned
        }
    };
    let fields = node.fields();
    let flat = node.flat();

    let printable: Vec<usize> = (0..fields.len())
        .filter(|&i| !flat.resolve_name(fields[i].name).starts_with("span"))
        .collect();

    let mut rendered: Vec<(usize, Value)> = Vec::new();
    for &i in &printable {
        let value = node.field_at(i).expect("index in range");
        let elided = match &value {
            Value::None => true,
            Value::Bool(b) => !b && fields[i].enc == FlatEnc::Bool as u8,
            Value::Seq(s) => s.is_empty(),
            _ => false,
        };
        if !elided {
            rendered.push((i, value));
        }
    }

    if is_sum && rendered.is_empty() {
        out.push_str(name);
        return;
    }
    out.push('(');
    out.push_str(name);
    for (i, value) in rendered {
        out.push_str(" (");
        out.push_str(flat.resolve_name(fields[i].name));
        out.push(' ');
        write_value(flat, value, out);
        out.push(')');
    }
    out.push(')');
}

fn write_value(flat: &FlatTree, value: Value, out: &mut String) {
    match value {
        Value::None => out.push_str("None"),
        Value::Bool(b) => out.push_str(if b { "true" } else { "false" }),
        Value::Byte(v) => push_int(v as i64, out),
        Value::Int(v) => push_int(v as i64, out),
        Value::Long(v) => push_int(v, out),
        Value::Str(s) => write_escaped(s, out),
        Value::SimpleSum(ty, tag) => {
            let name = flat.simple_variant_name(ty, tag).expect("tag in range");
            out.push_str(name);
        }
        Value::Node(n) => write_node(n, out),
        Value::Seq(s) => {
            out.push('[');
            for (i, item) in s.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                write_value(flat, item, out);
            }
            out.push(']');
        }
    }
}

fn push_int(v: i64, out: &mut String) {
    write!(out, "{v}").expect("writing to a String cannot fail");
}

/// Host-side dynamic loader for dialect shared libraries.
#[cfg(all(feature = "loader", any(unix, windows)))]
pub mod loader {
    use std::path::Path;

    use super::{
        AbiError, FlatDialect, FlatDialectBundle, FlatSchema, OwnedSource, PARSE_COPY_INPUT,
        ParseError, ParseOptions, ParseStatus, PortTable, RUNTIME_ABI_VERSION, StableSpec, Tree,
        validate_schema,
    };

    /// Loaded dialect library descriptor and parse entry point.
    ///
    /// The library stays loaded for the rest of the process so descriptors and
    /// trees remain valid.
    pub struct Dialect {
        descriptor: &'static FlatDialect,
    }

    /// Loaded bundle of dialect descriptors from one shared library.
    pub struct DialectBundle {
        raw: &'static FlatDialectBundle,
    }

    /// Reason a dialect library was not loaded.
    #[derive(Debug)]
    pub enum LoadError {
        /// `dlopen` failed.
        Open(String),
        /// The library exports no matching entry point or dialect name.
        MissingSymbol(String),
        /// The descriptor failed the version handshake.
        Abi(AbiError),
        /// The schema failed load-time validation.
        BadSchema(String),
    }

    impl std::fmt::Display for LoadError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                LoadError::Open(e) => write!(f, "cannot load the dialect library: {e}"),
                LoadError::MissingSymbol(s) => {
                    write!(f, "the library exports no `{s}` entry point")
                }
                LoadError::Abi(e) => write!(f, "the dialect library was refused: {e}"),
                LoadError::BadSchema(e) => {
                    write!(f, "the dialect library's schema is invalid: {e}")
                }
            }
        }
    }

    impl std::error::Error for LoadError {}

    impl DialectBundle {
        /// Loads a [`FlatDialectBundle`] from the shared library at `path` under `symbol`.
        ///
        /// # Safety
        /// `path` must name a trusted dialect library. Loading runs library initializers
        /// and calls `symbol`.
        pub unsafe fn load(path: &Path, symbol: &str) -> Result<DialectBundle, LoadError> {
            let lib = unsafe { libloading::Library::new(path) }
                .map_err(|e| LoadError::Open(e.to_string()))?;
            let entry = unsafe {
                lib.get::<unsafe extern "C" fn() -> *const FlatDialectBundle>(symbol.as_bytes())
            }
            .map_err(|_| LoadError::MissingSymbol(symbol.to_string()))?;
            let raw = unsafe { entry() };
            if raw.is_null() {
                return Err(LoadError::BadSchema("null dialect bundle".to_string()));
            }
            let bundle = unsafe { Self::from_raw(&*raw) }?;
            std::mem::forget(lib);
            Ok(bundle)
        }

        /// Wraps a static [`FlatDialectBundle`] after checking its runtime ABI version.
        ///
        /// # Safety
        /// `raw` and all non-null entries in `raw.dialects` must be valid for `'static`.
        pub unsafe fn from_raw(
            raw: &'static FlatDialectBundle,
        ) -> Result<DialectBundle, LoadError> {
            if raw.runtime_abi_version != RUNTIME_ABI_VERSION {
                return Err(LoadError::Abi(AbiError::RuntimeAbiVersion {
                    found: raw.runtime_abi_version,
                    expected: RUNTIME_ABI_VERSION,
                }));
            }
            if raw.count > 0 && raw.dialects.is_null() {
                return Err(LoadError::BadSchema("null dialect bundle table".to_string()));
            }
            Ok(DialectBundle { raw })
        }

        /// Returns the `dbt-asdl` runtime ABI version reported by this bundle.
        #[inline]
        pub fn runtime_abi_version(&self) -> u32 {
            self.raw.runtime_abi_version
        }

        /// Returns the number of dialect descriptors in this bundle.
        #[inline]
        pub fn len(&self) -> usize {
            self.raw.count as usize
        }

        /// Returns `true` if this bundle contains no dialects.
        #[inline]
        pub fn is_empty(&self) -> bool {
            self.raw.count == 0
        }

        /// Returns all non-null dialect descriptors in this bundle.
        pub fn descriptors(&self) -> Vec<&'static FlatDialect> {
            unsafe { self.raw.dialects_slice() }
                .iter()
                .filter(|&&ptr| !ptr.is_null())
                .map(|&ptr| unsafe { &*ptr })
                .collect()
        }

        /// Finds the dialect named `name` and validates its schema against `abi_version`.
        pub fn lookup(&self, name: &str, abi_version: u32) -> Result<Dialect, LoadError> {
            let desc = unsafe { self.raw.lookup(name) }
                .ok_or_else(|| LoadError::MissingSymbol(name.to_string()))?;
            unsafe { Dialect::from_descriptor(desc, abi_version) }
        }
    }

    fn tree_into_result<'src>(tree: Tree<'src>) -> Result<Tree<'src>, ParseError> {
        if tree.status() == ParseStatus::Ok && tree.has_root() {
            Ok(tree)
        } else {
            let err = ParseError {
                status: tree.status(),
                diagnostics: tree.diagnostics().iter().map(|d| d.to_owned()).collect(),
            };
            Err(err)
        }
    }

    impl Dialect {
        /// Loads the dialect library at `path` under `name` and runs the version handshake.
        ///
        /// The entry symbol is `sql_dialect_<name>`.
        ///
        /// # Safety
        /// `path` must name a trusted dialect library. Loading runs library initializers
        /// and calls its entry point.
        pub unsafe fn load(
            path: &Path,
            name: &str,
            abi_version: u32,
        ) -> Result<Dialect, LoadError> {
            let lib = unsafe { libloading::Library::new(path) }
                .map_err(|e| LoadError::Open(e.to_string()))?;
            let symbol = format!("sql_dialect_{name}");
            let entry = unsafe {
                lib.get::<unsafe extern "C" fn() -> *const FlatDialect>(symbol.as_bytes())
            }
            .map_err(|_| LoadError::MissingSymbol(symbol))?;
            let raw = unsafe { entry() };
            if raw.is_null() {
                return Err(LoadError::BadSchema("null descriptor".to_string()));
            }
            let descriptor = unsafe { &*raw };
            let dialect = unsafe { Self::from_descriptor(descriptor, abi_version) }?;
            std::mem::forget(lib);
            Ok(dialect)
        }

        /// Creates a [`Dialect`] from a static descriptor after validating its schema.
        ///
        /// # Safety
        /// `descriptor` must be valid for `'static` and come from a trusted dialect build.
        pub unsafe fn from_descriptor(
            descriptor: &'static FlatDialect,
            abi_version: u32,
        ) -> Result<Dialect, LoadError> {
            if descriptor.schema.is_null() {
                return Err(LoadError::Abi(AbiError::NullSchema));
            }
            let schema = unsafe { &*descriptor.schema };
            if schema.runtime_abi_version != RUNTIME_ABI_VERSION {
                return Err(LoadError::Abi(AbiError::RuntimeAbiVersion {
                    found: schema.runtime_abi_version,
                    expected: RUNTIME_ABI_VERSION,
                }));
            }
            if schema.abi_version != abi_version {
                return Err(LoadError::Abi(AbiError::AbiVersion {
                    found: schema.abi_version,
                    expected: abi_version,
                }));
            }
            unsafe { validate_schema(schema, abi_version) }.map_err(LoadError::BadSchema)?;
            Ok(Dialect { descriptor })
        }

        /// Returns the library descriptor.
        pub fn descriptor(&self) -> &FlatDialect {
            self.descriptor
        }

        /// Returns the static schema descriptor of the library.
        pub fn schema(&self) -> &FlatSchema {
            unsafe { &*self.descriptor.schema }
        }

        /// Returns the ASDL module name from the schema descriptor.
        pub fn module_name(&self) -> &str {
            unsafe { self.schema().module_name() }
        }

        /// Returns the `dbt-asdl` runtime ABI version of the loaded library.
        pub fn runtime_abi_version(&self) -> u32 {
            self.schema().runtime_abi_version
        }

        /// Returns the schema ABI version of the loaded library.
        pub fn abi_version(&self) -> u32 {
            self.schema().abi_version
        }

        /// Returns the dialect identifier name.
        pub fn name(&self) -> &str {
            self.descriptor.name()
        }

        /// Returns the dialect library version string.
        pub fn dialect_version(&self) -> &str {
            self.descriptor.dialect_version()
        }

        /// Returns the FNV-1a/64 schema hash of the loaded library.
        pub fn schema_hash(&self) -> u64 {
            self.schema().schema_hash
        }

        /// Validates this dialect schema against `spec` and builds an `O(1)` [`PortTable`].
        pub fn bind<const N: usize>(
            &self,
            spec: &StableSpec<N>,
        ) -> Result<PortTable<N>, LoadError> {
            if self.abi_version() != spec.abi_version {
                return Err(LoadError::Abi(AbiError::AbiVersion {
                    found: self.abi_version(),
                    expected: spec.abi_version,
                }));
            }
            // SAFETY: `self.schema()` passed load-time schema validation.
            unsafe { PortTable::bind(self.schema(), spec) }.map_err(LoadError::BadSchema)
        }

        /// Parses `sql` with `options` and returns the full [`Tree`] parse-session envelope.
        ///
        /// The returned tree preserves warnings, error-recovered partial trees, and diagnostics.
        pub fn parse_with_options<'src>(
            &self,
            sql: &'src str,
            options: ParseOptions,
        ) -> Tree<'src> {
            let raw = unsafe { (self.descriptor.parse)(sql.as_ptr(), sql.len(), &options) };
            let tree =
                unsafe { Tree::from_raw(raw) }.expect("the library passed the load-time handshake");
            assert_eq!(tree.abi_version(), self.abi_version());
            tree
        }

        /// Parses `sql` and returns a [`Tree`] that borrows `sql` for `'src`.
        ///
        /// ```compile_fail
        /// use dbt_asdl::{Dialect, ParseError, Tree};
        ///
        /// fn dangling(dialect: &Dialect) -> Result<Tree<'static>, ParseError> {
        ///     let sql = String::from("SELECT 1");
        ///     dialect.parse(&sql)
        /// }
        /// ```
        pub fn parse<'src>(&self, sql: &'src str) -> Result<Tree<'src>, ParseError> {
            tree_into_result(self.parse_with_options(sql, ParseOptions::new()))
        }

        /// Copies `sql` into the tree arena (`PARSE_COPY_INPUT`) and returns a self-contained
        /// `'static` [`Tree`] session envelope.
        ///
        /// Because the tree arena owns the copied input, [`Tree::into_raw`] succeeds on the
        /// returned tree.
        pub fn parse_copy_with_options(
            &self,
            sql: &str,
            mut options: ParseOptions,
        ) -> Tree<'static> {
            options.flags |= PARSE_COPY_INPUT;
            let raw = unsafe { (self.descriptor.parse)(sql.as_ptr(), sql.len(), &options) };
            let tree = unsafe { Tree::<'static>::from_raw(raw) }
                .expect("the library passed the load-time handshake");
            assert_eq!(tree.abi_version(), self.abi_version());
            assert!(
                !tree.has_root() || tree.has_copied_input(),
                "dialect did not honor PARSE_COPY_INPUT"
            );
            tree
        }

        /// Copies `sql` into the tree arena and returns a self-contained `'static` [`Tree`].
        pub fn parse_copy(&self, sql: &str) -> Result<Tree<'static>, ParseError> {
            tree_into_result(self.parse_copy_with_options(sql, ParseOptions::new()))
        }

        /// Parses an owned `String` with `options` and returns the full `'static` [`Tree`]
        /// session envelope.
        ///
        /// If `options` sets [`PARSE_COPY_INPUT`], copies `sql` into the tree arena and drops
        /// `sql` immediately so [`Tree::into_raw`] succeeds on the returned tree. Otherwise
        /// borrows `sql` zero-copy and drops it after the arena releases.
        pub fn parse_owned_with_options(
            &self,
            sql: String,
            options: ParseOptions,
        ) -> Tree<'static> {
            if options.copy_input() {
                return self.parse_copy_with_options(&sql, options);
            }
            let owned_src = OwnedSource::from_string(sql);
            let raw =
                unsafe { (self.descriptor.parse)(owned_src.ptr.as_ptr(), owned_src.len, &options) };
            let mut tree = unsafe { Tree::<'static>::from_raw(raw) }
                .expect("the library passed the load-time handshake");
            assert_eq!(tree.abi_version(), self.abi_version());
            if tree.has_root() {
                tree._owned_src = Some(owned_src);
            }
            tree
        }

        /// Parses an owned `String` without copying its bytes and returns a `'static` [`Tree`].
        ///
        /// The returned tree frees the `String` buffer after releasing the arena.
        pub fn parse_owned(&self, sql: String) -> Result<Tree<'static>, ParseError> {
            tree_into_result(self.parse_owned_with_options(sql, ParseOptions::new()))
        }
    }
}

#[cfg(all(feature = "loader", any(unix, windows)))]
pub use loader::{Dialect, DialectBundle, LoadError};
#[cfg(test)]
mod tests {
    use std::mem::{align_of, size_of};

    use std::mem::offset_of;

    use super::{
        AbiError, Arena, ArenaRoot, ArenaStr, AsdlDiagnostic, AsdlLocation, AsdlParseOptions,
        AsdlSpan, AsdlStr, Diagnostic, DiagnosticSeverity, FIELD_FLAG_ATTR, FlatCtorInfo,
        FlatDialect, FlatDialectBundle, FlatEnc, FlatFieldInfo, FlatName, FlatSchema, FlatTree,
        FlatTypeInfo, FlatTypeKind, NONE_I32, NONE_I64, NONE_U8, NONE_U16, Node, OptBool, OptByte,
        OptEnum, OptInt, OptLong, OptPortRef, OptStr, PARSE_COPY_INPUT, ParseOptions, ParseOutput,
        ParseStatus, PortRef, RUNTIME_ABI_VERSION, SEVERITY_ERROR, SEVERITY_NOTE, SEVERITY_WARNING,
        STATUS_ALLOC_LIMIT, STATUS_ERROR, STATUS_INVALID_INPUT, STATUS_INVALID_UTF8, STATUS_OK,
        STATUS_PANIC, SeqView, Sexpr, SimpleSum, TREE_FLAG_COPIED_INPUT, TYPE_FLAG_STABLE, Tree,
        TreeView, Value, parse_entry, validate_schema,
    };
    use crate::ArenaList;

    #[test]
    fn opt_scalar_layouts_and_roundtrips() {
        assert_eq!(size_of::<OptBool>(), 1);
        assert_eq!(align_of::<OptBool>(), 1);
        assert_eq!(OptBool::NONE.value, NONE_U8);
        assert!(OptBool::NONE.is_none());
        assert_eq!(OptBool::NONE.get(), None);
        assert_eq!(OptBool::from(None), OptBool::NONE);
        assert_eq!(OptBool::from(Some(false)).get(), Some(false));
        assert_eq!(OptBool::from(Some(true)).get(), Some(true));
        assert!(!OptBool::from(Some(false)).is_none());
        assert!(!OptBool::from(Some(true)).is_none());

        assert_eq!(size_of::<OptByte>(), 2);
        assert_eq!(align_of::<OptByte>(), 1);
        assert!(OptByte::NONE.is_none());
        assert_eq!(OptByte::NONE.get(), None);
        assert_eq!(OptByte::from(None), OptByte::NONE);
        for b in [0u8, 1, 64, 127, 254, u8::MAX] {
            let opt = OptByte::from(Some(b));
            assert!(!opt.is_none());
            assert_eq!(opt.get(), Some(b));
        }

        assert_eq!(size_of::<OptInt>(), 4);
        assert_eq!(align_of::<OptInt>(), 4);
        assert_eq!(OptInt::NONE.value, NONE_I32);
        assert!(OptInt::NONE.is_none());
        assert_eq!(OptInt::NONE.get(), None);
        assert_eq!(OptInt::from(None), OptInt::NONE);
        for v in [i32::MIN + 1, -1, 0, 1, 42, i32::MAX] {
            let opt = OptInt::from(Some(v));
            assert!(!opt.is_none());
            assert_eq!(opt.get(), Some(v));
        }

        assert_eq!(size_of::<OptLong>(), 8);
        assert_eq!(align_of::<OptLong>(), align_of::<i64>());
        assert_eq!(OptLong::NONE.value, NONE_I64);
        assert!(OptLong::NONE.is_none());
        assert_eq!(OptLong::NONE.get(), None);
        assert_eq!(OptLong::from(None), OptLong::NONE);
        for v in [i64::MIN + 1, -1, 0, 1, 42, i64::MAX] {
            let opt = OptLong::from(Some(v));
            assert!(!opt.is_none());
            assert_eq!(opt.get(), Some(v));
        }
    }

    #[test]
    fn descriptor_and_header_layouts() {
        assert_eq!(size_of::<FlatName>(), 4);
        assert_eq!(align_of::<FlatName>(), 2);

        assert_eq!(size_of::<FlatFieldInfo>(), 10);
        assert_eq!(align_of::<FlatFieldInfo>(), 2);
        assert_eq!(offset_of!(FlatFieldInfo, offset), 4);
        assert_eq!(offset_of!(FlatFieldInfo, type_index), 6);
        assert_eq!(offset_of!(FlatFieldInfo, enc), 8);
        assert_eq!(offset_of!(FlatFieldInfo, flags), 9);

        assert_eq!(size_of::<FlatCtorInfo>(), 14);
        assert_eq!(align_of::<FlatCtorInfo>(), 2);
        assert_eq!(offset_of!(FlatCtorInfo, payload_size), 8);

        assert_eq!(size_of::<FlatTypeInfo>(), 18);
        assert_eq!(align_of::<FlatTypeInfo>(), 2);
        assert_eq!(offset_of!(FlatTypeInfo, record_size), 6);
        assert_eq!(offset_of!(FlatTypeInfo, record_align), 8);
        assert_eq!(offset_of!(FlatTypeInfo, flags), 9);
        assert_eq!(offset_of!(FlatTypeInfo, ctor_off), 10);

        assert_eq!(size_of::<AsdlLocation>(), 16);
        assert_eq!(align_of::<AsdlLocation>(), align_of::<i64>());
        assert_eq!(offset_of!(AsdlLocation, lineno), 0);
        assert_eq!(offset_of!(AsdlLocation, col_offset), 4);
        assert_eq!(offset_of!(AsdlLocation, index), 8);

        assert_eq!(size_of::<AsdlSpan>(), 32);
        assert_eq!(align_of::<AsdlSpan>(), align_of::<i64>());
        assert_eq!(offset_of!(AsdlSpan, start), 0);
        assert_eq!(offset_of!(AsdlSpan, end), 16);

        if size_of::<*const u8>() == 8 {
            assert_eq!(size_of::<PortRef<'_>>(), 8);
            assert_eq!(align_of::<PortRef<'_>>(), 8);
            assert_eq!(size_of::<Option<PortRef<'_>>>(), 8);
            assert_eq!(size_of::<OptPortRef<'_>>(), 8);
            assert_eq!(align_of::<OptPortRef<'_>>(), 8);

            assert_eq!(size_of::<AsdlStr>(), 16);
            assert_eq!(align_of::<AsdlStr>(), 8);
            assert_eq!(size_of::<AsdlDiagnostic>(), 56);
            assert_eq!(align_of::<AsdlDiagnostic>(), 8);
            assert_eq!(offset_of!(AsdlDiagnostic, message), 0);
            assert_eq!(offset_of!(AsdlDiagnostic, span), 16);
            assert_eq!(offset_of!(AsdlDiagnostic, severity), 48);
            assert_eq!(offset_of!(AsdlDiagnostic, code), 52);

            assert_eq!(size_of::<AsdlParseOptions>(), 16);
            assert_eq!(align_of::<AsdlParseOptions>(), 8);
            assert_eq!(offset_of!(AsdlParseOptions, flags), 0);
            assert_eq!(offset_of!(AsdlParseOptions, reserved), 4);
            assert_eq!(offset_of!(AsdlParseOptions, max_arena_bytes), 8);

            assert_eq!(size_of::<FlatTree>(), 48);
            assert_eq!(align_of::<FlatTree>(), 8);
            assert_eq!(offset_of!(FlatTree, status), 0);
            assert_eq!(offset_of!(FlatTree, root_type), 4);
            assert_eq!(offset_of!(FlatTree, flags), 6);
            assert_eq!(offset_of!(FlatTree, root_ptr), 8);
            assert_eq!(offset_of!(FlatTree, schema), 16);
            assert_eq!(offset_of!(FlatTree, diagnostics), 24);
            assert_eq!(offset_of!(FlatTree, diagnostic_count), 32);
            assert_eq!(offset_of!(FlatTree, release), 40);

            assert_eq!(size_of::<FlatDialect>(), 48);
            assert_eq!(align_of::<FlatDialect>(), 8);
            assert_eq!(offset_of!(FlatDialect, name), 0);
            assert_eq!(offset_of!(FlatDialect, dialect_version), 16);
            assert_eq!(offset_of!(FlatDialect, schema), 32);
            assert_eq!(offset_of!(FlatDialect, parse), 40);

            assert_eq!(size_of::<FlatDialectBundle>(), 16);
            assert_eq!(align_of::<FlatDialectBundle>(), 8);
            assert_eq!(offset_of!(FlatDialectBundle, runtime_abi_version), 0);
            assert_eq!(offset_of!(FlatDialectBundle, count), 4);
            assert_eq!(offset_of!(FlatDialectBundle, dialects), 8);

            assert_eq!(size_of::<FlatSchema>(), 64);
            assert_eq!(align_of::<FlatSchema>(), 8);
            assert_eq!(offset_of!(FlatSchema, module_name), 26);
            assert_eq!(offset_of!(FlatSchema, flags), 30);
            assert_eq!(offset_of!(FlatSchema, strings), 32);

            assert_eq!(size_of::<TreeView<'_>>(), 8);
            assert_eq!(align_of::<TreeView<'_>>(), 8);
            assert_eq!(size_of::<Option<TreeView<'_>>>(), 8);

            assert_eq!(size_of::<Node<'_>>(), 24);
            assert_eq!(align_of::<Node<'_>>(), 8);
            assert_eq!(size_of::<Option<Node<'_>>>(), 24);

            assert_eq!(size_of::<SeqView<'_>>(), 24);
            assert_eq!(align_of::<SeqView<'_>>(), 8);
            assert_eq!(size_of::<Option<SeqView<'_>>>(), 24);

            assert_eq!(size_of::<Value<'_>>(), 32);
            assert_eq!(align_of::<Value<'_>>(), 8);
        } else if size_of::<*const u8>() == 4 {
            assert_eq!(size_of::<AsdlDiagnostic>(), 48);
            assert_eq!(size_of::<AsdlParseOptions>(), 12);
            assert_eq!(size_of::<FlatTree>(), 28);
            assert_eq!(size_of::<FlatDialect>(), 24);
            assert_eq!(size_of::<FlatDialectBundle>(), 12);
            assert_eq!(size_of::<FlatSchema>(), 48);
        }
    }

    #[test]
    fn opt_scalars_and_opt_enum_layouts_and_behavior() {
        use std::mem::{needs_drop, offset_of};

        #[repr(u8)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        enum TestOp {
            Add = 0,
            Sub = 1,
        }

        impl SimpleSum for TestOp {
            fn into_u8(self) -> u8 {
                self as u8
            }

            fn from_u8(v: u8) -> Option<Self> {
                match v {
                    0 => Some(Self::Add),
                    1 => Some(Self::Sub),
                    _ => None,
                }
            }
        }

        impl Sexpr for TestOp {
            fn write_sexpr(&self, out: &mut String) {
                match self {
                    Self::Add => out.push_str("Add"),
                    Self::Sub => out.push_str("Sub"),
                }
            }
        }

        assert!(!needs_drop::<OptBool>());
        assert!(!needs_drop::<OptByte>());
        assert!(!needs_drop::<OptInt>());
        assert!(!needs_drop::<OptLong>());
        assert!(!needs_drop::<OptEnum<TestOp>>());

        assert_eq!(size_of::<OptBool>(), 1);
        assert_eq!(align_of::<OptBool>(), 1);
        assert_eq!(size_of::<OptByte>(), 2);
        assert_eq!(align_of::<OptByte>(), 1);
        assert_eq!(offset_of!(OptByte, is_some), 0);
        assert_eq!(offset_of!(OptByte, value), 1);
        assert_eq!(size_of::<OptInt>(), 4);
        assert_eq!(align_of::<OptInt>(), 4);
        assert_eq!(size_of::<OptLong>(), 8);
        assert_eq!(align_of::<OptLong>(), 8);
        assert_eq!(size_of::<OptEnum<TestOp>>(), 1);
        assert_eq!(align_of::<OptEnum<TestOp>>(), 1);
        assert_eq!(offset_of!(OptEnum<TestOp>, raw), 0);

        assert_eq!(OptBool::default(), OptBool::NONE);
        assert!(OptBool::NONE.is_none());
        assert!(!OptBool::NONE.is_some());
        assert_eq!(OptBool::NONE.get(), None);
        assert_eq!(OptBool::NONE.to_sexpr(), "None");
        assert!(OptBool::some(true).is_some());
        assert_eq!(OptBool::some(true).get(), Some(true));
        assert_eq!(OptBool::some(false).get(), Some(false));
        assert_eq!(OptBool::some(true).to_sexpr(), "true");
        assert_eq!(OptBool::from(Some(false)), OptBool::some(false));

        assert_eq!(OptByte::default(), OptByte::NONE);
        assert!(OptByte::NONE.is_none());
        assert_eq!(OptByte::NONE.to_sexpr(), "None");
        assert!(OptByte::some(0).is_some());
        assert_eq!(OptByte::some(0).get(), Some(0));
        assert_eq!(OptByte::some(255).get(), Some(255));
        assert_eq!(OptByte::some(42).to_sexpr(), "42");

        assert_eq!(OptInt::default(), OptInt::NONE);
        assert!(OptInt::NONE.is_none());
        assert_eq!(OptInt::NONE.to_sexpr(), "None");
        assert!(OptInt::some(-7).is_some());
        assert_eq!(OptInt::some(-7).get(), Some(-7));
        assert_eq!(OptInt::some(-7).to_sexpr(), "-7");

        assert_eq!(OptLong::default(), OptLong::NONE);
        assert!(OptLong::NONE.is_none());
        assert_eq!(OptLong::NONE.to_sexpr(), "None");
        assert!(OptLong::some(9_000_000_000).is_some());
        assert_eq!(OptLong::some(9_000_000_000).get(), Some(9_000_000_000));
        assert_eq!(OptLong::some(9_000_000_000).to_sexpr(), "9000000000");

        let none_op = OptEnum::<TestOp>::default();
        assert_eq!(none_op, OptEnum::NONE);
        assert!(none_op.is_none());
        assert!(!none_op.is_some());
        assert_eq!(none_op.get(), None);
        assert_eq!(format!("{none_op:?}"), "None");
        assert_eq!(none_op.to_sexpr(), "None");

        let add_op = OptEnum::some(TestOp::Add);
        assert!(add_op.is_some());
        assert!(!add_op.is_none());
        assert_eq!(add_op.raw(), 0);
        assert_eq!(add_op.get(), Some(TestOp::Add));
        assert_eq!(format!("{add_op:?}"), "Some(Add)");
        assert_eq!(add_op.to_sexpr(), "Add");
        assert_eq!(OptEnum::from(Some(TestOp::Sub)), OptEnum::some(TestOp::Sub));
        assert_eq!(OptEnum::<TestOp>::from(None), OptEnum::NONE);

        fn hash_of<T: std::hash::Hash>(value: &T) -> u64 {
            let mut h = std::hash::DefaultHasher::new();
            value.hash(&mut h);
            std::hash::Hasher::finish(&h)
        }

        let dirty_none_byte = OptByte {
            is_some: 0,
            value: 42,
        };
        assert!(dirty_none_byte.is_none());
        assert_eq!(dirty_none_byte, OptByte::NONE);
        assert_eq!(hash_of(&dirty_none_byte), hash_of(&OptByte::NONE));
        assert_eq!(format!("{dirty_none_byte:?}"), "None");

        let alt_some_byte = OptByte {
            is_some: 2,
            value: 7,
        };
        assert_eq!(alt_some_byte, OptByte::some(7));
        assert_eq!(hash_of(&alt_some_byte), hash_of(&OptByte::some(7)));
        assert_eq!(format!("{alt_some_byte:?}"), "Some(7)");

        let alt_true_bool = OptBool { value: 2 };
        assert_eq!(alt_true_bool, OptBool::some(true));
        assert_eq!(hash_of(&alt_true_bool), hash_of(&OptBool::some(true)));
        assert_eq!(format!("{alt_true_bool:?}"), "Some(true)");
        assert_eq!(format!("{:?}", OptBool::NONE), "None");

        assert_eq!(format!("{:?}", OptInt::NONE), "None");
        assert_eq!(format!("{:?}", OptInt::some(-7)), "Some(-7)");
        assert_eq!(format!("{:?}", OptLong::NONE), "None");
        assert_eq!(format!("{:?}", OptLong::some(9)), "Some(9)");
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct TestSpan {
        start: i32,
        end: i32,
    }

    #[repr(C)]
    struct TestPayload<'a> {
        span: TestSpan,
        text: ArenaStr<'a>,
    }

    #[repr(C, u16)]
    enum TestSum<'a> {
        Text(&'a mut TestPayload<'a>) = 0,
        Empty = 1,
    }

    #[repr(C)]
    struct TestRoot<'a> {
        span: TestSpan,
        label: ArenaStr<'a>,
        note: OptStr<'a>,
        nums: ArenaList<'a, i32>,
        spans: ArenaList<'a, TestSpan>,
        items: ArenaList<'a, &'a TestSum<'a>>,
        opt_item: Option<&'a TestSum<'a>>,
    }

    const TEST_STRINGS: &[u8] =
        b"TestModintstringtest_spantest_sumtest_rootTextEmptystartendspantextlabelnotenumsspansitemsopt_item";

    const fn name_in(pool: &[u8], needle: &[u8]) -> FlatName {
        let mut i = 0;
        while i + needle.len() <= pool.len() {
            let mut j = 0;
            let mut eq = true;
            while j < needle.len() {
                if pool[i + j] != needle[j] {
                    eq = false;
                    break;
                }
                j += 1;
            }
            if eq {
                return FlatName {
                    off: i as u16,
                    len: needle.len() as u16,
                };
            }
            i += 1;
        }
        panic!("name not found in pool")
    }

    static TEST_FIELDS: &[FlatFieldInfo] = &[
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"start"),
            offset: offset_of!(TestSpan, start) as u16,
            type_index: 0,
            enc: FlatEnc::Int as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"end"),
            offset: offset_of!(TestSpan, end) as u16,
            type_index: 0,
            enc: FlatEnc::Int as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"span"),
            offset: offset_of!(TestPayload<'static>, span) as u16,
            type_index: 2,
            enc: FlatEnc::InlineNode as u8,
            flags: FIELD_FLAG_ATTR,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"text"),
            offset: offset_of!(TestPayload<'static>, text) as u16,
            type_index: 1,
            enc: FlatEnc::Str as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"span"),
            offset: offset_of!(TestRoot<'static>, span) as u16,
            type_index: 2,
            enc: FlatEnc::InlineNode as u8,
            flags: FIELD_FLAG_ATTR,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"label"),
            offset: offset_of!(TestRoot<'static>, label) as u16,
            type_index: 1,
            enc: FlatEnc::Str as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"note"),
            offset: offset_of!(TestRoot<'static>, note) as u16,
            type_index: 1,
            enc: FlatEnc::OptStr as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"nums"),
            offset: offset_of!(TestRoot<'static>, nums) as u16,
            type_index: 0,
            enc: FlatEnc::Seq as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"spans"),
            offset: offset_of!(TestRoot<'static>, spans) as u16,
            type_index: 2,
            enc: FlatEnc::Seq as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"items"),
            offset: offset_of!(TestRoot<'static>, items) as u16,
            type_index: 3,
            enc: FlatEnc::Seq as u8,
            flags: 0,
        },
        FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"opt_item"),
            offset: offset_of!(TestRoot<'static>, opt_item) as u16,
            type_index: 3,
            enc: FlatEnc::OptNode as u8,
            flags: 0,
        },
    ];

    static TEST_CTORS: &[FlatCtorInfo] = &[
        FlatCtorInfo {
            name: name_in(TEST_STRINGS, b"Text"),
            tag: 0,
            type_index: 3,
            payload_size: size_of::<TestPayload<'static>>() as u16,
            field_off: 2,
            field_count: 2,
        },
        FlatCtorInfo {
            name: name_in(TEST_STRINGS, b"Empty"),
            tag: 1,
            type_index: 3,
            payload_size: NONE_U16,
            field_off: 0,
            field_count: 0,
        },
    ];

    static TEST_TYPES: &[FlatTypeInfo] = &[
        FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"int"),
            kind: FlatTypeKind::Builtin as u8,
            enc: FlatEnc::Int as u8,
            record_size: 0,
            record_align: 0,
            flags: 0,
            ctor_off: 0,
            ctor_count: 0,
            field_off: 0,
            field_count: 0,
        },
        FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"string"),
            kind: FlatTypeKind::Builtin as u8,
            enc: FlatEnc::Str as u8,
            record_size: 0,
            record_align: 0,
            flags: 0,
            ctor_off: 0,
            ctor_count: 0,
            field_off: 0,
            field_count: 0,
        },
        FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_span"),
            kind: FlatTypeKind::Product as u8,
            enc: FlatEnc::InlineNode as u8,
            record_size: size_of::<TestSpan>() as u16,
            record_align: align_of::<TestSpan>() as u8,
            flags: TYPE_FLAG_STABLE,
            ctor_off: 0,
            ctor_count: 0,
            field_off: 0,
            field_count: 2,
        },
        FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_sum"),
            kind: FlatTypeKind::Sum as u8,
            enc: FlatEnc::Node as u8,
            record_size: 0,
            record_align: 0,
            flags: 0,
            ctor_off: 0,
            ctor_count: 2,
            field_off: 0,
            field_count: 0,
        },
        FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_root"),
            kind: FlatTypeKind::Product as u8,
            enc: FlatEnc::Node as u8,
            record_size: size_of::<TestRoot<'static>>() as u16,
            record_align: align_of::<TestRoot<'static>>() as u8,
            flags: 0,
            ctor_off: 0,
            ctor_count: 0,
            field_off: 4,
            field_count: 7,
        },
    ];

    static TEST_SCHEMA: FlatSchema = FlatSchema {
        runtime_abi_version: RUNTIME_ABI_VERSION,
        abi_version: 1,
        schema_hash: 0x1234_5678_9abc_def0,
        strings_len: TEST_STRINGS.len() as u32,
        type_count: TEST_TYPES.len() as u16,
        ctor_count: TEST_CTORS.len() as u16,
        field_count: TEST_FIELDS.len() as u16,
        module_name: name_in(TEST_STRINGS, b"TestMod"),
        flags: 0,
        strings: TEST_STRINGS.as_ptr(),
        types: TEST_TYPES.as_ptr(),
        ctors: TEST_CTORS.as_ptr(),
        fields: TEST_FIELDS.as_ptr(),
    };

    static DRIFTED_SCHEMA: FlatSchema = FlatSchema {
        runtime_abi_version: RUNTIME_ABI_VERSION,
        abi_version: 1,
        schema_hash: 0xfeed_face_cafe_babe,
        strings_len: TEST_STRINGS.len() as u32,
        type_count: TEST_TYPES.len() as u16,
        ctor_count: TEST_CTORS.len() as u16,
        field_count: TEST_FIELDS.len() as u16,
        module_name: name_in(TEST_STRINGS, b"TestMod"),
        flags: 0,
        strings: TEST_STRINGS.as_ptr(),
        types: TEST_TYPES.as_ptr(),
        ctors: TEST_CTORS.as_ptr(),
        fields: TEST_FIELDS.as_ptr(),
    };

    unsafe impl ArenaRoot for TestRoot<'_> {
        type Ref<'a> = &'a TestRoot<'a>;
        const TYPE_INDEX: u16 = 4;
        const SCHEMA: &'static FlatSchema = &TEST_SCHEMA;

        fn ref_to_ptr(r: Self::Ref<'_>) -> *const u8 {
            std::ptr::from_ref(r).cast::<u8>()
        }

        unsafe fn ptr_to_ref<'t>(ptr: *const u8) -> Self::Ref<'t> {
            unsafe { &*ptr.cast::<TestRoot<'t>>() }
        }
    }

    unsafe impl ArenaRoot for TestSpan {
        type Ref<'a> = &'a TestSpan;
        const TYPE_INDEX: u16 = 2;
        const SCHEMA: &'static FlatSchema = &TEST_SCHEMA;

        fn ref_to_ptr(r: Self::Ref<'_>) -> *const u8 {
            std::ptr::from_ref(r).cast::<u8>()
        }

        unsafe fn ptr_to_ref<'t>(ptr: *const u8) -> Self::Ref<'t> {
            unsafe { &*ptr.cast::<TestSpan>() }
        }
    }

    struct DriftedRoot;

    unsafe impl ArenaRoot for DriftedRoot {
        type Ref<'a> = &'a TestRoot<'a>;
        const TYPE_INDEX: u16 = 4;
        const SCHEMA: &'static FlatSchema = &DRIFTED_SCHEMA;

        fn ref_to_ptr(r: Self::Ref<'_>) -> *const u8 {
            std::ptr::from_ref(r).cast::<u8>()
        }

        unsafe fn ptr_to_ref<'t>(ptr: *const u8) -> Self::Ref<'t> {
            unsafe { &*ptr.cast::<TestRoot<'t>>() }
        }
    }

    fn build_test_root<'a>(arena: &'a Arena, sql: &'a str) -> &'a TestRoot<'a> {
        let first = sql.split_whitespace().next().unwrap_or("");
        let rest = sql.strip_prefix(first).map(str::trim).unwrap_or("");
        let mut nums = ArenaList::new();
        for n in 1..=6 {
            nums.push(n, arena);
        }
        let mut spans = ArenaList::new();
        for i in 0..4 {
            spans.push(
                TestSpan {
                    start: i,
                    end: i + 1,
                },
                arena,
            );
        }
        let sum_text = arena.alloc(TestSum::Text(arena.alloc(TestPayload {
            span: TestSpan { start: 0, end: 5 },
            text: ArenaStr::from_str(first),
        })));
        let sum_empty = arena.alloc(TestSum::Empty);
        let mut items = ArenaList::new();
        items.push(&*sum_text, arena);
        items.push(&*sum_empty, arena);
        arena.alloc(TestRoot {
            span: TestSpan {
                start: 0,
                end: sql.len() as i32,
            },
            label: ArenaStr::from_str(first),
            note: if rest.is_empty() {
                OptStr::NONE
            } else {
                OptStr::from_str(rest)
            },
            nums,
            spans,
            items,
            opt_item: Some(&*sum_text),
        })
    }

    #[test]
    fn validate_schema_accepts_valid_and_rejects_malformed_v3_schemas() {
        assert_eq!(unsafe { validate_schema(&TEST_SCHEMA, 1) }, Ok(()));
        assert_eq!(unsafe { TEST_SCHEMA.module_name() }, "TestMod");
        assert!(TEST_TYPES[2].is_stable());
        assert!(!TEST_TYPES[3].is_stable());
        assert!(TEST_FIELDS[2].is_attr());
        assert!(!TEST_FIELDS[3].is_attr());

        assert!(unsafe { validate_schema(&TEST_SCHEMA, 2) }.is_err());

        let bad_runtime = FlatSchema {
            runtime_abi_version: RUNTIME_ABI_VERSION + 1,
            ..TEST_SCHEMA
        };
        assert!(unsafe { validate_schema(&bad_runtime, 1) }.is_err());

        let bad_schema_flags = FlatSchema {
            flags: 1,
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bad_schema_flags, 1) }
                .unwrap_err()
                .contains("unknown flags")
        );

        let bad_module_name = FlatSchema {
            module_name: FlatName {
                off: TEST_STRINGS.len() as u16,
                len: 4,
            },
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bad_module_name, 1) }
                .unwrap_err()
                .contains("module_name")
        );

        let zero_size_types = [FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_span"),
            kind: FlatTypeKind::Product as u8,
            enc: FlatEnc::InlineNode as u8,
            record_size: 0,
            record_align: 4,
            flags: 0,
            ctor_off: 0,
            ctor_count: 0,
            field_off: 0,
            field_count: 0,
        }];
        let bad_size = FlatSchema {
            type_count: 1,
            ctor_count: 0,
            field_count: 0,
            types: zero_size_types.as_ptr(),
            ctors: std::ptr::null(),
            fields: std::ptr::null(),
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bad_size, 1) }
                .unwrap_err()
                .contains("zero record_size")
        );

        let bad_align_types = [FlatTypeInfo {
            record_size: 8,
            record_align: 3,
            ..zero_size_types[0]
        }];
        let bad_align = FlatSchema {
            types: bad_align_types.as_ptr(),
            ..bad_size
        };
        assert!(
            unsafe { validate_schema(&bad_align, 1) }
                .unwrap_err()
                .contains("invalid record_align")
        );

        let bad_type_flags_types = [FlatTypeInfo {
            record_size: 8,
            record_align: 4,
            flags: 0x02,
            ..zero_size_types[0]
        }];
        let bad_type_flags = FlatSchema {
            types: bad_type_flags_types.as_ptr(),
            ..bad_size
        };
        assert!(
            unsafe { validate_schema(&bad_type_flags, 1) }
                .unwrap_err()
                .contains("unknown flags")
        );

        let stable_builtin_types = [FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"int"),
            kind: FlatTypeKind::Builtin as u8,
            enc: FlatEnc::Int as u8,
            record_size: 0,
            record_align: 0,
            flags: TYPE_FLAG_STABLE,
            ctor_off: 0,
            ctor_count: 0,
            field_off: 0,
            field_count: 0,
        }];
        let stable_builtin = FlatSchema {
            types: stable_builtin_types.as_ptr(),
            ..bad_size
        };
        assert!(
            unsafe { validate_schema(&stable_builtin, 1) }
                .unwrap_err()
                .contains("builtin cannot be marked @stable")
        );

        let bad_ctor_types = [FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_sum"),
            kind: FlatTypeKind::Sum as u8,
            enc: FlatEnc::Node as u8,
            record_size: 0,
            record_align: 0,
            flags: 0,
            ctor_off: 0,
            ctor_count: 1,
            field_off: 0,
            field_count: 0,
        }];
        let bad_ctors = [FlatCtorInfo {
            name: name_in(TEST_STRINGS, b"Text"),
            tag: 0,
            type_index: 0,
            payload_size: 0,
            field_off: 0,
            field_count: 0,
        }];
        let bad_payload = FlatSchema {
            type_count: 1,
            ctor_count: 1,
            field_count: 0,
            types: bad_ctor_types.as_ptr(),
            ctors: bad_ctors.as_ptr(),
            fields: std::ptr::null(),
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bad_payload, 1) }
                .unwrap_err()
                .contains("zero payload_size")
        );

        let bad_inline_fields = [FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"span"),
            offset: 0,
            type_index: 0,
            enc: FlatEnc::InlineNode as u8,
            flags: 0,
        }];
        let bad_inline_types = [
            FlatTypeInfo {
                name: name_in(TEST_STRINGS, b"int"),
                kind: FlatTypeKind::Builtin as u8,
                enc: FlatEnc::Int as u8,
                record_size: 0,
                record_align: 0,
                flags: 0,
                ctor_off: 0,
                ctor_count: 0,
                field_off: 0,
                field_count: 0,
            },
            FlatTypeInfo {
                name: name_in(TEST_STRINGS, b"test_root"),
                kind: FlatTypeKind::Product as u8,
                enc: FlatEnc::Node as u8,
                record_size: 8,
                record_align: 4,
                flags: 0,
                ctor_off: 0,
                ctor_count: 0,
                field_off: 0,
                field_count: 1,
            },
        ];
        let bad_inline = FlatSchema {
            type_count: 2,
            ctor_count: 0,
            field_count: 1,
            types: bad_inline_types.as_ptr(),
            ctors: std::ptr::null(),
            fields: bad_inline_fields.as_ptr(),
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bad_inline, 1) }
                .unwrap_err()
                .contains("incompatible type index")
        );

        let missing_builtin_type_fields = [FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"start"),
            offset: 0,
            type_index: NONE_U16,
            enc: FlatEnc::Int as u8,
            flags: 0,
        }];
        let missing_builtin_type = FlatSchema {
            fields: missing_builtin_type_fields.as_ptr(),
            ..bad_inline
        };
        assert!(
            unsafe { validate_schema(&missing_builtin_type, 1) }
                .unwrap_err()
                .contains("out of range")
        );

        let wrong_builtin_type_fields = [FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"label"),
            offset: 0,
            type_index: 0,
            enc: FlatEnc::Str as u8,
            flags: 0,
        }];
        let wrong_builtin_type = FlatSchema {
            fields: wrong_builtin_type_fields.as_ptr(),
            ..bad_inline
        };
        assert!(
            unsafe { validate_schema(&wrong_builtin_type, 1) }
                .unwrap_err()
                .contains("incompatible type index")
        );

        let bad_field_flags_fields = [FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"start"),
            offset: 0,
            type_index: 0,
            enc: FlatEnc::Int as u8,
            flags: 0x04,
        }];
        let bad_field_flags = FlatSchema {
            fields: bad_field_flags_fields.as_ptr(),
            ..bad_inline
        };
        assert!(
            unsafe { validate_schema(&bad_field_flags, 1) }
                .unwrap_err()
                .contains("unknown flags")
        );
    }

    #[test]
    fn tree_build_as_root_zero_copy_and_introspection() {
        let sql = String::from("SELECT alpha");
        let sql_start = sql.as_ptr() as usize;
        let sql_end = sql_start + sql.len();

        let tree = Tree::build::<TestRoot<'_>>(&sql, build_test_root);
        assert_eq!(tree.runtime_abi_version(), RUNTIME_ABI_VERSION);
        assert_eq!(tree.abi_version(), 1);
        assert_eq!(tree.schema_hash(), TEST_SCHEMA.schema_hash);

        let root_ref = tree
            .as_root::<TestRoot<'_>>()
            .expect("exact schema fast cast");
        assert_eq!(root_ref.label, "SELECT");
        assert_eq!(root_ref.note.as_str(), Some("alpha"));
        assert_eq!(root_ref.nums, [1, 2, 3, 4, 5, 6]);
        match root_ref.opt_item {
            Some(TestSum::Text(p)) => {
                assert_eq!(p.span, TestSpan { start: 0, end: 5 });
                assert_eq!(p.text, "SELECT");
            }
            _ => panic!("expected TestSum::Text"),
        }
        assert!(tree.as_root::<TestSpan>().is_none());
        assert!(tree.as_root::<DriftedRoot>().is_none());

        let root = tree.root();
        assert_eq!(root.type_name(), "test_root");
        assert_eq!(root.kind(), None);

        let Some(Value::Str(label)) = root.field("label") else {
            panic!("expected Str for label");
        };
        assert_eq!(label, "SELECT");
        let label_ptr = label.as_ptr() as usize;
        assert!(label_ptr >= sql_start && label_ptr + label.len() <= sql_end);

        let Some(Value::Str(note)) = root.field("note") else {
            panic!("expected Str for note");
        };
        assert_eq!(note, "alpha");

        let Some(Value::Node(span_node)) = root.field("span") else {
            panic!("expected inline Node for span");
        };
        assert!(matches!(span_node.field("start"), Some(Value::Int(0))));
        assert!(matches!(span_node.field("end"), Some(Value::Int(12))));

        let Some(Value::Seq(nums)) = root.field("nums") else {
            panic!("expected Seq for nums");
        };
        let collected_nums: Vec<i32> = nums
            .iter()
            .map(|v| match v {
                Value::Int(n) => n,
                _ => panic!("expected Int"),
            })
            .collect();
        assert_eq!(collected_nums, [1, 2, 3, 4, 5, 6]);

        let Some(Value::Seq(spans)) = root.field("spans") else {
            panic!("expected Seq for spans");
        };
        assert_eq!(spans.len(), 4);
        let Some(Value::Node(span3)) = spans.get(3) else {
            panic!("expected inline TestSpan element");
        };
        assert!(matches!(span3.field("start"), Some(Value::Int(3))));
        assert!(matches!(span3.field("end"), Some(Value::Int(4))));

        let Some(Value::Seq(items)) = root.field("items") else {
            panic!("expected Seq for items");
        };
        assert_eq!(items.len(), 2);
        let Some(Value::Node(item0)) = items.get(0) else {
            panic!("expected Text sum node");
        };
        assert_eq!(item0.kind(), Some("Text"));
        assert!(matches!(item0.field("text"), Some(Value::Str("SELECT"))));

        let Some(Value::Node(item1)) = items.get(1) else {
            panic!("expected Empty bare sum node");
        };
        assert_eq!(item1.kind(), Some("Empty"));
        assert!(item1.fields().is_empty());

        assert_eq!(
            tree.to_sexpr(),
            "(TestRoot (label \"SELECT\") (note \"alpha\") (nums [1 2 3 4 5 6]) (items [(Text (text \"SELECT\")) Empty]) (opt_item (Text (text \"SELECT\"))))"
        );
    }

    #[test]
    fn tree_try_build_owned_keeps_zero_copy_source_alive() {
        let sql = String::from("FROM orders");
        let orig_start = sql.as_ptr() as usize;
        let orig_end = orig_start + sql.len();

        let tree: Tree<'static> = Tree::try_build_owned::<TestRoot<'_>, String>(sql, |arena, s| {
            Ok(build_test_root(arena, s))
        })
        .expect("owned build succeeds");

        let Some(Value::Str(label)) = tree.root().field("label") else {
            panic!("expected Str for label");
        };
        assert_eq!(label, "FROM");
        let ptr = label.as_ptr() as usize;
        assert!(ptr >= orig_start && ptr + label.len() <= orig_end);

        let err: Result<Tree<'static>, &str> =
            Tree::try_build_owned::<TestRoot<'_>, &str>(String::from("bad"), |_, _| Err("boom"));
        assert_eq!(err.err(), Some("boom"));
    }

    #[test]
    fn tree_from_raw_validates_null_and_abi() {
        assert_eq!(unsafe { Tree::from_raw(std::ptr::null_mut()) }.err(), Some(AbiError::NullTree));

        unsafe extern "C" fn noop_release(_: *mut FlatTree) {}
        let mut null_schema = FlatTree {
            status: STATUS_OK,
            root_type: 0,
            flags: 0,
            root_ptr: std::ptr::dangling(),
            schema: std::ptr::null(),
            diagnostics: std::ptr::null(),
            diagnostic_count: 0,
            release: noop_release,
        };
        assert_eq!(unsafe { Tree::from_raw(&mut null_schema) }.err(), Some(AbiError::NullSchema));

        let bad_schema = FlatSchema {
            runtime_abi_version: 999,
            ..TEST_SCHEMA
        };
        let mut wrong_abi = FlatTree {
            status: STATUS_OK,
            root_type: 0,
            flags: 0,
            root_ptr: std::ptr::dangling(),
            schema: &bad_schema,
            diagnostics: std::ptr::null(),
            diagnostic_count: 0,
            release: noop_release,
        };
        assert_eq!(
            unsafe { Tree::from_raw(&mut wrong_abi) }.err(),
            Some(AbiError::RuntimeAbiVersion {
                found: 999,
                expected: RUNTIME_ABI_VERSION,
            })
        );

        let mut null_root = FlatTree {
            status: STATUS_OK,
            root_type: 4,
            flags: 0,
            root_ptr: std::ptr::null(),
            schema: &TEST_SCHEMA,
            diagnostics: std::ptr::null(),
            diagnostic_count: 0,
            release: noop_release,
        };
        assert_eq!(unsafe { Tree::from_raw(&mut null_root) }.err(), Some(AbiError::NullTree));

        let diag = AsdlDiagnostic::static_error("syntax error", AsdlSpan::UNKNOWN, 42);
        let mut error_envelope = FlatTree {
            status: STATUS_ERROR,
            root_type: NONE_U16,
            flags: 0,
            root_ptr: std::ptr::null(),
            schema: &TEST_SCHEMA,
            diagnostics: &diag,
            diagnostic_count: 1,
            release: noop_release,
        };
        let err_tree = unsafe { Tree::from_raw(&mut error_envelope) }
            .expect("error envelope with null root_ptr is valid");
        assert_eq!(err_tree.status(), ParseStatus::Error);
        assert!(!err_tree.is_ok());
        assert!(!err_tree.has_root());
        assert!(err_tree.try_root().is_none());
        assert_eq!(err_tree.to_sexpr(), "");
        assert_eq!(err_tree.diagnostics().len(), 1);
        let d0 = err_tree.diagnostics().get(0).unwrap();
        assert_eq!(d0.message(), "syntax error");
        assert_eq!(d0.code(), 42);
        assert_eq!(d0.severity(), DiagnosticSeverity::Error);

        let mut oob_root_type = FlatTree {
            status: STATUS_OK,
            root_type: NONE_U16,
            flags: 0,
            root_ptr: std::ptr::dangling(),
            schema: &TEST_SCHEMA,
            diagnostics: std::ptr::null(),
            diagnostic_count: 0,
            release: noop_release,
        };
        assert_eq!(
            unsafe { Tree::from_raw(&mut oob_root_type) }.err(),
            Some(AbiError::InvalidRootType {
                root_type: NONE_U16,
                type_count: TEST_TYPES.len() as u16,
            })
        );

        let mut builtin_root_type = FlatTree {
            root_type: 0,
            ..oob_root_type
        };
        assert_eq!(
            unsafe { Tree::from_raw(&mut builtin_root_type) }.err(),
            Some(AbiError::InvalidRootType {
                root_type: 0,
                type_count: TEST_TYPES.len() as u16,
            })
        );
    }

    #[test]
    #[cfg_attr(not(panic = "unwind"), ignore = "needs panic=unwind")]
    fn parse_entry_catches_panic_and_alloc_limit() {
        fn test_parse<'a>(arena: &'a Arena, sql: &'a str) -> Result<&'a TestRoot<'a>, String> {
            if sql == "panic" {
                panic!("deliberate");
            }
            let _ = arena.alloc_slice_copy(&[1_u8; 4096]);
            Ok(build_test_root(arena, sql))
        }

        let panic_src = b"panic";
        let panic_raw = unsafe {
            parse_entry(test_parse, panic_src.as_ptr(), panic_src.len(), std::ptr::null())
        };
        let panic_tree = unsafe { Tree::from_raw(panic_raw) }.unwrap();
        assert_eq!(panic_tree.status(), ParseStatus::Panic);
        assert_eq!(panic_tree.raw_status(), STATUS_PANIC);
        assert!(!panic_tree.has_root());
        assert_eq!(panic_tree.diagnostics().get(0).unwrap().message(), "panic in parse");

        let limit_opts = ParseOptions::new().with_max_arena_bytes(256);
        let big_src = b"big";
        let limit_raw =
            unsafe { parse_entry(test_parse, big_src.as_ptr(), big_src.len(), &limit_opts) };
        let limit_tree = unsafe { Tree::from_raw(limit_raw) }.unwrap();
        assert_eq!(limit_tree.status(), ParseStatus::AllocLimit);
        assert_eq!(limit_tree.raw_status(), STATUS_ALLOC_LIMIT);
        assert!(!limit_tree.has_root());
        assert_eq!(limit_tree.diagnostics().len(), 1);
        assert!(
            limit_tree
                .diagnostics()
                .get(0)
                .unwrap()
                .message()
                .contains("allocation limit")
        );
    }

    #[test]
    fn parse_entry_options_diagnostics_alloc_limit_and_bundle() {
        fn test_parse<'a>(arena: &'a Arena, sql: &'a str) -> Result<&'a TestRoot<'a>, String> {
            match sql {
                "err" => Err("bad sql".to_string()),
                "big" => {
                    let _ = arena.alloc_slice_copy(&[1_u8; 4096]);
                    Ok(build_test_root(arena, sql))
                }
                _ => Ok(build_test_root(arena, sql)),
            }
        }

        fn test_parse_output<'a>(
            arena: &'a Arena,
            sql: &'a str,
        ) -> ParseOutput<'a, &'a TestRoot<'a>> {
            let loc_start = AsdlLocation::new(OptInt::some(1), OptInt::some(0), OptLong::some(0));
            let loc_end = AsdlLocation::new(
                OptInt::some(1),
                OptInt::some(sql.len() as i32),
                OptLong::some(sql.len() as i64),
            );
            let sp = AsdlSpan::new(loc_start, loc_end);
            match sql {
                "warn" => ParseOutput::with_warnings(
                    build_test_root(arena, sql),
                    vec![
                        Diagnostic::warning("deprecated syntax")
                            .with_span(sp)
                            .with_code(101),
                        Diagnostic::note("use SELECT instead"),
                    ],
                ),
                "partial" => ParseOutput::partial(
                    build_test_root(arena, sql),
                    Diagnostic::error("recovered missing semicolon")
                        .with_span(sp)
                        .with_code(202),
                ),
                "multi_err" => ParseOutput::error(vec![
                    Diagnostic::error("first error").with_code(1),
                    Diagnostic::error("second error").with_code(2),
                ]),
                _ => ParseOutput::ok(build_test_root(arena, sql)),
            }
        }

        let empty_raw = unsafe { parse_entry(test_parse, std::ptr::null(), 0, std::ptr::null()) };
        assert!(!empty_raw.is_null());
        let empty_tree = unsafe { Tree::from_raw(empty_raw) }.unwrap();
        assert_eq!(empty_tree.status(), ParseStatus::Ok);
        assert_eq!(empty_tree.module_name(), "TestMod");
        assert!(!empty_tree.has_copied_input());
        assert!(empty_tree.diagnostics().is_empty());
        assert!(matches!(empty_tree.root().field("label"), Some(Value::Str(""))));

        let null_nonzero_raw =
            unsafe { parse_entry(test_parse, std::ptr::null(), 4, std::ptr::null()) };
        let null_nonzero = unsafe { Tree::from_raw(null_nonzero_raw) }.unwrap();
        assert_eq!(null_nonzero.status(), ParseStatus::InvalidInput);
        assert_eq!(null_nonzero.raw_status(), STATUS_INVALID_INPUT);
        assert!(!null_nonzero.has_root());
        assert_eq!(null_nonzero.diagnostics().len(), 1);

        let bad_flag_opts = AsdlParseOptions {
            flags: 0x80,
            reserved: 0,
            max_arena_bytes: 0,
        };
        let bad_flag_raw = unsafe { parse_entry(test_parse, b"x".as_ptr(), 1, &bad_flag_opts) };
        let bad_flag = unsafe { Tree::from_raw(bad_flag_raw) }.unwrap();
        assert_eq!(bad_flag.status(), ParseStatus::InvalidInput);

        let bad_res_opts = AsdlParseOptions {
            flags: 0,
            reserved: 1,
            max_arena_bytes: 0,
        };
        let bad_res_raw = unsafe { parse_entry(test_parse, b"x".as_ptr(), 1, &bad_res_opts) };
        let bad_res = unsafe { Tree::from_raw(bad_res_raw) }.unwrap();
        assert_eq!(bad_res.status(), ParseStatus::InvalidInput);

        let bad_utf8 = [b'a', b'b', 0xff_u8, 0xfe_u8];
        let utf8_raw =
            unsafe { parse_entry(test_parse, bad_utf8.as_ptr(), bad_utf8.len(), std::ptr::null()) };
        let utf8_tree = unsafe { Tree::from_raw(utf8_raw) }.unwrap();
        assert_eq!(utf8_tree.status(), ParseStatus::InvalidUtf8);
        assert_eq!(utf8_tree.raw_status(), STATUS_INVALID_UTF8);
        assert!(!utf8_tree.has_root());
        let utf8_diag = utf8_tree.diagnostics().get(0).unwrap();
        assert!(utf8_diag.message().contains("not UTF-8"));
        assert_eq!(utf8_diag.span().start.index.get(), Some(2));

        let copy_tree: Tree<'static> = {
            let local_sql = String::from("SELECT copied");
            let local_start = local_sql.as_ptr() as usize;
            let local_end = local_start + local_sql.len();
            let opts = ParseOptions::new().with_copy_input(true);
            assert_eq!(opts.flags, PARSE_COPY_INPUT);
            let raw =
                unsafe { parse_entry(test_parse, local_sql.as_ptr(), local_sql.len(), &opts) };
            let tree = unsafe { Tree::<'static>::from_raw(raw) }.unwrap();
            assert!(tree.has_copied_input());
            assert_eq!(
                unsafe { (*tree.as_raw()).flags } & TREE_FLAG_COPIED_INPUT,
                TREE_FLAG_COPIED_INPUT
            );
            let Some(Value::Str(lbl)) = tree.root().field("label") else {
                panic!("expected Str");
            };
            let ptr = lbl.as_ptr() as usize;
            assert!(ptr < local_start || ptr >= local_end);
            tree
        };
        assert!(matches!(copy_tree.root().field("label"), Some(Value::Str("SELECT"))));
        let raw_copied = copy_tree
            .into_raw()
            .expect("copied-input static tree converts to raw");
        let adopted_copied = unsafe { Tree::<'static>::from_raw(raw_copied) }.unwrap();
        assert!(matches!(adopted_copied.root().field("label"), Some(Value::Str("SELECT"))));

        let warn_raw =
            unsafe { parse_entry(test_parse_output, b"warn".as_ptr(), 4, std::ptr::null()) };
        let warn_tree = unsafe { Tree::from_raw(warn_raw) }.unwrap();
        assert_eq!(warn_tree.status(), ParseStatus::Ok);
        assert!(warn_tree.has_root());
        assert_eq!(warn_tree.diagnostics().len(), 2);
        let wd0 = warn_tree.diagnostics().get(0).unwrap();
        assert_eq!(wd0.severity(), DiagnosticSeverity::Warning);
        assert_eq!(wd0.raw_severity(), SEVERITY_WARNING);
        assert_eq!(wd0.code(), 101);
        assert_eq!(wd0.span().start.lineno.get(), Some(1));
        assert_eq!(wd0.span().end.col_offset.get(), Some(4));
        let wd1 = warn_tree.diagnostics().get(1).unwrap();
        assert_eq!(wd1.severity(), DiagnosticSeverity::Note);
        assert_eq!(wd1.raw_severity(), SEVERITY_NOTE);

        let partial_raw =
            unsafe { parse_entry(test_parse_output, b"partial".as_ptr(), 7, std::ptr::null()) };
        let partial_tree = unsafe { Tree::from_raw(partial_raw) }.unwrap();
        assert_eq!(partial_tree.status(), ParseStatus::Error);
        assert!(partial_tree.has_root());
        assert_eq!(partial_tree.diagnostics().len(), 1);
        let pd0 = partial_tree.diagnostics().get(0).unwrap();
        assert_eq!(pd0.severity(), DiagnosticSeverity::Error);
        assert_eq!(pd0.raw_severity(), SEVERITY_ERROR);
        assert_eq!(pd0.code(), 202);
        assert!(matches!(partial_tree.root().field("label"), Some(Value::Str("partial"))));

        let multi_raw =
            unsafe { parse_entry(test_parse_output, b"multi_err".as_ptr(), 9, std::ptr::null()) };
        let multi_tree = unsafe { Tree::from_raw(multi_raw) }.unwrap();
        assert_eq!(multi_tree.status(), ParseStatus::Error);
        assert!(!multi_tree.has_root());
        let msgs: Vec<&str> = multi_tree
            .diagnostics()
            .iter()
            .map(|d| d.message())
            .collect();
        assert_eq!(msgs, ["first error", "second error"]);

        #[cfg(all(feature = "loader", any(unix, windows)))]
        {
            static SCHEMA: FlatSchema = FlatSchema {
                runtime_abi_version: TEST_SCHEMA.runtime_abi_version,
                abi_version: TEST_SCHEMA.abi_version,
                schema_hash: TEST_SCHEMA.schema_hash,
                strings_len: TEST_SCHEMA.strings_len,
                type_count: TEST_SCHEMA.type_count,
                ctor_count: TEST_SCHEMA.ctor_count,
                field_count: TEST_SCHEMA.field_count,
                module_name: TEST_SCHEMA.module_name,
                flags: TEST_SCHEMA.flags,
                strings: TEST_SCHEMA.strings,
                types: TEST_SCHEMA.types,
                ctors: TEST_SCHEMA.ctors,
                fields: TEST_SCHEMA.fields,
            };
            unsafe extern "C" fn test_parse_c(
                src: *const u8,
                src_len: usize,
                options: *const AsdlParseOptions,
            ) -> *mut FlatTree {
                unsafe { parse_entry(test_parse, src, src_len, options) }
            }
            static DESCRIPTOR: FlatDialect = FlatDialect {
                name: AsdlStr::from_static("test"),
                dialect_version: AsdlStr::from_static("0.1.0"),
                schema: &SCHEMA,
                parse: test_parse_c,
            };
            struct SyncPtrs([*const FlatDialect; 1]);
            unsafe impl Sync for SyncPtrs {}
            static BUNDLE_PTRS: SyncPtrs = SyncPtrs([&DESCRIPTOR]);
            static BUNDLE: FlatDialectBundle = FlatDialectBundle {
                runtime_abi_version: RUNTIME_ABI_VERSION,
                count: 1,
                dialects: BUNDLE_PTRS.0.as_ptr(),
            };

            let bundle = unsafe { super::DialectBundle::from_raw(&BUNDLE) }.expect("valid bundle");
            assert_eq!(bundle.len(), 1);
            assert!(!bundle.is_empty());
            assert_eq!(bundle.descriptors().len(), 1);
            assert!(bundle.lookup("missing", 1).is_err());

            let dialect = bundle.lookup("test", 1).expect("lookup valid dialect");
            assert_eq!(dialect.name(), "test");
            assert_eq!(dialect.dialect_version(), "0.1.0");
            assert_eq!(dialect.module_name(), "TestMod");

            let sql = String::from("SELECT beta");
            let tree = dialect.parse(&sql).expect("parse borrowed");
            let Some(Value::Str(lbl)) = tree.root().field("label") else {
                panic!("expected Str");
            };
            assert_eq!(lbl, "SELECT");
            assert_eq!(lbl.as_ptr(), sql.as_ptr());

            let copied = dialect.parse_copy(&sql).expect("parse_copy succeeds");
            assert!(copied.has_copied_input());
            let copied_raw = copied.into_raw().expect("parse_copy tree converts to raw");
            let adopted = unsafe { Tree::<'static>::from_raw(copied_raw) }.unwrap();
            assert!(matches!(adopted.root().field("label"), Some(Value::Str("SELECT"))));

            let owned_sql = String::from("INSERT gamma");
            let owned_ptr = owned_sql.as_ptr();
            let owned_tree: Tree<'static> = dialect.parse_owned(owned_sql).expect("parse owned");
            let Some(Value::Str(owned_lbl)) = owned_tree.root().field("label") else {
                panic!("expected Str");
            };
            assert_eq!(owned_lbl, "INSERT");
            assert_eq!(owned_lbl.as_ptr(), owned_ptr);

            let err = dialect.parse("err").expect_err("expected error");
            assert_eq!(err.status(), ParseStatus::Error);
            assert_eq!(err.message(), "bad sql");
            assert_eq!(err.to_string(), "bad sql");

            let owned_err = dialect
                .parse_owned("err".to_string())
                .expect_err("expected error");
            assert_eq!(owned_err.message(), "bad sql");

            let alloc_tree =
                dialect.parse_with_options("big", ParseOptions::new().with_max_arena_bytes(256));
            assert_eq!(alloc_tree.status(), ParseStatus::AllocLimit);
            assert!(!alloc_tree.has_root());

            let owned_alloc = dialect.parse_owned_with_options(
                String::from("big"),
                ParseOptions::new().with_max_arena_bytes(256),
            );
            assert_eq!(owned_alloc.status(), ParseStatus::AllocLimit);
            assert!(!owned_alloc.has_root());

            let owned_copy = dialect.parse_owned_with_options(
                String::from("SELECT delta"),
                ParseOptions::new().with_copy_input(true),
            );
            assert!(owned_copy.is_ok());
            assert!(owned_copy.has_copied_input());
            let raw_owned_copy = owned_copy
                .into_raw()
                .expect("parse_owned_with_options(copy_input) converts to raw");
            let adopted_owned_copy = unsafe { Tree::<'static>::from_raw(raw_owned_copy) }.unwrap();
            assert!(matches!(adopted_owned_copy.root().field("label"), Some(Value::Str("SELECT"))));
        }
    }

    #[test]
    fn into_diagnostics_variants_and_export_macros() {
        fn parse_str_err<'a>(
            arena: &'a Arena,
            sql: &'a str,
        ) -> Result<&'a TestRoot<'a>, &'static str> {
            if sql.is_empty() {
                Err("empty static err")
            } else {
                Ok(build_test_root(arena, sql))
            }
        }
        fn parse_diag_err<'a>(
            arena: &'a Arena,
            sql: &'a str,
        ) -> Result<&'a TestRoot<'a>, Diagnostic> {
            if sql.is_empty() {
                Err(Diagnostic::error("single diag").with_code(7))
            } else {
                Ok(build_test_root(arena, sql))
            }
        }
        fn parse_vec_err<'a>(
            arena: &'a Arena,
            sql: &'a str,
        ) -> Result<&'a TestRoot<'a>, Vec<Diagnostic>> {
            if sql.is_empty() {
                Err(vec![])
            } else {
                Ok(build_test_root(arena, sql))
            }
        }

        let r1 = unsafe { parse_entry(parse_str_err, std::ptr::null(), 0, std::ptr::null()) };
        let t1 = unsafe { Tree::from_raw(r1) }.unwrap();
        assert_eq!(t1.status(), ParseStatus::Error);
        assert_eq!(t1.diagnostics().get(0).unwrap().message(), "empty static err");

        let r2 = unsafe { parse_entry(parse_diag_err, std::ptr::null(), 0, std::ptr::null()) };
        let t2 = unsafe { Tree::from_raw(r2) }.unwrap();
        assert_eq!(t2.status(), ParseStatus::Error);
        assert_eq!(t2.diagnostics().get(0).unwrap().code(), 7);

        let r3 = unsafe { parse_entry(parse_vec_err, std::ptr::null(), 0, std::ptr::null()) };
        let t3 = unsafe { Tree::from_raw(r3) }.unwrap();
        assert_eq!(t3.status(), ParseStatus::Error);
        assert_eq!(t3.diagnostics().len(), 1);
        assert_eq!(t3.diagnostics().get(0).unwrap().message(), "parse error");

        mod exported {
            use super::{Arena, FlatSchema, TEST_SCHEMA, TestRoot, build_test_root};

            static SCHEMA: FlatSchema = FlatSchema {
                runtime_abi_version: TEST_SCHEMA.runtime_abi_version,
                abi_version: TEST_SCHEMA.abi_version,
                schema_hash: TEST_SCHEMA.schema_hash,
                strings_len: TEST_SCHEMA.strings_len,
                type_count: TEST_SCHEMA.type_count,
                ctor_count: TEST_SCHEMA.ctor_count,
                field_count: TEST_SCHEMA.field_count,
                module_name: TEST_SCHEMA.module_name,
                flags: TEST_SCHEMA.flags,
                strings: TEST_SCHEMA.strings,
                types: TEST_SCHEMA.types,
                ctors: TEST_SCHEMA.ctors,
                fields: TEST_SCHEMA.fields,
            };

            fn p<'a>(arena: &'a Arena, sql: &'a str) -> Result<&'a TestRoot<'a>, &'static str> {
                Ok(build_test_root(arena, sql))
            }

            crate::export_sql_dialect!(unit_dialect_alpha, "alpha", "1.0.0", p);
            crate::export_sql_dialects!(unit_dialects_bundle, [unit_dialect_alpha]);
            crate::export_sql_dialects!(unit_dialects_empty, []);
        }

        let b = unsafe { &*exported::unit_dialects_bundle() };
        assert_eq!(b.runtime_abi_version, RUNTIME_ABI_VERSION);
        assert_eq!(b.count, 1);
        let d = unsafe { b.lookup("alpha") }.expect("lookup alpha");
        assert_eq!(d.name(), "alpha");
        assert_eq!(d.dialect_version(), "1.0.0");
        assert!(unsafe { b.lookup("beta") }.is_none());

        let empty_b = unsafe { &*exported::unit_dialects_empty() };
        assert_eq!(empty_b.count, 0);
        assert!(empty_b.dialects.is_null());
        assert!(unsafe { empty_b.lookup("alpha") }.is_none());
    }

    #[test]
    fn hardening_simple_variant_name_and_validate_schema_edge_cases() {
        let tree = Tree::build::<TestRoot<'_>>("SELECT a", build_test_root);
        assert_eq!(tree.simple_variant_name(999, 0), None);
        assert_eq!(tree.simple_variant_name(3, 0), None);
        assert_eq!(tree.simple_variant_name(4, 0), None);

        let bare_with_size_types = [FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_sum"),
            kind: FlatTypeKind::Sum as u8,
            enc: FlatEnc::Node as u8,
            record_size: 0,
            record_align: 0,
            flags: 0,
            ctor_off: 0,
            ctor_count: 1,
            field_off: 0,
            field_count: 0,
        }];
        let bare_with_size_ctors = [FlatCtorInfo {
            name: name_in(TEST_STRINGS, b"Empty"),
            tag: 0,
            type_index: 0,
            payload_size: 8,
            field_off: 0,
            field_count: 0,
        }];
        let bare_with_size_schema = FlatSchema {
            type_count: 1,
            ctor_count: 1,
            field_count: 0,
            types: bare_with_size_types.as_ptr(),
            ctors: bare_with_size_ctors.as_ptr(),
            fields: std::ptr::null(),
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bare_with_size_schema, 1) }
                .unwrap_err()
                .contains("bare constructor has payload_size")
        );

        let bad_simple_types = [FlatTypeInfo {
            name: name_in(TEST_STRINGS, b"test_sum"),
            kind: FlatTypeKind::SimpleSum as u8,
            enc: FlatEnc::SimpleSum as u8,
            record_size: 0,
            record_align: 0,
            flags: 0,
            ctor_off: 0,
            ctor_count: 1,
            field_off: 0,
            field_count: 0,
        }];
        let bad_simple_ctors = [FlatCtorInfo {
            name: name_in(TEST_STRINGS, b"Empty"),
            tag: 0,
            type_index: 0,
            payload_size: 4,
            field_off: 0,
            field_count: 0,
        }];
        let bad_simple_schema = FlatSchema {
            type_count: 1,
            ctor_count: 1,
            field_count: 0,
            types: bad_simple_types.as_ptr(),
            ctors: bad_simple_ctors.as_ptr(),
            fields: std::ptr::null(),
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&bad_simple_schema, 1) }
                .unwrap_err()
                .contains("simple sum constructor has payload_size")
        );

        let oob_offset_fields = [FlatFieldInfo {
            name: name_in(TEST_STRINGS, b"start"),
            offset: 8,
            type_index: 0,
            enc: FlatEnc::Int as u8,
            flags: 0,
        }];
        let oob_offset_types = [
            FlatTypeInfo {
                name: name_in(TEST_STRINGS, b"int"),
                kind: FlatTypeKind::Builtin as u8,
                enc: FlatEnc::Int as u8,
                record_size: 0,
                record_align: 0,
                flags: 0,
                ctor_off: 0,
                ctor_count: 0,
                field_off: 0,
                field_count: 0,
            },
            FlatTypeInfo {
                name: name_in(TEST_STRINGS, b"test_span"),
                kind: FlatTypeKind::Product as u8,
                enc: FlatEnc::InlineNode as u8,
                record_size: 8,
                record_align: 4,
                flags: 0,
                ctor_off: 0,
                ctor_count: 0,
                field_off: 0,
                field_count: 1,
            },
        ];
        let oob_offset_schema = FlatSchema {
            type_count: 2,
            ctor_count: 0,
            field_count: 1,
            types: oob_offset_types.as_ptr(),
            ctors: std::ptr::null(),
            fields: oob_offset_fields.as_ptr(),
            ..TEST_SCHEMA
        };
        assert!(
            unsafe { validate_schema(&oob_offset_schema, 1) }
                .unwrap_err()
                .contains("exceeds owner size")
        );
    }
}
