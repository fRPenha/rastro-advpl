//! Candidatos a código morto sobre as fixtures sintéticas (D-009).

use rastro_index::dead::{self, Nivel};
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

fn run(src: &Path) -> dead::Dead {
    dead::dead(&query::open(src).unwrap(), src).unwrap()
}

fn nivel(d: &dead::Dead, chave: &str) -> Option<Nivel> {
    d.list.iter().find(|c| c.chave == chave).map(|c| c.nivel)
}

#[test]
fn sem_uso_static_alto_e_user_medio() {
    let (src, _) = setup("dc_base");
    rastro_index::index(&src).unwrap();
    let d = run(&src);
    assert_eq!(
        nivel(&d, "FNUNCACHAMADA@static_function.prw"),
        Some(Nivel::Alto)
    );
    assert_eq!(nivel(&d, "U_RFXMOR01"), Some(Nivel::Medio));
    // Chamados: fora da lista.
    for k in ["FSOMA@static_function.prw", "U_RFXUSR02", "U_RFXPEX01"] {
        assert_eq!(nivel(&d, k), None, "{k}");
    }
    let t = dead::text(&d, Nivel::Baixo);
    assert!(
        t.contains("- `U_RFXMOR01` (morto.prw:5): sem chamador em fontes; dicionário e menu não indexados; sem log de uso"),
        "{t}"
    );
    assert!(
        t.contains("\n## Alto\n") && t.contains("\n## Médio\n"),
        "{t}"
    );
    // Filtro por nível mínimo.
    assert!(!dead::text(&d, Nivel::Alto).contains("U_RFXMOR01"));
    let j = dead::json(&d, Nivel::Alto);
    assert!(j.lines().all(|l| l.contains(r#""nivel":"alto""#)), "{j}");
}

#[test]
fn chamada_dinamica_rebaixa_o_fonte() {
    let (src, _) = setup("dc_dyn");
    rastro_index::index(&src).unwrap();
    let d = run(&src);
    assert_eq!(nivel(&d, "FMACROSEMUSO@macro.prw"), Some(Nivel::Medio));
    assert_eq!(nivel(&d, "U_RFXMAC01"), Some(Nivel::Baixo));
    let c = d.list.iter().find(|c| c.chave == "U_RFXMAC01").unwrap();
    assert!(c.motivo.contains("chamada dinâmica"), "{}", c.motivo);
    assert!(d.dinamicos >= 1);
}

#[test]
fn uso_real_tira_da_lista_e_sobe_o_resto() {
    let (src, uso) = setup("dc_uso");
    rastro_index::index_full(&src, None, Some(&uso)).unwrap();
    let d = run(&src);
    assert_eq!(nivel(&d, "U_RFXSTA01"), None);
    assert_eq!(d.com_uso, 1);
    assert_eq!(nivel(&d, "U_RFXMOR01"), Some(Nivel::Alto));
    let c = d.list.iter().find(|c| c.chave == "U_RFXMOR01").unwrap();
    assert!(
        c.motivo.contains("sem execução em 121 dias de log"),
        "{}",
        c.motivo
    );
    assert!(dead::text(&d, Nivel::Baixo).contains("Com uso real: 1\n"));
}

#[test]
fn log_curto_nao_sobe_a_alto() {
    let (src, uso) = setup("dc_curto");
    std::fs::write(
        &uso,
        "{\"rotina\": \"RFXSTA01\", \"data\": \"2026-11-01\"}\n",
    )
    .unwrap();
    rastro_index::index_full(&src, None, Some(&uso)).unwrap();
    let d = run(&src);
    let c = d.list.iter().find(|c| c.chave == "U_RFXMOR01").unwrap();
    assert_eq!(c.nivel, Nivel::Medio);
    assert!(c.motivo.contains("log cobre 0 dias (< 90)"), "{}", c.motivo);
}

#[test]
fn padrao_de_entrada_exclui() {
    let (src, _) = setup("dc_entrada");
    std::fs::create_dir_all(src.join(".rastro/rules")).unwrap();
    std::fs::write(
        src.join(".rastro/rules/pe.toml"),
        "[[entrada]]\npadrao = \"rfxpe*\"\n",
    )
    .unwrap();
    rastro_index::index(&src).unwrap();
    let d = run(&src);
    assert_eq!(nivel(&d, "U_RFXPE01"), None);
    assert_eq!(d.entradas, 1);
    assert!(dead::text(&d, Nivel::Baixo).contains("Excluídos por padrão de entrada: 1\n"));
}
