//! Integration tests for C++ runtime header emission and the `dbt-asdl` CLI.

#[test]
fn cpp_runtime_header_emission_via_api_and_cli() {
    let base_dir = std::env::temp_dir().join(format!("dbt_asdl_cpp_emit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base_dir);

    let api_include = base_dir.join("api_include");
    let written = dbt_asdl::codegen::cpp::write_runtime_header(&api_include)
        .expect("write_runtime_header succeeds");
    assert_eq!(written, api_include.join("dbt_asdl/flat_runtime.hpp"));
    assert_eq!(
        std::fs::read_to_string(&written).unwrap(),
        dbt_asdl::codegen::cpp::FLAT_RUNTIME_HPP
    );
    assert_eq!(
        std::fs::read_to_string(api_include.join("dbt_asdl/asdl.h")).unwrap(),
        dbt_asdl::codegen::c::ASDL_H
    );

    let cli_include = base_dir.join("cli_include");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_dbt-asdl"))
        .arg("--emit-cpp-runtime")
        .arg(&cli_include)
        .status()
        .expect("failed to run dbt-asdl CLI");
    assert!(status.success());
    let cli_header = cli_include.join("dbt_asdl/flat_runtime.hpp");
    assert_eq!(
        std::fs::read_to_string(&cli_header).unwrap(),
        dbt_asdl::codegen::cpp::FLAT_RUNTIME_HPP
    );
    let cli_c_header = cli_include.join("dbt_asdl/asdl.h");
    assert_eq!(std::fs::read_to_string(&cli_c_header).unwrap(), dbt_asdl::codegen::c::ASDL_H);

    let asdl_path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini_sql.asdl");
    let cli_flat_hpp = base_dir.join("cli_flat/gen_flat.hpp");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_dbt-asdl"))
        .arg("--cpp-flat")
        .arg(&asdl_path)
        .arg(&cli_flat_hpp)
        .status()
        .expect("failed to run dbt-asdl --cpp-flat");
    assert!(status.success());
    let api_flat_hpp = base_dir.join("api_flat/gen_flat.hpp");
    dbt_asdl::codegen::cpp::generate_flat(&asdl_path, &api_flat_hpp)
        .expect("cpp::generate_flat succeeds");
    assert_eq!(
        std::fs::read_to_string(&cli_flat_hpp).unwrap(),
        std::fs::read_to_string(&api_flat_hpp).unwrap()
    );

    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn c_runtime_header_emission_via_api_and_cli() {
    let base_dir = std::env::temp_dir().join(format!("dbt_asdl_c_emit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base_dir);

    let api_include = base_dir.join("api_include");
    let written = dbt_asdl::codegen::c::write_runtime_header(&api_include)
        .expect("write_runtime_header succeeds");
    assert_eq!(written, api_include.join("dbt_asdl/asdl.h"));
    assert_eq!(std::fs::read_to_string(&written).unwrap(), dbt_asdl::codegen::c::ASDL_H);

    let cli_include = base_dir.join("cli_include");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_dbt-asdl"))
        .arg("--emit-c-runtime")
        .arg(&cli_include)
        .status()
        .expect("failed to run dbt-asdl --emit-c-runtime");
    assert!(status.success());
    let cli_header = cli_include.join("dbt_asdl/asdl.h");
    assert_eq!(std::fs::read_to_string(&cli_header).unwrap(), dbt_asdl::codegen::c::ASDL_H);

    let _ = std::fs::remove_dir_all(&base_dir);
}
