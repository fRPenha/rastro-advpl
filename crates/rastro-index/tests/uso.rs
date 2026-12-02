//! Log de uso real em JSON Lines sobre as fixtures sintéticas (D-009).

use rastro_index::query;
use std::path::{Path, PathBuf};

/// Fontes em `<tmp>/<name>/src`, log em `<tmp>/<name>/uso.jsonl`.
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&base);
    let src = base.join("src");
    std::fs::create_dir_all(&src).unwrap();
    for e in std::fs::read_dir(root.join("advpl")).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, src.join(p.file_name().unwrap())).unwrap();
        }
    }
    let uso = base.join("uso.jsonl");
    std::fs::copy(root.join("uso/uso.jsonl"), &uso).unwrap();
    (src, uso)
}

fn rotinas(src: &Path) -> Vec<(String, Option<String>)> {
    let c = query::open(src).unwrap();
    let mut st = c
        .prepare("SELECT rotina, data FROM usage ORDER BY rowid")
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn grava_execucoes_e_avisa_linha_invalida() {
    let (src, uso) = setup("u_grava");
    let r = rastro_index::index_full(&src, None, Some(&uso)).unwrap();
    assert_eq!(r.uso, Some(2));
    assert_eq!(r.uso_avisos, ["uso.jsonl:2: linha inválida"]);
    // Sem U_ no log, mas existe User Function: ganha o prefixo.
    assert_eq!(
        rotinas(&src),
        [
            ("U_RFXSTA01".into(), Some("2026-08-01".into())),
            ("U_RFXSTA01".into(), Some("2026-11-30".into())),
        ]
    );
}

#[test]
fn reusa_o_log_e_confere_no_fresh() {
    let (src, uso) = setup("u_fresh");
    rastro_index::index_full(&src, None, Some(&uso)).unwrap();
    let r = rastro_index::index(&src).unwrap();
    assert_eq!((r.new, r.changed, r.removed), (0, 0, 0));
    assert_eq!(r.uso, Some(2));
    assert!(query::fresh(&src).unwrap().is_fresh());
    std::fs::write(&uso, "{\"rotina\": \"U_RFXMOR01\"}\n").unwrap();
    assert_eq!(query::fresh(&src).unwrap().changed, ["uso:uso.jsonl"]);
    let r = rastro_index::index(&src).unwrap();
    assert_eq!((r.changed, r.uso), (1, Some(1)));
    assert_eq!(rotinas(&src), [("U_RFXMOR01".into(), None)]);
    // Log apagado: sai do índice sem erro.
    std::fs::remove_file(&uso).unwrap();
    assert_eq!(query::fresh(&src).unwrap().removed, ["uso:uso.jsonl"]);
    let r = rastro_index::index(&src).unwrap();
    assert_eq!((r.removed, r.uso), (1, None));
    assert!(rotinas(&src).is_empty());
}
