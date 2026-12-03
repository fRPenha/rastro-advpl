//! Servidor MCP por stdio sobre `<dir>/.rastro/index.db` (P8): ferramentas `brief`, `search`,
//! `query`, `dead_code` (D-009) e `doc` (D-010, só lê o cache). A conexão é só leitura (D6-1); o servidor nunca escreve no índice (RB-004).

use rastro_index::{dead, query};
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
            query_tool(&schema(&conn)?),
            dead_tool(),
            doc_tool(),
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
                dead::dead(&conn, &self.dir)
                    .map(|d| dead::text(&d, min))
                    .map_err(|e| e.to_string())
            }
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
        "Resumo em Markdown de um símbolo ADVPL/TLPP: onde está, quem chama, o que chama, \
         parâmetros MV_ e tabelas. Sem código-fonte. Nome ambíguo lista as candidatas. Nome não \
         definido nos fontes (rotina padrão, tabela): lista quem o usa.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn search_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {
            "text": {"type": "string", "description": "Trecho a buscar (3+ caracteres) em chaves, literais e linhas de código; também prefixo de nome chamado"},
            "limit": {"type": "integer", "minimum": 1, "description": "Máximo de achados (padrão 20)"},
        },
        "required": ["text"],
    });
    Tool::new(
        "search",
        "Busca trecho (FTS5 trigram, 3+ caracteres, sem caixa) em chaves de símbolo, literais e \
         linhas de código e, depois, chamadas cujo nome começa com o texto (tipo `call`). Uma \
         linha por achado: `arquivo:linha  tipo  texto  (em CHAVE)`, onde CHAVE é a função \
         que contém a linha.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn dead_tool() -> Tool {
    let input = json!({
        "type": "object",
        "properties": {"nivel": {"type": "string", "enum": ["alto", "medio", "baixo"], "description": "Nível mínimo de confiança (padrão baixo: todos)"}},
    });
    Tool::new(
        "dead_code",
        "Candidatos a código morto: User Function e Static Function sem chamador em fontes, \
         dicionário e menu. Cada um tem nível (alto, médio, baixo) e motivo. Rotina com execução \
         no log de uso (`rastro index --uso`) sai da lista. Markdown agrupado por nível.",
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
        "Documentação de uma função ou método, gerada por LLM e guardada no índice \
         (`rastro doc`). Diz se está fresca ou velha (fonte mudou). Não chama o LLM: sem doc em \
         cache, diz o comando que gera.",
        obj(input),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

/// `CREATE` das tabelas do índice, sem as tabelas internas do FTS5.
fn schema(conn: &Connection) -> rusqlite::Result<String> {
    let mut st = conn.prepare(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND sql IS NOT NULL
         AND name NOT LIKE 'fts\\_%' ESCAPE '\\' ORDER BY name",
    )?;
    let rows = st.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.join(";\n"))
}

fn query_tool(schema: &str) -> Tool {
    let desc = format!(
        "SQL só leitura (SQLite) no índice do Rastro. Escrita volta erro. Devolve no máximo \
         {MAX_ROWS} linhas, colunas separadas por TAB, com cabeçalho.\n\nSchema:\n{schema};\n\n\
         Exemplos:\n\
         SELECT key, kind, file, line FROM symbols WHERE name = 'MATA010';\n\
         SELECT dst, count(*) AS n FROM edges WHERE kind = 'call' GROUP BY dst ORDER BY n DESC LIMIT 10;\n\
         SELECT f.path, e.line FROM edges e JOIN files f ON f.id = e.file WHERE e.dst = 'MATA410';\n\n\
         `edges.file` e `fts.file` guardam `files.id`."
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
