#ifndef DBT_ASDL_FLAT_RUNTIME_HPP
#define DBT_ASDL_FLAT_RUNTIME_HPP

#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <iterator>
#include <limits>
#include <optional>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

namespace dbt_asdl {

inline constexpr uint32_t RUNTIME_ABI_VERSION = 3;

inline constexpr uint16_t NONE_U16 = std::numeric_limits<uint16_t>::max();
inline constexpr uint8_t NONE_U8 = std::numeric_limits<uint8_t>::max();
inline constexpr int32_t NONE_I32 = std::numeric_limits<int32_t>::min();
inline constexpr int64_t NONE_I64 = std::numeric_limits<int64_t>::min();

inline constexpr uint8_t TYPE_FLAG_STABLE = 0x01;
inline constexpr uint8_t FIELD_FLAG_ATTR = 0x01;

inline constexpr uint32_t PARSE_COPY_INPUT = 0x01;
inline constexpr uint16_t TREE_FLAG_COPIED_INPUT = 0x01;

inline constexpr uint32_t STATUS_OK = 0;
inline constexpr uint32_t STATUS_ERROR = 1;
inline constexpr uint32_t STATUS_ALLOC_LIMIT = 2;
inline constexpr uint32_t STATUS_INVALID_UTF8 = 3;
inline constexpr uint32_t STATUS_INVALID_INPUT = 4;
inline constexpr uint32_t STATUS_PANIC = 5;

inline constexpr uint32_t SEVERITY_ERROR = 0;
inline constexpr uint32_t SEVERITY_WARNING = 1;
inline constexpr uint32_t SEVERITY_NOTE = 2;

inline constexpr size_t ARENA_LIST_INLINE_CAPACITY = (sizeof(void*) == 4) ? 4 : 3;

struct Str {
    const char* ptr;
    size_t len;

    static const Str EMPTY;

    static constexpr Str from_view(std::string_view sv) noexcept {
        return Str{sv.data() != nullptr ? sv.data() : "", sv.size()};
    }

    constexpr size_t size() const noexcept { return len; }
    constexpr bool is_empty() const noexcept { return len == 0; }
    constexpr bool empty() const noexcept { return len == 0; }

    constexpr std::string_view as_view() const noexcept {
        return len == 0 ? std::string_view() : std::string_view(ptr, len);
    }

    constexpr operator std::string_view() const noexcept { return as_view(); }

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

    constexpr bool operator==(const OptStr& other) const noexcept {
        return as_view() == other.as_view();
    }
    constexpr bool operator!=(const OptStr& other) const noexcept { return !(*this == other); }
};

inline constexpr OptStr OptStr::NONE{nullptr, 0};

struct OptBool {
    uint8_t value;

    static const OptBool NONE;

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

    constexpr bool operator==(const OptBool& other) const noexcept { return get() == other.get(); }
    constexpr bool operator!=(const OptBool& other) const noexcept { return get() != other.get(); }
};

inline constexpr OptBool OptBool::NONE{NONE_U8};

struct OptByte {
    uint8_t is_some_flag;
    uint8_t value;

    static const OptByte NONE;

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

    constexpr bool operator==(const OptByte& other) const noexcept { return get() == other.get(); }
    constexpr bool operator!=(const OptByte& other) const noexcept { return get() != other.get(); }
};

inline constexpr OptByte OptByte::NONE{0, 0};

struct OptInt {
    int32_t value;

    static const OptInt NONE;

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

    constexpr bool operator==(const OptInt& other) const noexcept { return value == other.value; }
    constexpr bool operator!=(const OptInt& other) const noexcept { return value != other.value; }
};

inline constexpr OptInt OptInt::NONE{NONE_I32};

struct OptLong {
    int64_t value;

    static const OptLong NONE;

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

    template <typename T>
    static PortRef from_ptr(const T* p) noexcept {
        return PortRef{reinterpret_cast<const uint8_t*>(p)};
    }

    constexpr const uint8_t* as_ptr() const noexcept { return ptr; }

    constexpr bool operator==(const PortRef& other) const noexcept { return ptr == other.ptr; }
    constexpr bool operator!=(const PortRef& other) const noexcept { return ptr != other.ptr; }
};

struct OptPortRef {
    const uint8_t* ptr;

    static const OptPortRef NONE;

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

struct FlatName {
    uint16_t off;
    uint16_t len;

    constexpr bool operator==(const FlatName& other) const noexcept {
        return off == other.off && len == other.len;
    }
    constexpr bool operator!=(const FlatName& other) const noexcept { return !(*this == other); }
};

enum class FlatEnc : uint8_t {
    Bool = 0,
    Byte = 1,
    Int = 2,
    Long = 3,
    SimpleSum = 4,
    Str = 5,
    Node = 6,
    InlineNode = 7,
    OptBool = 8,
    OptByte = 9,
    OptInt = 10,
    OptLong = 11,
    OptSimpleSum = 12,
    OptStr = 13,
    OptNode = 14,
    Seq = 15,
};

constexpr std::optional<FlatEnc> flat_enc_from_u8(uint8_t v) noexcept {
    if (v <= static_cast<uint8_t>(FlatEnc::Seq)) {
        return static_cast<FlatEnc>(v);
    }
    return std::nullopt;
}

enum class FlatTypeKind : uint8_t {
    Builtin = 0,
    SimpleSum = 1,
    Product = 2,
    Sum = 3,
};

constexpr std::optional<FlatTypeKind> flat_type_kind_from_u8(uint8_t v) noexcept {
    if (v <= static_cast<uint8_t>(FlatTypeKind::Sum)) {
        return static_cast<FlatTypeKind>(v);
    }
    return std::nullopt;
}

struct FlatFieldInfo {
    FlatName name;
    uint16_t offset;
    uint16_t type_index;
    uint8_t enc;
    uint8_t flags;

    constexpr bool is_attr() const noexcept { return (flags & FIELD_FLAG_ATTR) != 0; }
};

struct FlatCtorInfo {
    FlatName name;
    uint16_t tag;
    uint16_t type_index;
    uint16_t payload_size;
    uint16_t field_off;
    uint16_t field_count;
};

struct FlatTypeInfo {
    FlatName name;
    uint8_t kind;
    uint8_t enc;
    uint16_t record_size;
    uint8_t record_align;
    uint8_t flags;
    uint16_t ctor_off;
    uint16_t ctor_count;
    uint16_t field_off;
    uint16_t field_count;

    constexpr bool is_stable() const noexcept { return (flags & TYPE_FLAG_STABLE) != 0; }
};

struct FlatSchema {
    uint32_t runtime_abi_version;
    uint32_t abi_version;
    uint64_t schema_hash;
    uint32_t strings_len;
    uint16_t type_count;
    uint16_t ctor_count;
    uint16_t field_count;
    FlatName module_name;
    uint16_t flags;
    const uint8_t* strings;
    const FlatTypeInfo* types;
    const FlatCtorInfo* ctors;
    const FlatFieldInfo* fields;

    std::string_view resolve_name(FlatName name) const noexcept {
        if (name.len == 0) {
            return std::string_view();
        }
        return std::string_view(reinterpret_cast<const char*>(strings + name.off), name.len);
    }

    std::string_view module_name_view() const noexcept { return resolve_name(module_name); }
};

struct AsdlLocation {
    OptInt lineno;
    OptInt col_offset;
    OptLong index;
};

struct AsdlSpan {
    AsdlLocation start;
    AsdlLocation end;
};

struct AsdlDiagnostic {
    Str message;
    AsdlSpan span;
    uint32_t severity;
    uint32_t code;
};

struct AsdlParseOptions {
    uint32_t flags;
    uint32_t reserved;
    size_t max_arena_bytes;
};

struct FlatTree {
    uint32_t status;
    uint16_t root_type;
    uint16_t flags;
    const uint8_t* root_ptr;
    const FlatSchema* schema;
    const AsdlDiagnostic* diagnostics;
    size_t diagnostic_count;
    void (*release)(FlatTree*);
};

using FlatParseFn = FlatTree* (*)(
    const uint8_t* src,
    size_t src_len,
    const AsdlParseOptions* options
);

struct FlatDialect {
    Str name_str;
    Str dialect_version_str;
    const FlatSchema* schema;
    FlatParseFn parse;

    std::string_view name() const noexcept { return name_str.as_view(); }

    std::string_view dialect_version() const noexcept { return dialect_version_str.as_view(); }
};

struct FlatDialectBundle {
    uint32_t runtime_abi_version;
    uint32_t count;
    const FlatDialect* const* dialects;
};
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

class FieldSlice {
public:
    constexpr FieldSlice() noexcept : ptr_(nullptr), len_(0) {}
    constexpr FieldSlice(const FlatFieldInfo* ptr, size_t len) noexcept : ptr_(ptr), len_(len) {}

    constexpr const FlatFieldInfo* data() const noexcept { return ptr_; }
    constexpr size_t len() const noexcept { return len_; }
    constexpr size_t size() const noexcept { return len_; }
    constexpr bool is_empty() const noexcept { return len_ == 0; }
    constexpr bool empty() const noexcept { return len_ == 0; }

    constexpr const FlatFieldInfo& operator[](size_t i) const noexcept {
        assert(i < len_);
        return ptr_[i];
    }

    constexpr const FlatFieldInfo* begin() const noexcept { return ptr_; }
    constexpr const FlatFieldInfo* end() const noexcept { return ptr_ ? ptr_ + len_ : nullptr; }

private:
    const FlatFieldInfo* ptr_;
    size_t len_;
};

namespace detail {

template <typename T>
inline T read_unaligned(const uint8_t* p) noexcept {
    static_assert(std::is_trivially_copyable_v<T>);
    T val;
    std::memcpy(&val, p, sizeof(T));
    return val;
}

constexpr size_t align_up(size_t offset, size_t align) noexcept {
    assert(align != 0 && (align & (align - 1)) == 0);
    return (offset + align - 1) & ~(align - 1);
}

inline bool is_valid_utf8(const uint8_t* bytes, size_t len) noexcept {
    size_t i = 0;
    while (i < len) {
        uint8_t b0 = bytes[i];
        if (b0 < 0x80) {
            i += 1;
        } else if ((b0 >> 5) == 0x6) {
            if (i + 1 >= len) {
                return false;
            }
            uint8_t b1 = bytes[i + 1];
            if ((b1 & 0xC0) != 0x80 || (b0 & 0x1E) == 0) {
                return false;
            }
            i += 2;
        } else if ((b0 >> 4) == 0xE) {
            if (i + 2 >= len) {
                return false;
            }
            uint8_t b1 = bytes[i + 1];
            uint8_t b2 = bytes[i + 2];
            if ((b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80) {
                return false;
            }
            uint32_t cp = ((static_cast<uint32_t>(b0 & 0x0F)) << 12) |
                          ((static_cast<uint32_t>(b1 & 0x3F)) << 6) |
                          static_cast<uint32_t>(b2 & 0x3F);
            if (cp < 0x800 || (cp >= 0xD800 && cp <= 0xDFFF)) {
                return false;
            }
            i += 3;
        } else if ((b0 >> 3) == 0x1E) {
            if (i + 3 >= len) {
                return false;
            }
            uint8_t b1 = bytes[i + 1];
            uint8_t b2 = bytes[i + 2];
            uint8_t b3 = bytes[i + 3];
            if ((b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 || (b3 & 0xC0) != 0x80) {
                return false;
            }
            uint32_t cp = ((static_cast<uint32_t>(b0 & 0x07)) << 18) |
                          ((static_cast<uint32_t>(b1 & 0x3F)) << 12) |
                          ((static_cast<uint32_t>(b2 & 0x3F)) << 6) |
                          static_cast<uint32_t>(b3 & 0x3F);
            if (cp < 0x10000 || cp > 0x10FFFF) {
                return false;
            }
            i += 4;
        } else {
            return false;
        }
    }
    return true;
}

inline std::optional<std::string_view> validate_name(
    const uint8_t* strings,
    uint32_t strings_len,
    FlatName name,
    std::string_view what,
    std::string* err_out
) {
    size_t start = name.off;
    size_t end = start + name.len;
    if (end > strings_len) {
        if (err_out) {
            *err_out = std::string(what) + ": name range " + std::to_string(start) + ".." +
                       std::to_string(end) + " out of bounds";
        }
        return std::nullopt;
    }
    if (name.len == 0) {
        return std::string_view();
    }
    if (!is_valid_utf8(strings + start, name.len)) {
        if (err_out) {
            *err_out = std::string(what) + ": name is not valid UTF-8";
        }
        return std::nullopt;
    }
    return std::string_view(reinterpret_cast<const char*>(strings + start), name.len);
}

inline bool validate_field_range(
    std::string_view owner,
    const uint8_t* strings,
    uint32_t strings_len,
    const FlatTypeInfo* types,
    const FlatFieldInfo* fields,
    uint16_t total_fields,
    uint16_t field_off,
    uint16_t field_count,
    uint16_t type_count,
    std::optional<uint16_t> owner_size,
    std::string* err_out
) {
    size_t start = field_off;
    size_t end = start + field_count;
    if (end > total_fields) {
        if (err_out) {
            *err_out = std::string(owner) + ": field range " + std::to_string(start) + ".." +
                       std::to_string(end) + " out of bounds";
        }
        return false;
    }
    for (size_t i = start; i < end; ++i) {
        const FlatFieldInfo& f = fields[i];
        auto fname = validate_name(strings, strings_len, f.name, owner, err_out);
        if (!fname) {
            return false;
        }
        auto enc = flat_enc_from_u8(f.enc);
        if (!enc) {
            if (err_out) {
                *err_out = std::string(owner) + "." + std::string(*fname) +
                           ": unknown encoding " + std::to_string(f.enc);
            }
            return false;
        }
        if (owner_size.has_value() && f.offset >= *owner_size) {
            if (err_out) {
                *err_out = std::string(owner) + "." + std::string(*fname) + ": field offset " +
                           std::to_string(f.offset) + " exceeds owner size " +
                           std::to_string(*owner_size);
            }
            return false;
        }
        if ((f.flags & ~FIELD_FLAG_ATTR) != 0) {
            if (err_out) {
                *err_out = std::string(owner) + "." + std::string(*fname) + ": unknown flags " +
                           std::to_string(f.flags);
            }
            return false;
        }
        if (f.type_index >= type_count) {
            if (err_out) {
                *err_out = std::string(owner) + "." + std::string(*fname) + ": type index " +
                           std::to_string(f.type_index) + " out of range";
            }
            return false;
        }
        auto target_kind = flat_type_kind_from_u8(types[f.type_index].kind);
        auto target_enc = flat_enc_from_u8(types[f.type_index].enc);
        bool target_ok = false;
        switch (*enc) {
            case FlatEnc::Bool:
            case FlatEnc::OptBool:
                target_ok = (target_kind == FlatTypeKind::Builtin && target_enc == FlatEnc::Bool);
                break;
            case FlatEnc::Byte:
            case FlatEnc::OptByte:
                target_ok = (target_kind == FlatTypeKind::Builtin && target_enc == FlatEnc::Byte);
                break;
            case FlatEnc::Int:
            case FlatEnc::OptInt:
                target_ok = (target_kind == FlatTypeKind::Builtin && target_enc == FlatEnc::Int);
                break;
            case FlatEnc::Long:
            case FlatEnc::OptLong:
                target_ok = (target_kind == FlatTypeKind::Builtin && target_enc == FlatEnc::Long);
                break;
            case FlatEnc::Str:
            case FlatEnc::OptStr:
                target_ok = (target_kind == FlatTypeKind::Builtin && target_enc == FlatEnc::Str);
                break;
            case FlatEnc::InlineNode:
                target_ok = (target_kind == FlatTypeKind::Product);
                break;
            case FlatEnc::SimpleSum:
            case FlatEnc::OptSimpleSum:
                target_ok = (target_kind == FlatTypeKind::SimpleSum);
                break;
            case FlatEnc::Node:
            case FlatEnc::OptNode:
                target_ok =
                    (target_kind == FlatTypeKind::Product || target_kind == FlatTypeKind::Sum);
                break;
            case FlatEnc::Seq:
                target_ok = (target_kind.has_value() && target_enc.has_value());
                break;
        }
        if (!target_ok) {
            if (err_out) {
                *err_out = std::string(owner) + "." + std::string(*fname) +
                           ": encoding targets incompatible type index " +
                           std::to_string(f.type_index);
            }
            return false;
        }
    }
    return true;
}

inline std::pair<size_t, size_t> elem_layout(const FlatTree* flat, uint16_t elem_ty) noexcept {
    const FlatTypeInfo& t = flat->schema->types[elem_ty];
    auto enc = flat_enc_from_u8(t.enc);
    assert(enc.has_value() && "schema and host ABI agree (handshake)");
    switch (*enc) {
        case FlatEnc::InlineNode:
            return {static_cast<size_t>(t.record_size), static_cast<size_t>(t.record_align)};
        case FlatEnc::Node:
            return {sizeof(const uint8_t*), alignof(const uint8_t*)};
        case FlatEnc::Str:
            return {sizeof(Str), alignof(Str)};
        case FlatEnc::Bool:
        case FlatEnc::Byte:
        case FlatEnc::SimpleSum:
            return {1, 1};
        case FlatEnc::Int:
            return {sizeof(int32_t), alignof(int32_t)};
        case FlatEnc::Long:
            return {sizeof(int64_t), alignof(int64_t)};
        default:
            assert(false && "sequence element encodings are never optional or seq");
            return {1, 1};
    }
}

struct NodeRecord {
    const uint8_t* base;
    FieldSlice fields;
    const FlatCtorInfo* ctor;
};

inline NodeRecord node_record(const FlatTree* flat, uint16_t ty, const uint8_t* ptr) noexcept {
    const FlatSchema* s = flat->schema;
    if (ty >= s->type_count || ptr == nullptr) {
        return NodeRecord{nullptr, FieldSlice(), nullptr};
    }
    const FlatTypeInfo& t = s->types[ty];
    const FlatFieldInfo* all_fields = s->fields;
    auto kind = flat_type_kind_from_u8(t.kind);
    if (kind == FlatTypeKind::Product) {
        FieldSlice fields(
            t.field_count ? all_fields + t.field_off : nullptr,
            t.field_count
        );
        return NodeRecord{ptr, fields, nullptr};
    }
    if (kind == FlatTypeKind::Sum) {
        uint16_t tag = read_unaligned<uint16_t>(ptr);
        if (tag >= t.ctor_count) {
            return NodeRecord{nullptr, FieldSlice(), nullptr};
        }
        size_t ctor_idx = static_cast<size_t>(t.ctor_off) + tag;
        if (ctor_idx >= s->ctor_count) {
            return NodeRecord{nullptr, FieldSlice(), nullptr};
        }
        const FlatCtorInfo& ctor = s->ctors[ctor_idx];
        if (ctor.payload_size == NONE_U16) {
            return NodeRecord{nullptr, FieldSlice(), &ctor};
        }
        const uint8_t* payload_ptr = read_unaligned<const uint8_t*>(ptr + sizeof(const uint8_t*));
        FieldSlice fields(
            ctor.field_count ? all_fields + ctor.field_off : nullptr,
            ctor.field_count
        );
        return NodeRecord{payload_ptr, fields, &ctor};
    }
    return NodeRecord{nullptr, FieldSlice(), nullptr};
}

inline std::optional<std::string_view> simple_variant_name(
    const FlatTree* flat,
    uint16_t ty,
    uint8_t tag
) noexcept {
    const FlatSchema* s = flat->schema;
    if (ty >= s->type_count) {
        return std::nullopt;
    }
    const FlatTypeInfo& t = s->types[ty];
    if (flat_type_kind_from_u8(t.kind) != FlatTypeKind::SimpleSum) {
        return std::nullopt;
    }
    if (static_cast<uint16_t>(tag) >= t.ctor_count) {
        return std::nullopt;
    }
    size_t idx = static_cast<size_t>(t.ctor_off) + tag;
    if (idx >= s->ctor_count) {
        return std::nullopt;
    }
    return s->resolve_name(s->ctors[idx].name);
}

} // namespace detail

inline bool validate_schema(
    const FlatSchema& schema,
    uint32_t abi_version,
    std::string* err_out = nullptr
) {
    if (schema.runtime_abi_version != RUNTIME_ABI_VERSION) {
        if (err_out) {
            *err_out = "schema runtime_abi_version " +
                       std::to_string(schema.runtime_abi_version) +
                       " does not match host RUNTIME_ABI_VERSION " +
                       std::to_string(RUNTIME_ABI_VERSION);
        }
        return false;
    }
    if (schema.abi_version != abi_version) {
        if (err_out) {
            *err_out = "schema abi_version " + std::to_string(schema.abi_version) +
                       " does not match host abi_version " + std::to_string(abi_version);
        }
        return false;
    }
    if (schema.flags != 0) {
        if (err_out) {
            *err_out = "schema has unknown flags " + std::to_string(schema.flags);
        }
        return false;
    }
    if (schema.strings_len > 0 && schema.strings == nullptr) {
        if (err_out) {
            *err_out = "null string table";
        }
        return false;
    }
    if (schema.type_count > 0 && schema.types == nullptr) {
        if (err_out) {
            *err_out = "null type table";
        }
        return false;
    }
    if (schema.ctor_count > 0 && schema.ctors == nullptr) {
        if (err_out) {
            *err_out = "null constructor table";
        }
        return false;
    }
    if (schema.field_count > 0 && schema.fields == nullptr) {
        if (err_out) {
            *err_out = "null field table";
        }
        return false;
    }
    if (!detail::validate_name(
            schema.strings,
            schema.strings_len,
            schema.module_name,
            "schema module_name",
            err_out
        )) {
        return false;
    }

    for (uint16_t i = 0; i < schema.type_count; ++i) {
        const FlatTypeInfo& t = schema.types[i];
        std::string what = "type[" + std::to_string(i) + "]";
        auto name = detail::validate_name(schema.strings, schema.strings_len, t.name, what, err_out);
        if (!name) {
            return false;
        }
        auto kind = flat_type_kind_from_u8(t.kind);
        if (!kind) {
            if (err_out) {
                *err_out = "type " + std::string(*name) + ": unknown kind " +
                           std::to_string(t.kind);
            }
            return false;
        }
        auto enc = flat_enc_from_u8(t.enc);
        if (!enc) {
            if (err_out) {
                *err_out = "type " + std::string(*name) + ": unknown encoding " +
                           std::to_string(t.enc);
            }
            return false;
        }
        bool enc_ok = false;
        if (*kind == FlatTypeKind::Product &&
            (*enc == FlatEnc::InlineNode || *enc == FlatEnc::Node)) {
            enc_ok = true;
        } else if (*kind == FlatTypeKind::Sum && *enc == FlatEnc::Node) {
            enc_ok = true;
        } else if (*kind == FlatTypeKind::SimpleSum && *enc == FlatEnc::SimpleSum) {
            enc_ok = true;
        } else if (*kind == FlatTypeKind::Builtin &&
                   (*enc == FlatEnc::Bool || *enc == FlatEnc::Byte || *enc == FlatEnc::Int ||
                    *enc == FlatEnc::Long || *enc == FlatEnc::Str)) {
            enc_ok = true;
        }
        if (!enc_ok) {
            if (err_out) {
                *err_out = "type " + std::string(*name) + ": incompatible kind and encoding";
            }
            return false;
        }
        if ((t.flags & ~TYPE_FLAG_STABLE) != 0) {
            if (err_out) {
                *err_out =
                    "type " + std::string(*name) + ": unknown flags " + std::to_string(t.flags);
            }
            return false;
        }
        if (*kind == FlatTypeKind::Builtin && t.is_stable()) {
            if (err_out) {
                *err_out = "type " + std::string(*name) + ": builtin cannot be marked @stable";
            }
            return false;
        }
        if (*kind == FlatTypeKind::Product) {
            if (t.record_size == 0) {
                if (err_out) {
                    *err_out = "type " + std::string(*name) + ": product has zero record_size";
                }
                return false;
            }
            if (t.record_align == 0 || (t.record_align & (t.record_align - 1)) != 0) {
                if (err_out) {
                    *err_out = "type " + std::string(*name) + ": product has invalid record_align " +
                               std::to_string(t.record_align);
                }
                return false;
            }
            if (!detail::validate_field_range(
                    *name,
                    schema.strings,
                    schema.strings_len,
                    schema.types,
                    schema.fields,
                    schema.field_count,
                    t.field_off,
                    t.field_count,
                    schema.type_count,
                    t.record_size,
                    err_out
                )) {
                return false;
            }
        }
        if (*kind == FlatTypeKind::SimpleSum || *kind == FlatTypeKind::Sum) {
            if (static_cast<uint32_t>(t.ctor_off) + static_cast<uint32_t>(t.ctor_count) >
                static_cast<uint32_t>(schema.ctor_count)) {
                if (err_out) {
                    *err_out =
                        "type " + std::string(*name) + ": constructor range out of bounds";
                }
                return false;
            }
            for (uint16_t j = 0; j < t.ctor_count; ++j) {
                const FlatCtorInfo& c = schema.ctors[static_cast<size_t>(t.ctor_off) + j];
                std::string cwhat =
                    "type " + std::string(*name) + " ctor[" + std::to_string(j) + "]";
                auto cname = detail::validate_name(
                    schema.strings,
                    schema.strings_len,
                    c.name,
                    cwhat,
                    err_out
                );
                if (!cname) {
                    return false;
                }
                if (c.type_index != i) {
                    if (err_out) {
                        *err_out = "constructor " + std::string(*cname) +
                                   ": lists owning type " + std::to_string(c.type_index);
                    }
                    return false;
                }
                if (c.tag != j) {
                    if (err_out) {
                        *err_out = "constructor " + std::string(*cname) + ": tag " +
                                   std::to_string(c.tag) + " != its position " +
                                   std::to_string(j);
                    }
                    return false;
                }
                std::optional<uint16_t> owner_size;
                if (*kind == FlatTypeKind::SimpleSum) {
                    if (c.field_count != 0) {
                        if (err_out) {
                            *err_out = "constructor " + std::string(*cname) +
                                       ": simple sum constructor has fields";
                        }
                        return false;
                    }
                    if (c.payload_size != NONE_U16) {
                        if (err_out) {
                            *err_out = "constructor " + std::string(*cname) +
                                       ": simple sum constructor has payload_size";
                        }
                        return false;
                    }
                } else {
                    if (c.payload_size == 0) {
                        if (err_out) {
                            *err_out = "constructor " + std::string(*cname) +
                                       ": has zero payload_size";
                        }
                        return false;
                    }
                    if (c.field_count > 0 && c.payload_size == NONE_U16) {
                        if (err_out) {
                            *err_out = "constructor " + std::string(*cname) +
                                       ": has fields without payload_size";
                        }
                        return false;
                    }
                    if (c.field_count == 0 && c.payload_size != NONE_U16) {
                        if (err_out) {
                            *err_out = "constructor " + std::string(*cname) +
                                       ": bare constructor has payload_size";
                        }
                        return false;
                    }
                    if (c.payload_size != NONE_U16) {
                        owner_size = c.payload_size;
                    }
                }
                if (!detail::validate_field_range(
                        *cname,
                        schema.strings,
                        schema.strings_len,
                        schema.types,
                        schema.fields,
                        schema.field_count,
                        c.field_off,
                        c.field_count,
                        schema.type_count,
                        owner_size,
                        err_out
                    )) {
                    return false;
                }
            }
        }
    }
    return true;
}

class TreeView;
class Tree;
class Node;
class SeqView;
class Value;

struct SimpleSumVal {
    uint16_t type_index;
    uint8_t tag;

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
            if (raw->root_type >= schema->type_count || schema->types == nullptr) {
                if (err_out) {
                    *err_out = AbiError::invalid_root_type(raw->root_type, schema->type_count);
                }
                return std::nullopt;
            }
            auto kind = flat_type_kind_from_u8(schema->types[raw->root_type].kind);
            if (kind != FlatTypeKind::Product && kind != FlatTypeKind::Sum) {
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

    uint32_t status() const noexcept { return raw_->status; }
    bool is_ok() const noexcept { return raw_->status == STATUS_OK; }
    bool has_root() const noexcept { return raw_->root_ptr != nullptr; }
    bool has_copied_input() const noexcept { return (raw_->flags & TREE_FLAG_COPIED_INPUT) != 0; }

    inline std::optional<Node> try_root() const noexcept;
    std::string_view resolve_name(FlatName name) const noexcept {
        return raw_->schema->resolve_name(name);
    }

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
        const FlatSchema* s = raw_->schema;
        for (uint16_t i = 0; i < s->type_count; ++i) {
            if (s->resolve_name(s->types[i].name) == name) {
                return i;
            }
        }
        return std::nullopt;
    }

    std::optional<uint32_t> kind_by_name(std::string_view ctor_name) const noexcept {
        const FlatSchema* s = raw_->schema;
        for (uint16_t i = 0; i < s->ctor_count; ++i) {
            if (s->resolve_name(s->ctors[i].name) == ctor_name) {
                return static_cast<uint32_t>(i);
            }
        }
        return std::nullopt;
    }

    std::optional<std::string_view> simple_variant_name(uint16_t ty, uint8_t tag) const noexcept {
        return detail::simple_variant_name(raw_, ty, tag);
    }

    std::optional<uint16_t> sum_tag(uint16_t ty, const uint8_t* ptr) const noexcept {
        if (raw_ == nullptr || raw_->schema == nullptr || ptr == nullptr) {
            return std::nullopt;
        }
        const FlatSchema* s = raw_->schema;
        if (ty >= s->type_count) {
            return std::nullopt;
        }
        const FlatTypeInfo& t = s->types[ty];
        if (flat_type_kind_from_u8(t.kind) != FlatTypeKind::Sum) {
            return std::nullopt;
        }
        return detail::read_unaligned<uint16_t>(ptr);
    }

    std::optional<std::pair<const uint8_t*, size_t>> product_ptr(
        uint16_t ty,
        const uint8_t* ptr
    ) const noexcept {
        if (raw_ == nullptr || raw_->schema == nullptr || ptr == nullptr) {
            return std::nullopt;
        }
        const FlatSchema* s = raw_->schema;
        if (ty >= s->type_count) {
            return std::nullopt;
        }
        const FlatTypeInfo& t = s->types[ty];
        if (flat_type_kind_from_u8(t.kind) != FlatTypeKind::Product) {
            return std::nullopt;
        }
        return std::pair<const uint8_t*, size_t>{ptr, static_cast<size_t>(t.record_size)};
    }

    std::optional<std::pair<const uint8_t*, size_t>> payload_ptr(
        uint16_t ty,
        const uint8_t* ptr,
        uint16_t tag
    ) const noexcept {
        if (raw_ == nullptr || raw_->schema == nullptr || ptr == nullptr) {
            return std::nullopt;
        }
        const FlatSchema* s = raw_->schema;
        if (ty >= s->type_count) {
            return std::nullopt;
        }
        const FlatTypeInfo& t = s->types[ty];
        if (flat_type_kind_from_u8(t.kind) != FlatTypeKind::Sum) {
            return std::nullopt;
        }
        uint16_t node_tag = detail::read_unaligned<uint16_t>(ptr);
        if (node_tag != tag || tag >= t.ctor_count) {
            return std::nullopt;
        }
        size_t ctor_idx = static_cast<size_t>(t.ctor_off) + tag;
        if (ctor_idx >= s->ctor_count) {
            return std::nullopt;
        }
        const FlatCtorInfo& ctor = s->ctors[ctor_idx];
        if (ctor.payload_size == NONE_U16) {
            return std::nullopt;
        }
        const uint8_t* payload = detail::read_unaligned<const uint8_t*>(ptr + sizeof(const uint8_t*));
        if (payload == nullptr) {
            return std::nullopt;
        }
        return std::pair<const uint8_t*, size_t>{payload, static_cast<size_t>(ctor.payload_size)};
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
            if (raw_ != nullptr && raw_->release != nullptr) {
                raw_->release(const_cast<FlatTree*>(raw_));
            }
            raw_ = other.raw_;
            other.raw_ = nullptr;
        }
        return *this;
    }

    ~Tree() {
        if (raw_ != nullptr && raw_->release != nullptr) {
            raw_->release(const_cast<FlatTree*>(raw_));
        }
    }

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
    constexpr Node(const FlatTree* raw, const uint8_t* ptr, uint16_t ty) noexcept
        : raw_(raw), ptr_(ptr), ty_(ty) {}

    constexpr TreeView tree() const noexcept { return TreeView(raw_); }

    constexpr uint16_t type_index() const noexcept { return ty_; }

    constexpr const uint8_t* as_ptr() const noexcept { return ptr_; }

    std::string_view type_name() const noexcept {
        if (ty_ >= raw_->schema->type_count) {
            return std::string_view();
        }
        return raw_->schema->resolve_name(raw_->schema->types[ty_].name);
    }

    std::optional<std::string_view> kind() const noexcept {
        auto rec = detail::node_record(raw_, ty_, ptr_);
        if (rec.ctor == nullptr) {
            return std::nullopt;
        }
        return raw_->schema->resolve_name(rec.ctor->name);
    }

    std::optional<uint32_t> kind_id() const noexcept {
        const FlatSchema* s = raw_->schema;
        if (ty_ >= s->type_count || ptr_ == nullptr) {
            return std::nullopt;
        }
        const FlatTypeInfo& t = s->types[ty_];
        if (flat_type_kind_from_u8(t.kind) != FlatTypeKind::Sum) {
            return std::nullopt;
        }
        uint16_t tag = detail::read_unaligned<uint16_t>(ptr_);
        if (tag >= t.ctor_count) {
            return std::nullopt;
        }
        return static_cast<uint32_t>(t.ctor_off) + static_cast<uint32_t>(tag);
    }

    std::optional<uint16_t> sum_tag() const noexcept { return tree().sum_tag(ty_, ptr_); }

    std::optional<std::pair<const uint8_t*, size_t>> product_ptr() const noexcept {
        return tree().product_ptr(ty_, ptr_);
    }

    std::optional<std::pair<const uint8_t*, size_t>> payload_ptr(uint16_t tag) const noexcept {
        return tree().payload_ptr(ty_, ptr_, tag);
    }

    FieldSlice fields() const noexcept {
        return detail::node_record(raw_, ty_, ptr_).fields;
    }

    inline std::optional<Value> field(std::string_view name) const noexcept;

    inline std::optional<Value> field_at(size_t i) const noexcept;

    template <typename T>
    const T* as_product(std::string_view expected_type_name) const noexcept {
        auto ty = tree().type_by_name(expected_type_name);
        if (!ty || *ty != ty_) {
            return nullptr;
        }
        return tree().template product<T>(*ty, ptr_);
    }

    template <typename T>
    const T* as_payload(std::string_view expected_type_name, uint16_t tag) const noexcept {
        auto ty = tree().type_by_name(expected_type_name);
        if (!ty || *ty != ty_) {
            return nullptr;
        }
        return tree().template payload<T>(*ty, ptr_, tag);
    }

    inline std::string to_sexpr() const;

private:
    const FlatTree* raw_;
    const uint8_t* ptr_;
    uint16_t ty_;
};

class SeqView {
public:
    class Iterator;

    constexpr SeqView(
        const FlatTree* raw,
        const uint8_t* data_ptr,
        uint32_t len,
        uint16_t elem_ty
    ) noexcept
        : raw_(raw), data_ptr_(data_ptr), len_(len), elem_ty_(elem_ty) {}

    constexpr size_t len() const noexcept { return len_; }

    constexpr size_t size() const noexcept { return len_; }

    constexpr bool is_empty() const noexcept { return len_ == 0; }

    constexpr bool empty() const noexcept { return len_ == 0; }

    constexpr uint16_t elem_type() const noexcept { return elem_ty_; }

    inline std::optional<Value> get(size_t i) const noexcept;

    inline Value operator[](size_t i) const noexcept;

    inline Iterator begin() const noexcept;
    inline Iterator end() const noexcept;

private:
    const FlatTree* raw_;
    const uint8_t* data_ptr_;
    uint32_t len_;
    uint16_t elem_ty_;
};

enum class ValueKind : uint8_t {
    None,
    Bool,
    Byte,
    Int,
    Long,
    Str,
    SimpleSum,
    Node,
    Seq,
};

class Value {
public:
    static constexpr Value none() noexcept { return Value(); }

    static constexpr Value from_bool(bool v) noexcept {
        Value out;
        out.kind_ = ValueKind::Bool;
        out.payload_.bool_val = v;
        return out;
    }

    static constexpr Value from_byte(uint8_t v) noexcept {
        Value out;
        out.kind_ = ValueKind::Byte;
        out.payload_.byte_val = v;
        return out;
    }

    static constexpr Value from_int(int32_t v) noexcept {
        Value out;
        out.kind_ = ValueKind::Int;
        out.payload_.int_val = v;
        return out;
    }

    static constexpr Value from_long(int64_t v) noexcept {
        Value out;
        out.kind_ = ValueKind::Long;
        out.payload_.long_val = v;
        return out;
    }

    static constexpr Value from_str(std::string_view v) noexcept {
        Value out;
        out.kind_ = ValueKind::Str;
        out.payload_.str_val = v;
        return out;
    }

    static constexpr Value from_simple_sum(uint16_t ty, uint8_t tag) noexcept {
        Value out;
        out.kind_ = ValueKind::SimpleSum;
        out.payload_.simple_sum_val = SimpleSumVal{ty, tag};
        return out;
    }

    static constexpr Value from_node(Node v) noexcept {
        Value out;
        out.kind_ = ValueKind::Node;
        out.payload_.node_val = v;
        return out;
    }

    static constexpr Value from_seq(SeqView v) noexcept {
        Value out;
        out.kind_ = ValueKind::Seq;
        out.payload_.seq_val = v;
        return out;
    }

    constexpr ValueKind kind() const noexcept { return kind_; }

    constexpr bool is_none() const noexcept { return kind_ == ValueKind::None; }
    constexpr bool is_bool() const noexcept { return kind_ == ValueKind::Bool; }
    constexpr bool is_byte() const noexcept { return kind_ == ValueKind::Byte; }
    constexpr bool is_int() const noexcept { return kind_ == ValueKind::Int; }
    constexpr bool is_long() const noexcept { return kind_ == ValueKind::Long; }
    constexpr bool is_str() const noexcept { return kind_ == ValueKind::Str; }
    constexpr bool is_simple_sum() const noexcept { return kind_ == ValueKind::SimpleSum; }
    constexpr bool is_node() const noexcept { return kind_ == ValueKind::Node; }
    constexpr bool is_seq() const noexcept { return kind_ == ValueKind::Seq; }

    constexpr std::optional<bool> as_bool() const noexcept {
        if (kind_ != ValueKind::Bool) {
            return std::nullopt;
        }
        return payload_.bool_val;
    }

    constexpr std::optional<uint8_t> as_byte() const noexcept {
        if (kind_ != ValueKind::Byte) {
            return std::nullopt;
        }
        return payload_.byte_val;
    }

    constexpr std::optional<int32_t> as_int() const noexcept {
        if (kind_ != ValueKind::Int) {
            return std::nullopt;
        }
        return payload_.int_val;
    }

    constexpr std::optional<int64_t> as_long() const noexcept {
        if (kind_ != ValueKind::Long) {
            return std::nullopt;
        }
        return payload_.long_val;
    }

    constexpr std::optional<std::string_view> as_str() const noexcept {
        if (kind_ != ValueKind::Str) {
            return std::nullopt;
        }
        return payload_.str_val;
    }

    constexpr std::optional<SimpleSumVal> as_simple_sum() const noexcept {
        if (kind_ != ValueKind::SimpleSum) {
            return std::nullopt;
        }
        return payload_.simple_sum_val;
    }

    constexpr std::optional<Node> as_node() const noexcept {
        if (kind_ != ValueKind::Node) {
            return std::nullopt;
        }
        return payload_.node_val;
    }

    constexpr std::optional<SeqView> as_seq() const noexcept {
        if (kind_ != ValueKind::Seq) {
            return std::nullopt;
        }
        return payload_.seq_val;
    }

private:
    constexpr Value() noexcept : kind_(ValueKind::None), payload_() {}

    ValueKind kind_;
    union Payload {
        bool bool_val;
        uint8_t byte_val;
        int32_t int_val;
        int64_t long_val;
        std::string_view str_val;
        SimpleSumVal simple_sum_val;
        Node node_val;
        SeqView seq_val;

        constexpr Payload() noexcept : long_val(0) {}
    } payload_;
};

namespace detail {

inline Value read_field(
    const FlatTree* flat,
    const uint8_t* base,
    const FlatFieldInfo& f
) noexcept {
    const uint8_t* p = base + f.offset;
    auto enc = flat_enc_from_u8(f.enc);
    assert(enc.has_value() && "schema and host ABI agree (handshake)");
    switch (*enc) {
        case FlatEnc::Bool:
            return Value::from_bool(read_unaligned<uint8_t>(p) != 0);
        case FlatEnc::Byte:
            return Value::from_byte(read_unaligned<uint8_t>(p));
        case FlatEnc::Int:
            return Value::from_int(read_unaligned<int32_t>(p));
        case FlatEnc::Long:
            return Value::from_long(read_unaligned<int64_t>(p));
        case FlatEnc::SimpleSum:
            return Value::from_simple_sum(f.type_index, read_unaligned<uint8_t>(p));
        case FlatEnc::Str:
            return Value::from_str(read_unaligned<Str>(p).as_view());
        case FlatEnc::Node: {
            const uint8_t* child = read_unaligned<const uint8_t*>(p);
            return Value::from_node(Node(flat, child, f.type_index));
        }
        case FlatEnc::InlineNode:
            return Value::from_node(Node(flat, p, f.type_index));
        case FlatEnc::OptBool: {
            auto v = read_unaligned<OptBool>(p).get();
            return v.has_value() ? Value::from_bool(*v) : Value::none();
        }
        case FlatEnc::OptByte: {
            auto v = read_unaligned<OptByte>(p).get();
            return v.has_value() ? Value::from_byte(*v) : Value::none();
        }
        case FlatEnc::OptInt: {
            auto v = read_unaligned<OptInt>(p).get();
            return v.has_value() ? Value::from_int(*v) : Value::none();
        }
        case FlatEnc::OptLong: {
            auto v = read_unaligned<OptLong>(p).get();
            return v.has_value() ? Value::from_long(*v) : Value::none();
        }
        case FlatEnc::OptSimpleSum: {
            uint8_t v = read_unaligned<uint8_t>(p);
            return v == NONE_U8 ? Value::none() : Value::from_simple_sum(f.type_index, v);
        }
        case FlatEnc::OptStr: {
            auto s = read_unaligned<OptStr>(p).as_view();
            return s.has_value() ? Value::from_str(*s) : Value::none();
        }
        case FlatEnc::OptNode: {
            const uint8_t* child = read_unaligned<const uint8_t*>(p);
            return child == nullptr ? Value::none()
                                    : Value::from_node(Node(flat, child, f.type_index));
        }
        case FlatEnc::Seq: {
            uint32_t len = read_unaligned<uint32_t>(p);
            uint32_t cap = read_unaligned<uint32_t>(p + 4);
            auto [_, elem_align] = elem_layout(flat, f.type_index);
            size_t storage_align =
                alignof(const uint8_t*) > elem_align ? alignof(const uint8_t*) : elem_align;
            size_t storage_off = align_up(8, storage_align);
            const uint8_t* storage_ptr = p + storage_off;
            const uint8_t* data_ptr =
                (cap == 0) ? storage_ptr : read_unaligned<const uint8_t*>(storage_ptr);
            return Value::from_seq(SeqView(flat, data_ptr, len, f.type_index));
        }
    }
    return Value::none();
}

} // namespace detail

inline std::optional<Node> TreeView::try_root() const noexcept {
    if (raw_ == nullptr || raw_->root_ptr == nullptr) {
        return std::nullopt;
    }
    return Node(raw_, raw_->root_ptr, raw_->root_type);
}

inline Node TreeView::root() const noexcept {
    assert(raw_ != nullptr && raw_->root_ptr != nullptr);
    return Node(raw_, raw_->root_ptr, raw_->root_type);
}

inline std::optional<Node> TreeView::port_node(
    PortRef port,
    std::string_view type_name
) const noexcept {
    if (port.ptr == nullptr) {
        return std::nullopt;
    }
    auto ty = type_by_name(type_name);
    if (!ty) {
        return std::nullopt;
    }
    auto kind = flat_type_kind_from_u8(raw_->schema->types[*ty].kind);
    if (kind != FlatTypeKind::Product && kind != FlatTypeKind::Sum) {
        return std::nullopt;
    }
    return Node(raw_, port.ptr, *ty);
}

inline std::optional<Node> TreeView::opt_port_node(
    OptPortRef port,
    std::string_view type_name
) const noexcept {
    auto p = port.get();
    if (!p) {
        return std::nullopt;
    }
    return port_node(*p, type_name);
}

inline std::optional<Value> Node::field(std::string_view name) const noexcept {
    auto rec = detail::node_record(raw_, ty_, ptr_);
    const FlatSchema* s = raw_->schema;
    for (const FlatFieldInfo& f : rec.fields) {
        if (s->resolve_name(f.name) == name) {
            return detail::read_field(raw_, rec.base, f);
        }
    }
    return std::nullopt;
}

inline std::optional<Value> Node::field_at(size_t i) const noexcept {
    auto rec = detail::node_record(raw_, ty_, ptr_);
    if (i >= rec.fields.len()) {
        return std::nullopt;
    }
    return detail::read_field(raw_, rec.base, rec.fields[i]);
}

inline std::optional<Value> SeqView::get(size_t i) const noexcept {
    if (i >= len_) {
        return std::nullopt;
    }
    auto [stride, _] = detail::elem_layout(raw_, elem_ty_);
    const uint8_t* p = data_ptr_ + i * stride;
    const FlatTypeInfo& t = raw_->schema->types[elem_ty_];
    auto enc = flat_enc_from_u8(t.enc);
    assert(enc.has_value() && "schema and host ABI agree (handshake)");
    switch (*enc) {
        case FlatEnc::Str:
            return Value::from_str(detail::read_unaligned<Str>(p).as_view());
        case FlatEnc::SimpleSum:
            return Value::from_simple_sum(elem_ty_, detail::read_unaligned<uint8_t>(p));
        case FlatEnc::Int:
            return Value::from_int(detail::read_unaligned<int32_t>(p));
        case FlatEnc::Long:
            return Value::from_long(detail::read_unaligned<int64_t>(p));
        case FlatEnc::Bool:
            return Value::from_bool(detail::read_unaligned<uint8_t>(p) != 0);
        case FlatEnc::Byte:
            return Value::from_byte(detail::read_unaligned<uint8_t>(p));
        case FlatEnc::InlineNode:
            return Value::from_node(Node(raw_, p, elem_ty_));
        case FlatEnc::Node:
            return Value::from_node(Node(raw_, detail::read_unaligned<const uint8_t*>(p), elem_ty_));
        default:
            assert(false && "element encodings are never optional");
            return std::nullopt;
    }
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

inline SeqView::Iterator SeqView::end() const noexcept { return Iterator(*this, len_); }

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
    for (unsigned char c : s) {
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
        std::string_view fname = s->resolve_name(fields[i].name);
        if (fname.substr(0, 4) == "span") {
            continue;
        }
        Value val = *node.field_at(i);
        bool elided = false;
        if (val.is_none()) {
            elided = true;
        } else if (val.is_bool() && !*val.as_bool() &&
                   fields[i].enc == static_cast<uint8_t>(FlatEnc::Bool)) {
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
        out.append(s->resolve_name(fields[i].name));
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
            auto vname = simple_variant_name(flat, ss.type_index, ss.tag);
            assert(vname.has_value());
            out.append(*vname);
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
static_assert(sizeof(OptBool) == 1 && alignof(OptBool) == 1);
static_assert(sizeof(OptByte) == 2 && alignof(OptByte) == 1);
static_assert(offsetof(OptByte, is_some_flag) == 0 && offsetof(OptByte, value) == 1);
static_assert(sizeof(OptInt) == 4 && alignof(OptInt) == 4);
static_assert(sizeof(OptLong) == 8 && alignof(OptLong) == alignof(int64_t));
static_assert(sizeof(Str) == 2 * sizeof(size_t) && alignof(Str) == alignof(size_t));
static_assert(sizeof(OptStr) == 2 * sizeof(size_t) && alignof(OptStr) == alignof(size_t));
static_assert(sizeof(PortRef) == sizeof(void*) && alignof(PortRef) == alignof(void*));
static_assert(sizeof(OptPortRef) == sizeof(void*) && alignof(OptPortRef) == alignof(void*));
static_assert(sizeof(FlatName) == 4 && alignof(FlatName) == 2);
static_assert(sizeof(FlatFieldInfo) == 10 && alignof(FlatFieldInfo) == 2);
static_assert(offsetof(FlatFieldInfo, flags) == 9);
static_assert(sizeof(FlatCtorInfo) == 14 && alignof(FlatCtorInfo) == 2);
static_assert(offsetof(FlatCtorInfo, payload_size) == 8);
static_assert(sizeof(FlatTypeInfo) == 18 && alignof(FlatTypeInfo) == 2);
static_assert(
    offsetof(FlatTypeInfo, record_size) == 6 && offsetof(FlatTypeInfo, record_align) == 8 &&
    offsetof(FlatTypeInfo, flags) == 9 && offsetof(FlatTypeInfo, ctor_off) == 10
);
static_assert(sizeof(AsdlLocation) == 16 && alignof(AsdlLocation) == alignof(int64_t));
static_assert(sizeof(AsdlSpan) == 32 && alignof(AsdlSpan) == alignof(int64_t));

static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<uint8_t>) == 16 && alignof(ArenaList<uint8_t>) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<int32_t>) == 24 && alignof(ArenaList<int32_t>) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<const uint8_t*>) == 32 && alignof(ArenaList<const uint8_t*>) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(ArenaList<Str>) == 56 && alignof(ArenaList<Str>) == 8));
static_assert(std::is_standard_layout_v<ArenaList<uint8_t>>);
static_assert(std::is_standard_layout_v<ArenaList<int32_t>>);
static_assert(std::is_standard_layout_v<ArenaList<const uint8_t*>>);
static_assert(std::is_standard_layout_v<ArenaList<Str>>);
static_assert(sizeof(void*) != 8 || (sizeof(AsdlDiagnostic) == 56 && alignof(AsdlDiagnostic) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(AsdlParseOptions) == 16 && alignof(AsdlParseOptions) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(FlatTree) == 48 && alignof(FlatTree) == 8));
static_assert(
    sizeof(void*) != 8 ||
    (offsetof(FlatTree, status) == 0 && offsetof(FlatTree, root_type) == 4 &&
     offsetof(FlatTree, flags) == 6 && offsetof(FlatTree, root_ptr) == 8 &&
     offsetof(FlatTree, schema) == 16 && offsetof(FlatTree, diagnostics) == 24 &&
     offsetof(FlatTree, diagnostic_count) == 32 && offsetof(FlatTree, release) == 40)
);
static_assert(sizeof(void*) != 8 || (sizeof(FlatDialect) == 48 && alignof(FlatDialect) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(FlatDialectBundle) == 16 && alignof(FlatDialectBundle) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(FlatSchema) == 64 && alignof(FlatSchema) == 8));
static_assert(
    sizeof(void*) != 8 ||
    (offsetof(FlatSchema, module_name) == 26 && offsetof(FlatSchema, flags) == 30 &&
     offsetof(FlatSchema, strings) == 32)
);
static_assert(sizeof(void*) != 8 || (sizeof(TreeView) == 8 && alignof(TreeView) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(Tree) == 8 && alignof(Tree) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(Node) == 24 && alignof(Node) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(SeqView) == 24 && alignof(SeqView) == 8));
static_assert(sizeof(void*) != 8 || (sizeof(Value) == 32 && alignof(Value) == 8));

} // namespace dbt_asdl

#endif // DBT_ASDL_FLAT_RUNTIME_HPP
