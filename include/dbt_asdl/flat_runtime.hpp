#ifndef DBT_ASDL_FLAT_RUNTIME_HPP
#define DBT_ASDL_FLAT_RUNTIME_HPP

#include <dbt_asdl/asdl.h>

#include <array>

#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <iterator>
#include <optional>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

namespace dbt_asdl {

inline constexpr uint32_t RUNTIME_ABI_VERSION = ASDL_RUNTIME_ABI_VERSION;

inline constexpr uint16_t NONE_U16 = ASDL_NONE_U16;
inline constexpr uint8_t NONE_U8 = ASDL_NONE_U8;
inline constexpr int32_t NONE_I32 = ASDL_NONE_I32;
inline constexpr int64_t NONE_I64 = ASDL_NONE_I64;

inline constexpr uint8_t TYPE_FLAG_STABLE = ASDL_TYPE_FLAG_STABLE;
inline constexpr uint8_t FIELD_FLAG_ATTR = ASDL_FIELD_FLAG_ATTR;

inline constexpr uint32_t PARSE_COPY_INPUT = ASDL_PARSE_COPY_INPUT;
inline constexpr uint16_t TREE_FLAG_COPIED_INPUT = ASDL_TREE_FLAG_COPIED_INPUT;

inline constexpr uint32_t STATUS_OK = ASDL_STATUS_OK;
inline constexpr uint32_t STATUS_ERROR = ASDL_STATUS_ERROR;
inline constexpr uint32_t STATUS_ALLOC_LIMIT = ASDL_STATUS_ALLOC_LIMIT;
inline constexpr uint32_t STATUS_INVALID_UTF8 = ASDL_STATUS_INVALID_UTF8;
inline constexpr uint32_t STATUS_INVALID_INPUT = ASDL_STATUS_INVALID_INPUT;
inline constexpr uint32_t STATUS_PANIC = ASDL_STATUS_PANIC;

inline constexpr uint32_t SEVERITY_ERROR = ASDL_SEVERITY_ERROR;
inline constexpr uint32_t SEVERITY_WARNING = ASDL_SEVERITY_WARNING;
inline constexpr uint32_t SEVERITY_NOTE = ASDL_SEVERITY_NOTE;

inline constexpr size_t ARENA_LIST_INLINE_CAPACITY = (sizeof(void*) == 4) ? 4 : 3;

constexpr std::string_view as_view(::AsdlStr s) noexcept {
    return s.len == 0 ? std::string_view() : std::string_view(s.ptr, s.len);
}

constexpr std::optional<std::string_view> as_view(::AsdlOptStr s) noexcept {
    if (s.ptr == nullptr) {
        return std::nullopt;
    }
    return s.len == 0 ? std::string_view() : std::string_view(s.ptr, s.len);
}

struct Str {
    const char* ptr;
    size_t len;

    static const Str EMPTY;

    static constexpr Str from_c(::AsdlStr s) noexcept { return Str{s.ptr, s.len}; }

    static constexpr Str from_view(std::string_view sv) noexcept {
        return Str{sv.data() != nullptr ? sv.data() : "", sv.size()};
    }

    constexpr size_t size() const noexcept { return len; }
    constexpr bool is_empty() const noexcept { return len == 0; }
    constexpr bool empty() const noexcept { return len == 0; }

    constexpr std::string_view as_view() const noexcept {
        return len == 0 ? std::string_view() : std::string_view(ptr, len);
    }

    constexpr ::AsdlStr as_c() const noexcept { return ::AsdlStr{ptr, len}; }

    constexpr operator std::string_view() const noexcept { return as_view(); }
    constexpr operator ::AsdlStr() const noexcept { return as_c(); }

    constexpr bool operator==(const Str& other) const noexcept {
        return as_view() == other.as_view();
    }
    constexpr bool operator!=(const Str& other) const noexcept { return !(*this == other); }
    constexpr bool operator==(std::string_view other) const noexcept {
        return as_view() == other;
    }
    constexpr bool operator!=(std::string_view other) const noexcept {
        return as_view() != other;
    }
};

inline constexpr Str Str::EMPTY{"", 0};

constexpr bool operator==(std::string_view lhs, const Str& rhs) noexcept {
    return lhs == rhs.as_view();
}

constexpr bool operator!=(std::string_view lhs, const Str& rhs) noexcept {
    return lhs != rhs.as_view();
}

struct OptStr {
    const char* ptr;
    size_t len;

    static const OptStr NONE;

    static constexpr OptStr from_c(::AsdlOptStr s) noexcept { return OptStr{s.ptr, s.len}; }

    static constexpr OptStr some(Str s) noexcept { return OptStr{s.ptr, s.len}; }

    static constexpr OptStr from_view(std::string_view sv) noexcept {
        return some(Str::from_view(sv));
    }

    static constexpr OptStr from(std::optional<std::string_view> v) noexcept {
        return v.has_value() ? from_view(*v) : NONE;
    }

    constexpr bool is_none() const noexcept { return ptr == nullptr; }
    constexpr bool is_some() const noexcept { return ptr != nullptr; }

    constexpr std::optional<Str> get() const noexcept {
        if (ptr == nullptr) {
            return std::nullopt;
        }
        return Str{ptr, len};
    }

    constexpr std::optional<std::string_view> as_view() const noexcept {
        if (ptr == nullptr) {
            return std::nullopt;
        }
        return len == 0 ? std::string_view() : std::string_view(ptr, len);
    }

    constexpr ::AsdlOptStr as_c() const noexcept { return ::AsdlOptStr{ptr, len}; }
    constexpr operator ::AsdlOptStr() const noexcept { return as_c(); }

    constexpr bool operator==(const OptStr& other) const noexcept {
        return as_view() == other.as_view();
    }
    constexpr bool operator!=(const OptStr& other) const noexcept { return !(*this == other); }
};

inline constexpr OptStr OptStr::NONE{nullptr, 0};

struct OptBool {
    uint8_t value;

    static const OptBool NONE;

    static constexpr OptBool from_c(::AsdlOptBool v) noexcept { return OptBool{v.value}; }

    static constexpr OptBool some(bool v) noexcept {
        return OptBool{static_cast<uint8_t>(v ? 1 : 0)};
    }

    static constexpr OptBool from(std::optional<bool> v) noexcept {
        return v.has_value() ? some(*v) : NONE;
    }

    constexpr bool is_none() const noexcept { return value == NONE_U8; }
    constexpr bool is_some() const noexcept { return value != NONE_U8; }

    constexpr std::optional<bool> get() const noexcept {
        if (value == NONE_U8) {
            return std::nullopt;
        }
        return value != 0;
    }

    constexpr ::AsdlOptBool as_c() const noexcept { return ::AsdlOptBool{value}; }
    constexpr operator ::AsdlOptBool() const noexcept { return as_c(); }

    constexpr bool operator==(const OptBool& other) const noexcept { return get() == other.get(); }
    constexpr bool operator!=(const OptBool& other) const noexcept { return get() != other.get(); }
};

inline constexpr OptBool OptBool::NONE{NONE_U8};

struct OptByte {
    uint8_t is_some_flag;
    uint8_t value;

    static const OptByte NONE;

    static constexpr OptByte from_c(::AsdlOptByte v) noexcept {
        return OptByte{v.is_some, v.value};
    }

    static constexpr OptByte some(uint8_t v) noexcept { return OptByte{1, v}; }

    static constexpr OptByte from(std::optional<uint8_t> v) noexcept {
        return v.has_value() ? some(*v) : NONE;
    }

    constexpr bool is_none() const noexcept { return is_some_flag == 0; }
    constexpr bool is_some() const noexcept { return is_some_flag != 0; }

    constexpr std::optional<uint8_t> get() const noexcept {
        if (is_some_flag == 0) {
            return std::nullopt;
        }
        return value;
    }

    constexpr ::AsdlOptByte as_c() const noexcept { return ::AsdlOptByte{is_some_flag, value}; }
    constexpr operator ::AsdlOptByte() const noexcept { return as_c(); }

    constexpr bool operator==(const OptByte& other) const noexcept { return get() == other.get(); }
    constexpr bool operator!=(const OptByte& other) const noexcept { return get() != other.get(); }
};

inline constexpr OptByte OptByte::NONE{0, 0};

struct OptInt {
    int32_t value;

    static const OptInt NONE;

    static constexpr OptInt from_c(::AsdlOptInt v) noexcept { return OptInt{v.value}; }

    static constexpr OptInt some(int32_t v) noexcept {
        assert(v != NONE_I32 && "value collides with NONE sentinel");
        return OptInt{v};
    }

    static constexpr OptInt from(std::optional<int32_t> v) noexcept {
        return v.has_value() ? some(*v) : NONE;
    }

    constexpr bool is_none() const noexcept { return value == NONE_I32; }
    constexpr bool is_some() const noexcept { return value != NONE_I32; }

    constexpr std::optional<int32_t> get() const noexcept {
        if (value == NONE_I32) {
            return std::nullopt;
        }
        return value;
    }

    constexpr ::AsdlOptInt as_c() const noexcept { return ::AsdlOptInt{value}; }
    constexpr operator ::AsdlOptInt() const noexcept { return as_c(); }

    constexpr bool operator==(const OptInt& other) const noexcept { return value == other.value; }
    constexpr bool operator!=(const OptInt& other) const noexcept { return value != other.value; }
};

inline constexpr OptInt OptInt::NONE{NONE_I32};

struct OptLong {
    int64_t value;

    static const OptLong NONE;

    static constexpr OptLong from_c(::AsdlOptLong v) noexcept { return OptLong{v.value}; }

    static constexpr OptLong some(int64_t v) noexcept {
        assert(v != NONE_I64 && "value collides with NONE sentinel");
        return OptLong{v};
    }

    static constexpr OptLong from(std::optional<int64_t> v) noexcept {
        return v.has_value() ? some(*v) : NONE;
    }

    constexpr bool is_none() const noexcept { return value == NONE_I64; }
    constexpr bool is_some() const noexcept { return value != NONE_I64; }

    constexpr std::optional<int64_t> get() const noexcept {
        if (value == NONE_I64) {
            return std::nullopt;
        }
        return value;
    }

    constexpr ::AsdlOptLong as_c() const noexcept { return ::AsdlOptLong{value}; }
    constexpr operator ::AsdlOptLong() const noexcept { return as_c(); }

    constexpr bool operator==(const OptLong& other) const noexcept { return value == other.value; }
    constexpr bool operator!=(const OptLong& other) const noexcept { return value != other.value; }
};

inline constexpr OptLong OptLong::NONE{NONE_I64};

template <typename E>
struct OptEnum {
    static_assert(std::is_enum_v<E>, "OptEnum requires an enum type");
    static_assert(
        sizeof(E) == 1 && std::is_same_v<std::underlying_type_t<E>, uint8_t>,
        "OptEnum requires a uint8_t-backed enum class"
    );

    uint8_t raw;

    static const OptEnum NONE;

    static constexpr OptEnum none() noexcept { return OptEnum{NONE_U8}; }

    static constexpr OptEnum some(E v) noexcept {
        uint8_t r = static_cast<uint8_t>(v);
        assert(r != NONE_U8 && "simple sum discriminant collides with NONE_U8");
        return OptEnum{r};
    }

    static constexpr OptEnum from(std::optional<E> v) noexcept {
        return v.has_value() ? some(*v) : none();
    }

    constexpr bool is_none() const noexcept { return raw == NONE_U8; }
    constexpr bool is_some() const noexcept { return raw != NONE_U8; }

    constexpr std::optional<E> get() const noexcept {
        if (raw == NONE_U8) {
            return std::nullopt;
        }
        return static_cast<E>(raw);
    }

    constexpr bool operator==(const OptEnum& other) const noexcept { return raw == other.raw; }
    constexpr bool operator!=(const OptEnum& other) const noexcept { return raw != other.raw; }
};

template <typename E>
inline constexpr OptEnum<E> OptEnum<E>::NONE{NONE_U8};

struct PortRef {
    const uint8_t* ptr;

    static constexpr PortRef from_c(::AsdlPortRef p) noexcept { return PortRef{p.ptr}; }

    template <typename T>
    static PortRef from_ptr(const T* p) noexcept {
        return PortRef{reinterpret_cast<const uint8_t*>(p)};
    }

    constexpr const uint8_t* as_ptr() const noexcept { return ptr; }
    constexpr ::AsdlPortRef as_c() const noexcept { return ::AsdlPortRef{ptr}; }
    constexpr operator ::AsdlPortRef() const noexcept { return as_c(); }

    constexpr bool operator==(const PortRef& other) const noexcept { return ptr == other.ptr; }
    constexpr bool operator!=(const PortRef& other) const noexcept { return ptr != other.ptr; }
};

struct OptPortRef {
    const uint8_t* ptr;

    static const OptPortRef NONE;

    static constexpr OptPortRef from_c(::AsdlOptPortRef p) noexcept { return OptPortRef{p.ptr}; }

    template <typename T>
    static OptPortRef from_ptr(const T* p) noexcept {
        return OptPortRef{reinterpret_cast<const uint8_t*>(p)};
    }

    constexpr bool is_none() const noexcept { return ptr == nullptr; }
    constexpr bool is_some() const noexcept { return ptr != nullptr; }

    constexpr std::optional<PortRef> get() const noexcept {
        if (ptr == nullptr) {
            return std::nullopt;
        }
        return PortRef{ptr};
    }

    constexpr const uint8_t* as_ptr() const noexcept { return ptr; }
    constexpr ::AsdlOptPortRef as_c() const noexcept { return ::AsdlOptPortRef{ptr}; }
    constexpr operator ::AsdlOptPortRef() const noexcept { return as_c(); }

    constexpr bool operator==(const OptPortRef& other) const noexcept { return ptr == other.ptr; }
    constexpr bool operator!=(const OptPortRef& other) const noexcept { return ptr != other.ptr; }
};

inline constexpr OptPortRef OptPortRef::NONE{nullptr};

template <typename T>
class ArenaList {
public:
    static_assert(
        std::is_trivially_destructible_v<T>,
        "ArenaList element type must be trivially destructible"
    );

    const T* data() const noexcept {
        return cap_ == 0 ? storage_.inline_items : storage_.spilled;
    }

    constexpr size_t len() const noexcept { return len_; }
    constexpr size_t size() const noexcept { return len_; }
    constexpr bool is_empty() const noexcept { return len_ == 0; }
    constexpr bool empty() const noexcept { return len_ == 0; }
    constexpr bool is_spilled() const noexcept { return cap_ != 0; }

    const T& operator[](size_t i) const noexcept {
        assert(i < len_);
        return data()[i];
    }

    const T* begin() const noexcept { return data(); }
    const T* end() const noexcept { return data() + len_; }

private:
    union Storage {
        T inline_items[ARENA_LIST_INLINE_CAPACITY];
        const T* spilled;
    };

    uint32_t len_;
    uint32_t cap_;
    Storage storage_;
};

using FlatName = ::AsdlName;
using FlatFieldInfo = ::AsdlFieldInfo;
using FlatCtorInfo = ::AsdlCtorInfo;
using FlatTypeInfo = ::AsdlTypeInfo;
using FlatSchema = ::AsdlSchema;
using ::AsdlLocation;
using ::AsdlSpan;
using ::AsdlDiagnostic;
using ::AsdlParseOptions;
using FlatTree = ::AsdlTree;
using FlatParseFn = ::AsdlParseFn;
using FlatDialect = ::AsdlDialect;
using FlatDialectBundle = ::AsdlDialectBundle;
using ::AsdlExpectedField;
using ::AsdlExpectedCtor;
using ::AsdlExpectedType;

enum class FlatEnc : uint8_t {
    Bool = ASDL_ENC_BOOL,
    Byte = ASDL_ENC_BYTE,
    Int = ASDL_ENC_INT,
    Long = ASDL_ENC_LONG,
    SimpleSum = ASDL_ENC_SIMPLE_SUM,
    Str = ASDL_ENC_STR,
    Node = ASDL_ENC_NODE,
    InlineNode = ASDL_ENC_INLINE_NODE,
    OptBool = ASDL_ENC_OPT_BOOL,
    OptByte = ASDL_ENC_OPT_BYTE,
    OptInt = ASDL_ENC_OPT_INT,
    OptLong = ASDL_ENC_OPT_LONG,
    OptSimpleSum = ASDL_ENC_OPT_SIMPLE_SUM,
    OptStr = ASDL_ENC_OPT_STR,
    OptNode = ASDL_ENC_OPT_NODE,
    Seq = ASDL_ENC_SEQ,
};

constexpr std::optional<FlatEnc> flat_enc_from_u8(uint8_t v) noexcept {
    if (v <= ASDL_ENC_SEQ) {
        return static_cast<FlatEnc>(v);
    }
    return std::nullopt;
}

enum class FlatTypeKind : uint8_t {
    Builtin = ASDL_TYPE_KIND_BUILTIN,
    SimpleSum = ASDL_TYPE_KIND_SIMPLE_SUM,
    Product = ASDL_TYPE_KIND_PRODUCT,
    Sum = ASDL_TYPE_KIND_SUM,
};

constexpr std::optional<FlatTypeKind> flat_type_kind_from_u8(uint8_t v) noexcept {
    if (v <= ASDL_TYPE_KIND_SUM) {
        return static_cast<FlatTypeKind>(v);
    }
    return std::nullopt;
}

enum class AbiErrorKind : uint8_t {
    RuntimeAbiVersion,
    AbiVersion,
    NullTree,
    NullSchema,
    InvalidRootType,
};

struct AbiError {
    AbiErrorKind kind;
    uint32_t found = 0;
    uint32_t expected = 0;

    static constexpr AbiError runtime_abi_version(uint32_t found, uint32_t expected) noexcept {
        return AbiError{AbiErrorKind::RuntimeAbiVersion, found, expected};
    }

    static constexpr AbiError abi_version(uint32_t found, uint32_t expected) noexcept {
        return AbiError{AbiErrorKind::AbiVersion, found, expected};
    }

    static constexpr AbiError null_tree() noexcept {
        return AbiError{AbiErrorKind::NullTree, 0, 0};
    }

    static constexpr AbiError null_schema() noexcept {
        return AbiError{AbiErrorKind::NullSchema, 0, 0};
    }

    static constexpr AbiError invalid_root_type(uint16_t root_type, uint16_t type_count) noexcept {
        return AbiError{
            AbiErrorKind::InvalidRootType,
            static_cast<uint32_t>(root_type),
            static_cast<uint32_t>(type_count)
        };
    }

    constexpr bool operator==(const AbiError& other) const noexcept {
        return kind == other.kind && found == other.found && expected == other.expected;
    }
    constexpr bool operator!=(const AbiError& other) const noexcept { return !(*this == other); }

    std::string message() const {
        switch (kind) {
            case AbiErrorKind::RuntimeAbiVersion:
                return "unsupported dbt-asdl runtime ABI version " + std::to_string(found) +
                       " (this host expects " + std::to_string(expected) + ")";
            case AbiErrorKind::AbiVersion:
                return "unsupported schema ABI version " + std::to_string(found) +
                       " (this host expects " + std::to_string(expected) + ")";
            case AbiErrorKind::NullTree:
                return "null tree";
            case AbiErrorKind::NullSchema:
                return "null schema";
            case AbiErrorKind::InvalidRootType:
                return "invalid root type index " + std::to_string(found) +
                       " (schema has " + std::to_string(expected) + " types)";
        }
        return "unknown ABI error";
    }
};

template <typename T>
class Slice {
public:
    constexpr Slice() noexcept : ptr_(nullptr), len_(0) {}
    constexpr Slice(const T* ptr, size_t len) noexcept : ptr_(ptr), len_(len) {}

    constexpr const T* data() const noexcept { return ptr_; }
    constexpr size_t len() const noexcept { return len_; }
    constexpr size_t size() const noexcept { return len_; }
    constexpr bool is_empty() const noexcept { return len_ == 0; }
    constexpr bool empty() const noexcept { return len_ == 0; }

    constexpr const T& operator[](size_t i) const noexcept {
        assert(i < len_);
        return ptr_[i];
    }

    constexpr const T* begin() const noexcept { return ptr_; }
    constexpr const T* end() const noexcept { return ptr_ ? ptr_ + len_ : nullptr; }

private:
    const T* ptr_;
    size_t len_;
};

using FieldSlice = Slice<FlatFieldInfo>;
using DiagnosticSlice = Slice<AsdlDiagnostic>;

inline bool validate_schema(
    const FlatSchema& schema,
    uint32_t abi_version,
    std::string* err_out = nullptr
) {
    ::AsdlStr err{};
    if (::asdl_validate_schema(&schema, abi_version, err_out != nullptr ? &err : nullptr)) {
        return true;
    }
    if (err_out != nullptr) {
        err_out->assign(err.ptr != nullptr ? err.ptr : "", err.len);
    }
    return false;
}

inline bool validate_expected_types(
    const FlatSchema& schema,
    const AsdlExpectedType* expected,
    size_t count,
    std::string* err_out = nullptr
) {
    ::AsdlStr err{};
    if (::asdl_validate_expected_types(
            &schema, expected, count, err_out != nullptr ? &err : nullptr)) {
        return true;
    }
    if (err_out != nullptr) {
        err_out->assign(err.ptr != nullptr ? err.ptr : "", err.len);
    }
    return false;
}

inline bool resolve_type_names(
    const FlatSchema& schema,
    const ::AsdlStr* names,
    size_t count,
    uint16_t* out_indices,
    std::string* err_out = nullptr
) {
    ::AsdlStr err{};
    if (::asdl_resolve_type_names(
            &schema, names, count, out_indices, err_out != nullptr ? &err : nullptr)) {
        return true;
    }
    if (err_out != nullptr) {
        err_out->assign(err.ptr != nullptr ? err.ptr : "", err.len);
    }
    return false;
}

template <size_t N>
class PortTable {
public:
    static std::optional<PortTable<N>> bind(
        const FlatSchema& schema,
        uint32_t expected_abi_version,
        const AsdlExpectedType* expected_types,
        size_t expected_type_count,
        const std::array<::AsdlStr, N>& port_type_names,
        std::string* err_out = nullptr
    ) {
        if (!validate_schema(schema, expected_abi_version, err_out)) {
            return std::nullopt;
        }
        if (!validate_expected_types(schema, expected_types, expected_type_count, err_out)) {
            return std::nullopt;
        }
        std::array<uint16_t, N> indices{};
        if (!resolve_type_names(schema, port_type_names.data(), N, indices.data(), err_out)) {
            return std::nullopt;
        }
        for (size_t i = 0; i < N; ++i) {
            uint16_t ty = indices[i];
            uint8_t kind = schema.types[ty].kind;
            if (kind != ASDL_TYPE_KIND_PRODUCT && kind != ASDL_TYPE_KIND_SUM) {
                if (err_out != nullptr) {
                    *err_out = "port target type is not a product or sum";
                }
                return std::nullopt;
            }
        }
        return PortTable<N>(schema.abi_version, schema.schema_hash, indices);
    }

    constexpr size_t size() const noexcept { return N; }
    constexpr size_t len() const noexcept { return N; }
    constexpr bool empty() const noexcept { return N == 0; }
    constexpr uint32_t abi_version() const noexcept { return abi_version_; }
    constexpr uint64_t schema_hash() const noexcept { return schema_hash_; }
    constexpr const std::array<uint16_t, N>& indices() const noexcept { return indices_; }

    constexpr uint16_t operator[](size_t slot) const noexcept {
        assert(slot < N);
        return indices_[slot];
    }

private:
    constexpr PortTable(
        uint32_t abi_version,
        uint64_t schema_hash,
        std::array<uint16_t, N> indices
    ) noexcept
        : abi_version_(abi_version), schema_hash_(schema_hash), indices_(indices) {}

    uint32_t abi_version_;
    uint64_t schema_hash_;
    std::array<uint16_t, N> indices_;
};

inline const FlatDialect* bundle_lookup(
    const FlatDialectBundle* bundle,
    std::string_view name
) noexcept {
    return ::asdl_bundle_lookup(bundle, name.data(), name.size());
}

class TreeView;
class Tree;
class Node;
class SeqView;
class Value;

struct SimpleSumVal {
    uint16_t type_index;
    uint8_t tag;

    static constexpr SimpleSumVal from_c(::AsdlSimpleSumValue v) noexcept {
        return SimpleSumVal{v.type_index, v.value};
    }

    constexpr ::AsdlSimpleSumValue as_c() const noexcept {
        return ::AsdlSimpleSumValue{type_index, tag};
    }

    constexpr bool operator==(const SimpleSumVal& other) const noexcept {
        return type_index == other.type_index && tag == other.tag;
    }
    constexpr bool operator!=(const SimpleSumVal& other) const noexcept {
        return !(*this == other);
    }
};

class TreeView {
public:
    static std::optional<TreeView> from_raw(
        const FlatTree* raw,
        AbiError* err_out = nullptr
    ) noexcept {
        if (raw == nullptr) {
            if (err_out) {
                *err_out = AbiError::null_tree();
            }
            return std::nullopt;
        }
        const FlatSchema* schema = raw->schema;
        if (schema == nullptr) {
            if (err_out) {
                *err_out = AbiError::null_schema();
            }
            return std::nullopt;
        }
        if (schema->runtime_abi_version != RUNTIME_ABI_VERSION) {
            if (err_out) {
                *err_out = AbiError::runtime_abi_version(
                    schema->runtime_abi_version,
                    RUNTIME_ABI_VERSION
                );
            }
            return std::nullopt;
        }
        if (raw->status == STATUS_OK && raw->root_ptr == nullptr) {
            if (err_out) {
                *err_out = AbiError::null_tree();
            }
            return std::nullopt;
        }
        if (raw->diagnostic_count > 0 && raw->diagnostics == nullptr) {
            if (err_out) {
                *err_out = AbiError::null_tree();
            }
            return std::nullopt;
        }
        if (raw->root_ptr != nullptr) {
            ::AsdlNode root_node{};
            if (!::asdl_tree_root(raw, &root_node)) {
                if (err_out) {
                    *err_out = AbiError::invalid_root_type(raw->root_type, schema->type_count);
                }
                return std::nullopt;
            }
        }
        return TreeView(raw);
    }

    constexpr explicit TreeView(const FlatTree* raw) noexcept : raw_(raw) {}

    constexpr const FlatTree* raw() const noexcept { return raw_; }
    constexpr TreeView view() const noexcept { return TreeView(raw_); }
    uint32_t runtime_abi_version() const noexcept { return raw_->schema->runtime_abi_version; }
    uint32_t abi_version() const noexcept { return raw_->schema->abi_version; }
    uint64_t schema_hash() const noexcept { return raw_->schema->schema_hash; }
    std::string_view module_name() const noexcept {
        return as_view(::asdl_schema_module_name(raw_->schema));
    }

    uint32_t status() const noexcept { return raw_->status; }
    bool is_ok() const noexcept { return raw_->status == STATUS_OK; }
    bool has_root() const noexcept { return raw_->root_ptr != nullptr; }
    bool has_copied_input() const noexcept { return (raw_->flags & TREE_FLAG_COPIED_INPUT) != 0; }

    DiagnosticSlice diagnostics() const noexcept {
        if (raw_ == nullptr || raw_->diagnostic_count == 0 || raw_->diagnostics == nullptr) {
            return DiagnosticSlice();
        }
        return DiagnosticSlice(raw_->diagnostics, raw_->diagnostic_count);
    }

    std::string_view resolve_name(FlatName name) const noexcept {
        return as_view(::asdl_schema_resolve_name(raw_->schema, name));
    }

    inline std::optional<Node> try_root() const noexcept;
    inline Node root() const noexcept;

    template <typename T>
    const T* as_root(
        uint32_t expected_abi_version,
        uint64_t expected_schema_hash,
        uint16_t expected_root_type
    ) const noexcept {
        if (raw_ == nullptr || raw_->schema == nullptr || raw_->root_ptr == nullptr) {
            return nullptr;
        }
        const FlatSchema* s = raw_->schema;
        if (s->runtime_abi_version != RUNTIME_ABI_VERSION ||
            s->abi_version != expected_abi_version ||
            s->schema_hash != expected_schema_hash ||
            raw_->root_type != expected_root_type) {
            return nullptr;
        }
        return reinterpret_cast<const T*>(raw_->root_ptr);
    }

    std::optional<uint16_t> type_by_name(std::string_view name) const noexcept {
        uint16_t idx = 0;
        if (!::asdl_schema_type_by_name(raw_->schema, name.data(), name.size(), &idx)) {
            return std::nullopt;
        }
        return idx;
    }

    std::optional<uint32_t> kind_by_name(std::string_view ctor_name) const noexcept {
        uint32_t idx = 0;
        if (!::asdl_schema_ctor_by_name(raw_->schema, ctor_name.data(), ctor_name.size(), &idx)) {
            return std::nullopt;
        }
        return idx;
    }

    std::optional<std::string_view> simple_variant_name(uint16_t ty, uint8_t tag) const noexcept {
        ::AsdlStr name{};
        if (!::asdl_simple_sum_name(raw_->schema, ty, tag, &name)) {
            return std::nullopt;
        }
        return as_view(name);
    }

    std::optional<uint16_t> sum_tag(uint16_t ty, const uint8_t* ptr) const noexcept {
        ::AsdlNode node{raw_, ptr, ty};
        ::AsdlNodeRecord rec = ::asdl_node_record(&node);
        if (rec.ctor == nullptr) {
            return std::nullopt;
        }
        return rec.ctor->tag;
    }

    std::optional<std::pair<const uint8_t*, size_t>> product_ptr(
        uint16_t ty,
        const uint8_t* ptr
    ) const noexcept {
        ::AsdlNode node{raw_, ptr, ty};
        ::AsdlNodeRecord rec = ::asdl_node_record(&node);
        if (rec.record_ptr == nullptr || rec.ctor != nullptr) {
            return std::nullopt;
        }
        return std::pair<const uint8_t*, size_t>{
            rec.record_ptr,
            static_cast<size_t>(raw_->schema->types[ty].record_size)
        };
    }

    std::optional<std::pair<const uint8_t*, size_t>> payload_ptr(
        uint16_t ty,
        const uint8_t* ptr,
        uint16_t tag
    ) const noexcept {
        ::AsdlNode node{raw_, ptr, ty};
        ::AsdlNodeRecord rec = ::asdl_node_record(&node);
        if (rec.ctor == nullptr || rec.ctor->tag != tag || rec.record_ptr == nullptr) {
            return std::nullopt;
        }
        return std::pair<const uint8_t*, size_t>{
            rec.record_ptr,
            static_cast<size_t>(rec.ctor->payload_size)
        };
    }

    template <typename T>
    const T* product(uint16_t ty, const uint8_t* ptr) const noexcept {
        auto res = product_ptr(ty, ptr);
        if (!res || res->second != sizeof(T)) {
            return nullptr;
        }
        return reinterpret_cast<const T*>(res->first);
    }

    template <typename T>
    const T* payload(uint16_t ty, const uint8_t* ptr, uint16_t tag) const noexcept {
        auto res = payload_ptr(ty, ptr, tag);
        if (!res || res->second != sizeof(T)) {
            return nullptr;
        }
        return reinterpret_cast<const T*>(res->first);
    }

    inline std::optional<Node> port_node(PortRef port, std::string_view type_name) const noexcept;

    inline std::optional<Node> opt_port_node(
        OptPortRef port,
        std::string_view type_name
    ) const noexcept;

    template <size_t N>
    inline std::optional<Node> port_node_bound(
        const PortTable<N>& ports,
        PortRef port,
        size_t port_slot
    ) const noexcept;

    template <typename Target, size_t N>
    inline std::optional<Node> port_node_bound(
        const PortTable<N>& ports,
        PortRef port
    ) const noexcept;

    template <size_t N>
    inline std::optional<Node> opt_port_node_bound(
        const PortTable<N>& ports,
        OptPortRef port,
        size_t port_slot
    ) const noexcept;

    template <typename Target, size_t N>
    inline std::optional<Node> opt_port_node_bound(
        const PortTable<N>& ports,
        OptPortRef port
    ) const noexcept;

    inline std::string to_sexpr() const;

protected:
    const FlatTree* raw_;
};

class Tree final : public TreeView {
public:
    static std::optional<Tree> from_raw(FlatTree* raw, AbiError* err_out = nullptr) noexcept {
        if (!TreeView::from_raw(raw, err_out).has_value()) {
            return std::nullopt;
        }
        return Tree(raw);
    }

    Tree(const Tree&) = delete;
    Tree& operator=(const Tree&) = delete;

    Tree(Tree&& other) noexcept : TreeView(other.raw_) { other.raw_ = nullptr; }

    Tree& operator=(Tree&& other) noexcept {
        if (this != &other) {
            ::asdl_tree_free(const_cast<FlatTree*>(raw_));
            raw_ = other.raw_;
            other.raw_ = nullptr;
        }
        return *this;
    }

    ~Tree() { ::asdl_tree_free(const_cast<FlatTree*>(raw_)); }

    FlatTree* into_raw() noexcept {
        FlatTree* ptr = const_cast<FlatTree*>(raw_);
        raw_ = nullptr;
        return ptr;
    }

private:
    explicit constexpr Tree(FlatTree* raw) noexcept : TreeView(raw) {}
};

class Node {
public:
    constexpr explicit Node(::AsdlNode raw) noexcept : raw_(raw) {}

    constexpr Node(const FlatTree* raw, const uint8_t* ptr, uint16_t ty) noexcept
        : raw_{raw, ptr, ty} {}

    constexpr ::AsdlNode as_c() const noexcept { return raw_; }
    constexpr TreeView tree() const noexcept { return TreeView(raw_.tree); }
    constexpr uint16_t type_index() const noexcept { return raw_.type_index; }
    constexpr const uint8_t* as_ptr() const noexcept { return raw_.ptr; }

    std::string_view type_name() const noexcept { return as_view(::asdl_node_type_name(&raw_)); }

    std::optional<std::string_view> kind() const noexcept {
        ::AsdlStr name{};
        if (!::asdl_node_ctor_name(&raw_, &name)) {
            return std::nullopt;
        }
        return as_view(name);
    }

    std::optional<uint32_t> kind_id() const noexcept {
        ::AsdlNodeRecord rec = ::asdl_node_record(&raw_);
        if (rec.ctor == nullptr) {
            return std::nullopt;
        }
        return static_cast<uint32_t>(rec.ctor - raw_.tree->schema->ctors);
    }

    std::optional<uint16_t> sum_tag() const noexcept {
        return tree().sum_tag(raw_.type_index, raw_.ptr);
    }

    std::optional<std::pair<const uint8_t*, size_t>> product_ptr() const noexcept {
        return tree().product_ptr(raw_.type_index, raw_.ptr);
    }

    std::optional<std::pair<const uint8_t*, size_t>> payload_ptr(uint16_t tag) const noexcept {
        return tree().payload_ptr(raw_.type_index, raw_.ptr, tag);
    }

    FieldSlice fields() const noexcept {
        ::AsdlNodeRecord rec = ::asdl_node_record(&raw_);
        return FieldSlice(rec.fields, rec.field_count);
    }

    inline std::optional<Value> field(std::string_view name) const noexcept;
    inline std::optional<Value> field_at(size_t i) const noexcept;

    template <typename T>
    const T* as_product(std::string_view expected_type_name) const noexcept {
        auto ty = tree().type_by_name(expected_type_name);
        if (!ty || *ty != raw_.type_index) {
            return nullptr;
        }
        return tree().template product<T>(*ty, raw_.ptr);
    }

    template <typename T>
    const T* as_payload(std::string_view expected_type_name, uint16_t tag) const noexcept {
        auto ty = tree().type_by_name(expected_type_name);
        if (!ty || *ty != raw_.type_index) {
            return nullptr;
        }
        return tree().template payload<T>(*ty, raw_.ptr, tag);
    }

    inline std::string to_sexpr() const;

private:
    ::AsdlNode raw_;
};

class SeqView {
public:
    class Iterator;

    constexpr explicit SeqView(::AsdlSeqView raw) noexcept : raw_(raw) {}

    constexpr SeqView(
        const FlatTree* raw,
        const uint8_t* data_ptr,
        uint32_t len,
        uint16_t elem_ty
    ) noexcept
        : raw_{raw, data_ptr, len, elem_ty} {}

    constexpr ::AsdlSeqView as_c() const noexcept { return raw_; }
    constexpr size_t len() const noexcept { return raw_.len; }
    constexpr size_t size() const noexcept { return raw_.len; }
    constexpr bool is_empty() const noexcept { return raw_.len == 0; }
    constexpr bool empty() const noexcept { return raw_.len == 0; }
    constexpr uint16_t elem_type() const noexcept { return raw_.elem_type; }

    inline std::optional<Value> get(size_t i) const noexcept;
    inline Value operator[](size_t i) const noexcept;
    inline Iterator begin() const noexcept;
    inline Iterator end() const noexcept;

private:
    ::AsdlSeqView raw_;
};

enum class ValueKind : uint8_t {
    None = ASDL_VALUE_KIND_NONE,
    Bool = ASDL_VALUE_KIND_BOOL,
    Byte = ASDL_VALUE_KIND_BYTE,
    Int = ASDL_VALUE_KIND_INT,
    Long = ASDL_VALUE_KIND_LONG,
    Str = ASDL_VALUE_KIND_STR,
    SimpleSum = ASDL_VALUE_KIND_SIMPLE_SUM,
    Node = ASDL_VALUE_KIND_NODE,
    Seq = ASDL_VALUE_KIND_SEQ,
};

class Value {
public:
    constexpr explicit Value(::AsdlValue raw) noexcept : raw_(raw) {}

    static constexpr Value none() noexcept { return Value(); }

    static constexpr Value from_bool(bool v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_BOOL;
        raw.data.bool_val = v;
        return Value(raw);
    }

    static constexpr Value from_byte(uint8_t v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_BYTE;
        raw.data.byte_val = v;
        return Value(raw);
    }

    static constexpr Value from_int(int32_t v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_INT;
        raw.data.int_val = v;
        return Value(raw);
    }

    static constexpr Value from_long(int64_t v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_LONG;
        raw.data.long_val = v;
        return Value(raw);
    }

    static constexpr Value from_str(std::string_view v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_STR;
        raw.data.str_val = Str::from_view(v).as_c();
        return Value(raw);
    }

    static constexpr Value from_simple_sum(uint16_t ty, uint8_t tag) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_SIMPLE_SUM;
        raw.data.simple_sum = ::AsdlSimpleSumValue{ty, tag};
        return Value(raw);
    }

    static constexpr Value from_node(Node v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_NODE;
        raw.data.node = v.as_c();
        return Value(raw);
    }

    static constexpr Value from_seq(SeqView v) noexcept {
        ::AsdlValue raw{};
        raw.kind = ASDL_VALUE_KIND_SEQ;
        raw.data.seq = v.as_c();
        return Value(raw);
    }

    constexpr const ::AsdlValue& as_c() const noexcept { return raw_; }
    constexpr ValueKind kind() const noexcept { return static_cast<ValueKind>(raw_.kind); }

    constexpr bool is_none() const noexcept { return raw_.kind == ASDL_VALUE_KIND_NONE; }
    constexpr bool is_bool() const noexcept { return raw_.kind == ASDL_VALUE_KIND_BOOL; }
    constexpr bool is_byte() const noexcept { return raw_.kind == ASDL_VALUE_KIND_BYTE; }
    constexpr bool is_int() const noexcept { return raw_.kind == ASDL_VALUE_KIND_INT; }
    constexpr bool is_long() const noexcept { return raw_.kind == ASDL_VALUE_KIND_LONG; }
    constexpr bool is_str() const noexcept { return raw_.kind == ASDL_VALUE_KIND_STR; }
    constexpr bool is_simple_sum() const noexcept {
        return raw_.kind == ASDL_VALUE_KIND_SIMPLE_SUM;
    }
    constexpr bool is_node() const noexcept { return raw_.kind == ASDL_VALUE_KIND_NODE; }
    constexpr bool is_seq() const noexcept { return raw_.kind == ASDL_VALUE_KIND_SEQ; }

    constexpr std::optional<bool> as_bool() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_BOOL) {
            return std::nullopt;
        }
        return raw_.data.bool_val;
    }

    constexpr std::optional<uint8_t> as_byte() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_BYTE) {
            return std::nullopt;
        }
        return raw_.data.byte_val;
    }

    constexpr std::optional<int32_t> as_int() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_INT) {
            return std::nullopt;
        }
        return raw_.data.int_val;
    }

    constexpr std::optional<int64_t> as_long() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_LONG) {
            return std::nullopt;
        }
        return raw_.data.long_val;
    }

    constexpr std::optional<std::string_view> as_str() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_STR) {
            return std::nullopt;
        }
        return as_view(raw_.data.str_val);
    }

    constexpr std::optional<SimpleSumVal> as_simple_sum() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_SIMPLE_SUM) {
            return std::nullopt;
        }
        return SimpleSumVal::from_c(raw_.data.simple_sum);
    }

    constexpr std::optional<Node> as_node() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_NODE) {
            return std::nullopt;
        }
        return Node(raw_.data.node);
    }

    constexpr std::optional<SeqView> as_seq() const noexcept {
        if (raw_.kind != ASDL_VALUE_KIND_SEQ) {
            return std::nullopt;
        }
        return SeqView(raw_.data.seq);
    }

private:
    constexpr Value() noexcept : raw_{ASDL_VALUE_KIND_NONE, {}} {}

    ::AsdlValue raw_;
};

inline std::optional<Node> TreeView::try_root() const noexcept {
    ::AsdlNode node{};
    if (!::asdl_tree_root(raw_, &node)) {
        return std::nullopt;
    }
    return Node(node);
}

inline Node TreeView::root() const noexcept {
    ::AsdlNode node{};
    bool ok = ::asdl_tree_root(raw_, &node);
    assert(ok && "TreeView::root() called on tree without valid root");
    (void)ok;
    return Node(node);
}

inline std::optional<Node> TreeView::port_node(
    PortRef port,
    std::string_view type_name
) const noexcept {
    ::AsdlNode node{};
    if (!::asdl_port_node(raw_, port, type_name.data(), type_name.size(), &node)) {
        return std::nullopt;
    }
    return Node(node);
}

inline std::optional<Node> TreeView::opt_port_node(
    OptPortRef port,
    std::string_view type_name
) const noexcept {
    ::AsdlNode node{};
    if (!::asdl_opt_port_node(raw_, port, type_name.data(), type_name.size(), &node)) {
        return std::nullopt;
    }
    return Node(node);
}

template <size_t N>
inline std::optional<Node> TreeView::port_node_bound(
    const PortTable<N>& ports,
    PortRef port,
    size_t port_slot
) const noexcept {
    if (raw_ == nullptr || raw_->schema == nullptr || port_slot >= N) {
        return std::nullopt;
    }
    if (raw_->schema->abi_version != ports.abi_version() ||
        raw_->schema->schema_hash != ports.schema_hash()) {
        return std::nullopt;
    }
    ::AsdlNode node{};
    if (!::asdl_port_node_by_index(raw_, port, ports[port_slot], &node)) {
        return std::nullopt;
    }
    return Node(node);
}

template <typename Target, size_t N>
inline std::optional<Node> TreeView::port_node_bound(
    const PortTable<N>& ports,
    PortRef port
) const noexcept {
    static_assert(Target::INDEX < N, "port target index out of bounds for PortTable");
    return port_node_bound(ports, port, Target::INDEX);
}

template <size_t N>
inline std::optional<Node> TreeView::opt_port_node_bound(
    const PortTable<N>& ports,
    OptPortRef port,
    size_t port_slot
) const noexcept {
    if (port.is_none()) {
        return std::nullopt;
    }
    return port_node_bound(ports, PortRef{port.ptr}, port_slot);
}

template <typename Target, size_t N>
inline std::optional<Node> TreeView::opt_port_node_bound(
    const PortTable<N>& ports,
    OptPortRef port
) const noexcept {
    static_assert(Target::INDEX < N, "port target index out of bounds for PortTable");
    return opt_port_node_bound(ports, port, Target::INDEX);
}

inline std::optional<Value> Node::field(std::string_view name) const noexcept {
    ::AsdlValue val{};
    if (!::asdl_node_field_by_name(&raw_, name.data(), name.size(), &val)) {
        return std::nullopt;
    }
    return Value(val);
}

inline std::optional<Value> Node::field_at(size_t i) const noexcept {
    if (i > NONE_U16) {
        return std::nullopt;
    }
    ::AsdlValue val{};
    if (!::asdl_node_field_at(&raw_, static_cast<uint16_t>(i), &val)) {
        return std::nullopt;
    }
    return Value(val);
}

inline std::optional<Value> SeqView::get(size_t i) const noexcept {
    if (i >= raw_.len) {
        return std::nullopt;
    }
    ::AsdlValue val{};
    if (!::asdl_seq_get(&raw_, static_cast<uint32_t>(i), &val)) {
        return std::nullopt;
    }
    return Value(val);
}

inline Value SeqView::operator[](size_t i) const noexcept {
    auto v = get(i);
    assert(v.has_value());
    return *v;
}

class SeqView::Iterator {
public:
    using iterator_category = std::input_iterator_tag;
    using value_type = Value;
    using difference_type = std::ptrdiff_t;
    using pointer = void;
    using reference = Value;

    constexpr Iterator(SeqView seq, size_t index) noexcept : seq_(seq), index_(index) {}

    Value operator*() const noexcept { return seq_[index_]; }

    Iterator& operator++() noexcept {
        ++index_;
        return *this;
    }

    Iterator operator++(int) noexcept {
        Iterator tmp = *this;
        ++(*this);
        return tmp;
    }

    constexpr bool operator==(const Iterator& other) const noexcept {
        return index_ == other.index_;
    }
    constexpr bool operator!=(const Iterator& other) const noexcept {
        return index_ != other.index_;
    }

private:
    SeqView seq_;
    size_t index_;
};

inline SeqView::Iterator SeqView::begin() const noexcept { return Iterator(*this, 0); }

inline SeqView::Iterator SeqView::end() const noexcept { return Iterator(*this, raw_.len); }

namespace detail {

inline std::string camel_sexpr(std::string_view name) {
    std::string out;
    out.reserve(name.size());
    bool cap_next = true;
    for (char c : name) {
        if (c == '_') {
            cap_next = true;
        } else if (cap_next) {
            if (c >= 'a' && c <= 'z') {
                out.push_back(static_cast<char>(c - 'a' + 'A'));
            } else {
                out.push_back(c);
            }
            cap_next = false;
        } else {
            out.push_back(c);
        }
    }
    return out;
}

inline void write_escaped(std::string_view s, std::string& out) {
    out.push_back('"');
    for (char ch : s) {
        const auto c = static_cast<unsigned char>(ch);
        switch (c) {
            case '"':
                out.append("\\\"");
                break;
            case '\\':
                out.append("\\\\");
                break;
            case '\n':
                out.append("\\n");
                break;
            case '\r':
                out.append("\\r");
                break;
            case '\t':
                out.append("\\t");
                break;
            default:
                if (c < 0x20) {
                    char buf[16];
                    std::snprintf(buf, sizeof(buf), "\\u{%x}", static_cast<unsigned int>(c));
                    out.append(buf);
                } else {
                    out.push_back(static_cast<char>(c));
                }
                break;
        }
    }
    out.push_back('"');
}

inline void write_value(const FlatTree* flat, Value value, std::string& out);

inline void write_node(Node node, std::string& out) {
    auto ctor = node.kind();
    bool is_sum = ctor.has_value();
    std::string name_owned;
    std::string_view name;
    if (ctor.has_value()) {
        name = *ctor;
    } else {
        name_owned = camel_sexpr(node.type_name());
        name = name_owned;
    }

    FieldSlice fields = node.fields();
    const FlatTree* flat = node.tree().raw();
    const FlatSchema* s = flat->schema;

    std::vector<std::pair<size_t, Value>> rendered;
    for (size_t i = 0; i < fields.len(); ++i) {
        std::string_view fname = as_view(::asdl_schema_resolve_name(s, fields[i].name));
        if (fname.substr(0, 4) == "span") {
            continue;
        }
        Value val = *node.field_at(i);
        bool elided = false;
        if (val.is_none()) {
            elided = true;
        } else if (val.is_bool() && !*val.as_bool() && fields[i].enc == ASDL_ENC_BOOL) {
            elided = true;
        } else if (val.is_seq() && val.as_seq()->is_empty()) {
            elided = true;
        }
        if (!elided) {
            rendered.emplace_back(i, val);
        }
    }

    if (is_sum && rendered.empty()) {
        out.append(name);
        return;
    }

    out.push_back('(');
    out.append(name);
    for (const auto& [i, val] : rendered) {
        out.append(" (");
        out.append(as_view(::asdl_schema_resolve_name(s, fields[i].name)));
        out.push_back(' ');
        write_value(flat, val, out);
        out.push_back(')');
    }
    out.push_back(')');
}

inline void write_value(const FlatTree* flat, Value value, std::string& out) {
    switch (value.kind()) {
        case ValueKind::None:
            out.append("None");
            break;
        case ValueKind::Bool:
            out.append(*value.as_bool() ? "true" : "false");
            break;
        case ValueKind::Byte:
            out.append(std::to_string(static_cast<int64_t>(*value.as_byte())));
            break;
        case ValueKind::Int:
            out.append(std::to_string(*value.as_int()));
            break;
        case ValueKind::Long:
            out.append(std::to_string(*value.as_long()));
            break;
        case ValueKind::Str:
            write_escaped(*value.as_str(), out);
            break;
        case ValueKind::SimpleSum: {
            auto ss = *value.as_simple_sum();
            ::AsdlStr vname{};
            bool ok = ::asdl_simple_sum_name(flat->schema, ss.type_index, ss.tag, &vname);
            assert(ok);
            (void)ok;
            out.append(as_view(vname));
            break;
        }
        case ValueKind::Node:
            write_node(*value.as_node(), out);
            break;
        case ValueKind::Seq: {
            SeqView seq = *value.as_seq();
            out.push_back('[');
            for (size_t i = 0; i < seq.len(); ++i) {
                if (i > 0) {
                    out.push_back(' ');
                }
                write_value(flat, seq[i], out);
            }
            out.push_back(']');
            break;
        }
    }
}

} // namespace detail

inline std::string TreeView::to_sexpr() const {
    auto r = try_root();
    if (!r) {
        return std::string();
    }
    std::string out;
    detail::write_node(*r, out);
    return out;
}

inline std::string Node::to_sexpr() const {
    std::string out;
    detail::write_node(*this, out);
    return out;
}

static_assert(sizeof(bool) == 1 && alignof(bool) == 1);
static_assert(
    sizeof(Str) == sizeof(::AsdlStr) && alignof(Str) == alignof(::AsdlStr) &&
    offsetof(Str, ptr) == offsetof(::AsdlStr, ptr) &&
    offsetof(Str, len) == offsetof(::AsdlStr, len)
);
static_assert(
    sizeof(OptStr) == sizeof(::AsdlOptStr) && alignof(OptStr) == alignof(::AsdlOptStr) &&
    offsetof(OptStr, ptr) == offsetof(::AsdlOptStr, ptr) &&
    offsetof(OptStr, len) == offsetof(::AsdlOptStr, len)
);
static_assert(
    sizeof(OptBool) == sizeof(::AsdlOptBool) && alignof(OptBool) == alignof(::AsdlOptBool) &&
    offsetof(OptBool, value) == offsetof(::AsdlOptBool, value)
);
static_assert(
    sizeof(OptByte) == sizeof(::AsdlOptByte) && alignof(OptByte) == alignof(::AsdlOptByte) &&
    offsetof(OptByte, is_some_flag) == offsetof(::AsdlOptByte, is_some) &&
    offsetof(OptByte, value) == offsetof(::AsdlOptByte, value)
);
static_assert(
    sizeof(OptInt) == sizeof(::AsdlOptInt) && alignof(OptInt) == alignof(::AsdlOptInt) &&
    offsetof(OptInt, value) == offsetof(::AsdlOptInt, value)
);
static_assert(
    sizeof(OptLong) == sizeof(::AsdlOptLong) && alignof(OptLong) == alignof(::AsdlOptLong) &&
    offsetof(OptLong, value) == offsetof(::AsdlOptLong, value)
);
static_assert(
    sizeof(PortRef) == sizeof(::AsdlPortRef) && alignof(PortRef) == alignof(::AsdlPortRef) &&
    offsetof(PortRef, ptr) == offsetof(::AsdlPortRef, ptr)
);
static_assert(
    sizeof(OptPortRef) == sizeof(::AsdlOptPortRef) &&
    alignof(OptPortRef) == alignof(::AsdlOptPortRef) &&
    offsetof(OptPortRef, ptr) == offsetof(::AsdlOptPortRef, ptr)
);

static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<uint8_t>) == 16 && alignof(ArenaList<uint8_t>) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<int32_t>) == 24 && alignof(ArenaList<int32_t>) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<const uint8_t*>) == 32 && alignof(ArenaList<const uint8_t*>) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<Str>) == 56 && alignof(ArenaList<Str>) == 8));
static_assert(std::is_standard_layout_v<ArenaList<uint8_t>>);
static_assert(std::is_standard_layout_v<ArenaList<int32_t>>);
static_assert(std::is_standard_layout_v<ArenaList<const uint8_t*>>);
static_assert(std::is_standard_layout_v<ArenaList<Str>>);

static_assert(sizeof(Node) == sizeof(::AsdlNode) && alignof(Node) == alignof(::AsdlNode));
static_assert(sizeof(SeqView) == sizeof(::AsdlSeqView) && alignof(SeqView) == alignof(::AsdlSeqView));
static_assert(sizeof(Value) == sizeof(::AsdlValue) && alignof(Value) == alignof(::AsdlValue));
static_assert(sizeof(void*) != 8 || (sizeof(TreeView) == 8 && alignof(TreeView) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(Tree) == 8 && alignof(Tree) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(Node) == 24 && alignof(Node) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(SeqView) == 24 && alignof(SeqView) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(Value) == 32 && alignof(Value) == 8));

} // namespace dbt_asdl

#endif // DBT_ASDL_FLAT_RUNTIME_HPP
