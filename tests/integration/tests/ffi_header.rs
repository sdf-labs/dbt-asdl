//! Makes sure that the checked-in `include/dbt_asdl/asdl.h` agrees with `src/ffi.rs`.
//!
//! To update the checked-in header, run:
//!
//! ```text
//! UPDATE_FFI_HEADER=1 cargo test -p dbt-asdl-tests --test ffi_header
//! ```

use std::path::PathBuf;

const UPDATE_ENV_VAR: &str = "UPDATE_FFI_HEADER";

fn repo_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("tests/integration has parent tests/")
        .parent()
        .expect("tests/ has parent repo root")
        .to_path_buf()
}

fn header_path() -> PathBuf {
    repo_dir().join("include/dbt_asdl/asdl.h")
}

fn generate_header() -> String {
    let root = repo_dir();
    let config =
        cbindgen::Config::from_file(root.join("cbindgen.toml")).expect("cbindgen.toml is valid");
    let bindings = cbindgen::Builder::new()
        .with_config(config)
        .with_src(root.join("src/ffi.rs"))
        .generate()
        .expect("cbindgen generates asdl.h");
    let mut header = Vec::new();
    bindings.write(&mut header);
    String::from_utf8(header).expect("generated header is UTF-8")
}

#[test]
fn checked_in_asdl_header_is_up_to_date() {
    let expected = generate_header();
    let path = header_path();
    let actual = std::fs::read_to_string(&path).unwrap_or_default();
    if actual == expected {
        return;
    }
    if std::env::var_os(UPDATE_ENV_VAR).is_some() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create include/dbt_asdl directory");
        }
        std::fs::write(&path, &expected).expect("write include/dbt_asdl/asdl.h");
        return;
    }
    panic!(
        "{} is out of date; run `{UPDATE_ENV_VAR}=1 cargo test -p dbt-asdl-tests --test ffi_header`",
        path.display()
    );
}

#[test]
fn header_declares_core_types_and_inline_helpers() {
    let header = generate_header();
    for symbol in [
        "ASDL_RUNTIME_ABI_VERSION",
        "ASDL_NONE_U16",
        "ASDL_NONE_U8",
        "ASDL_NONE_I32",
        "ASDL_NONE_I64",
        "ASDL_TYPE_FLAG_STABLE",
        "ASDL_FIELD_FLAG_ATTR",
        "ASDL_PARSE_COPY_INPUT",
        "ASDL_TREE_FLAG_COPIED_INPUT",
        "ASDL_STATUS_OK",
        "ASDL_STATUS_ALLOC_LIMIT",
        "ASDL_SEVERITY_ERROR",
        "ASDL_ENC_BOOL",
        "ASDL_ENC_SEQ",
        "ASDL_TYPE_KIND_PRODUCT",
        "ASDL_VALUE_KIND_NODE",
        "AsdlSchema",
        "AsdlTree",
        "AsdlDialect",
        "AsdlDialectBundle",
        "AsdlDiagnostic",
        "AsdlParseOptions",
        "AsdlNode",
        "AsdlNodeRecord",
        "AsdlSeqView",
        "AsdlValue",
        "AsdlExpectedField",
        "AsdlExpectedCtor",
        "AsdlExpectedType",
        "asdl_tree_free(",
        "asdl_tree_root(",
        "asdl_bundle_lookup(",
        "asdl_validate_schema(",
        "asdl_validate_expected_types(",
        "asdl_resolve_type_names(",
        "asdl_schema_resolve_name(",
        "asdl_schema_module_name(",
        "asdl_schema_type_by_name(",
        "asdl_schema_ctor_by_name(",
        "asdl_simple_sum_name(",
        "asdl_type_is_stable(",
        "asdl_field_is_attr(",
        "asdl_node_record(",
        "asdl_node_type_name(",
        "asdl_node_ctor_name(",
        "asdl_read_field(",
        "asdl_node_field_at(",
        "asdl_node_field_by_name(",
        "asdl_seq_get(",
        "asdl_port_node(",
        "asdl_opt_port_node(",
        "asdl_port_node_by_index(",
        "asdl_opt_port_node_by_index(",
    ] {
        assert!(header.contains(symbol), "asdl.h does not contain `{symbol}`");
    }
    assert!(
        !header
            .lines()
            .any(|line| line.trim_start().starts_with("#if ")),
        "asdl.h must not contain `#if ` directives so CFFI preprocessors can parse it"
    );
}
