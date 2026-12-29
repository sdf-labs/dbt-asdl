#include <dbt_asdl/flat_runtime.hpp>
#include "gen_flat.hpp"

#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <string>
#include <string_view>
#include <vector>

namespace {

using namespace dbt_asdl;
using namespace mini_sql;

static_assert(
    sizeof(void*) != 8 ||
    (sizeof(CodeLocation) == 16 && alignof(CodeLocation) == 8 &&
     offsetof(CodeLocation, lineno) == 0 && offsetof(CodeLocation, col_offset) == 4 &&
     offsetof(CodeLocation, index) == 8)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(Span) == 32 && alignof(Span) == 8 && offsetof(Span, start) == 0 &&
     offsetof(Span, end) == 16)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(data_type::Int) == 40 && alignof(data_type::Int) == 8 &&
     offsetof(data_type::Int, span) == 0 && offsetof(data_type::Int, nullable) == 32 &&
     offsetof(data_type::Int, unsigned_) == 33 && offsetof(data_type::Int, width) == 34)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(data_type::Bool) == 40 && alignof(data_type::Bool) == 8 &&
     offsetof(data_type::Bool, span) == 0 && offsetof(data_type::Bool, nullable) == 32)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(DataType) == 16 && alignof(DataType) == 8 && offsetof(DataType, tag) == 0 &&
     offsetof(DataType, payload) == 8)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(literal::Number) == 48 && alignof(literal::Number) == 8 &&
     offsetof(literal::Number, span) == 0 && offsetof(literal::Number, text) == 32)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(literal::String) == 48 && alignof(literal::String) == 8 &&
     offsetof(literal::String, span) == 0 && offsetof(literal::String, value) == 32)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(literal::Null) == 32 && alignof(literal::Null) == 8 &&
     offsetof(literal::Null, span) == 0)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(Literal) == 16 && alignof(Literal) == 8 && offsetof(Literal, tag) == 0 &&
     offsetof(Literal, payload) == 8)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(WhenThen) == 24 && alignof(WhenThen) == 8 && offsetof(WhenThen, when) == 0 &&
     offsetof(WhenThen, then) == 8 && offsetof(WhenThen, op) == 16)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(expr::Identifier) == 88 && alignof(expr::Identifier) == 8 &&
     offsetof(expr::Identifier, span) == 0 && offsetof(expr::Identifier, parts) == 32)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(expr::Literal) == 40 && alignof(expr::Literal) == 8 &&
     offsetof(expr::Literal, span) == 0 && offsetof(expr::Literal, value) == 32)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(expr::BinaryOp) == 56 && alignof(expr::BinaryOp) == 8 &&
     offsetof(expr::BinaryOp, span) == 0 && offsetof(expr::BinaryOp, left) == 32 &&
     offsetof(expr::BinaryOp, op) == 40 && offsetof(expr::BinaryOp, right) == 48)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(expr::Case) == 80 && alignof(expr::Case) == 8 &&
     offsetof(expr::Case, span) == 0 && offsetof(expr::Case, operand) == 32 &&
     offsetof(expr::Case, cases) == 40 && offsetof(expr::Case, else_) == 72)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(expr::Cast) == 144 && alignof(expr::Cast) == 8 &&
     offsetof(expr::Cast, span) == 0 && offsetof(expr::Cast, e) == 32 &&
     offsetof(expr::Cast, to) == 40 && offsetof(expr::Cast, notes) == 48 &&
     offsetof(expr::Cast, flags) == 104 && offsetof(expr::Cast, ops) == 128)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(Expr) == 16 && alignof(Expr) == 8 && offsetof(Expr, tag) == 0 &&
     offsetof(Expr, payload) == 8)
);
static_assert(
    sizeof(void*) != 8 ||
    (sizeof(File) == 136 && alignof(File) == 8 && offsetof(File, exprs) == 0 &&
     offsetof(File, spans) == 32)
);

std::optional<Node> child_node(Node node, std::string_view field_name) {
    auto v = node.field(field_name);
    if (!v) {
        return std::nullopt;
    }
    return v->as_node();
}

void write_out_str(const std::string& s, uint8_t* buf, size_t cap, size_t* out_len) {
    size_t n = s.size() < cap ? s.size() : cap;
    if (n > 0 && buf != nullptr) {
        std::memcpy(buf, s.data(), n);
    }
    if (out_len != nullptr) {
        *out_len = n;
    }
}

struct WalkStats {
    uint32_t node_count = 0;
    uint32_t ident_part_count = 0;
    int64_t number_sum = 0;
    uint32_t binary_op_count = 0;
    uint32_t cast_count = 0;
    uint32_t when_then_count = 0;
    uint32_t note_count = 0;
    int64_t location_index_sum = 0;
    int64_t cast_flag_sum = 0;
    uint32_t cast_op_count = 0;
};

void walk_node_recursive(Node node, WalkStats& stats) {
    stats.node_count += 1;

    std::string_view tname = node.type_name();
    auto ctor = node.kind();

    if (tname == "when_then") {
        stats.when_then_count += 1;
    } else if (tname == "code_location") {
        if (auto idx_val = node.field("index")) {
            if (auto idx = idx_val->as_long()) {
                stats.location_index_sum += *idx;
            }
        }
    }

    if (ctor == "Identifier") {
        if (auto parts_val = node.field("parts")) {
            if (auto parts = parts_val->as_seq()) {
                stats.ident_part_count += static_cast<uint32_t>(parts->len());
            }
        }
    } else if (ctor == "Number") {
        if (auto text_val = node.field("text")) {
            if (auto text = text_val->as_str()) {
                std::string s(*text);
                stats.number_sum += std::strtoll(s.c_str(), nullptr, 10);
            }
        }
    } else if (ctor == "BinaryOp") {
        stats.binary_op_count += 1;
    } else if (ctor == "Cast") {
        stats.cast_count += 1;
        if (auto notes_val = node.field("notes")) {
            if (auto notes = notes_val->as_seq()) {
                stats.note_count += static_cast<uint32_t>(notes->len());
            }
        }
        if (auto flags_val = node.field("flags")) {
            if (auto flags = flags_val->as_seq()) {
                for (Value item : *flags) {
                    stats.cast_flag_sum += *item.as_int();
                }
            }
        }
        if (auto ops_val = node.field("ops")) {
            if (auto ops = ops_val->as_seq()) {
                stats.cast_op_count += static_cast<uint32_t>(ops->len());
            }
        }
    }

    FieldSlice fields = node.fields();
    for (size_t i = 0; i < fields.len(); ++i) {
        auto val = node.field_at(i);
        if (!val) {
            continue;
        }
        if (auto child = val->as_node()) {
            walk_node_recursive(*child, stats);
        } else if (auto seq = val->as_seq()) {
            for (Value item : *seq) {
                if (auto elem_node = item.as_node()) {
                    walk_node_recursive(*elem_node, stats);
                }
            }
        }
    }
}

void walk_code_location_direct(const CodeLocation& loc, WalkStats& stats) {
    stats.node_count += 1;
    if (auto idx = loc.index.get()) {
        stats.location_index_sum += *idx;
    }
}

void walk_span_direct(const Span& sp, WalkStats& stats) {
    stats.node_count += 1;
    walk_code_location_direct(sp.start, stats);
    walk_code_location_direct(sp.end, stats);
}

void walk_data_type_direct(const DataType* dt, WalkStats& stats) {
    stats.node_count += 1;
    switch (dt->tag) {
        case DataTypeTag::Int:
            walk_span_direct(dt->as_int()->span, stats);
            break;
        case DataTypeTag::Bool:
            walk_span_direct(dt->as_bool()->span, stats);
            break;
    }
}

void walk_literal_direct(const Literal* lit, WalkStats& stats) {
    stats.node_count += 1;
    switch (lit->tag) {
        case LiteralTag::Number: {
            const literal::Number* r = lit->as_number();
            walk_span_direct(r->span, stats);
            std::string s(r->text.as_view());
            stats.number_sum += std::strtoll(s.c_str(), nullptr, 10);
            break;
        }
        case LiteralTag::String:
            walk_span_direct(lit->as_string()->span, stats);
            break;
        case LiteralTag::Null:
            walk_span_direct(lit->as_null()->span, stats);
            break;
    }
}

void walk_expr_direct(const Expr* e, WalkStats& stats);

void walk_when_then_direct(const WhenThen* wt, WalkStats& stats) {
    stats.node_count += 1;
    stats.when_then_count += 1;
    walk_expr_direct(wt->when, stats);
    walk_expr_direct(wt->then, stats);
}

void walk_expr_direct(const Expr* e, WalkStats& stats) {
    stats.node_count += 1;
    switch (e->tag) {
        case ExprTag::Identifier: {
            const expr::Identifier* r = e->as_identifier();
            walk_span_direct(r->span, stats);
            stats.ident_part_count += static_cast<uint32_t>(r->parts.len());
            break;
        }
        case ExprTag::Literal: {
            const expr::Literal* r = e->as_literal();
            walk_span_direct(r->span, stats);
            walk_literal_direct(r->value, stats);
            break;
        }
        case ExprTag::BinaryOp: {
            stats.binary_op_count += 1;
            const expr::BinaryOp* r = e->as_binary_op();
            walk_span_direct(r->span, stats);
            walk_expr_direct(r->left, stats);
            walk_expr_direct(r->right, stats);
            break;
        }
        case ExprTag::Case: {
            const expr::Case* r = e->as_case();
            walk_span_direct(r->span, stats);
            if (r->operand != nullptr) {
                walk_expr_direct(r->operand, stats);
            }
            for (const WhenThen* wt : r->cases) {
                walk_when_then_direct(wt, stats);
            }
            if (r->else_ != nullptr) {
                walk_expr_direct(r->else_, stats);
            }
            break;
        }
        case ExprTag::Cast: {
            stats.cast_count += 1;
            const expr::Cast* r = e->as_cast();
            walk_span_direct(r->span, stats);
            walk_expr_direct(r->e, stats);
            walk_data_type_direct(r->to, stats);
            stats.note_count += static_cast<uint32_t>(r->notes.len());
            for (int32_t flag : r->flags) {
                stats.cast_flag_sum += flag;
            }
            stats.cast_op_count += static_cast<uint32_t>(r->ops.len());
            break;
        }
    }
}

void walk_file_direct(const File* f, WalkStats& stats) {
    stats.node_count += 1;
    for (const Expr* e : f->exprs) {
        walk_expr_direct(e, stats);
    }
    for (const Span& sp : f->spans) {
        walk_span_direct(sp, stats);
    }
}

} // namespace

extern "C" {

struct CppTreeReport {
    uint32_t runtime_abi_version;
    uint32_t abi_version;
    uint64_t schema_hash;
    uint32_t expr_count;
    uint32_t span_count;
    uint32_t note_count;
    uint32_t ident_part_count;
    uint32_t case_count;
    int32_t number_value;
    uint8_t dt0_nullable;
    uint8_t dt0_unsigned;
    uint8_t dt0_width;
    uint8_t dt1_nullable;
    int64_t span0_end_index;
    int64_t span1_end_index;
};

struct CppWalkSummary {
    uint32_t node_count;
    uint32_t ident_part_count;
    int64_t number_sum;
    uint32_t binary_op_count;
    uint32_t cast_count;
    uint32_t when_then_count;
    uint32_t note_count;
    int64_t location_index_sum;
    int64_t cast_flag_sum;
    uint32_t cast_op_count;
};

struct CppLayoutMetrics {
    size_t code_location_size;
    size_t span_size;
    size_t data_type_int_size;
    size_t data_type_bool_size;
    size_t data_type_size;
    size_t literal_number_size;
    size_t literal_string_size;
    size_t literal_null_size;
    size_t literal_size;
    size_t when_then_size;
    size_t expr_identifier_size;
    size_t expr_literal_size;
    size_t expr_binary_op_size;
    size_t expr_case_size;
    size_t expr_cast_size;
    size_t expr_size;
    size_t file_size;
    size_t cast_notes_off;
    size_t cast_flags_off;
    size_t cast_ops_off;
    size_t file_spans_off;
};

void cpp_fill_layout_metrics(CppLayoutMetrics* out) {
    out->code_location_size = sizeof(CodeLocation);
    out->span_size = sizeof(Span);
    out->data_type_int_size = sizeof(data_type::Int);
    out->data_type_bool_size = sizeof(data_type::Bool);
    out->data_type_size = sizeof(DataType);
    out->literal_number_size = sizeof(literal::Number);
    out->literal_string_size = sizeof(literal::String);
    out->literal_null_size = sizeof(literal::Null);
    out->literal_size = sizeof(Literal);
    out->when_then_size = sizeof(WhenThen);
    out->expr_identifier_size = sizeof(expr::Identifier);
    out->expr_literal_size = sizeof(expr::Literal);
    out->expr_binary_op_size = sizeof(expr::BinaryOp);
    out->expr_case_size = sizeof(expr::Case);
    out->expr_cast_size = sizeof(expr::Cast);
    out->expr_size = sizeof(Expr);
    out->file_size = sizeof(File);
    out->cast_notes_off = offsetof(expr::Cast, notes);
    out->cast_flags_off = offsetof(expr::Cast, flags);
    out->cast_ops_off = offsetof(expr::Cast, ops);
    out->file_spans_off = offsetof(File, spans);
}

int32_t cpp_inspect_mini_sql_tree(
    FlatTree* raw,
    CppTreeReport* out,
    uint8_t* sexpr_buf,
    size_t sexpr_cap,
    size_t* sexpr_len
) {
    AbiError err{};
    auto tree_opt = Tree::from_raw(raw, &err);
    if (!tree_opt) {
        return 1;
    }
    Tree tree = std::move(*tree_opt);

    std::string schema_err;
    if (!validate_schema(*tree.raw()->schema, ABI_VERSION, &schema_err) ||
        tree.schema_hash() != SCHEMA_HASH || tree.module_name() != "MiniSql" ||
        tree.status() != STATUS_OK || !tree.is_ok() || !tree.diagnostics().empty()) {
        return 2;
    }

    out->runtime_abi_version = tree.runtime_abi_version();
    out->abi_version = tree.abi_version();
    out->schema_hash = tree.schema_hash();
    const File* fast_file = as_file(tree);
    if (fast_file == nullptr || as_expr(tree) != nullptr) {
        return 3;
    }

    Node root = tree.root();
    if (root.type_name() != "file" || root.kind().has_value() || root.kind_id().has_value()) {
        return 4;
    }
    if (root.field("nonexistent").has_value()) {
        return 5;
    }
    if (as_when_then(root) != nullptr || as_data_type(root).has_value()) {
        return 6;
    }
    const File* file_rec = as_file(root);
    if (file_rec != fast_file || root.fields().len() != 2 || !root.field_at(0).has_value() ||
        root.field_at(2).has_value()) {
        return 7;
    }

    auto exprs_val = root.field("exprs");
    if (!exprs_val || !exprs_val->is_seq()) {
        return 8;
    }
    SeqView exprs = *exprs_val->as_seq();
    if (exprs.is_empty() || exprs.len() != 2 || fast_file->exprs.len() != 2 ||
        exprs.get(2).has_value()) {
        return 9;
    }
    if (exprs.elem_type() != tree.type_by_name("expr")) {
        return 10;
    }
    out->expr_count = static_cast<uint32_t>(exprs.len());

    const Expr* fast_cast0 = fast_file->exprs[0];
    if (fast_cast0->tag != ExprTag::Cast || fast_cast0->as_identifier() != nullptr) {
        return 11;
    }
    const expr::Cast* cast0_direct = fast_cast0->as_cast();
    if (cast0_direct == nullptr) {
        return 12;
    }

    Node cast0 = *exprs[0].as_node();
    auto cast0_view = as_expr(cast0);
    if (!cast0_view || cast0_view->tag() != ExprTag::Cast || cast0.kind() != "Cast") {
        return 13;
    }
    const expr::Cast* cast0_rec = cast0_view->as_cast();
    if (cast0_rec != cast0_direct || cast0.kind_id() != tree.kind_by_name("Cast") ||
        tree.kind_by_name("NoSuchCtor").has_value()) {
        return 14;
    }

    if (cast0_direct->notes.len() != 2 || cast0_direct->notes[0] != "narrow" ||
        cast0_direct->notes[1] != "checked") {
        return 15;
    }
    auto notes_seq = cast0.field("notes")->as_seq();
    if (!notes_seq || notes_seq->len() != 2 || notes_seq->get(0)->as_str() != "narrow" ||
        notes_seq->get(1)->as_str() != "checked") {
        return 16;
    }
    out->note_count = static_cast<uint32_t>(cast0_direct->notes.len());

    if (cast0_direct->flags.len() < 2 || cast0_direct->flags[0] != 10 ||
        cast0_direct->flags[1] != 20) {
        return 17;
    }
    auto flags_seq = cast0.field("flags")->as_seq();
    if (!flags_seq || flags_seq->len() != cast0_direct->flags.len()) {
        return 18;
    }
    for (size_t i = 0; i < flags_seq->len(); ++i) {
        if (flags_seq->get(i)->as_int() != cast0_direct->flags[i]) {
            return 19;
        }
    }

    if (cast0_direct->ops.len() != 2 || cast0_direct->ops[0] != BinOp::Add ||
        cast0_direct->ops[1] != BinOp::Sub) {
        return 20;
    }
    auto ops_seq = cast0.field("ops")->as_seq();
    if (!ops_seq || ops_seq->len() != 2) {
        return 21;
    }
    auto op0 = ops_seq->get(0)->as_simple_sum();
    auto op1 = ops_seq->get(1)->as_simple_sum();
    if (!op0 || !op1 || bin_op_from_u8(op0->tag) != BinOp::Add ||
        bin_op_from_u8(op1->tag) != BinOp::Sub ||
        tree.simple_variant_name(op0->type_index, op0->tag) != "Add" ||
        tree.simple_variant_name(op1->type_index, op1->tag) != "Sub") {
        return 22;
    }

    Node to0 = *child_node(cast0, "to");
    auto dt0_view = as_data_type(to0);
    if (!dt0_view || dt0_view->tag() != DataTypeTag::Int || to0.kind() != "Int") {
        return 23;
    }
    if (to0.field("nullable")->as_bool() != true ||
        to0.field("unsigned")->as_bool() != false ||
        to0.field("width")->as_byte() != 64) {
        return 24;
    }
    if (dt0_view->as_bool() != nullptr) {
        return 25;
    }
    const data_type::Int* dt0 = dt0_view->as_int();
    if (dt0 == nullptr || dt0 != cast0_direct->to->as_int() || !dt0->nullable ||
        dt0->unsigned_.get() != false || dt0->width.get() != 64 ||
        dt0->span.start.index.get() != 44) {
        return 26;
    }
    out->dt0_nullable = static_cast<uint8_t>(dt0->nullable ? 1 : 0);
    out->dt0_unsigned = static_cast<uint8_t>(*dt0->unsigned_.get() ? 1 : 0);
    out->dt0_width = *dt0->width.get();

    const expr::Case* case_rec = cast0_direct->e->as_case();
    if (case_rec == nullptr || case_rec->operand == nullptr || case_rec->else_ == nullptr) {
        return 27;
    }
    auto operand_port = tree.opt_port_node(OptPortRef::from_ptr(case_rec->operand), "expr");
    if (!operand_port || operand_port->kind() != "Identifier") {
        return 28;
    }

    const expr::Identifier* ident_rec = case_rec->operand->as_identifier();
    if (ident_rec == nullptr || ident_rec->parts.len() != 3 || ident_rec->parts[0] != "db" ||
        ident_rec->parts[1] != "users" || ident_rec->parts[2] != "id") {
        return 29;
    }
    auto ident_parts_seq = operand_port->field("parts")->as_seq();
    if (!ident_parts_seq || ident_parts_seq->get(0)->as_str()->data() != ident_rec->parts[0].ptr) {
        return 30;
    }
    out->ident_part_count = static_cast<uint32_t>(ident_rec->parts.len());

    if (case_rec->cases.len() != 2) {
        return 31;
    }
    out->case_count = static_cast<uint32_t>(case_rec->cases.len());

    const WhenThen* wt0 = case_rec->cases[0];
    if (wt0->op.get() != BinOp::Add) {
        return 32;
    }
    auto wt0_when_port = tree.port_node(PortRef::from_ptr(wt0->when), "expr");
    if (!wt0_when_port || wt0_when_port->kind() != "BinaryOp") {
        return 33;
    }

    const expr::BinaryOp* bin_rec = wt0->when->as_binary_op();
    if (bin_rec == nullptr || bin_rec->op != BinOp::Eq) {
        return 34;
    }
    const expr::Literal* right0_lit_expr = bin_rec->right->as_literal();
    if (right0_lit_expr == nullptr || right0_lit_expr->value->tag != LiteralTag::Number) {
        return 35;
    }
    const literal::Number* num_rec = right0_lit_expr->value->as_number();
    std::string num_text(num_rec->text.as_view());
    out->number_value = static_cast<int32_t>(std::strtol(num_text.c_str(), nullptr, 10));

    const literal::String* str_rec = wt0->then->as_literal()->value->as_string();
    if (str_rec == nullptr || str_rec->value != "ok\n\"1\"") {
        return 36;
    }

    const WhenThen* wt1 = case_rec->cases[1];
    if (!wt1->op.is_none() || wt1->op.get().has_value()) {
        return 37;
    }

    const literal::Null* null_rec = case_rec->else_->as_literal()->value->as_null();
    if (null_rec == nullptr) {
        return 38;
    }

    const data_type::Bool* dt1 = fast_file->exprs[1]->as_cast()->to->as_bool();
    if (dt1 == nullptr || dt1->nullable) {
        return 39;
    }
    out->dt1_nullable = static_cast<uint8_t>(dt1->nullable ? 1 : 0);

    if (fast_file->spans.len() != 2) {
        return 40;
    }
    out->span_count = static_cast<uint32_t>(fast_file->spans.len());

    const Span& span0 = fast_file->spans[0];
    if (span0.start.lineno.get() != 1 || span0.start.col_offset.get() != 0 ||
        span0.start.index.get() != 0) {
        return 41;
    }
    out->span0_end_index = *span0.end.index.get();

    const Span& span1 = fast_file->spans[1];
    if (!span1.start.lineno.is_none() || !span1.start.col_offset.is_none() ||
        !span1.start.index.is_none()) {
        return 42;
    }
    out->span1_end_index = *span1.end.index.get();

    std::string sexpr = tree.to_sexpr();
    if (sexpr != root.to_sexpr()) {
        return 43;
    }
    write_out_str(sexpr, sexpr_buf, sexpr_cap, sexpr_len);

    return 0;
}

int32_t cpp_walk_and_summarize(
    FlatTree* raw,
    CppWalkSummary* out,
    uint8_t* sexpr_buf,
    size_t sexpr_cap,
    size_t* sexpr_len
) {
    auto tree_opt = Tree::from_raw(raw);
    if (!tree_opt) {
        return 1;
    }
    Tree tree = std::move(*tree_opt);

    if (!validate_schema(*tree.raw()->schema, tree.abi_version())) {
        return 2;
    }

    WalkStats stats{};
    walk_node_recursive(tree.root(), stats);

    const File* fast_file = as_file(tree);
    if (fast_file == nullptr) {
        return 3;
    }

    WalkStats direct_stats{};
    walk_file_direct(fast_file, direct_stats);
    if (direct_stats.node_count != stats.node_count ||
        direct_stats.ident_part_count != stats.ident_part_count ||
        direct_stats.number_sum != stats.number_sum ||
        direct_stats.binary_op_count != stats.binary_op_count ||
        direct_stats.cast_count != stats.cast_count ||
        direct_stats.when_then_count != stats.when_then_count ||
        direct_stats.note_count != stats.note_count ||
        direct_stats.location_index_sum != stats.location_index_sum ||
        direct_stats.cast_flag_sum != stats.cast_flag_sum ||
        direct_stats.cast_op_count != stats.cast_op_count) {
        return 4;
    }

    out->node_count = stats.node_count;
    out->ident_part_count = stats.ident_part_count;
    out->number_sum = stats.number_sum;
    out->binary_op_count = stats.binary_op_count;
    out->cast_count = stats.cast_count;
    out->when_then_count = stats.when_then_count;
    out->note_count = stats.note_count;
    out->location_index_sum = stats.location_index_sum;
    out->cast_flag_sum = stats.cast_flag_sum;
    out->cast_op_count = stats.cast_op_count;

    std::string sexpr = tree.to_sexpr();
    write_out_str(sexpr, sexpr_buf, sexpr_cap, sexpr_len);

    return 0;
}

int32_t cpp_inspect_expr_root(FlatTree* raw) {
    auto tree_opt = Tree::from_raw(raw);
    if (!tree_opt) {
        return 1;
    }
    Tree tree = std::move(*tree_opt);
    if (as_file(tree) != nullptr) {
        return 2;
    }
    const Expr* expr_root = as_expr(tree);
    if (expr_root == nullptr || expr_root->tag != ExprTag::Case) {
        return 3;
    }
    if (expr_root->as_case() == nullptr || expr_root->as_cast() != nullptr) {
        return 4;
    }
    if (tree.root().type_name() != "expr" || tree.root().kind() != "Case") {
        return 5;
    }
    return 0;
}

int32_t cpp_test_abi_and_primitives() {
    if (!Str::EMPTY.is_empty() || Str::EMPTY != "" || "" != Str::EMPTY) {
        return 1;
    }
    Str hello = Str::from_view("hello");
    if (hello.size() != 5 || hello != "hello" || "hello" != hello ||
        static_cast<std::string_view>(hello) != "hello") {
        return 2;
    }

    if (!OptStr::NONE.is_none() || OptStr::NONE.is_some() || OptStr::NONE.as_view().has_value()) {
        return 3;
    }
    OptStr empty_some = OptStr::some(Str::EMPTY);
    if (empty_some.is_none() || !empty_some.is_some() || empty_some.as_view() != "" ||
        empty_some == OptStr::NONE) {
        return 4;
    }
    OptStr hello_opt = OptStr::from_view("hello");
    if (hello_opt.as_view() != "hello" || hello_opt.get() != hello) {
        return 5;
    }

    if (!OptBool::NONE.is_none() || OptBool::NONE.is_some() || OptBool::NONE.get().has_value()) {
        return 6;
    }
    if (OptBool::from(true).get() != true || OptBool::from(false).get() != false ||
        OptBool{1} != OptBool{2}) {
        return 7;
    }
    if (!OptByte::NONE.is_none() || OptByte::from(uint8_t{255}).get() != 255 ||
        OptByte{0, 1} != OptByte{0, 99}) {
        return 8;
    }
    if (!OptInt::NONE.is_none() || OptInt::some(42).get() != 42) {
        return 9;
    }
    if (!OptLong::NONE.is_none() || OptLong::some(int64_t{-99}).get() != -99) {
        return 10;
    }

    if (!OptEnum<BinOp>::NONE.is_none() || OptEnum<BinOp>::NONE.is_some() ||
        OptEnum<BinOp>::NONE.get().has_value()) {
        return 11;
    }
    OptEnum<BinOp> op_add = OptEnum<BinOp>::some(BinOp::Add);
    if (!op_add.is_some() || op_add.get() != BinOp::Add || op_add.raw != 0) {
        return 12;
    }

    if (!OptPortRef::NONE.is_none() || OptPortRef::NONE.get().has_value()) {
        return 13;
    }
    uint8_t dummy = 0;
    PortRef pr = PortRef::from_ptr(&dummy);
    OptPortRef opr = OptPortRef::from_ptr(&dummy);
    if (pr.as_ptr() != &dummy || !opr.is_some() || opr.get() != pr) {
        return 14;
    }

    AbiError err{};
    if (Tree::from_raw(nullptr, &err).has_value() || err != AbiError::null_tree() ||
        err.message() != "null tree") {
        return 15;
    }
    if (TreeView::from_raw(nullptr, &err).has_value() || err != AbiError::null_tree()) {
        return 15;
    }

    FlatTree null_schema_tree{};
    null_schema_tree.schema = nullptr;
    if (Tree::from_raw(&null_schema_tree, &err).has_value() || err != AbiError::null_schema() ||
        err.message() != "null schema") {
        return 16;
    }
    if (TreeView::from_raw(&null_schema_tree, &err).has_value() || err != AbiError::null_schema()) {
        return 16;
    }

    FlatSchema bad_runtime_schema{};
    bad_runtime_schema.runtime_abi_version = 999;
    FlatTree bad_runtime_tree{};
    bad_runtime_tree.schema = &bad_runtime_schema;
    bad_runtime_tree.root_ptr = &dummy;
    if (Tree::from_raw(&bad_runtime_tree, &err).has_value() ||
        err != AbiError::runtime_abi_version(999, RUNTIME_ABI_VERSION)) {
        return 17;
    }

    FlatSchema ok_runtime_schema{};
    ok_runtime_schema.runtime_abi_version = RUNTIME_ABI_VERSION;
    FlatTree null_root_tree{};
    null_root_tree.schema = &ok_runtime_schema;
    null_root_tree.root_ptr = nullptr;
    if (Tree::from_raw(&null_root_tree, &err).has_value() || err != AbiError::null_tree()) {
        return 18;
    }
    if (TreeView::from_raw(&null_root_tree, &err).has_value() || err != AbiError::null_tree()) {
        return 18;
    }

    AsdlDiagnostic sample_diag{Str::from_view("err"), AsdlSpan{}, SEVERITY_ERROR, 9};
    FlatTree err_session_tree{};
    err_session_tree.status = STATUS_ERROR;
    err_session_tree.root_type = NONE_U16;
    err_session_tree.root_ptr = nullptr;
    err_session_tree.schema = &ok_runtime_schema;
    err_session_tree.diagnostics = &sample_diag;
    err_session_tree.diagnostic_count = 1;
    err_session_tree.release = [](FlatTree*) {};
    auto err_view = TreeView::from_raw(&err_session_tree, &err);
    if (!err_view || err_view->is_ok() || err_view->has_root() ||
        err_view->try_root().has_value() || !err_view->to_sexpr().empty() ||
        err_view->diagnostics().size() != 1 || err_view->diagnostics().empty() ||
        err_view->diagnostics()[0].severity != SEVERITY_ERROR ||
        err_view->diagnostics()[0].code != 9 ||
        as_view(err_view->diagnostics()[0].message) != "err") {
        return 23;
    }
    auto err_owned = Tree::from_raw(&err_session_tree, &err);
    if (!err_owned || err_owned->status() != STATUS_ERROR || err_owned->has_root() ||
        err_owned->diagnostics().len() != 1) {
        return 24;
    }

    FlatTree null_diag_tree = err_session_tree;
    null_diag_tree.diagnostics = nullptr;
    if (TreeView::from_raw(&null_diag_tree, &err).has_value() || err != AbiError::null_tree()) {
        return 25;
    }

    FlatTree bad_root_type_tree{};
    bad_root_type_tree.status = STATUS_OK;
    bad_root_type_tree.root_type = NONE_U16;
    bad_root_type_tree.root_ptr = &dummy;
    bad_root_type_tree.schema = &ok_runtime_schema;
    if (TreeView::from_raw(&bad_root_type_tree, &err).has_value() ||
        err != AbiError::invalid_root_type(NONE_U16, 0)) {
        return 26;
    }

    std::string msg;
    if (validate_schema(bad_runtime_schema, 1, &msg)) {
        return 19;
    }

    FlatSchema bad_abi_schema{};
    bad_abi_schema.runtime_abi_version = RUNTIME_ABI_VERSION;
    bad_abi_schema.abi_version = 2;
    if (validate_schema(bad_abi_schema, 1, &msg)) {
        return 20;
    }

    const char type_name[] = "p";
    FlatTypeInfo zero_size_prod{};
    zero_size_prod.name = FlatName{0, 1};
    zero_size_prod.kind = static_cast<uint8_t>(FlatTypeKind::Product);
    zero_size_prod.enc = static_cast<uint8_t>(FlatEnc::InlineNode);
    zero_size_prod.record_size = 0;
    zero_size_prod.record_align = 1;
    FlatSchema zero_size_schema{};
    zero_size_schema.runtime_abi_version = RUNTIME_ABI_VERSION;
    zero_size_schema.abi_version = 1;
    zero_size_schema.strings_len = 1;
    zero_size_schema.strings = type_name;
    zero_size_schema.type_count = 1;
    zero_size_schema.types = &zero_size_prod;
    if (validate_schema(zero_size_schema, 1, &msg)) {
        return 21;
    }

    zero_size_prod.record_size = 4;
    zero_size_prod.record_align = 3;
    if (validate_schema(zero_size_schema, 1, &msg)) {
        return 22;
    }

    return 0;
}


int32_t cpp_inspect_borrowed_const_tree(const FlatTree* raw) {
    AbiError err{};
    auto view_opt = TreeView::from_raw(raw, &err);
    if (!view_opt) {
        return 1;
    }
    TreeView tree = *view_opt;

    const File* fast_file = as_file(tree);
    if (fast_file == nullptr || fast_file->exprs.len() != 2) {
        return 2;
    }

    Node root = tree.root();
    Node cast0 = *root.field("exprs")->as_seq()->get(0)->as_node();
    Node case_node = *cast0.field("e")->as_node();
    Node wt0_node = *case_node.field("cases")->as_seq()->get(0)->as_node();

    const stable::WhenThen* wt0 = as_when_then(wt0_node);
    static_assert(std::is_same_v<decltype(wt0->when), PortRef>);
    static_assert(std::is_same_v<decltype(wt0->then), PortRef>);
    if (wt0 == nullptr || wt0->op.get() != BinOp::Add) {
        return 3;
    }
    auto when_node = tree.port_node(wt0->when, "expr");
    if (!when_node || when_node->kind() != "BinaryOp") {
        return 4;
    }

    if (tree.sum_tag(9999, wt0_node.as_ptr()).has_value() ||
        tree.product_ptr(9999, wt0_node.as_ptr()).has_value() ||
        tree.payload_ptr(9999, wt0_node.as_ptr(), 0).has_value()) {
        return 5;
    }
    Node oob_type_node(raw, wt0_node.as_ptr(), 9999);
    if (!oob_type_node.type_name().empty() || oob_type_node.kind().has_value() ||
        oob_type_node.kind_id().has_value() || !oob_type_node.fields().empty()) {
        return 6;
    }
    uint16_t bad_tag_buf[8] = {999, 0, 0, 0, 0, 0, 0, 0};
    Node bad_tag_node(
        raw,
        reinterpret_cast<const uint8_t*>(bad_tag_buf),
        *tree.type_by_name("expr")
    );
    if (bad_tag_node.kind().has_value() || bad_tag_node.kind_id().has_value() ||
        !bad_tag_node.fields().empty()) {
        return 7;
    }

    return 0;
}

int32_t cpp_test_schema_drift_guards(const FlatTree* exact_raw) {
    if (exact_raw == nullptr || exact_raw->schema == nullptr) {
        return 1;
    }

    FlatSchema drifted_schema = *exact_raw->schema;
    drifted_schema.schema_hash = SCHEMA_HASH ^ 0x1ULL;
    FlatTree drifted_raw = *exact_raw;
    drifted_raw.schema = &drifted_schema;

    auto drifted_opt = TreeView::from_raw(&drifted_raw);
    if (!drifted_opt) {
        return 2;
    }
    TreeView drifted = *drifted_opt;

    if (as_file(drifted) != nullptr || as_file(drifted.root()) != nullptr) {
        return 3;
    }

    Node root = drifted.root();
    Node cast0 = *root.field("exprs")->as_seq()->get(0)->as_node();
    if (as_expr(cast0).has_value()) {
        return 4;
    }
    ExprView direct_expr_view(cast0);
    if (direct_expr_view.tag().has_value() || direct_expr_view.as_cast() != nullptr) {
        return 5;
    }

    Node to0 = *cast0.field("to")->as_node();
    auto dt0_view = as_data_type(to0);
    if (!dt0_view || dt0_view->tag() != DataTypeTag::Int) {
        return 6;
    }
    const data_type::Int* dt0_int = dt0_view->as_int();
    if (dt0_int == nullptr || !dt0_int->nullable || dt0_int->width.get() != 64) {
        return 7;
    }

    Node case_node = *cast0.field("e")->as_node();
    Node wt0_node = *case_node.field("cases")->as_seq()->get(0)->as_node();
    const stable::WhenThen* wt0 = as_when_then(wt0_node);
    if (wt0 == nullptr || wt0->op.get() != BinOp::Add) {
        return 8;
    }
    auto when_node = drifted.port_node(wt0->when, "expr");
    if (!when_node || when_node->kind() != "BinaryOp") {
        return 9;
    }

    FlatSchema wrong_abi_schema = *exact_raw->schema;
    wrong_abi_schema.abi_version = ABI_VERSION + 1;
    FlatTree wrong_abi_raw = *exact_raw;
    wrong_abi_raw.schema = &wrong_abi_schema;
    TreeView wrong_abi = *TreeView::from_raw(&wrong_abi_raw);
    Node wrong_cast0 = *wrong_abi.root().field("exprs")->as_seq()->get(0)->as_node();
    Node wrong_to0 = *wrong_cast0.field("to")->as_node();
    Node wrong_wt0 = *wrong_cast0.field("e")->as_node()->field("cases")->as_seq()->get(0)->as_node();
    if (as_data_type(wrong_to0).has_value() || as_when_then(wrong_wt0) != nullptr) {
        return 10;
    }
    DataTypeView direct_dt_view(wrong_to0);
    if (direct_dt_view.tag().has_value() || direct_dt_view.as_int() != nullptr) {
        return 11;
    }

    return 0;
}

int32_t cpp_test_bundle_diagnostics_and_parse_modes(const FlatDialectBundle* bundle) {
    if (bundle == nullptr || bundle_lookup(bundle, "no_such_dialect") != nullptr) {
        return 1;
    }
    const FlatDialect* dialect = bundle_lookup(bundle, "mini_inproc");
    if (dialect == nullptr || dialect->schema == nullptr || dialect->parse == nullptr) {
        return 2;
    }
    if (as_view(dialect->name) != "mini_inproc" || as_view(dialect->dialect_version) != "3.0.0" ||
        bundle_lookup(bundle, "mini_alias") == nullptr) {
        return 3;
    }
    std::string schema_err;
    if (!validate_schema(*dialect->schema, dialect->schema->abi_version, &schema_err)) {
        return 4;
    }

    {
        const char sql[] = "db SELECT 1";
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, nullptr));
        if (!tree_opt || tree_opt->status() != STATUS_OK || !tree_opt->is_ok() ||
            !tree_opt->has_root() || tree_opt->has_copied_input() ||
            !tree_opt->diagnostics().empty() || tree_opt->module_name() != "MiniSql") {
            return 10;
        }
        Node root = tree_opt->root();
        Node cast0 = *root.field("exprs")->as_seq()->get(0)->as_node();
        FieldSlice cast_fields = cast0.fields();
        bool saw_attr = false;
        for (const FlatFieldInfo& f : cast_fields) {
            if (asdl_field_is_attr(&f) && tree_opt->resolve_name(f.name) == "span") {
                saw_attr = true;
            }
        }
        if (!saw_attr) {
            return 11;
        }
        auto wt_ty = tree_opt->type_by_name("when_then");
        auto expr_ty = tree_opt->type_by_name("expr");
        if (!wt_ty || !expr_ty || !asdl_type_is_stable(&dialect->schema->types[*wt_ty]) ||
            asdl_type_is_stable(&dialect->schema->types[*expr_ty])) {
            return 12;
        }
    }

    {
        char mutable_sql[] = "catalog SELECT 1";
        AsdlParseOptions opts{PARSE_COPY_INPUT, 0, 0};
        auto tree_opt = Tree::from_raw(dialect->parse(mutable_sql, sizeof(mutable_sql) - 1, &opts));
        std::memset(mutable_sql, 'X', sizeof(mutable_sql) - 1);
        if (!tree_opt || !tree_opt->is_ok() || !tree_opt->has_copied_input() ||
            !tree_opt->has_root()) {
            return 20;
        }
        const File* file = as_file(*tree_opt);
        if (file == nullptr) {
            return 21;
        }
        const expr::Identifier* ident = file->exprs[0]->as_cast()->e->as_case()->operand->as_identifier();
        if (ident == nullptr || ident->parts.len() < 1 || ident->parts[0] != "catalog") {
            return 22;
        }
    }

    {
        const char sql[] = "big";
        AsdlParseOptions opts{0, 0, 64};
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, &opts));
        if (!tree_opt || tree_opt->status() != STATUS_ALLOC_LIMIT || tree_opt->is_ok() ||
            tree_opt->has_root() || tree_opt->try_root().has_value() ||
            tree_opt->diagnostics().size() != 1 ||
            tree_opt->diagnostics()[0].severity != SEVERITY_ERROR ||
            as_view(tree_opt->diagnostics()[0].message).empty()) {
            return 30;
        }
    }

    {
        const char sql[] = "warn";
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, nullptr));
        if (!tree_opt || tree_opt->status() != STATUS_OK || !tree_opt->is_ok() ||
            !tree_opt->has_root() || tree_opt->diagnostics().size() != 2) {
            return 40;
        }
        size_t iter_count = 0;
        for (const AsdlDiagnostic& d : tree_opt->diagnostics()) {
            (void)d;
            ++iter_count;
        }
        if (iter_count != 2) {
            return 41;
        }
        const AsdlDiagnostic& d0 = tree_opt->diagnostics()[0];
        if (d0.severity != SEVERITY_WARNING || d0.code != 1001 ||
            as_view(d0.message) != "deprecated cast syntax" ||
            OptInt::from_c(d0.span.start.lineno).get() != 1 ||
            OptInt::from_c(d0.span.start.col_offset).get() != 0 ||
            OptLong::from_c(d0.span.end.index).get() != 4) {
            return 42;
        }
        const AsdlDiagnostic& d1 = tree_opt->diagnostics()[1];
        if (d1.severity != SEVERITY_NOTE ||
            as_view(d1.message) != "prefer explicit type width" ||
            !OptInt::from_c(d1.span.start.lineno).is_none() ||
            !OptLong::from_c(d1.span.start.index).is_none()) {
            return 43;
        }
    }

    {
        const char sql[] = "partial";
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, nullptr));
        if (!tree_opt || tree_opt->status() != STATUS_ERROR || tree_opt->is_ok() ||
            !tree_opt->has_root() || !tree_opt->try_root().has_value() ||
            tree_opt->diagnostics().size() != 1 ||
            tree_opt->diagnostics()[0].severity != SEVERITY_ERROR ||
            tree_opt->diagnostics()[0].code != 2001) {
            return 50;
        }
    }

    {
        const char sql[] = "multi_err";
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, nullptr));
        if (!tree_opt || tree_opt->status() != STATUS_ERROR || tree_opt->has_root() ||
            tree_opt->try_root().has_value() || tree_opt->diagnostics().size() != 2 ||
            tree_opt->diagnostics()[0].code != 3001 ||
            as_view(tree_opt->diagnostics()[0].message) != "unexpected token" ||
            tree_opt->diagnostics()[1].code != 3002 ||
            as_view(tree_opt->diagnostics()[1].message) != "unterminated expression") {
            return 60;
        }
    }

    {
        const unsigned char bad_utf8[2] = {0xFFu, 0xFEu};
        auto tree_opt = Tree::from_raw(
            dialect->parse(reinterpret_cast<const char*>(bad_utf8), sizeof(bad_utf8), nullptr)
        );
        if (!tree_opt || tree_opt->status() != STATUS_INVALID_UTF8 || tree_opt->has_root() ||
            tree_opt->diagnostics().size() != 1) {
            return 70;
        }
    }

    {
        const char sql[] = "db SELECT 1";
        AsdlParseOptions bad_flags{0x80u, 0, 0};
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, &bad_flags));
        if (!tree_opt || tree_opt->status() != STATUS_INVALID_INPUT || tree_opt->has_root() ||
            tree_opt->diagnostics().size() != 1) {
            return 80;
        }
        AsdlParseOptions bad_reserved{0, 1, 0};
        auto tree_opt2 = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, &bad_reserved));
        if (!tree_opt2 || tree_opt2->status() != STATUS_INVALID_INPUT || tree_opt2->has_root() ||
            tree_opt2->diagnostics().size() != 1) {
            return 81;
        }
    }

    {
        const char sql[] = "panic";
        auto tree_opt = Tree::from_raw(dialect->parse(sql, sizeof(sql) - 1, nullptr));
        if (!tree_opt || tree_opt->status() != STATUS_PANIC || tree_opt->has_root() ||
            tree_opt->diagnostics().size() != 1) {
            return 90;
        }
    }

    return 0;
}


int32_t cpp_test_expected_types_and_port_binding(
    const FlatTree* exact_raw,
    const FlatDialectBundle* bundle
) {
    if (exact_raw == nullptr || exact_raw->schema == nullptr || bundle == nullptr) {
        return 1;
    }
    const FlatDialect* dialect = bundle_lookup(bundle, "mini_inproc");
    if (dialect == nullptr) {
        return 2;
    }

    static_assert(port::PORT_COUNT == 1);
    static_assert(port::Expr::INDEX == 0);
    static_assert(port::Expr::TYPE_NAME == "expr");
    static_assert(EXPECTED_TYPES.size() == 5);

    std::string err;
    auto ports_opt = bind_dialect(*dialect, &err);
    if (!ports_opt || ports_opt->size() != 1 || ports_opt->empty()) {
        return 3;
    }
    mini_sql::PortTable ports = *ports_opt;
    if (ports[port::Expr::INDEX] != ty::EXPR) {
        return 4;
    }

    auto view_opt = TreeView::from_raw(exact_raw);
    if (!view_opt) {
        return 5;
    }
    TreeView tree = *view_opt;
    Node root = tree.root();
    Node cast0 = *root.field("exprs")->as_seq()->get(0)->as_node();
    Node case_node = *cast0.field("e")->as_node();
    Node wt0_node = *case_node.field("cases")->as_seq()->get(0)->as_node();
    const stable::WhenThen* wt0 = as_when_then(wt0_node);
    if (wt0 == nullptr) {
        return 6;
    }

    auto when_by_slot = tree.port_node_bound(ports, wt0->when, port::Expr::INDEX);
    auto when_by_tag = tree.port_node_bound<port::Expr>(ports, wt0->when);
    if (!when_by_slot || !when_by_tag || when_by_slot->kind() != "BinaryOp" ||
        when_by_tag->as_ptr() != when_by_slot->as_ptr()) {
        return 7;
    }
    if (tree.port_node_bound(ports, wt0->when, port::PORT_COUNT).has_value()) {
        return 8;
    }

    OptPortRef some_opt{wt0->then.as_ptr()};
    auto then_by_tag = tree.opt_port_node_bound<port::Expr>(ports, some_opt);
    if (!then_by_tag || then_by_tag->kind() != "Literal") {
        return 9;
    }
    if (tree.opt_port_node_bound<port::Expr>(ports, OptPortRef::NONE).has_value()) {
        return 10;
    }

    // Drifted schema hash with untouched @stable subset binds and resolves in O(1).
    FlatSchema drifted_schema = *exact_raw->schema;
    drifted_schema.schema_hash = SCHEMA_HASH ^ 0x55ULL;
    FlatTree drifted_raw = *exact_raw;
    drifted_raw.schema = &drifted_schema;
    auto drifted_ports = bind_schema(drifted_schema, &err);
    if (!drifted_ports) {
        return 11;
    }
    TreeView drifted_tree = *TreeView::from_raw(&drifted_raw);
    if (drifted_tree.port_node_bound<port::Expr>(ports, wt0->when).has_value()) {
        return 12;
    }
    auto drifted_when = drifted_tree.port_node_bound<port::Expr>(*drifted_ports, wt0->when);
    if (!drifted_when || drifted_when->kind() != "BinaryOp") {
        return 13;
    }

    // Negative tests: load-time rejection of mutated @stable layouts.
    const FlatSchema& base = *exact_raw->schema;
    std::vector<FlatTypeInfo> bad_types(base.types, base.types + base.type_count);
    std::vector<FlatFieldInfo> bad_fields(base.fields, base.fields + base.field_count);
    std::vector<FlatCtorInfo> bad_ctors(base.ctors, base.ctors + base.ctor_count);

    // 1. Mutated when_then record_size.
    {
        auto types = bad_types;
        types[ty::WHEN_THEN].record_size += 8;
        FlatSchema bad = base;
        bad.types = types.data();
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 20;
        }
    }

    // 2. Removed @stable flag on data_type.
    {
        auto types = bad_types;
        types[ty::DATA_TYPE].flags = 0;
        FlatSchema bad = base;
        bad.types = types.data();
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 21;
        }
    }

    // 3. Mutated field offset on data_type::Int.
    {
        auto fields = bad_fields;
        uint16_t foff = base.ctors[base.types[ty::DATA_TYPE].ctor_off].field_off;
        fields[foff + 2].offset += 1;
        FlatSchema bad = base;
        bad.fields = fields.data();
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 22;
        }
    }

    // 4. Removed FIELD_FLAG_ATTR on data_type::Int.nullable.
    {
        auto fields = bad_fields;
        uint16_t foff = base.ctors[base.types[ty::DATA_TYPE].ctor_off].field_off;
        fields[foff + 1].flags = 0;
        FlatSchema bad = base;
        bad.fields = fields.data();
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 23;
        }
    }

    // 5. Mutated bin_op constructor count.
    {
        auto types = bad_types;
        types[ty::BIN_OP].ctor_count -= 1;
        FlatSchema bad = base;
        bad.types = types.data();
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 24;
        }
    }

    // 6. Mutated data_type::Int payload_size.
    {
        auto ctors = bad_ctors;
        ctors[base.types[ty::DATA_TYPE].ctor_off].payload_size += 8;
        FlatSchema bad = base;
        bad.ctors = ctors.data();
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 25;
        }
    }

    // 7. Wrong ABI version.
    {
        FlatSchema bad = base;
        bad.abi_version = ABI_VERSION + 1;
        err.clear();
        if (bind_schema(bad, &err).has_value() || err.empty()) {
            return 26;
        }
    }

    return 0;
}
} // extern "C"
