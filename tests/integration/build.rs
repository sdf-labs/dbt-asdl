//! Build script that generates AST fixtures and compiles the C++ shim for integration tests.

use std::env;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let tests_dir = manifest.join("..");
    let fixtures_dir = tests_dir.join("fixtures");
    let asdl_path = fixtures_dir.join("mini_sql.asdl");
    println!("cargo:rerun-if-changed={}", asdl_path.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    dbt_asdl::codegen::rust::generate_trees(&asdl_path, out_dir.join("gen.rs"))
        .expect("failed to generate Rust AST from mini_sql.asdl");
    dbt_asdl::codegen::rust::generate_flat(&asdl_path, out_dir.join("gen_flat.rs"))
        .expect("failed to generate flat Rust AST from mini_sql.asdl");

    for stem in ["no_shared", "embedded_seq", "self_ref"] {
        let fixture = fixtures_dir.join(format!("{stem}.asdl"));
        println!("cargo:rerun-if-changed={}", fixture.display());
        dbt_asdl::codegen::rust::generate_trees(&fixture, out_dir.join(format!("{stem}.rs")))
            .unwrap_or_else(|e| panic!("failed to generate Rust AST from {stem}.asdl: {e}"));
    }

    let cpp_path = tests_dir.join("flat_cpp.cpp");
    println!("cargo:rerun-if-changed={}", cpp_path.display());
    println!(
        "cargo:rerun-if-changed={}",
        tests_dir
            .join("../include/dbt_asdl/flat_runtime.hpp")
            .display()
    );

    let include_dir = out_dir.join("cpp_include");
    dbt_asdl::codegen::cpp::write_runtime_header(&include_dir)
        .expect("failed to emit dbt_asdl/flat_runtime.hpp");
    dbt_asdl::codegen::cpp::generate_flat(&asdl_path, include_dir.join("gen_flat.hpp"))
        .expect("failed to generate flat C++ AST from mini_sql.asdl");

    let mut cpp_build = cc::Build::new();
    cpp_build
        .cpp(true)
        .std("c++17")
        .warnings(true)
        .extra_warnings(true)
        .warnings_into_errors(true)
        .include(&include_dir)
        .file(&cpp_path);
    if !cpp_build.get_compiler().is_like_msvc() {
        cpp_build.flag("-Wpedantic");
    }
    cpp_build.compile("flat_cpp_shim");

    let c_path = tests_dir.join("flat_c.c");
    println!("cargo:rerun-if-changed={}", c_path.display());
    println!(
        "cargo:rerun-if-changed={}",
        tests_dir.join("../include/dbt_asdl/asdl.h").display()
    );

    let c_include_dir = out_dir.join("c_include");
    dbt_asdl::codegen::c::write_runtime_header(&c_include_dir)
        .expect("failed to emit dbt_asdl/asdl.h");

    let mut c_build = cc::Build::new();
    c_build
        .std("c11")
        .warnings(true)
        .extra_warnings(true)
        .warnings_into_errors(true)
        .include(&c_include_dir)
        .file(&c_path);
    if !c_build.get_compiler().is_like_msvc() {
        c_build.flag("-Wpedantic");
    }
    c_build.compile("flat_c_shim");
}
