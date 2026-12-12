//! Cliente MCP em memória contra o servidor sobre as fixtures sintéticas indexadas.

use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RunningService};
use std::path::{Path, PathBuf};

/// Copia `fixtures/advpl` para um diretório próprio do teste e indexa.
fn indexed(name: &str) -> PathBuf {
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
    dir.join(".rastro/index.db")
}

async fn client(db: &Path) -> RunningService<RoleClient, ()> {
    let (s, c) = tokio::io::duplex(1 << 16);
    let server = rastro_mcp::Server::open(db).unwrap();
    tokio::spawn(async move { server.serve(s).await.unwrap().waiting().await });
    ().serve(c).await.unwrap()
}

async fn call(
    c: &RunningService<RoleClient, ()>,
    tool: &str,
    args: serde_json::Value,
) -> CallToolResult {
    let serde_json::Value::Object(args) = args else {
        unreachable!()
    };
    c.call_tool(CallToolRequestParams::new(tool.to_string()).with_arguments(args))
        .await
        .unwrap()
}

fn text(r: &CallToolResult) -> String {
    r.content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect()
}

#[tokio::test]
async fn lista_as_ferramentas_com_schema_na_query() {
    let db = indexed("mcp_list");
    let c = client(&db).await;
    let tools = c.list_all_tools().await.unwrap();
    let mut names: Vec<_> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "brief",
            "caminho",
            "dead_code",
            "doc",
            "hubs",
            "impacto",
            "investigar",
            "query",
            "search"
        ]
    );
    let q = tools.iter().find(|t| t.name == "query").unwrap();
    let desc = q.description.as_deref().unwrap();
    assert!(desc.contains("symbols(id, kind, name"), "{desc}");
    assert!(desc.contains("edges(src, dst, kind"), "{desc}");
    assert!(!desc.contains("fts_data"), "{desc}");
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn query_conta_e_corta() {
    let db = indexed("mcp_query");
    let want: i64 = rusqlite::Connection::open(&db)
        .unwrap()
        .query_row("SELECT count(*) FROM symbols", [], |r| r.get(0))
        .unwrap();
    let c = client(&db).await;
    let r = call(
        &c,
        "query",
        serde_json::json!({"sql": "SELECT count(*) FROM symbols"}),
    )
    .await;
    assert_ne!(r.is_error, Some(true));
    assert_eq!(text(&r), format!("count(*)\n{want}"));

    let r = call(
        &c,
        "query",
        serde_json::json!({"sql": "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 500) SELECT i FROM n"}),
    )
    .await;
    let t = text(&r);
    assert_eq!(t.lines().count(), 1 + 200 + 1, "{t}");
    assert!(t.ends_with("… cortado em 200 linhas"), "{t}");
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn escrita_volta_erro_e_banco_fica_igual() {
    let db = indexed("mcp_write");
    let before = std::fs::read(&db).unwrap();
    let attach = db.with_file_name("anexo.db");
    let attach_sql = format!("ATTACH DATABASE '{}' AS anexo", attach.display());
    let c = client(&db).await;
    for sql in [
        attach_sql.as_str(),
        "INSERT INTO symbols(kind, name, key, scope, file, line, end_line) VALUES ('x','x','x','x','x',1,1)",
        "DROP TABLE symbols",
        "DELETE FROM edges",
        "PRAGMA query_only = OFF",
        "CREATE TABLE t(x)",
    ] {
        let r = call(&c, "query", serde_json::json!({"sql": sql})).await;
        // `PRAGMA query_only = OFF` passa, mas a conexão segue só leitura pela flag de abertura.
        if !sql.starts_with("PRAGMA") {
            assert_eq!(r.is_error, Some(true), "{sql}: {}", text(&r));
        }
    }
    let r = call(
        &c,
        "query",
        serde_json::json!({"sql": "SELECT count(*) FROM symbols"}),
    )
    .await;
    assert_ne!(r.is_error, Some(true), "servidor parou de responder");
    c.cancel().await.unwrap();
    assert!(std::fs::read(&db).unwrap() == before, "index.db mudou");
    assert!(!attach.exists(), "ATTACH criou arquivo");
}

#[tokio::test]
async fn brief_e_search_iguais_ao_cli() {
    let db = indexed("mcp_brief");
    let conn = rastro_index::query::open(db.parent().unwrap().parent().unwrap()).unwrap();
    let want = rastro_index::query::brief(&conn, "U_RFXPEX01").unwrap();
    let c = client(&db).await;
    let r = call(&c, "brief", serde_json::json!({"symbol": "U_RFXPEX01"})).await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    assert_eq!(text(&r), want);

    let want = rastro_index::query::brief(&conn, "MATA410").unwrap();
    assert!(want.contains("externo"), "{want}");
    let r = call(&c, "brief", serde_json::json!({"symbol": "MATA410"})).await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    assert_eq!(text(&r), want);

    let r = call(&c, "brief", serde_json::json!({"symbol": "NAO_EXISTE"})).await;
    assert_eq!(r.is_error, Some(true));

    let r = call(&c, "search", serde_json::json!({"text": "MV_RFXDIAS"})).await;
    let t = text(&r);
    assert!(t.contains("MV_RFXDIAS"), "{t}");
    assert!(t.lines().all(|l| l.contains(".prw:")), "{t}");

    let r = call(
        &c,
        "search",
        serde_json::json!({"text": "MV_RFXDIAS", "limit": 1}),
    )
    .await;
    assert_eq!(text(&r).lines().count(), 1);
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn brief_do_dicionario_igual_ao_cli() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/dict");
    let db = indexed("mcp_dict");
    let dir = db.parent().unwrap().parent().unwrap();
    rastro_index::index_dict(dir, Some(&root)).unwrap();
    let want =
        rastro_index::query::brief(&rastro_index::query::open(dir).unwrap(), "ZZ1_COD").unwrap();
    assert!(want.contains("X3_VALID"), "{want}");
    let c = client(&db).await;
    let r = call(&c, "brief", serde_json::json!({"symbol": "ZZ1_COD"})).await;
    assert_eq!(text(&r), want);
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn dead_code_igual_ao_cli() {
    let db = indexed("mcp_dead");
    let dir = db.parent().unwrap().parent().unwrap();
    let conn = rastro_index::query::open(dir).unwrap();
    let d = rastro_index::dead::dead(&conn, dir).unwrap();
    let c = client(&db).await;
    let r = call(&c, "dead_code", serde_json::json!({})).await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    assert_eq!(
        text(&r),
        rastro_index::dead::text(&d, rastro_index::dead::Nivel::Baixo, 100)
    );
    let r = call(&c, "dead_code", serde_json::json!({"nivel": "alto"})).await;
    assert_eq!(
        text(&r),
        rastro_index::dead::text(&d, rastro_index::dead::Nivel::Alto, 100)
    );
    assert!(!text(&r).contains("## Baixo"));
    let r = call(&c, "dead_code", serde_json::json!({"resumo": true})).await;
    assert_eq!(
        text(&r),
        rastro_index::dead::resumo(&d, rastro_index::dead::Nivel::Baixo)
    );
    let r = c
        .call_tool(
            CallToolRequestParams::new("dead_code").with_arguments(
                serde_json::json!({"nivel": "x"})
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await;
    assert!(r.is_err(), "{r:?}");
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn doc_le_so_o_cache() {
    let db = indexed("mcp_doc");
    let dir = db.parent().unwrap().parent().unwrap();
    let c = client(&db).await;
    let r = call(
        &c,
        "doc",
        serde_json::json!({"symbol": "FSOMA@static_function.prw"}),
    )
    .await;
    assert!(text(&r).contains("sem doc em cache"), "{}", text(&r));
    let conn = rastro_index::query::open(dir).unwrap();
    let a = rastro_index::doc::alvo(&conn, dir, "FSOMA@static_function.prw").unwrap();
    rastro_index::doc::gravar(dir, &a, "modelo-teste", "DOC DE TESTE").unwrap();
    let r = call(
        &c,
        "doc",
        serde_json::json!({"symbol": "FSOMA@static_function.prw"}),
    )
    .await;
    let t = text(&r);
    assert!(t.contains("(fresco)") && t.contains("DOC DE TESTE"), "{t}");
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn impacto_caminho_hubs_iguais_ao_nucleo() {
    use rastro_index::grafo;
    let db = indexed("mcp_grafo");
    let dir = db.parent().unwrap().parent().unwrap();
    let conn = rastro_index::query::open(dir).unwrap();
    let c = client(&db).await;
    let r = call(&c, "impacto", serde_json::json!({"symbol": "sa1"})).await;
    let want = grafo::impacto_text(&grafo::impacto(&conn, "sa1", 2).unwrap(), 30);
    assert!(want.contains("U_RFXTAB01"), "{want}");
    assert_eq!(text(&r), want);
    let r = call(
        &c,
        "caminho",
        serde_json::json!({"from": "U_RFXTAB01", "to": "SA1"}),
    )
    .await;
    let v = grafo::caminho(&conn, "U_RFXTAB01", "SA1", 10)
        .unwrap()
        .unwrap();
    assert_eq!(text(&r), grafo::caminho_text(&v));
    let r = call(&c, "hubs", serde_json::json!({"top": 3})).await;
    assert_eq!(text(&r), grafo::hubs_text(&grafo::hubs(&conn, 3).unwrap()));
    // Não encontrado volta como erro da ferramenta, não do protocolo.
    let r = call(&c, "impacto", serde_json::json!({"symbol": "NADAXYZ"})).await;
    assert_eq!(r.is_error, Some(true), "{}", text(&r));
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn brief_mcp_referencia_textual_publica() {
    let db = indexed("mcp_referencia_textual");
    let dir = db.parent().unwrap().parent().unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/referencia-textual/menu.prw");
    std::fs::copy(fixture, dir.join("menu.prw")).unwrap();
    std::fs::write(
        dir.join("nomes.prw"),
        r#"User Function Nomes()
Local aRotina := {{"Ver", "DEMOVISU", 0, 2}, {"Ver", "U_DEMOALVO", 0, 2}}
Return
"#,
    )
    .unwrap();
    rastro_index::index(dir).unwrap();
    let c = client(&db).await;
    for (key, secao) in [
        ("U_DEMOCANC", "## Referenciado por texto"),
        ("U_DEMOVISU", "## Referenciado por texto"),
        ("U_DEMOALVO", "## Chamado por"),
        ("U_DEMODINA", "3 chamadas dinâmicas"),
    ] {
        let r = call(&c, "brief", serde_json::json!({"symbol": key})).await;
        assert_ne!(r.is_error, Some(true), "{}", text(&r));
        assert!(text(&r).contains(secao), "{}", text(&r));
        assert_eq!(
            text(&r).contains("baixa certeza"),
            key == "U_DEMOALVO",
            "{}",
            text(&r)
        );
        if key != "U_DEMOALVO" {
            assert!(!text(&r).contains("## Chamado por"), "{}", text(&r));
        }
    }
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn investigar_prioriza_chamadas_e_pagina_todos_os_candidatos() {
    let db = indexed("mcp_investigar_paginas");
    let dir = db.parent().unwrap().parent().unwrap();
    let mut mencoes = String::new();
    for n in 0..61 {
        mencoes.push_str(&format!(
            "User Function Texto{n:02}()\n    GetMV(\"MV_EXMFLUX\")\n    Return \"EXMROTINA\"\n"
        ));
    }
    std::fs::write(dir.join("aa_mencoes.prw"), mencoes).unwrap();
    std::fs::write(
        dir.join("zz_chamadas.prw"),
        "User Function Menos()\n    EXMROTINAPRC()\nReturn\n\
         User Function Mais()\n    EXMROTINAEXC()\nReturn\n\
         User Function OrigemA()\n    U_Mais()\nReturn\n\
         User Function OrigemB()\n    U_Mais()\n    U_Menos()\nReturn\n",
    )
    .unwrap();
    rastro_index::index(dir).unwrap();
    let c = client(&db).await;
    for (term, total) in [("EXMROTINA", 63), ("MV_EXMFLUX", 61)] {
        let mut offset = 0;
        let mut chaves = Vec::new();
        loop {
            let r = call(
                &c,
                "investigar",
                serde_json::json!({"text":term,"limite":3,"offset":offset}),
            )
            .await;
            assert_ne!(r.is_error, Some(true), "{}", text(&r));
            let page: serde_json::Value = serde_json::from_str(&text(&r)).unwrap();
            let candidatos = page["candidatos"].as_array().unwrap();
            if offset == 0 && term == "EXMROTINA" {
                assert_eq!(candidatos[0]["chave"], "U_MAIS");
                assert_eq!(candidatos[1]["chave"], "U_MENOS");
                assert_eq!(candidatos[0]["evidencias"][0]["tipo"], "call");
            }
            chaves.extend(
                candidatos
                    .iter()
                    .map(|c| c["chave"].as_str().unwrap().to_owned()),
            );
            assert_eq!(page["candidatos_omitidos"], total - chaves.len());
            match page["proximo_offset"].as_u64() {
                Some(next) => {
                    assert_eq!(next as usize, chaves.len());
                    offset = next;
                }
                None => break,
            }
        }
        assert_eq!(chaves.len(), total);
        chaves.sort();
        chaves.dedup();
        assert_eq!(chaves.len(), total);
    }
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn investigar_explica_impacto_vazio() {
    let db = indexed("mcp_investigar_impacto");
    let dir = db.parent().unwrap().parent().unwrap();
    std::fs::write(dir.join("maa.prw"), "User Function EXMALVO()\nReturn\n").unwrap();
    let menu =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/referencia-textual/menu.prw");
    std::fs::copy(menu, dir.join("menu.prw")).unwrap();
    rastro_index::index(dir).unwrap();
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "INSERT INTO edges SELECT NULL, '', 'dynamic', min(id), 1 FROM files",
        [],
    )
    .unwrap();
    let c = client(&db).await;
    let r = call(
        &c,
        "investigar",
        serde_json::json!({"text":"U_EXMALVO","impacto":true}),
    )
    .await;
    let page: serde_json::Value = serde_json::from_str(&text(&r)).unwrap();
    let impacto = &page["candidatos"][0]["impacto"];
    assert_eq!(impacto["status"], "sem_chamador_estatico");
    assert_eq!(impacto["itens"], serde_json::json!([]));
    assert!(impacto["fontes_com_chamada_dinamica"].as_u64().unwrap() > 0);
    assert!(impacto["aviso"].as_str().unwrap().contains("dinâmica"));
    let menu = call(
        &c,
        "investigar",
        serde_json::json!({"text":"U_DEMOCANC","impacto":true}),
    )
    .await;
    let page: serde_json::Value = serde_json::from_str(&text(&menu)).unwrap();
    let aviso = &page["candidatos"][0]["impacto"];
    assert_eq!(aviso["status"], "sem_chamador_estatico");
    assert!(
        aviso["aviso"]
            .as_str()
            .unwrap()
            .contains("Referências textuais")
    );
    c.cancel().await.unwrap();
}

#[tokio::test]
async fn investigar_trunca_texto_sem_esconder_chamadas() {
    let db = indexed("mcp_investigar_teto");
    let dir = db.parent().unwrap().parent().unwrap();
    let texto = "    Local c := 'EXMLIMITE'\n".repeat(2001);
    std::fs::write(
        dir.join("teto.prw"),
        format!("User Function ExmTexto()\n{texto}Return\nUser Function ExmChama()\n    EXMLIMITEPRC()\nReturn\n"),
    ).unwrap();
    rastro_index::index(dir).unwrap();
    let c = client(&db).await;
    let result = call(
        &c,
        "investigar",
        serde_json::json!({"text":"EXMLIMITE","limite":1}),
    )
    .await;
    let page: serde_json::Value = serde_json::from_str(&text(&result)).unwrap();
    assert_eq!(page["busca_limitada"], true);
    assert_eq!(page["achados_na_amostra"], 2001);
    assert_eq!(page["candidatos"][0]["chave"], "U_EXMCHAMA");
    assert_eq!(page["candidatos"][0]["evidencias"][0]["tipo"], "call");
    assert_eq!(page["proximo_offset"], 1);
    c.cancel().await.unwrap();
}
