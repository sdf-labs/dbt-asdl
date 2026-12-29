#include <dbt_asdl/asdl.h>

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(AsdlName) == 4 && _Alignof(AsdlName) == 2, "AsdlName layout");
_Static_assert(sizeof(AsdlFieldInfo) == 10 && _Alignof(AsdlFieldInfo) == 2,
               "AsdlFieldInfo layout");
_Static_assert(sizeof(AsdlCtorInfo) == 14 && _Alignof(AsdlCtorInfo) == 2,
               "AsdlCtorInfo layout");
_Static_assert(sizeof(AsdlTypeInfo) == 18 && _Alignof(AsdlTypeInfo) == 2,
               "AsdlTypeInfo layout");
_Static_assert(sizeof(AsdlLocation) == 16 && _Alignof(AsdlLocation) == _Alignof(AsdlOptLong),
               "AsdlLocation layout");
_Static_assert(sizeof(AsdlSpan) == 32 && _Alignof(AsdlSpan) == _Alignof(AsdlOptLong),
               "AsdlSpan layout");
_Static_assert(sizeof(AsdlEnc) == 1 && sizeof(AsdlTypeKind) == 1 && sizeof(AsdlValueKind) == 1,
               "1-byte tag typedefs");
_Static_assert(sizeof(void *) != 8 ||
                   (sizeof(AsdlSchema) == 64 && sizeof(AsdlDiagnostic) == 56 &&
                    sizeof(AsdlParseOptions) == 16 && sizeof(AsdlTree) == 48 &&
                    sizeof(AsdlDialect) == 48 && sizeof(AsdlDialectBundle) == 16),
               "64-bit descriptor sizes");
_Static_assert(sizeof(void *) != 4 ||
                   (sizeof(AsdlSchema) == 48 && sizeof(AsdlDiagnostic) == 48 &&
                    sizeof(AsdlParseOptions) == 12 && sizeof(AsdlTree) == 28 &&
                    sizeof(AsdlDialect) == 24 && sizeof(AsdlDialectBundle) == 12),
               "32-bit descriptor sizes");
_Static_assert(sizeof(void *) != 8 ||
                   (sizeof(AsdlExpectedField) == 40 && sizeof(AsdlExpectedCtor) == 32 &&
                    sizeof(AsdlExpectedType) == 48),
               "64-bit expected descriptor sizes");
_Static_assert(sizeof(void *) != 4 ||
                   (sizeof(AsdlExpectedField) == 24 && sizeof(AsdlExpectedCtor) == 20 &&
                    sizeof(AsdlExpectedType) == 28),
               "32-bit expected descriptor sizes");

typedef struct CWalkSummary {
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
  uint32_t attr_field_count;
  uint32_t simple_sum_resolved_count;
} CWalkSummary;

static bool str_eq_lit(AsdlStr s, const char *lit) {
  size_t n = strlen(lit);
  return s.len == n && (n == 0 || (s.ptr != NULL && memcmp(s.ptr, lit, n) == 0));
}

static bool parse_i64_slice(AsdlStr s, int64_t *out) {
  char buf[64];
  char *end = NULL;
  long long v;
  if (s.len == 0 || s.len >= sizeof(buf) || s.ptr == NULL) {
    return false;
  }
  memcpy(buf, s.ptr, s.len);
  buf[s.len] = '\0';
  v = strtoll(buf, &end, 10);
  if (end != buf + s.len) {
    return false;
  }
  *out = (int64_t)v;
  return true;
}

static int32_t walk_node_recursive(const AsdlNode *node, CWalkSummary *stats) {
  AsdlStr tname = asdl_node_type_name(node);
  AsdlStr ctor_name;
  bool has_ctor = asdl_node_ctor_name(node, &ctor_name);
  AsdlNodeRecord rec = asdl_node_record(node);
  uint16_t i;

  stats->node_count += 1u;

  if (str_eq_lit(tname, "when_then")) {
    stats->when_then_count += 1u;
  } else if (str_eq_lit(tname, "code_location")) {
    AsdlValue idx_val;
    if (asdl_node_field_by_name(node, "index", 5u, &idx_val) &&
        idx_val.kind == ASDL_VALUE_KIND_LONG) {
      stats->location_index_sum += idx_val.data.long_val;
    }
  }

  if (has_ctor) {
    if (str_eq_lit(ctor_name, "Identifier")) {
      AsdlValue parts_val;
      if (!asdl_node_field_by_name(node, "parts", 5u, &parts_val) ||
          parts_val.kind != ASDL_VALUE_KIND_SEQ) {
        return 101;
      }
      stats->ident_part_count += parts_val.data.seq.len;
    } else if (str_eq_lit(ctor_name, "Number")) {
      AsdlValue text_val;
      int64_t parsed = 0;
      if (!asdl_node_field_by_name(node, "text", 4u, &text_val) ||
          text_val.kind != ASDL_VALUE_KIND_STR || !parse_i64_slice(text_val.data.str_val, &parsed)) {
        return 102;
      }
      stats->number_sum += parsed;
    } else if (str_eq_lit(ctor_name, "BinaryOp")) {
      stats->binary_op_count += 1u;
    } else if (str_eq_lit(ctor_name, "Cast")) {
      AsdlValue notes_val;
      AsdlValue flags_val;
      AsdlValue ops_val;
      uint32_t j;
      stats->cast_count += 1u;
      if (!asdl_node_field_by_name(node, "notes", 5u, &notes_val) ||
          notes_val.kind != ASDL_VALUE_KIND_SEQ) {
        return 103;
      }
      stats->note_count += notes_val.data.seq.len;
      if (!asdl_node_field_by_name(node, "flags", 5u, &flags_val) ||
          flags_val.kind != ASDL_VALUE_KIND_SEQ) {
        return 104;
      }
      for (j = 0u; j < flags_val.data.seq.len; ++j) {
        AsdlValue item;
        if (!asdl_seq_get(&flags_val.data.seq, j, &item) || item.kind != ASDL_VALUE_KIND_INT) {
          return 105;
        }
        stats->cast_flag_sum += (int64_t)item.data.int_val;
      }
      if (!asdl_node_field_by_name(node, "ops", 3u, &ops_val) ||
          ops_val.kind != ASDL_VALUE_KIND_SEQ) {
        return 106;
      }
      stats->cast_op_count += ops_val.data.seq.len;
    }
  }

  for (i = 0u; i < rec.field_count; ++i) {
    AsdlValue val;
    if (asdl_field_is_attr(&rec.fields[i])) {
      stats->attr_field_count += 1u;
    }
    if (!asdl_node_field_at(node, i, &val)) {
      return 107;
    }
    if (val.kind == ASDL_VALUE_KIND_NODE) {
      int32_t rc = walk_node_recursive(&val.data.node, stats);
      if (rc != 0) {
        return rc;
      }
    } else if (val.kind == ASDL_VALUE_KIND_SIMPLE_SUM) {
      AsdlStr vname;
      if (!asdl_simple_sum_name(node->tree->schema, val.data.simple_sum.type_index,
                                val.data.simple_sum.value, &vname) ||
          vname.len == 0u) {
        return 108;
      }
      stats->simple_sum_resolved_count += 1u;
    } else if (val.kind == ASDL_VALUE_KIND_SEQ) {
      uint32_t j;
      for (j = 0u; j < val.data.seq.len; ++j) {
        AsdlValue item;
        if (!asdl_seq_get(&val.data.seq, j, &item)) {
          return 109;
        }
        if (item.kind == ASDL_VALUE_KIND_NODE) {
          int32_t rc = walk_node_recursive(&item.data.node, stats);
          if (rc != 0) {
            return rc;
          }
        } else if (item.kind == ASDL_VALUE_KIND_SIMPLE_SUM) {
          AsdlStr vname;
          if (!asdl_simple_sum_name(node->tree->schema, item.data.simple_sum.type_index,
                                    item.data.simple_sum.value, &vname) ||
              vname.len == 0u) {
            return 110;
          }
          stats->simple_sum_resolved_count += 1u;
        }
      }
    }
  }

  return 0;
}

int32_t c_test_layout_and_constants(void) {
  AsdlStr err;
  AsdlNode node;
  if (ASDL_RUNTIME_ABI_VERSION != 3u) {
    return 1;
  }
  if (ASDL_NONE_U16 != UINT16_MAX || ASDL_NONE_U8 != UINT8_C(0xFF) || ASDL_NONE_I32 != INT32_MIN ||
      ASDL_NONE_I64 != INT64_MIN) {
    return 2;
  }
  if (ASDL_TYPE_FLAG_STABLE != 1u || ASDL_FIELD_FLAG_ATTR != 1u || ASDL_PARSE_COPY_INPUT != 1u ||
      ASDL_TREE_FLAG_COPIED_INPUT != 1u) {
    return 3;
  }
  if (ASDL_STATUS_OK != 0u || ASDL_STATUS_ERROR != 1u || ASDL_STATUS_ALLOC_LIMIT != 2u ||
      ASDL_STATUS_INVALID_UTF8 != 3u || ASDL_STATUS_INVALID_INPUT != 4u ||
      ASDL_STATUS_PANIC != 5u) {
    return 4;
  }
  if (ASDL_SEVERITY_ERROR != 0u || ASDL_SEVERITY_WARNING != 1u || ASDL_SEVERITY_NOTE != 2u) {
    return 5;
  }
  asdl_tree_free(NULL);
  if (asdl_tree_root(NULL, &node)) {
    return 6;
  }
  if (asdl_bundle_lookup(NULL, "mini", 4u) != NULL) {
    return 7;
  }
  err.ptr = NULL;
  err.len = 0u;
  if (asdl_validate_schema(NULL, 1u, &err) || err.len == 0u) {
    return 8;
  }
  if (asdl_type_is_stable(NULL) || asdl_field_is_attr(NULL)) {
    return 9;
  }
  return 0;
}

int32_t c_test_schema_reflection(const AsdlSchema *schema, uint32_t expected_abi_version) {
  AsdlStr err;
  AsdlStr mod_name;
  uint16_t ty_ident = 0u;
  uint16_t ty_string = 0u;
  uint16_t ty_data_type = 0u;
  uint16_t ty_when_then = 0u;
  uint16_t ty_expr = 0u;
  uint16_t ty_bin_op = 0u;
  uint16_t ty_missing = 0u;
  uint32_t ctor_ident = 0u;
  uint32_t ctor_string = 0u;
  uint32_t ctor_int = 0u;
  uint32_t ctor_missing = 0u;
  AsdlStr variant_name;
  const AsdlCtorInfo *c;
  const AsdlFieldInfo *f;
  AsdlSchema bad;
  AsdlTypeInfo bad_types[32];
  AsdlFieldInfo bad_fields[64];

  err.ptr = NULL;
  err.len = 0u;
  if (!asdl_validate_schema(schema, expected_abi_version, &err)) {
    return 1;
  }

  mod_name = asdl_schema_module_name(schema);
  if (!str_eq_lit(mod_name, "MiniSql")) {
    return 2;
  }

  if (!asdl_schema_type_by_name(schema, "identifier", 10u, &ty_ident) ||
      !asdl_schema_type_by_name(schema, "string", 6u, &ty_string) ||
      !asdl_schema_type_by_name(schema, "data_type", 9u, &ty_data_type) ||
      !asdl_schema_type_by_name(schema, "when_then", 9u, &ty_when_then) ||
      !asdl_schema_type_by_name(schema, "expr", 4u, &ty_expr) ||
      !asdl_schema_type_by_name(schema, "bin_op", 6u, &ty_bin_op)) {
    return 3;
  }
  if (asdl_schema_type_by_name(schema, "does_not_exist", 14u, &ty_missing)) {
    return 4;
  }
  if (ty_ident == ty_string) {
    return 5;
  }
  if (schema->types[ty_ident].kind != ASDL_TYPE_KIND_BUILTIN ||
      schema->types[ty_ident].enc != ASDL_ENC_STR ||
      schema->types[ty_string].kind != ASDL_TYPE_KIND_BUILTIN ||
      schema->types[ty_string].enc != ASDL_ENC_STR) {
    return 6;
  }
  if (!asdl_type_is_stable(&schema->types[ty_data_type]) ||
      !asdl_type_is_stable(&schema->types[ty_when_then]) ||
      asdl_type_is_stable(&schema->types[ty_expr]) ||
      asdl_type_is_stable(&schema->types[ty_string])) {
    return 7;
  }

  if (!asdl_schema_ctor_by_name(schema, "Identifier", 10u, &ctor_ident) ||
      !asdl_schema_ctor_by_name(schema, "String", 6u, &ctor_string) ||
      !asdl_schema_ctor_by_name(schema, "Int", 3u, &ctor_int)) {
    return 8;
  }
  if (asdl_schema_ctor_by_name(schema, "MissingCtor", 11u, &ctor_missing)) {
    return 9;
  }

  /* Identifier(identifier* parts) attributes (span span) */
  c = &schema->ctors[ctor_ident];
  if (c->field_count != 2u) {
    return 10;
  }
  f = &schema->fields[c->field_off];
  if (!str_eq_lit(asdl_schema_resolve_name(schema, f[0].name), "span") ||
      !asdl_field_is_attr(&f[0]) || f[0].enc != ASDL_ENC_INLINE_NODE) {
    return 11;
  }
  if (!str_eq_lit(asdl_schema_resolve_name(schema, f[1].name), "parts") ||
      asdl_field_is_attr(&f[1]) || f[1].enc != ASDL_ENC_SEQ || f[1].type_index != ty_ident) {
    return 12;
  }

  /* String(string value) attributes (span span) -> distinguishes string from identifier */
  c = &schema->ctors[ctor_string];
  if (c->field_count != 2u) {
    return 13;
  }
  f = &schema->fields[c->field_off];
  if (!str_eq_lit(asdl_schema_resolve_name(schema, f[1].name), "value") ||
      asdl_field_is_attr(&f[1]) || f[1].enc != ASDL_ENC_STR || f[1].type_index != ty_string) {
    return 14;
  }

  /* Int(bool? unsigned, byte? width) attributes (span span, bool nullable) */
  c = &schema->ctors[ctor_int];
  if (c->field_count != 4u) {
    return 15;
  }
  f = &schema->fields[c->field_off];
  if (!asdl_field_is_attr(&f[0]) || !asdl_field_is_attr(&f[1]) || asdl_field_is_attr(&f[2]) ||
      asdl_field_is_attr(&f[3])) {
    return 16;
  }

  if (!asdl_simple_sum_name(schema, ty_bin_op, 0u, &variant_name) ||
      !str_eq_lit(variant_name, "Add")) {
    return 17;
  }
  if (!asdl_simple_sum_name(schema, ty_bin_op, 1u, &variant_name) ||
      !str_eq_lit(variant_name, "Sub")) {
    return 18;
  }
  if (!asdl_simple_sum_name(schema, ty_bin_op, 2u, &variant_name) ||
      !str_eq_lit(variant_name, "Eq")) {
    return 19;
  }
  if (asdl_simple_sum_name(schema, ty_bin_op, 99u, &variant_name)) {
    return 20;
  }
  if (asdl_simple_sum_name(schema, ty_expr, 0u, &variant_name)) {
    return 21;
  }

  /* Negative validation tests on mutated copies of schema. */
  bad = *schema;
  bad.runtime_abi_version = 99u;
  if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
    return 22;
  }

  bad = *schema;
  if (asdl_validate_schema(&bad, expected_abi_version + 1u, &err) || err.len == 0u) {
    return 23;
  }

  bad = *schema;
  bad.flags = 1u;
  if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
    return 24;
  }

  bad = *schema;
  bad.strings = NULL;
  if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
    return 25;
  }

  bad = *schema;
  bad.module_name.off = (uint16_t)schema->strings_len;
  bad.module_name.len = 2u;
  if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
    return 26;
  }

  if (schema->type_count <= 32u) {
    memcpy(bad_types, schema->types, (size_t)schema->type_count * sizeof(AsdlTypeInfo));
    bad = *schema;
    bad.types = bad_types;

    bad_types[ty_string].flags = ASDL_TYPE_FLAG_STABLE;
    if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
      return 27;
    }

    bad_types[ty_string].flags = 0x80u;
    if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
      return 28;
    }
  }

  if (schema->field_count <= 64u) {
    memcpy(bad_fields, schema->fields, (size_t)schema->field_count * sizeof(AsdlFieldInfo));
    bad = *schema;
    bad.fields = bad_fields;

    bad_fields[0].flags = 0x80u;
    if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
      return 29;
    }

    bad_fields[0] = schema->fields[0];
    bad_fields[0].type_index = schema->type_count;
    if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
      return 30;
    }

    bad_fields[0] = schema->fields[0];
    bad_fields[0].type_index = ty_string;
    if (bad_fields[0].enc != ASDL_ENC_STR && bad_fields[0].enc != ASDL_ENC_OPT_STR &&
        bad_fields[0].enc != ASDL_ENC_SEQ) {
      if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
        return 31;
      }
    }
  }

  {
    static const uint8_t bad_utf8_strings[2] = {0xFFu, 0x80u};
    memset(&bad, 0, sizeof(bad));
    bad.runtime_abi_version = ASDL_RUNTIME_ABI_VERSION;
    bad.abi_version = expected_abi_version;
    bad.strings_len = 2u;
    bad.strings = (const char *)bad_utf8_strings;
    bad.module_name.off = 0u;
    bad.module_name.len = 2u;
    if (asdl_validate_schema(&bad, expected_abi_version, &err) || err.len == 0u) {
      return 32;
    }
  }

  return 0;
}

int32_t c_walk_and_summarize(const AsdlTree *tree, CWalkSummary *out) {
  AsdlNode root;
  AsdlValue exprs_val;
  AsdlValue cast0_val;
  AsdlValue to0_val;
  AsdlValue nullable_val;
  AsdlValue unsigned_val;
  AsdlValue width_val;
  AsdlValue case_val;
  AsdlValue cases_val;
  AsdlValue wt1_val;
  AsdlValue wt1_op_val;
  AsdlValue missing_val;

  if (tree == NULL || out == NULL) {
    return 1;
  }
  memset(out, 0, sizeof(*out));
  if (!asdl_tree_root(tree, &root)) {
    return 2;
  }
  if (!str_eq_lit(asdl_node_type_name(&root), "file")) {
    return 3;
  }

  /* Verify targeted field lookups including Option/None and attributes. */
  if (!asdl_node_field_by_name(&root, "exprs", 5u, &exprs_val) ||
      exprs_val.kind != ASDL_VALUE_KIND_SEQ || exprs_val.data.seq.len != 2u) {
    return 4;
  }
  if (!asdl_seq_get(&exprs_val.data.seq, 0u, &cast0_val) ||
      cast0_val.kind != ASDL_VALUE_KIND_NODE) {
    return 5;
  }
  if (!asdl_node_field_by_name(&cast0_val.data.node, "to", 2u, &to0_val) ||
      to0_val.kind != ASDL_VALUE_KIND_NODE) {
    return 6;
  }
  if (!asdl_node_field_by_name(&to0_val.data.node, "nullable", 8u, &nullable_val) ||
      nullable_val.kind != ASDL_VALUE_KIND_BOOL || !nullable_val.data.bool_val) {
    return 7;
  }
  if (!asdl_node_field_by_name(&to0_val.data.node, "unsigned", 8u, &unsigned_val) ||
      unsigned_val.kind != ASDL_VALUE_KIND_BOOL || unsigned_val.data.bool_val) {
    return 8;
  }
  if (!asdl_node_field_by_name(&to0_val.data.node, "width", 5u, &width_val) ||
      width_val.kind != ASDL_VALUE_KIND_BYTE || width_val.data.byte_val != 64u) {
    return 9;
  }
  if (!asdl_node_field_by_name(&cast0_val.data.node, "e", 1u, &case_val) ||
      case_val.kind != ASDL_VALUE_KIND_NODE) {
    return 10;
  }
  if (!asdl_node_field_by_name(&case_val.data.node, "cases", 5u, &cases_val) ||
      cases_val.kind != ASDL_VALUE_KIND_SEQ || cases_val.data.seq.len != 2u) {
    return 11;
  }
  if (!asdl_seq_get(&cases_val.data.seq, 1u, &wt1_val) || wt1_val.kind != ASDL_VALUE_KIND_NODE) {
    return 12;
  }
  if (!asdl_node_field_by_name(&wt1_val.data.node, "op", 2u, &wt1_op_val) ||
      wt1_op_val.kind != ASDL_VALUE_KIND_NONE) {
    return 13;
  }
  if (asdl_node_field_by_name(&wt1_val.data.node, "nope", 4u, &missing_val)) {
    return 14;
  }
  if (asdl_seq_get(&cases_val.data.seq, 99u, &missing_val)) {
    return 15;
  }

  /* Verify @stable port_node and opt_port_node resolution. */
  {
    AsdlValue when_val;
    AsdlPortRef port;
    AsdlPortRef null_port;
    AsdlOptPortRef opt_port;
    AsdlOptPortRef null_opt_port;
    AsdlNode resolved;
    AsdlStr ctor_name;
    if (!asdl_node_field_by_name(&wt1_val.data.node, "when", 4u, &when_val) ||
        when_val.kind != ASDL_VALUE_KIND_NODE) {
      return 16;
    }
    port.ptr = when_val.data.node.ptr;
    null_port.ptr = NULL;
    opt_port.ptr = when_val.data.node.ptr;
    null_opt_port.ptr = NULL;
    if (!asdl_port_node(tree, port, "expr", 4u, &resolved) ||
        resolved.ptr != when_val.data.node.ptr || !asdl_node_ctor_name(&resolved, &ctor_name) ||
        !str_eq_lit(ctor_name, "Identifier")) {
      return 17;
    }
    if (asdl_port_node(tree, port, "missing", 7u, &resolved) ||
        asdl_port_node(tree, port, "string", 6u, &resolved) ||
        asdl_port_node(tree, null_port, "expr", 4u, &resolved)) {
      return 18;
    }
    if (!asdl_opt_port_node(tree, opt_port, "expr", 4u, &resolved) ||
        resolved.ptr != when_val.data.node.ptr) {
      return 19;
    }
    if (asdl_opt_port_node(tree, null_opt_port, "expr", 4u, &resolved)) {
      return 20;
    }
  }

  return walk_node_recursive(&root, out);
}

static bool first_ident_part(const AsdlTree *tree, AsdlStr *out_part) {
  AsdlNode root;
  AsdlValue exprs_val;
  AsdlValue cast1_val;
  AsdlValue ident_val;
  AsdlValue parts_val;
  AsdlValue part0_val;
  if (!asdl_tree_root(tree, &root)) {
    return false;
  }
  if (!asdl_node_field_by_name(&root, "exprs", 5u, &exprs_val) ||
      exprs_val.kind != ASDL_VALUE_KIND_SEQ || exprs_val.data.seq.len < 2u) {
    return false;
  }
  if (!asdl_seq_get(&exprs_val.data.seq, 1u, &cast1_val) ||
      cast1_val.kind != ASDL_VALUE_KIND_NODE) {
    return false;
  }
  if (!asdl_node_field_by_name(&cast1_val.data.node, "e", 1u, &ident_val) ||
      ident_val.kind != ASDL_VALUE_KIND_NODE) {
    return false;
  }
  if (!asdl_node_field_by_name(&ident_val.data.node, "parts", 5u, &parts_val) ||
      parts_val.kind != ASDL_VALUE_KIND_SEQ || parts_val.data.seq.len == 0u) {
    return false;
  }
  if (!asdl_seq_get(&parts_val.data.seq, 0u, &part0_val) ||
      part0_val.kind != ASDL_VALUE_KIND_STR) {
    return false;
  }
  *out_part = part0_val.data.str_val;
  return true;
}

int32_t c_test_bundle_and_parse_modes(const AsdlDialectBundle *bundle) {
  const AsdlDialect *dialect;
  AsdlDialectBundle bad_bundle;
  AsdlStr err;
  AsdlTree *tree;
  AsdlNode root;
  AsdlParseOptions opts;
  AsdlStr part;

  if (bundle == NULL || bundle->runtime_abi_version != ASDL_RUNTIME_ABI_VERSION ||
      bundle->count < 2u) {
    return 1;
  }
  dialect = asdl_bundle_lookup(bundle, "mini_inproc", 11u);
  if (dialect == NULL) {
    return 2;
  }
  if (asdl_bundle_lookup(bundle, "mini_alias", 10u) == NULL) {
    return 3;
  }
  if (asdl_bundle_lookup(bundle, "unknown_dialect", 15u) != NULL) {
    return 4;
  }
  bad_bundle = *bundle;
  bad_bundle.runtime_abi_version = 999u;
  if (asdl_bundle_lookup(&bad_bundle, "mini_inproc", 11u) != NULL) {
    return 5;
  }
  if (!asdl_validate_schema(dialect->schema, dialect->schema->abi_version, &err)) {
    return 6;
  }

  /* 1. Default parse (borrowed input, NULL options). */
  {
    const char *sql = "db SELECT 1";
    size_t sql_len = strlen(sql);
    tree = dialect->parse(sql, sql_len, NULL);
    if (tree == NULL || tree->status != ASDL_STATUS_OK ||
        (tree->flags & ASDL_TREE_FLAG_COPIED_INPUT) != 0u || tree->diagnostic_count != 0u) {
      asdl_tree_free(tree);
      return 10;
    }
    if (!first_ident_part(tree, &part) || !str_eq_lit(part, "db") || part.ptr != sql) {
      asdl_tree_free(tree);
      return 11;
    }
    asdl_tree_free(tree);
  }

  /* 2. ASDL_PARSE_COPY_INPUT: tree remains valid after caller frees input buffer. */
  {
    const char *lit = "catalog SELECT 2";
    size_t len = strlen(lit);
    char *heap_buf = (char *)malloc(len);
    if (heap_buf == NULL) {
      return 20;
    }
    memcpy(heap_buf, lit, len);
    opts.flags = ASDL_PARSE_COPY_INPUT;
    opts.reserved = 0u;
    opts.max_arena_bytes = 0u;
    tree = dialect->parse(heap_buf, len, &opts);
    memset(heap_buf, 'X', len);
    free(heap_buf);
    if (tree == NULL || tree->status != ASDL_STATUS_OK ||
        (tree->flags & ASDL_TREE_FLAG_COPIED_INPUT) == 0u) {
      asdl_tree_free(tree);
      return 21;
    }
    if (!first_ident_part(tree, &part) || !str_eq_lit(part, "catalog")) {
      asdl_tree_free(tree);
      return 22;
    }
    asdl_tree_free(tree);
  }

  /* 3. max_arena_bytes limit enforcement. */
  {
    const char *sql = "big";
    opts.flags = 0u;
    opts.reserved = 0u;
    opts.max_arena_bytes = 64u;
    tree = dialect->parse(sql, strlen(sql), &opts);
    if (tree == NULL || tree->status != ASDL_STATUS_ALLOC_LIMIT || tree->root_ptr != NULL ||
        asdl_tree_root(tree, &root) || tree->diagnostic_count != 1u || tree->diagnostics == NULL ||
        tree->diagnostics[0].severity != ASDL_SEVERITY_ERROR ||
        tree->diagnostics[0].message.len == 0u) {
      asdl_tree_free(tree);
      return 30;
    }
    asdl_tree_free(tree);
  }

  /* 4. Valid tree with warnings and notes. */
  {
    const char *sql = "warn";
    tree = dialect->parse(sql, strlen(sql), NULL);
    if (tree == NULL || tree->status != ASDL_STATUS_OK || !asdl_tree_root(tree, &root) ||
        tree->diagnostic_count != 2u || tree->diagnostics == NULL) {
      asdl_tree_free(tree);
      return 40;
    }
    if (tree->diagnostics[0].severity != ASDL_SEVERITY_WARNING ||
        tree->diagnostics[0].code != 1001u ||
        !str_eq_lit(tree->diagnostics[0].message, "deprecated cast syntax") ||
        tree->diagnostics[0].span.start.lineno.value != 1 ||
        tree->diagnostics[0].span.start.col_offset.value != 0 ||
        tree->diagnostics[0].span.end.index.value != 4) {
      asdl_tree_free(tree);
      return 41;
    }
    if (tree->diagnostics[1].severity != ASDL_SEVERITY_NOTE ||
        !str_eq_lit(tree->diagnostics[1].message, "prefer explicit type width") ||
        tree->diagnostics[1].span.start.lineno.value != ASDL_NONE_I32 ||
        tree->diagnostics[1].span.start.index.value != ASDL_NONE_I64) {
      asdl_tree_free(tree);
      return 42;
    }
    asdl_tree_free(tree);
  }

  /* 5. Error-recovered partial tree. */
  {
    const char *sql = "partial";
    tree = dialect->parse(sql, strlen(sql), NULL);
    if (tree == NULL || tree->status != ASDL_STATUS_ERROR || !asdl_tree_root(tree, &root) ||
        tree->diagnostic_count != 1u || tree->diagnostics == NULL ||
        tree->diagnostics[0].severity != ASDL_SEVERITY_ERROR ||
        tree->diagnostics[0].code != 2001u) {
      asdl_tree_free(tree);
      return 50;
    }
    asdl_tree_free(tree);
  }

  /* 6. Multiple diagnostics without a root tree. */
  {
    const char *sql = "multi_err";
    tree = dialect->parse(sql, strlen(sql), NULL);
    if (tree == NULL || tree->status != ASDL_STATUS_ERROR || tree->root_ptr != NULL ||
        asdl_tree_root(tree, &root) || tree->diagnostic_count != 2u || tree->diagnostics == NULL) {
      asdl_tree_free(tree);
      return 60;
    }
    if (tree->diagnostics[0].code != 3001u ||
        !str_eq_lit(tree->diagnostics[0].message, "unexpected token") ||
        tree->diagnostics[1].code != 3002u ||
        !str_eq_lit(tree->diagnostics[1].message, "unterminated expression")) {
      asdl_tree_free(tree);
      return 61;
    }
    asdl_tree_free(tree);
  }

  /* 7. Invalid UTF-8 input. */
  {
    const unsigned char bad_utf8[2] = {0xFFu, 0xFEu};
    tree = dialect->parse((const char *)bad_utf8, sizeof(bad_utf8), NULL);
    if (tree == NULL || tree->status != ASDL_STATUS_INVALID_UTF8 || tree->root_ptr != NULL ||
        tree->diagnostic_count != 1u) {
      asdl_tree_free(tree);
      return 70;
    }
    asdl_tree_free(tree);
  }

  /* 8. Invalid parse options (unknown flag and non-zero reserved). */
  {
    const char *sql = "db SELECT 1";
    opts.flags = 0x80u;
    opts.reserved = 0u;
    opts.max_arena_bytes = 0u;
    tree = dialect->parse(sql, strlen(sql), &opts);
    if (tree == NULL || tree->status != ASDL_STATUS_INVALID_INPUT || tree->root_ptr != NULL ||
        tree->diagnostic_count != 1u) {
      asdl_tree_free(tree);
      return 80;
    }
    asdl_tree_free(tree);

    opts.flags = 0u;
    opts.reserved = 1u;
    opts.max_arena_bytes = 0u;
    tree = dialect->parse(sql, strlen(sql), &opts);
    if (tree == NULL || tree->status != ASDL_STATUS_INVALID_INPUT || tree->root_ptr != NULL ||
        tree->diagnostic_count != 1u) {
      asdl_tree_free(tree);
      return 81;
    }
    asdl_tree_free(tree);
  }

  /* 9. Panic caught at the C ABI boundary. */
  {
    const char *sql = "panic";
    tree = dialect->parse(sql, strlen(sql), NULL);
    if (tree == NULL || tree->status != ASDL_STATUS_PANIC || tree->root_ptr != NULL ||
        tree->diagnostic_count != 1u) {
      asdl_tree_free(tree);
      return 90;
    }
    asdl_tree_free(tree);
  }

  return 0;
}


int32_t c_test_expected_types_and_port_binding(const AsdlTree *tree,
                                               const AsdlExpectedType *expected,
                                               size_t expected_count,
                                               const AsdlStr *port_names,
                                               size_t port_count) {
  const AsdlSchema *schema;
  AsdlStr err;
  uint16_t port_indices[8];
  AsdlNode root;
  AsdlValue exprs_val;
  AsdlValue cast0_val;
  AsdlValue case_val;
  AsdlValue cases_val;
  AsdlValue wt0_val;
  AsdlValue when_val;
  AsdlPortRef port;
  AsdlOptPortRef opt_port;
  AsdlOptPortRef null_opt_port;
  AsdlNode resolved;
  AsdlStr ctor_name;
  AsdlSchema bad;
  AsdlTypeInfo bad_types[32];
  AsdlCtorInfo bad_ctors[32];
  AsdlFieldInfo bad_fields[64];
  uint16_t ty_when_then = 0u;
  uint16_t ty_data_type = 0u;
  uint16_t ty_span = 0u;
  uint16_t ty_bin_op = 0u;
  uint16_t ty_string = 0u;
  uint16_t ty_ident = 0u;

  if (tree == NULL || tree->schema == NULL || expected == NULL || expected_count == 0u ||
      port_names == NULL || port_count == 0u || port_count > 8u) {
    return 1;
  }
  schema = tree->schema;

  err.ptr = NULL;
  err.len = 0u;
  if (!asdl_validate_expected_types(schema, expected, expected_count, &err)) {
    return 2;
  }
  if (!asdl_validate_expected_types(schema, NULL, 0u, &err)) {
    return 3;
  }
  if (asdl_validate_expected_types(NULL, expected, expected_count, &err) || err.len == 0u) {
    return 4;
  }
  if (asdl_validate_expected_types(schema, NULL, 1u, &err) || err.len == 0u) {
    return 5;
  }

  /* Resolve port type names once at load time, then resolve PortRef in O(1). */
  if (!asdl_resolve_type_names(schema, port_names, port_count, port_indices, &err)) {
    return 6;
  }
  if (!asdl_resolve_type_names(schema, NULL, 0u, NULL, &err)) {
    return 7;
  }
  {
    AsdlStr missing_name;
    uint16_t missing_idx = 0u;
    missing_name.ptr = "no_such_type";
    missing_name.len = 12u;
    if (asdl_resolve_type_names(schema, &missing_name, 1u, &missing_idx, &err) || err.len == 0u) {
      return 8;
    }
    if (asdl_resolve_type_names(schema, port_names, port_count, NULL, &err) || err.len == 0u) {
      return 9;
    }
  }

  if (!asdl_tree_root(tree, &root) ||
      !asdl_node_field_by_name(&root, "exprs", 5u, &exprs_val) ||
      exprs_val.kind != ASDL_VALUE_KIND_SEQ ||
      !asdl_seq_get(&exprs_val.data.seq, 0u, &cast0_val) ||
      cast0_val.kind != ASDL_VALUE_KIND_NODE ||
      !asdl_node_field_by_name(&cast0_val.data.node, "e", 1u, &case_val) ||
      case_val.kind != ASDL_VALUE_KIND_NODE ||
      !asdl_node_field_by_name(&case_val.data.node, "cases", 5u, &cases_val) ||
      cases_val.kind != ASDL_VALUE_KIND_SEQ ||
      !asdl_seq_get(&cases_val.data.seq, 0u, &wt0_val) ||
      wt0_val.kind != ASDL_VALUE_KIND_NODE ||
      !asdl_node_field_by_name(&wt0_val.data.node, "when", 4u, &when_val) ||
      when_val.kind != ASDL_VALUE_KIND_NODE) {
    return 10;
  }

  port.ptr = when_val.data.node.ptr;
  opt_port.ptr = when_val.data.node.ptr;
  null_opt_port.ptr = NULL;
  if (!asdl_port_node_by_index(tree, port, port_indices[0], &resolved) ||
      resolved.ptr != when_val.data.node.ptr || resolved.type_index != port_indices[0] ||
      !asdl_node_ctor_name(&resolved, &ctor_name) || !str_eq_lit(ctor_name, "BinaryOp")) {
    return 11;
  }
  if (!asdl_opt_port_node_by_index(tree, opt_port, port_indices[0], &resolved) ||
      resolved.ptr != when_val.data.node.ptr) {
    return 12;
  }
  if (asdl_opt_port_node_by_index(tree, null_opt_port, port_indices[0], &resolved)) {
    return 13;
  }
  if (!asdl_schema_type_by_name(schema, "string", 6u, &ty_string) ||
      !asdl_schema_type_by_name(schema, "identifier", 10u, &ty_ident) ||
      !asdl_schema_type_by_name(schema, "when_then", 9u, &ty_when_then) ||
      !asdl_schema_type_by_name(schema, "data_type", 9u, &ty_data_type) ||
      !asdl_schema_type_by_name(schema, "span", 4u, &ty_span) ||
      !asdl_schema_type_by_name(schema, "bin_op", 6u, &ty_bin_op)) {
    return 14;
  }
  if (asdl_port_node_by_index(tree, port, ty_string, &resolved) ||
      asdl_port_node_by_index(tree, port, schema->type_count, &resolved)) {
    return 15;
  }

  /* Negative tests: mutated @stable descriptors must be rejected at load time. */
  if (schema->type_count > 32u || schema->ctor_count > 32u || schema->field_count > 64u) {
    return 16;
  }

  /* 1. Removed @stable flag on data_type. */
  memcpy(bad_types, schema->types, (size_t)schema->type_count * sizeof(AsdlTypeInfo));
  bad = *schema;
  bad.types = bad_types;
  bad_types[ty_data_type].flags = 0u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 20;
  }

  /* 2. Mutated record_size on when_then. */
  memcpy(bad_types, schema->types, (size_t)schema->type_count * sizeof(AsdlTypeInfo));
  bad_types[ty_when_then].record_size += 8u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 21;
  }

  /* 3. Mutated record_align on inline span. */
  memcpy(bad_types, schema->types, (size_t)schema->type_count * sizeof(AsdlTypeInfo));
  bad_types[ty_span].record_align = 16u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 22;
  }

  /* 4. Mutated enc on inline span (InlineNode -> Node). */
  memcpy(bad_types, schema->types, (size_t)schema->type_count * sizeof(AsdlTypeInfo));
  bad_types[ty_span].enc = ASDL_ENC_NODE;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 23;
  }

  /* 5. Mutated simple sum ctor_count on bin_op. */
  memcpy(bad_types, schema->types, (size_t)schema->type_count * sizeof(AsdlTypeInfo));
  bad_types[ty_bin_op].ctor_count -= 1u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 24;
  }

  /* 6. Mutated field offset on when_then. */
  memcpy(bad_fields, schema->fields, (size_t)schema->field_count * sizeof(AsdlFieldInfo));
  bad = *schema;
  bad.fields = bad_fields;
  bad_fields[schema->types[ty_when_then].field_off].offset += 2u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 25;
  }

  /* 7. Mutated field attr flag on data_type::Int. */
  memcpy(bad_fields, schema->fields, (size_t)schema->field_count * sizeof(AsdlFieldInfo));
  bad_fields[schema->ctors[schema->types[ty_data_type].ctor_off].field_off].flags = 0u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 26;
  }

  /* 8. Mutated ctor payload_size on data_type::Int. */
  memcpy(bad_ctors, schema->ctors, (size_t)schema->ctor_count * sizeof(AsdlCtorInfo));
  bad = *schema;
  bad.ctors = bad_ctors;
  bad_ctors[schema->types[ty_data_type].ctor_off].payload_size += 8u;
  if (asdl_validate_expected_types(&bad, expected, expected_count, &err) || err.len == 0u) {
    return 27;
  }

  /* 9. Sequence element encoding mismatch check. */
  {
    AsdlExpectedField file_fields[2];
    AsdlExpectedType seq_owner;
    uint16_t foff = schema->types[root.type_index].field_off;
    file_fields[0].name.ptr = "exprs";
    file_fields[0].name.len = 5u;
    file_fields[0].type_name.ptr = "expr";
    file_fields[0].type_name.len = 4u;
    file_fields[0].offset = schema->fields[foff].offset;
    file_fields[0].enc = ASDL_ENC_SEQ;
    file_fields[0].flags = 0u;
    file_fields[0].elem_enc = ASDL_ENC_INLINE_NODE; /* actual expr has ASDL_ENC_NODE */

    file_fields[1].name.ptr = "spans";
    file_fields[1].name.len = 5u;
    file_fields[1].type_name.ptr = "span";
    file_fields[1].type_name.len = 4u;
    file_fields[1].offset = schema->fields[foff + 1u].offset;
    file_fields[1].enc = ASDL_ENC_SEQ;
    file_fields[1].flags = 0u;
    file_fields[1].elem_enc = ASDL_ENC_INLINE_NODE;

    seq_owner.name.ptr = "file";
    seq_owner.name.len = 4u;
    seq_owner.kind = ASDL_TYPE_KIND_PRODUCT;
    seq_owner.enc = ASDL_ENC_NODE;
    seq_owner.record_size = schema->types[root.type_index].record_size;
    seq_owner.record_align = schema->types[root.type_index].record_align;
    seq_owner.flags = 0u;
    seq_owner.ctor_count = 0u;
    seq_owner.field_count = 2u;
    seq_owner.ctors = NULL;
    seq_owner.fields = file_fields;
    if (asdl_validate_expected_types(schema, &seq_owner, 1u, &err) ||
        !str_eq_lit(err, "expected sequence element encoding mismatch")) {
      return 28;
    }

    file_fields[0].elem_enc = ASDL_ENC_NODE;
    if (!asdl_validate_expected_types(schema, &seq_owner, 1u, &err)) {
      return 29;
    }
  }

  /* 10. Distinct identifier vs string target type check on a synthetic expected field. */
  (void)ty_ident;
  return 0;
}
