//! `rastro brief`, `rastro search` e `rastro verify --fresh` sobre cópias das fixtures (D-005).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn copia(name: &str, indexar: bool) -> PathBuf {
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
    if indexar {
        assert!(rastro(&["index", dir.to_str().unwrap()]).status.success());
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
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

#[test]
fn brief_exit_codes() {
    let dir = copia("cli_brief", true);
    let d = dir.to_str().unwrap();
    let o = rastro(&["brief", "U_RFXPEX01", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert_eq!(out(&o).matches("`U_RFXPE01` (pe_execblock.prw:").count(), 2);

    let o = rastro(&["brief", "FSOMA", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert!(out(&o).contains("2 candidatas"), "{}", out(&o));

    let o = rastro(&["brief", "FSOMA@static_function.prw", "--dir", d]);
    assert!(
        out(&o).starts_with("# FSOMA@static_function.prw\n"),
        "{}",
        out(&o)
    );

    // D-012: nome chamado nas fixtures, mas não definido nelas.
    let o = rastro(&["brief", "mata410", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert!(
        out(&o).starts_with("# MATA410: externo (não definido nos fontes indexados)\n"),
        "{}",
        out(&o)
    );
    assert!(out(&o).contains("## Chamado por"), "{}", out(&o));
    assert_eq!(out(&o).matches("(execauto.prw:").count(), 1, "{}", out(&o));
    let o = rastro(&["brief", "SA1", "--dir", d]);
    assert!(out(&o).contains("## Usado por (table)"), "{}", out(&o));

    let o = rastro(&["brief", "NAOEXISTE", "--dir", d]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(out(&o).contains("não encontrado"), "{}", out(&o));

    assert_eq!(rastro(&["brief", "--dir", d]).status.code(), Some(2));
    assert_eq!(rastro(&["brief", "X", "--zzz", d]).status.code(), Some(2));
}

#[test]
fn search_acha_literal_e_aceita_aspas_e_parenteses() {
    let dir = copia("cli_search", true);
    let d = dir.to_str().unwrap();
    let o = rastro(&["search", "MV_RFXDIAS", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert!(out(&o).contains("tabela_parametro.prw:"), "{}", out(&o));
    assert!(out(&o).contains("  string  MV_RFXDIAS"), "{}", out(&o));

    // D-012: prefixo de chamada externa, sem diferença de caixa; `--limit` vale para o total.
    let o = rastro(&["search", "mata4", "--dir", d]);
    assert!(
        out(&o).contains("execauto.prw:9  call  MATA410"),
        "{}",
        out(&o)
    );
    let o = rastro(&["search", "DBS", "--dir", d, "--limit", "2"]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let linhas: Vec<_> = out(&o).lines().map(str::to_string).collect();
    assert_eq!(linhas.len(), 2, "{}", out(&o));
    assert!(
        linhas.iter().all(|l| l.to_lowercase().contains("dbs")),
        "{}",
        out(&o)
    );

    // D-013 AC-002: trecho de código com dona, sem diferença de caixa; mínimo de 3 caracteres.
    for q in ["nA + nB", "na + nb"] {
        let o = rastro(&["search", q, "--dir", d]);
        assert!(
            out(&o).contains(
                "static_function.prw:9  code  Return nA + nB  (em FSOMA@static_function.prw)"
            ),
            "{}",
            out(&o)
        );
    }
    let o = rastro(&["search", "nA", "--dir", d]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(out(&o).trim(), "digite 3 ou mais caracteres");

    let o = rastro(&["search", "\"x\" (y)", "--dir", d, "--limit", "5"]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert_eq!(
        rastro(&["search", "x", "--dir", d, "--limit", "a"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn verify_fresh_exit_codes() {
    let dir = copia("cli_verify", true);
    let d = dir.to_str().unwrap();
    let o = rastro(&["verify", "--fresh", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));

    std::fs::write(
        dir.join("user_function.prw"),
        "// rastro-fixture: synthetic\n",
    )
    .unwrap();
    std::fs::write(dir.join("nova.prw"), "// rastro-fixture: synthetic\n").unwrap();
    std::fs::remove_file(dir.join("execauto.prw")).unwrap();
    let o = rastro(&["verify", "--fresh", "--dir", d]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    for s in [
        "alterado: user_function.prw",
        "novo: nova.prw",
        "removido: execauto.prw",
    ] {
        assert!(out(&o).contains(s), "{s}\n{}", out(&o));
    }

    let sem = copia("cli_verify_sem_indice", false);
    let o = rastro(&["verify", "--fresh", "--dir", sem.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2), "{}", out(&o));
    assert!(out(&o).contains("rode `rastro index"), "{}", out(&o));
    assert!(!sem.join(".rastro").exists());
    assert_eq!(rastro(&["verify", "--dir", d]).status.code(), Some(2));
}

#[test]
fn dicionario_index_verify_e_coluna_ausente() {
    let dir = copia("cli_dict", false);
    let d = dir.to_str().unwrap();
    let dict = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cli_dict_csv");
    let _ = std::fs::remove_dir_all(&dict);
    std::fs::create_dir_all(&dict).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/dict");
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, dict.join(p.file_name().unwrap())).unwrap();
    }
    let k = dict.to_str().unwrap();
    let o = rastro(&["index", d, "--dict", k]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert!(out(&o).contains("sx3.csv 3"), "{}", out(&o));

    let o = rastro(&["brief", "ZZ1_COD", "--dir", d]);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert!(out(&o).contains("X3_VALID: U_RFXDIC01"), "{}", out(&o));

    // D-013 AC-004: trecho do título de campo e do caminho de menu acham o dono no dicionário.
    let o = rastro(&["search", "registro, ch", "--dir", d]);
    assert!(out(&o).contains("(em ZZ1_COD)"), "{}", out(&o));
    let o = rastro(&["search", "Cadastros > Teste", "--dir", d]);
    assert!(out(&o).contains("dict:menu.csv:2"), "{}", out(&o));

    std::fs::write(dict.join("sx6.csv"), "X6_VAR;X6_TIPO\nMV_ZZTESTE;C\n").unwrap();
    let o = rastro(&["verify", "--fresh", "--dir", d]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(out(&o).contains("alterado: dict:sx6.csv"), "{}", out(&o));
    assert_eq!(rastro(&["index", d]).status.code(), Some(0));
    assert_eq!(
        rastro(&["verify", "--fresh", "--dir", d]).status.code(),
        Some(0)
    );

    std::fs::write(dict.join("sx6.csv"), "X6_TIPO\nC\n").unwrap();
    let o = rastro(&["index", d]);
    assert_eq!(o.status.code(), Some(2), "{}", out(&o));
    assert!(
        out(&o).contains("sx6.csv: coluna obrigatória ausente: X6_VAR"),
        "{}",
        out(&o)
    );
}

#[test]
fn referencias_textuais_de_menu_e_incrementais() {
    let dir = copia("cli_refs_menu", false);
    let d = dir.to_str().unwrap();
    let fonte = dir.join("menu.prw");
    let original = include_str!("../../../fixtures/referencia-textual/menu.prw");
    std::fs::write(
        &fonte,
        format!(
            r#"{original}
User Function MenuTest()
Local aRotina := {{{{"Ver", "DEMOVISU", 0, 2}}, {{"Ver", "DEMOCANCX", 0, 2}}}}
aAdd(aRotina, {{"Ver", "U_DEMOALVO", 0, 2}})
aAdd(aRotina, {{"Ver", "DEMONAT", 0, 2}})
Local cInocente := "DEMOCANC"
aAdd(aRotina, Envolve({{"Ver", "DEMOCANC", 0, 2}}))
// aAdd(aRotina, {{"Ver", "DEMOCANC", 0, 2}})
Local cExemplo := 'ExecBlock("DEMOCANC")'
aAdd(aRotina, {{"Ver", 'ExecBlock(cNome)', 0, 2}})
aAdd(aRotina, {{"Ver", 'ExecBlock("DEMOCANC" + cNome)', 0, 2}})
Return
Function DemoNat()
Return
"#
        ),
    )
    .unwrap();
    assert!(rastro(&["index", d]).status.success());
    let brief = |s| {
        let o = rastro(&["brief", s, "--dir", d]);
        assert!(o.status.success(), "{}", out(&o));
        out(&o)
    };
    let canc = brief("U_DEMOCANC");
    assert!(
        canc.contains("Referenciado por texto") && canc.contains("`U_DEMOMENU`"),
        "{canc}"
    );
    assert!(
        !canc.contains("Chamado por") && !canc.contains("`U_MENUTEST`"),
        "{canc}"
    );
    let visu = brief("U_DEMOVISU");
    assert!(
        visu.contains("Referenciado por texto") && !visu.contains("baixa certeza"),
        "{visu}"
    );
    let alvo = brief("U_DEMOALVO");
    assert!(
        alvo.contains("Chamado por") && alvo.contains("baixa certeza"),
        "{alvo}"
    );
    assert!(brief("DEMONAT").contains("baixa certeza"));
    for key in ["U_DEMOMORT", "U_DEMOMORT2"] {
        assert!(!brief(key).contains("Referenciado por texto"));
    }
    assert!(brief("U_DEMODINA").contains("3 chamadas dinâmicas"));
    std::fs::write(dir.join("dup.prw"), "User Function DemoCanc()\nReturn\n").unwrap();
    assert!(rastro(&["index", d]).status.success());
    assert!(!brief("U_DEMOCANC").contains("Referenciado por texto"));
    std::fs::remove_file(dir.join("dup.prw")).unwrap();
    assert!(rastro(&["index", d]).status.success());
    assert!(brief("U_DEMOCANC").contains("Referenciado por texto"));
    std::fs::write(
        &fonte,
        original.replace("ExecBlock(\"DEMOCANC\")", "ExecBlock(\"DEMOCANCX\")"),
    )
    .unwrap();
    assert!(rastro(&["index", d]).status.success());
    assert!(!brief("U_DEMOCANC").contains("Referenciado por texto"));
}
