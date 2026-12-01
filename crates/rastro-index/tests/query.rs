//! `rastro_index::query` sobre as fixtures sintéticas indexadas (D-005).

use rastro_index::query::{self, NotFound};
use std::path::{Path, PathBuf};

fn fixtures(name: &str) -> PathBuf {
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
    rastro_index::index(&dir).unwrap();
    dir
}

#[test]
fn brief_de_todo_simbolo_cabe_em_2_mil_tokens() {
    let dir = fixtures("q_limite");
    let c = query::open(&dir).unwrap();
    let mut st = c.prepare("SELECT key FROM symbols").unwrap();
    let keys: Vec<String> = st
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(keys.len() > 10, "{keys:?}");
    for k in keys {
        let b = query::brief(&c, &k).unwrap();
        assert!(b.len() < query::MAX_BYTES, "{k}: {} bytes", b.len());
        assert!(b.starts_with(&format!("# {k}\n")), "{b}");
    }
}

#[test]
fn brief_lista_chamadores_tabela_campo_e_parametros() {
    let dir = fixtures("q_brief");
    let c = query::open(&dir).unwrap();
    let b = query::brief(&c, "U_RFXPEX01").unwrap();
    assert_eq!(
        b.matches("`U_RFXPE01` (pe_execblock.prw:").count(),
        2,
        "{b}"
    );
    let b = query::brief(&c, "U_RFXTAB01").unwrap();
    for s in [
        "## Tabelas",
        "`SA1`",
        "## Campos",
        "`A1_COD`",
        "`MV_RFXDIAS`",
        "`MV_RFXATIV`",
        "## Includes",
        "- arquivo: tabela_parametro.prw",
    ] {
        assert!(b.contains(s), "{s}\n{b}");
    }
    // Nome sem `U_` e minúsculo acha a mesma User Function.
    assert_eq!(query::brief(&c, "rfxtab01").unwrap(), b);
    let b = query::brief(&c, "U_RFXEXA01").unwrap();
    assert!(b.contains("## ExecAuto\n\n- `MATA410`"), "{b}");
    let b = query::brief(&c, "U_RFXCOLIDE1").unwrap();
    assert!(b.contains("## Avisos"), "{b}");
    assert!(b.contains("U_RFXCOLIDE1, U_RFXCOLIDE2"), "{b}");
}

#[test]
fn brief_de_static_homonima_e_inexistente() {
    let dir = fixtures("q_homonima");
    let c = query::open(&dir).unwrap();
    let b = query::brief(&c, "fSoma").unwrap();
    assert!(b.contains("2 candidatas"), "{b}");
    assert!(b.contains("`FSOMA@static_function.prw` (static, static_function.prw:"));
    assert!(b.contains("`FSOMA@static_homonima.prw` (static, static_homonima.prw:"));
    let b = query::brief(&c, "FSOMA@static_homonima.prw").unwrap();
    assert!(b.starts_with("# FSOMA@static_homonima.prw\n"), "{b}");
    assert!(b.contains("`U_RFXHOM01` (static_homonima.prw:"), "{b}");
    assert!(!b.contains("static_function.prw"), "{b}");
    let err = query::brief(&c, "NAOEXISTE").unwrap_err();
    assert!(err.downcast_ref::<NotFound>().is_some(), "{err}");
}

#[test]
fn search_acha_literal_e_aceita_pontuacao() {
    let dir = fixtures("q_search");
    let c = query::open(&dir).unwrap();
    let hits = query::search(&c, "MV_RFXDIAS", 20).unwrap();
    assert!(
        hits.iter()
            .any(|h| h.file == "tabela_parametro.prw" && h.kind == "string" && h.line > 0),
        "{hits:?}"
    );
    for t in ["\"aspas\" e (parênteses)", "a\"b", "(", "", "NOT AND OR *"] {
        query::search(&c, t, 20).unwrap();
    }
    assert_eq!(query::search(&c, "U_RFXPEX01", 1).unwrap().len(), 1);
}

#[test]
fn fresh_detecta_alterado_novo_removido_e_config() {
    let dir = fixtures("q_fresh");
    assert!(query::fresh(&dir).unwrap().is_fresh());
    std::fs::write(
        dir.join("user_function.prw"),
        "// rastro-fixture: synthetic\n",
    )
    .unwrap();
    std::fs::write(dir.join("nova.prw"), "// rastro-fixture: synthetic\n").unwrap();
    std::fs::remove_file(dir.join("execauto.prw")).unwrap();
    let f = query::fresh(&dir).unwrap();
    assert_eq!(f.changed, ["user_function.prw"]);
    assert_eq!(f.added, ["nova.prw"]);
    assert_eq!(f.removed, ["execauto.prw"]);
    assert!(!f.config_changed);
    rastro_index::index(&dir).unwrap();
    assert!(query::fresh(&dir).unwrap().is_fresh());
    // Regra local nova muda o hash de config.
    std::fs::create_dir_all(dir.join(".rastro/rules")).unwrap();
    std::fs::write(
        dir.join(".rastro/rules/local.toml"),
        "[[rule]]\nid = \"x\"\nmatch = \"call\"\nname = [\"MostraErro\"]\nedge = \"ui\"\ntarget = \"log\"\n",
    )
    .unwrap();
    assert!(query::fresh(&dir).unwrap().config_changed);
}

#[test]
fn open_sem_indice_falha_sem_criar_arquivo() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("q_sem_indice");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(query::open(&dir).is_err());
    assert!(query::fresh(&dir).is_err());
    assert!(!dir.join(".rastro").exists());
}
