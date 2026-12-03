//! `rastro impacto|caminho|hubs` e `dead-code --limit|--resumo` (D-014).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Cadeia sintética: 01 → 02 → 03, 04 → 03 e o ciclo CIC01 ↔ CIC02.
const CADEIA: &str = "// rastro-fixture: synthetic
#include \"protheus.ch\"

User Function RFXCAD01()
    U_RFXCAD02()
Return

User Function RFXCAD02()
    U_RFXCAD03()
Return

User Function RFXCAD03()
Return .T.

User Function RFXCAD04()
    U_RFXCAD03()
Return

User Function RFXCIC01()
    U_RFXCIC02()
Return

User Function RFXCIC02()
    U_RFXCIC01()
Return
";

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn copia(src: &str, dst: &Path) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(src);
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dst.join(p.file_name().unwrap())).unwrap();
        }
    }
}

fn cadeia(name: &str) -> PathBuf {
    let d = dir(name);
    std::fs::write(d.join("cadeia.prw"), CADEIA).unwrap();
    assert!(rastro(&["index", d.to_str().unwrap()]).status.success());
    d
}

fn rastro(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rastro"))
        .args(args)
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

/// Texto da seção `## Nível k` até a próxima seção.
fn nivel(t: &str, k: usize) -> &str {
    let i = t.find(&format!("## Nível {k}")).unwrap_or(t.len());
    let r = &t[i..];
    &r[..r[1..].find("\n## ").map_or(r.len(), |j| j + 1)]
}

#[test]
fn impacto_por_nivel_e_ciclo() {
    let d = cadeia("grafo_impacto");
    let d = d.to_str().unwrap();
    let o = rastro(&["impacto", "U_RFXCAD03", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let t = out(&o);
    assert!(nivel(&t, 1).contains("U_RFXCAD02"), "{t}");
    assert!(nivel(&t, 1).contains("U_RFXCAD04"), "{t}");
    assert!(nivel(&t, 2).contains("U_RFXCAD01"), "{t}");
    let t = out(&rastro(&[
        "impacto",
        "U_RFXCAD03",
        "--dir",
        d,
        "--niveis",
        "1",
    ]));
    assert!(t.contains("U_RFXCAD02") && !t.contains("U_RFXCAD01"), "{t}");
    // Ciclo: termina e não repete o alvo nem o vizinho.
    let t = out(&rastro(&[
        "impacto",
        "U_RFXCIC01",
        "--dir",
        d,
        "--niveis",
        "5",
    ]));
    assert_eq!(t.matches("U_RFXCIC02").count(), 1, "{t}");
    assert!(!t.contains("- `U_RFXCIC01`"), "{t}");
    let o = rastro(&["impacto", "NADAXYZ", "--dir", d]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    let j = out(&rastro(&["impacto", "U_RFXCAD03", "--dir", d, "--json"]));
    let v: Vec<serde_json::Value> = j
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(v.len(), 4, "{j}");
    assert_eq!(v[2]["chave"], "U_RFXCAD01");
    assert_eq!(v[2]["nivel"], 2);
    assert_eq!(v[3]["total"], 3, "{j}");
    assert_eq!(v[3]["mostrados"], 3, "{j}");
    assert!(v[3].get("fontes_dinamicas").is_some(), "{j}");
    assert_eq!(v[3]["limite"], 30, "{j}");
    assert_eq!(v[3]["por_nivel"][1]["mostrados"], 1, "{j}");
    let j = out(&rastro(&[
        "impacto",
        "U_RFXCAD03",
        "--dir",
        d,
        "--json",
        "--limit",
        "1",
    ]));
    let r: serde_json::Value = serde_json::from_str(j.lines().last().unwrap()).unwrap();
    assert_eq!(r["limite"], 1, "{j}");
    assert!(r["por_nivel"][0]["total"].as_u64().unwrap() > 1, "{j}");
    assert_eq!(r["por_nivel"][0]["mostrados"], 1, "{j}");
}

#[test]
fn impacto_no_dicionario_e_tabela() {
    let d = dir("grafo_dict");
    copia("advpl", &d);
    let k = dir("grafo_dict_csv");
    copia("dict", &k);
    let (d, k) = (d.to_str().unwrap(), k.to_str().unwrap());
    assert!(rastro(&["index", d, "--dict", k]).status.success());
    let t = out(&rastro(&["impacto", "U_RFXDIC02", "--dir", d]));
    let n1 = nivel(&t, 1);
    assert!(n1.contains("ZZ1_DESC:X3_RELACAO"), "{t}");
    assert!(n1.contains("ZZ1_COD#001:X7_REGRA"), "{t}");
    let t = out(&rastro(&["impacto", "SA1", "--dir", d]));
    assert!(t.contains("U_RFXTAB01") && t.contains("U_RFXALI01"), "{t}");
    let o = rastro(&["caminho", "U_RFXTAB01", "SA1", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert_eq!(out(&o).matches(" → ").count(), 1, "{}", out(&o));
}

#[test]
fn caminho_e_hubs() {
    let d = cadeia("grafo_caminho");
    let d = d.to_str().unwrap();
    let o = rastro(&["caminho", "U_RFXCAD01", "U_RFXCAD03", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let t = out(&o);
    assert!(
        t.contains("cadeia.prw:5") && t.contains("cadeia.prw:9"),
        "{t}"
    );
    assert_eq!(t.matches(" → ").count(), 2, "{t}");
    let o = rastro(&["caminho", "U_RFXCAD03", "U_RFXCAD01", "--dir", d]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    let t = out(&rastro(&["hubs", "--dir", d]));
    let primeiro = t
        .lines()
        .find(|l| l.starts_with("- ") || l.starts_with("| `"));
    assert!(primeiro.is_some_and(|l| l.contains("U_RFXCAD03")), "{t}");
}

#[test]
fn dead_code_limite_resumo_e_json() {
    let d = dir("grafo_dead");
    copia("advpl", &d);
    let d = d.to_str().unwrap();
    assert!(rastro(&["index", d]).status.success());
    let t = out(&rastro(&["dead-code", d, "--limit", "1"]));
    assert_eq!(t.lines().filter(|l| l.starts_with("- `")).count(), 1, "{t}");
    assert!(t.contains("- … e mais "), "{t}");
    let t = out(&rastro(&["dead-code", d, "--resumo"]));
    assert!(t.contains("- Alto: ") && t.contains("- Baixo: "), "{t}");
    let j = out(&rastro(&["dead-code", d, "--json", "--limit", "1"]));
    assert_eq!(j.lines().count(), 2, "{j}");
    let r: serde_json::Value = serde_json::from_str(j.lines().last().unwrap()).unwrap();
    assert_eq!(r["mostrados"], 1, "{j}");
    assert!(r["total"].as_u64().unwrap() > 1, "{j}");
    assert_eq!(
        rastro(&["dead-code", d, "--limit", "x"]).status.code(),
        Some(2)
    );
}
