//! `rastro --help` e uso inválido listam todos os subcomandos (D-007 FR-003).

use std::process::Command;

const SUBCOMANDOS: [&str; 6] = ["index", "brief", "search", "verify", "mcp", "bench"];

#[test]
fn help_lista_subcomandos_e_uso_invalido_tambem() {
    let rastro = |a: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rastro"))
            .args(a)
            .output()
            .unwrap()
    };
    let help = rastro(&["--help"]);
    assert!(help.status.success());
    let out = String::from_utf8(help.stdout).unwrap();
    let bad = rastro(&["nada"]);
    assert_eq!(bad.status.code(), Some(2));
    let err = String::from_utf8(bad.stderr).unwrap();
    for s in SUBCOMANDOS {
        assert!(out.contains(&format!("rastro {s} ")), "{s}: {out}");
        assert!(err.contains(&format!("rastro {s} ")), "{s}: {err}");
    }
}
