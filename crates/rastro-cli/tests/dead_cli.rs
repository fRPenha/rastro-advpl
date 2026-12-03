//! `rastro index --uso` e `rastro dead-code` sobre uma cópia das fixtures (D-009).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn setup(name: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/advpl");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

fn rastro(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rastro"))
        .args(args)
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn dead_code_markdown_nivel_e_json() {
    let dir = setup("dead_cli");
    let d = dir.to_str().unwrap();
    assert!(rastro(&["index", d]).status.success());
    let o = rastro(&["dead-code", d]);
    assert_eq!(o.status.code(), Some(0));
    let t = out(&o);
    assert!(t.starts_with("# Código morto: "), "{t}");
    assert!(
        t.contains("`FNUNCACHAMADA@static_function.prw` (static_function.prw:11)"),
        "{t}"
    );
    assert!(t.contains("`U_RFXMOR01` (morto.prw:5)"), "{t}");
    let t = out(&rastro(&["dead-code", d, "--nivel", "alto"]));
    assert!(!t.contains("## Médio") && !t.contains("## Baixo"), "{t}");
    let j = out(&rastro(&["dead-code", d, "--json"]));
    assert!(!j.is_empty());
    let (itens, resumo) = j.trim_end().rsplit_once('\n').unwrap();
    let r: serde_json::Value = serde_json::from_str(resumo).unwrap();
    assert_eq!(r["total"], r["mostrados"], "{resumo}");
    for l in itens.lines() {
        let v: serde_json::Value = serde_json::from_str(l).unwrap();
        for k in ["nivel", "chave", "arquivo", "linha", "motivo"] {
            assert!(v.get(k).is_some(), "{k}: {l}");
        }
    }
    assert_eq!(
        rastro(&["dead-code", d, "--nivel", "x"]).status.code(),
        Some(2)
    );
    let vazio = setup("dead_cli_vazio");
    let o = rastro(&["dead-code", vazio.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn index_com_uso_avisa_e_tira_rotina_da_lista() {
    let dir = setup("dead_cli_uso");
    let d = dir.to_str().unwrap();
    let uso = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/uso/uso.jsonl");
    let o = rastro(&["index", d, "--uso", uso.to_str().unwrap()]);
    assert!(o.status.success());
    assert!(out(&o).contains("uso: 2 execuções"), "{}", out(&o));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("aviso: uso.jsonl:2: linha inválida"), "{err}");
    let t = out(&rastro(&["dead-code", d]));
    assert!(!t.contains("U_RFXSTA01"), "{t}");
    assert!(t.contains("Com uso real: 1\n"), "{t}");
}
