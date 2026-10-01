use std::process::Command;

#[test]
fn no_arguments_show_read_only_contract_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_ech_mapgen"))
        .output()
        .expect("ech_mapgen should start during its integration test");

    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("Project Echelon offline map contracts\n"));
    assert!(text.contains("grid-contract [directory]"));
    assert!(text.contains("validate <directory>"));
    assert!(text.contains("never writes map assets"));
    assert!(output.stderr.is_empty());
}

#[test]
fn incomplete_or_unknown_operations_fail_without_generation() {
    for arguments in [
        vec!["validate"],
        vec!["build"],
        vec!["grid-contract", "missing-map"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ech_mapgen"))
            .args(arguments)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
