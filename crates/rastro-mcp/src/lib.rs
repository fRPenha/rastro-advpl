//! Servidor MCP por stdio sobre `<dir>/.rastro/index.db` (P8): ferramentas `brief`, `search`,
//! `query`, `dead_code` (D-009), `doc` (D-010, só lê o cache) e `impacto`, `caminho`, `hubs`
//! (D-014). A conexão é só leitura (D6-1); o servidor nunca escreve no índice (RB-004).

mod investigar;

use rastro_index::{dead, grafo, query};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Linhas máximas devolvidas pela `query` (FR-006).
pub const MAX_ROWS: usize = 200;

pub struct Server {
    conn: Mutex<Connection>,
    /// Projeto: pai de `.rastro`. O `dead_code` lê as regras dele.
    dir: PathBuf,
    tools: Vec<Tool>,
}

/// Bloqueia servindo MCP no stdio. Exit 2 se o índice não existe ou não abre.
pub fn serve(db: &Path) -> i32 {
    if !db.is_file() {
        eprintln!(
            "erro: índice ausente em {}; rode `rastro index <dir>`",
            db.display()
        );
        return 2;
    }
    let server = match Server::open(db) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("erro: {e}; índice de versão anterior? rode `rastro index <dir>`");
            return 2;
        }
    };
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("erro: runtime: {e}");
            return 2;
        }
    };
    rt.block_on(async {
        match server.serve(rmcp::transport::stdio()).await {
            Ok(running) => match running.waiting().await {
                Ok(_) => 0,
                Err(e) => {
                    eprintln!("erro: {e}");
                    1
                }
            },
            Err(e) => {
                eprintln!("erro: initialize: {e}");
                1
            }
        }
    })
}

impl Server {
    /// Abre o índice só leitura e monta as ferramentas (o schema da `query` vem do banco).
    pub fn open(db: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.pragma_update(None, "query_only", true)?;
        // Índice de schema anterior (sem `files.id`) falha aqui, não na primeira consulta.
        conn.prepare("SELECT id FROM files LIMIT 0")?;
        let tools = vec![
            brief_tool(),
            search_tool(),
            investigar::tool(),
            query_tool(&schema(&conn)?),
            dead_tool(),
            doc_tool(),
            impacto_tool(),
            caminho_tool(),
            hubs_tool(),
        ];
        let dir = db
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."))
            .to_path_buf();
        Ok(Self {
            conn: Mutex::new(conn),
            dir,
            tools,
        })
    }

    fn call(&self, name: &str, args: &JsonObject) -> Result<CallToolResult, ErrorData> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let text = |k: &str| {
            args.get(k)
                .and_then(|v| v.as_str())
                .ok_or_else(|| ErrorData::invalid_params(format!("falta `{k}` (texto)"), None))
        };
        // Inteiro opcional >= 0; ausente = padrão.
        let num = |k: &str, padrao: usize| match args.get(k) {
            None => Ok(padrao),
            Some(v) => v.as_u64().map(|n| n as usize).ok_or_else(|| {
                ErrorData::invalid_params(format!("`{k}` é inteiro maior ou igual a 0"), None)
            }),
        };
        let out = match name {
            "brief" => query::brief(&conn, text("symbol")?).map_err(|e| e.to_string()),
            "search" => {
                let limit = match args.get("limit") {
                    None => 20,
                    Some(v) => v.as_u64().filter(|&n| n > 0).ok_or_else(|| {
                        ErrorData::invalid_params("`limit` é inteiro maior que 0", None)
                    })? as usize,
                };
                query::search(&conn, text("text")?, limit)
                    .map(|hits| hits_text(&hits))
                    .map_err(|e| e.to_string())
            }
            "investigar" => {
                let (text, limite, impacto, offset) = investigar::args(args)?;
                investigar::run(&conn, text, limite, impacto, offset).map_err(|e| e.to_string())
            }
            "doc" => {
                rastro_index::doc::ler(&conn, &self.dir, text("symbol")?).map_err(|e| e.to_string())
            }
            "query" => run_query(&conn, text("sql")?).map_err(|e| e.to_string()),
            "dead_code" => {
                let min = match args.get("nivel") {
                    None => dead::Nivel::Baixo,
                    Some(v) => v.as_str().and_then(dead::Nivel::parse).ok_or_else(|| {
                        ErrorData::invalid_params("`nivel` é alto, medio ou baixo", None)
                    })?,
                };
                let limit = num("limit", 100)?;
                let resumo = args.get("resumo").and_then(|v| v.as_bool()) == Some(true);
                dead::dead(&conn, &self.dir)
                    .map(|d| {
                        if resumo {
                            dead::resumo(&d, min)
                        } else {
                            dead::text(&d, min, limit)
                        }
                    })
                    .map_err(|e| e.to_string())
            }
            "impacto" => {
                let (niveis, limit) = (num("niveis", 2)?, num("limit", 30)?);
                grafo::impacto(&conn, text("symbol")?, niveis as i64)
                    .map(|i| grafo::impacto_text(&i, limit))
                    .map_err(|e| e.to_string())
            }
            "caminho" => {
                let (a, b, max) = (text("from")?, text("to")?, num("max", 10)?);
                grafo::caminho(&conn, a, b, max)
                    .map(|v| match v {
                        Some(v) => grafo::caminho_text(&v),
                        None => format!("sem caminho de {a} até {b} em até {max} salto(s)"),
                    })
                    .map_err(|e| e.to_string())
            }
            "hubs" => grafo::hubs(&conn, num("top", 20)?)
                .map(|v| grafo::hubs_text(&v))
                .map_err(|e| e.to_string()),
            _ => {
                return Err(ErrorData::invalid_params(
                    format!("ferramenta `{name}` não existe"),
                    None,
                ));
            }
        };
        Ok(match out {
            Ok(s) => CallToolResult::success(vec![ContentBlock::text(s)]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(format!("erro: {e}"))]),
        })
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("rastro", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    async fn call_tool(
        &self,
        req: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = req.arguments.unwrap_or_default();
        self.call(&req.name, &args).map(Into::into)
    }
}

/// Uma linha por achado, no formato do `rastro search`.
fn hits_text(hits: &[query::Hit]) -> String {
    if hits.is_empty() {
        return "(nenhum resultado; a busca pede 3 ou mais caracteres)".into();
    }
    let lines: Vec<_> = hits.iter().map(query::Hit::linha).collect();
    lines.join("\n")
}

fn brief_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {"symbol": {"type": "string", "description": "Chave (U_NOME, NOME@arquivo, CLASSE:METODO) ou nome"}},
        "required": ["symbol"],
    });
    Tool::new(
        "brief",
        "Resumo de um símbolo ADVPL/TLPP: local, chamadores, chamadas, MV_ e tabelas. Nome \
         ambíguo lista candidatas; nome sem definição (rotina padrão, tabela) lista quem usa.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn search_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {
            "text": {"type": "string", "description": "Trecho (3+ caracteres)"},
            "limit": {"type": "integer", "minimum": 1, "description": "Máximo de achados (padrão 20)"},
        },
        "required": ["text"],
    });
    Tool::new(
        "search",
        "Busca trecho, sem caixa, em chaves, literais, linhas de código e prefixo de chamada. \
         Linha: `arquivo:linha  tipo  texto  (em FUNÇÃO)`.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn dead_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {
            "nivel": {"type": "string", "enum": ["alto", "medio", "baixo"], "description": "Nível mínimo (padrão baixo)"},
            "limit": {"type": "integer", "minimum": 0, "description": "Máximo de itens (padrão 100; 0 = todos)"},
            "resumo": {"type": "boolean", "description": "Só contagens"},
        },
    });
    Tool::new(
        "dead_code",
        "Código morto: User e Static Function sem chamador em fontes, dicionário e menu, com \
         nível e motivo. Rotina executada no log de uso sai da lista.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn impacto_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {
            "symbol": {"type": "string", "description": "Função (U_NOME, NOME@arquivo), tabela, campo ou MV_"},
            "niveis": {"type": "integer", "minimum": 1, "description": "Níveis de chamadores (padrão 2)"},
            "limit": {"type": "integer", "minimum": 0, "description": "Itens por nível (padrão 30; 0 = todos)"},
        },
        "required": ["symbol"],
    });
    Tool::new(
        "impacto",
        "Quem é afetado se o símbolo mudar: nível 1 = usos diretos, seguintes = chamadores \
         desses. Com arquivo:linha.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn caminho_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {
            "from": {"type": "string", "description": "Função de origem"},
            "to": {"type": "string", "description": "Função, tabela, campo ou MV_ de destino"},
            "max": {"type": "integer", "minimum": 1, "description": "Máximo de saltos (padrão 10)"},
        },
        "required": ["from", "to"],
    });
    Tool::new(
        "caminho",
        "Menor cadeia de chamadas de uma função até outra função, tabela, campo ou MV_, com \
         arquivo:linha.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn hubs_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {"top": {"type": "integer", "minimum": 1, "description": "Quantos (padrão 20)"}},
    });
    Tool::new(
        "hubs",
        "Funções mais chamadas: onde uma mudança tem maior impacto.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn doc_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {"symbol": {"type": "string", "description": "Chave (U_NOME, NOME@arquivo, CLASSE:METODO) ou nome"}},
        "required": ["symbol"],
    });
    Tool::new(
        "doc",
        "Doc de função ou método gerada por `rastro doc` e guardada no índice; diz se ficou \
         velha. Não chama LLM.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

/// Tabelas do índice como `nome(col, …)`, sem as internas do FTS5: o `CREATE` inteiro custa
/// tokens em toda sessão MCP.
fn schema(conn: &Connection) -> rusqlite::Result<String> {
    let mut st = conn.prepare(
        "SELECT t, group_concat(c, ', ') FROM (
           SELECT m.name AS t, p.name AS c FROM sqlite_master m, pragma_table_info(m.name) p
            WHERE m.type = 'table' AND m.sql IS NOT NULL AND m.name NOT LIKE 'fts\\_%' ESCAPE '\\'
            ORDER BY m.name, p.cid)
          GROUP BY t ORDER BY t",
    )?;
    let rows = st.query_map([], |r| {
        Ok(format!(
            "{}({})",
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.join("\n"))
}

fn query_tool(schema: &str) -> Tool {
    let desc = format!(
        "SELECT (SQLite, só leitura) no índice. Até {MAX_ROWS} linhas, TAB, com cabeçalho.\n\
         Tabelas:\n{schema}\n\
         edges.src = symbols.id; edges.file e fts.file = files.id; edges.kind: call, method, \
         table, field, include, param, dynamic, execauto, menu.\n\
         Ex.: SELECT f.path, e.line FROM edges e JOIN files f ON f.id = e.file WHERE e.dst = 'MATA410';"
    );
    let input = json!({
        "type": "object",
        "properties": {"sql": {"type": "string", "description": "Uma instrução SELECT"}},
        "required": ["sql"],
    });
    Tool::new("query", desc, obj(input)).with_annotations(ToolAnnotations::new().read_only(true))
}

fn obj(v: serde_json::Value) -> JsonObject {
    match v {
        serde_json::Value::Object(m) => m,
        _ => unreachable!("schema literal é objeto"),
    }
}

fn run_query(conn: &Connection, sql: &str) -> rusqlite::Result<String> {
    let mut st = conn.prepare(sql)?;
    let cols = st.column_count();
    let mut out = st.column_names().collect::<Vec<_>>().join("\t");
    let mut rows = st.query([])?;
    let mut n = 0;
    while let Some(r) = rows.next()? {
        if n == MAX_ROWS {
            out.push_str(&format!("\n… cortado em {MAX_ROWS} linhas"));
            break;
        }
        n += 1;
        out.push('\n');
        for i in 0..cols {
            if i > 0 {
                out.push('\t');
            }
            match r.get_ref(i)? {
                ValueRef::Null => out.push_str("NULL"),
                ValueRef::Integer(v) => out.push_str(&v.to_string()),
                ValueRef::Real(v) => out.push_str(&v.to_string()),
                ValueRef::Text(t) => out.push_str(&String::from_utf8_lossy(t)),
                ValueRef::Blob(b) => out.push_str(&format!("<blob {} bytes>", b.len())),
            }
        }
    }
    Ok(out)
}
