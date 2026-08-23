use std::process::Command;

#[test]
fn reports_gis_generation_placeholder() {
    let output = Command::new(env!("CARGO_BIN_EXE_ech_mapgen"))
        .output()
        .expect("ech_mapgen should start during its integration test");

    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        format!(
            "Project Echelon GIS generation is not implemented. ech_core version: {}.\n",
            ech_core::version()
        )
        .into_bytes()
    );
    assert!(output.stderr.is_empty());
}
