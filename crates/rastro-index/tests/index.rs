//! Testes de consulta sobre as fixtures sintéticas indexadas.

use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Copia `fixtures/advpl` para um diretório próprio do teste e indexa.
fn fixtures(name: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/advpl");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if !p.is_file() {
            continue;
        }
        std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
    }
    dir
}

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join(".rastro/index.db")).unwrap()
}

fn col(c: &Connection, sql: &str) -> Vec<String> {
    let mut st = c.prepare(sql).unwrap();
    st.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[test]
fn static_homonima_vira_dois_simbolos() {
    let dir = fixtures("static_homonima");
    rastro_index::index(&dir).unwrap();
    let c = db(&dir);
    assert_eq!(
        col(
            &c,
            "SELECT key FROM symbols WHERE name = 'FSOMA' ORDER BY key"
        ),
        ["FSOMA@static_function.prw", "FSOMA@static_homonima.prw"]
    );
    // Cada chamada resolve para a Static do próprio arquivo.
    assert_eq!(
        col(
            &c,
            "SELECT dst || ' ' || f.path FROM edges e JOIN files f ON f.id = e.file
             WHERE dst LIKE 'FSOMA%' ORDER BY f.path"
        ),
        [
            "FSOMA@static_function.prw static_function.prw",
            "FSOMA@static_homonima.prw static_homonima.prw"
        ]
    );
}

#[test]
fn colisao_nos_10_primeiros_caracteres_avisa() {
    let dir = fixtures("colisao");
    let rep = rastro_index::index(&dir).unwrap();
    assert_eq!(rep.warnings, ["U_RFXCOLID: U_RFXCOLIDE1, U_RFXCOLIDE2"]);
    let c = db(&dir);
    assert_eq!(
        col(&c, "SELECT keys FROM warnings"),
        ["U_RFXCOLIDE1,U_RFXCOLIDE2"]
    );
    // Aviso não descarta símbolo (BR-003).
    assert_eq!(
        col(
            &c,
            "SELECT key FROM symbols WHERE key LIKE 'U_RFXCOLID%' ORDER BY key"
        ),
        ["U_RFXCOLIDE1", "U_RFXCOLIDE2"]
    );
}

#[test]
fn fts_acha_simbolo_e_literal() {
    let dir = fixtures("fts");
    rastro_index::index(&dir).unwrap();
    let c = db(&dir);
    assert_eq!(
        col(
            &c,
            "SELECT f.path FROM fts JOIN files f ON f.id = fts.file
             WHERE fts MATCH 'U_RFXSTA01' AND kind = 'symbol'"
        ),
        ["static_function.prw"]
    );
    assert!(
        !col(
            &c,
            "SELECT f.path FROM fts JOIN files f ON f.id = fts.file WHERE fts MATCH '\"MV_RFXDIAS\"' AND kind = 'string'"
        )
        .is_empty()
    );
}

#[test]
fn incremental_por_hash() {
    let dir = fixtures("incremental");
    let total = std::fs::read_dir(&dir).unwrap().count();
    let r1 = rastro_index::index(&dir).unwrap();
    assert_eq!((r1.new, r1.unchanged), (total, 0));

    // Sem mudança: nada regravado.
    let r2 = rastro_index::index(&dir).unwrap();
    assert_eq!(
        (r2.new, r2.changed, r2.removed, r2.unchanged),
        (0, 0, 0, total)
    );
    assert_eq!(r2.writes, 0);
    assert_eq!((r2.symbols, r2.edges), (r1.symbols, r1.edges));

    // Alterar 1 fonte reindexa só ele.
    let f = dir.join("user_function.prw");
    let mut src = std::fs::read_to_string(&f).unwrap();
    src.push_str("\nUser Function RFXNOVA1()\nReturn\n");
    std::fs::write(&f, src).unwrap();
    let r3 = rastro_index::index(&dir).unwrap();
    assert_eq!(
        (r3.new, r3.changed, r3.removed, r3.unchanged),
        (0, 1, 0, total - 1)
    );
    let c = db(&dir);
    assert_eq!(
        col(&c, "SELECT file FROM symbols WHERE key = 'U_RFXNOVA1'"),
        ["user_function.prw"]
    );

    // Remover apaga símbolos, arestas, FTS e o registro do arquivo.
    let fid: i64 = c
        .query_row(
            "SELECT id FROM files WHERE path = 'static_homonima.prw'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    std::fs::remove_file(dir.join("static_homonima.prw")).unwrap();
    let r4 = rastro_index::index(&dir).unwrap();
    assert_eq!((r4.removed, r4.unchanged), (1, total - 1));
    for t in [
        "files WHERE path = 'static_homonima.prw'".to_string(),
        "symbols WHERE file = 'static_homonima.prw'".into(),
        format!("edges WHERE file = {fid}"),
        format!("fts WHERE file = {fid}"),
    ] {
        let n: i64 = c
            .query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{t}");
    }
}

/// Quem gera aresta `kind` para `dst`: `chave do símbolo de origem @ arquivo`.
fn quem(c: &Connection, kind: &str, dst: &str) -> Vec<String> {
    col(
        c,
        &format!(
            "SELECT DISTINCT coalesce(s.key, '-') || ' ' || f.path FROM edges e
             JOIN files f ON f.id = e.file LEFT JOIN symbols s ON s.id = e.src
             WHERE e.kind = '{kind}' AND e.dst = '{dst}' ORDER BY 1"
        ),
    )
}

#[test]
fn consultas_de_referencia() {
    let dir = fixtures("consultas");
    rastro_index::index(&dir).unwrap();
    let c = db(&dir);
    // U_X e ExistBlock/ExecBlock("X").
    assert_eq!(
        quem(&c, "call", "U_RFXPEX01"),
        ["U_RFXPE01 pe_execblock.prw"]
    );
    let n: i64 = c
        .query_row(
            "SELECT count(*) FROM edges WHERE kind = 'call' AND dst = 'U_RFXPEX01'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2, "ExistBlock + ExecBlock");
    // Tabela por RetSqlName e por alias->campo; campo.
    assert_eq!(
        quem(&c, "table", "SA1"),
        [
            "U_RFXALI01 alias_campo.prw",
            "U_RFXTAB01 tabela_parametro.prw"
        ]
    );
    assert_eq!(
        quem(&c, "field", "A1_COD"),
        ["U_RFXTAB01 tabela_parametro.prw"]
    );
    // Parâmetro MV_ por SuperGetMV e por GetMV.
    assert_eq!(
        quem(&c, "param", "MV_RFXDIAS"),
        ["U_RFXTAB01 tabela_parametro.prw"]
    );
    assert_eq!(
        quem(&c, "param", "MV_RFXATIV"),
        ["U_RFXTAB01 tabela_parametro.prw"]
    );
    // ExecAuto da rotina dentro do codeblock.
    assert_eq!(quem(&c, "execauto", "MATA410"), ["U_RFXEXA01 execauto.prw"]);
    // include.
    assert!(quem(&c, "include", "PROTHEUS.CH").len() > 1);
}

#[test]
fn regra_local_gera_aresta() {
    let dir = fixtures("regra_local");
    std::fs::create_dir_all(dir.join(".rastro/rules")).unwrap();
    std::fs::write(
        dir.join(".rastro/rules/local.toml"),
        "[[rule]]\nid = \"mostraerro\"\nmatch = \"call\"\nname = [\"MostraErro\"]\nedge = \"ui\"\ntarget = \"log de erro\"\n",
    )
    .unwrap();
    rastro_index::index(&dir).unwrap();
    let c = db(&dir);
    assert_eq!(quem(&c, "ui", "LOG DE ERRO"), ["U_RFXEXA01 execauto.prw"]);

    // Regra local inválida é erro, com o nome do arquivo.
    std::fs::write(dir.join(".rastro/rules/ruim.toml"), "[[rule]]\nid = 1\n").unwrap();
    let err = rastro_index::index(&dir).unwrap_err().to_string();
    assert!(err.contains("ruim.toml"), "{err}");
}

/// Banco no schema da 0.1.0 (caminho em `edges.file` e `fts.file`): consulta pede reindex,
/// `verify` acusa config mudada e o `index` recria as tabelas (D-012 T4).
#[test]
fn schema_anterior_forca_reindex_completo() {
    let dir = fixtures("schema_anterior");
    std::fs::create_dir_all(dir.join(".rastro")).unwrap();
    db(&dir)
        .execute_batch(
            "CREATE TABLE meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             INSERT INTO meta VALUES ('config', 'antigo');
             CREATE TABLE files(path TEXT PRIMARY KEY, hash TEXT NOT NULL, encoding TEXT NOT NULL);
             INSERT INTO files VALUES ('fantasma.prw', 'x', 'utf8');
             CREATE TABLE symbols(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL,
               key TEXT NOT NULL, scope TEXT NOT NULL, file TEXT NOT NULL, line INTEGER NOT NULL,
               end_line INTEGER NOT NULL);
             CREATE TABLE edges(src INTEGER, dst TEXT NOT NULL, kind TEXT NOT NULL,
               file TEXT NOT NULL, line INTEGER NOT NULL);
             CREATE TABLE warnings(kind TEXT NOT NULL, prefix TEXT NOT NULL, keys TEXT NOT NULL);
             CREATE VIRTUAL TABLE fts USING fts5(text, kind UNINDEXED, file UNINDEXED, line UNINDEXED);",
        )
        .unwrap();
    let err = rastro_index::query::open(&dir).unwrap_err().to_string();
    assert!(err.contains("índice de versão anterior"), "{err}");
    assert!(rastro_index::query::fresh(&dir).unwrap().config_changed);

    let r = rastro_index::index(&dir).unwrap();
    assert!(r.new > 0 && r.edges > 0);
    let c = rastro_index::query::open(&dir).unwrap();
    assert!(col(&c, "SELECT path FROM files WHERE path = 'fantasma.prw'").is_empty());
    assert!(rastro_index::query::fresh(&dir).unwrap().is_fresh());
}

#[test]
fn pasta_oculta_nao_entra() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pasta_oculta");
    let _ = std::fs::remove_dir_all(&dir);
    let wt = dir.join(".claude/worktrees/x");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::create_dir_all(dir.join("fontes")).unwrap();
    let src = "User Function A()\nReturn\n";
    std::fs::write(dir.join("fontes/a.prw"), src).unwrap();
    std::fs::write(wt.join("a.prw"), src).unwrap();
    let mut list = vec![];
    rastro_index::sources(&dir, &mut list);
    assert_eq!(list.len(), 1);
    assert!(list[0].0.ends_with("fontes/a.prw"));
}

#[test]
fn gitignore_respeitado() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gitignore");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("_util")).unwrap();
    std::fs::create_dir_all(dir.join("fontes")).unwrap();
    let src = "User Function A()\nReturn\n";
    std::fs::write(dir.join(".gitignore"), "_util/\n").unwrap();
    std::fs::write(dir.join("fontes/a.prw"), src).unwrap();
    std::fs::write(dir.join("_util/b.prw"), src).unwrap();
    let mut list = vec![];
    rastro_index::sources(&dir, &mut list);
    assert_eq!(list.len(), 1);
    assert!(list[0].0.ends_with("fontes/a.prw"));
}
