//! Dicionário SX e menu em CSV sobre as fixtures sintéticas (D-008).

use rastro_index::query;
use std::path::{Path, PathBuf};

fn copy(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dst.join(p.file_name().unwrap())).unwrap();
        }
    }
}

/// Fontes em `<tmp>/<name>/src`, CSVs em `<tmp>/<name>/dict`.
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&base);
    let (src, dict) = (base.join("src"), base.join("dict"));
    copy(&root.join("advpl"), &src);
    copy(&root.join("dict"), &dict);
    (src, dict)
}

#[test]
fn index_conta_linhas_por_csv_e_reusa_o_dir() {
    let (src, dict) = setup("d_index");
    let r = rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let n = |f: &str| r.dict.iter().find(|(x, _)| x == f).map(|(_, n)| *n);
    assert_eq!(n("sx3.csv"), Some(3), "{:?}", r.dict);
    assert_eq!(n("menu.csv"), Some(1));
    assert_eq!(r.dict.len(), 7);
    // Sem `--dict`: mesmo diretório, nada muda.
    let r = rastro_index::index(&src).unwrap();
    assert_eq!((r.new, r.changed, r.removed, r.writes), (0, 0, 0, 0));
    assert_eq!(r.dict.len(), 7);
}

#[test]
fn brief_de_tabela_campo_e_parametro() {
    let (src, dict) = setup("d_brief");
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let c = query::open(&src).unwrap();
    let b = query::brief(&c, "ZZ1").unwrap();
    for t in [
        "tabela (SX2)",
        "Cadastro sintético ZZ1",
        "campos (SX3): 3",
        "`ZZ1#1`: ZZ1_FILIAL+ZZ1_COD",
    ] {
        assert!(b.contains(t), "{t}\n{b}");
    }
    assert!(b.contains("U_RFXDIC03"), "uso nos fontes\n{b}");
    let b = query::brief(&c, "zz1_cod").unwrap();
    for t in [
        "X3_TIPO: C",
        "X3_TAMANHO: 6",
        "X3_VALID: U_RFXDIC01(M->ZZ1_COD)",
        "`ZZ1_COD#001`",
    ] {
        assert!(b.contains(t), "{t}\n{b}");
    }
    let b = query::brief(&c, "MV_ZZTESTE").unwrap();
    for t in [
        "parâmetro (SX6)",
        "X6_TIPO: N",
        "Dias de teste do Rastro",
        "X6_CONTEUD: 5",
    ] {
        assert!(b.contains(t), "{t}\n{b}");
    }
}

#[test]
fn expressao_e_menu_viram_arestas() {
    let (src, dict) = setup("d_arestas");
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let c = query::open(&src).unwrap();
    let b = query::brief(&c, "U_RFXDIC01").unwrap();
    assert!(b.contains("`ZZ1_COD:X3_VALID` (dict:sx3.csv:3)"), "{b}");
    let b = query::brief(&c, "U_RFXDIC02").unwrap();
    assert!(b.contains("`ZZ1_COD#001:X7_REGRA` (dict:sx7.csv:2)"), "{b}");
    assert!(b.contains("`ZZ1_DESC:X3_RELACAO`"), "{b}");
    let b = query::brief(&c, "U_RFXDIC03").unwrap();
    assert!(
        b.contains("## Menu\n\n- `SIGAFAT > Atualizações > Cadastros > Teste ZZ1`"),
        "{b}"
    );
}

#[test]
fn csv_alterado_deixa_indice_velho() {
    let (src, dict) = setup("d_fresh");
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    assert!(query::fresh(&src).unwrap().is_fresh());
    let p = dict.join("sx6.csv");
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, t.replace(";5", ";7")).unwrap();
    assert_eq!(query::fresh(&src).unwrap().changed, ["dict:sx6.csv"]);
    rastro_index::index(&src).unwrap();
    assert!(query::fresh(&src).unwrap().is_fresh());
}

#[test]
fn coluna_ausente_e_erro_com_arquivo_e_coluna() {
    let (src, dict) = setup("d_erro");
    // Apaga antes de gravar: em FS sem distinção de caixa (macOS, Windows) é o mesmo arquivo.
    std::fs::remove_file(dict.join("sx2.csv")).unwrap();
    std::fs::write(dict.join("SX2.CSV"), "X2_CHAVE;X2_MODO\nZZ1;C\n").unwrap();
    let e = rastro_index::index_dict(&src, Some(&dict)).unwrap_err();
    assert!(e.is::<rastro_index::dict::DictError>());
    assert_eq!(
        e.to_string(),
        "sx2.csv: coluna obrigatória ausente: X2_NOME"
    );
}

#[test]
fn csv_em_cp1252() {
    let (src, dict) = setup("d_cp1252");
    // "Descrição" em cp1252: ç = 0xE7, ã = 0xE3.
    let mut raw = b"X2_CHAVE;X2_NOME\nZZ9;Descri".to_vec();
    raw.extend([0xE7, 0xE3]);
    raw.extend(b"o ZZ9\n");
    std::fs::write(dict.join("sx2.csv"), raw).unwrap();
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let c = query::open(&src).unwrap();
    assert!(
        query::brief(&c, "ZZ9")
            .unwrap()
            .contains("X2_NOME: Descrição ZZ9")
    );
}

#[test]
fn chamador_do_dicionario_vem_antes_dos_fontes() {
    let (src, dict) = setup("d_ordem");
    // `A.prw` ordena antes de `dict:` por caminho; o dicionário deve vir primeiro.
    std::fs::write(
        src.join("A.prw"),
        "User Function ZZCHAMA()\nU_RFXDIC01('1')\nReturn\n",
    )
    .unwrap();
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let c = query::open(&src).unwrap();
    let b = query::brief(&c, "U_RFXDIC01").unwrap();
    let (d, f) = (b.find("dict:sx3.csv"), b.find("A.prw"));
    assert!(d.is_some() && f.is_some() && d < f, "{b}");
}

#[test]
fn parametro_por_filial_vira_brief_unico() {
    let (src, dict) = setup("d_filial");
    std::fs::write(
        dict.join("sx6.csv"),
        "X6_FIL;X6_VAR;X6_TIPO;X6_DESCRIC;X6_CONTEUD\n\
         01;MV_ZZFIL;C;Teste por filial;SP\n02;MV_ZZFIL;C;Teste por filial;SP\n\
         03;MV_ZZFIL;C;Teste por filial;RJ\n",
    )
    .unwrap();
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let c = query::open(&src).unwrap();
    let b = query::brief(&c, "MV_ZZFIL").unwrap();
    for t in [
        "# MV_ZZFIL\n",
        "linhas: 3",
        "X6_DESCRIC: Teste por filial",
        "`SP` em 2: 01, 02",
        "`RJ` em 1: 03",
    ] {
        assert!(b.contains(t), "{t}\n{b}");
    }
    assert!(!b.contains("candidatas"), "{b}");
    assert!(
        query::brief(&c, "MV_ZZFIL@03")
            .unwrap()
            .contains("X6_CONTEUD: RJ")
    );
}

#[test]
fn menu_sem_prefixo_u_liga_a_user_function() {
    let (src, dict) = setup("d_menu_u");
    std::fs::write(
        dict.join("menu.csv"),
        "MODULO;CAMINHO;FUNCAO\nSIGAFAT;Cadastros > Teste;rfxdic03\nSIGAFAT;Padrao;MATA010\n",
    )
    .unwrap();
    rastro_index::index_dict(&src, Some(&dict)).unwrap();
    let c = query::open(&src).unwrap();
    let b = query::brief(&c, "U_RFXDIC03").unwrap();
    assert!(
        b.contains("## Menu\n\n- `SIGAFAT > Cadastros > Teste`"),
        "{b}"
    );
    // Sem User Function com o nome: fica como está.
    let n: i64 = c
        .query_row(
            "SELECT count(*) FROM edges WHERE kind = 'menu' AND dst = 'MATA010'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
}
