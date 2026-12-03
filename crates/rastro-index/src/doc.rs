//! Documentação gerada por LLM, em cache na tabela `docs` (D-010). O hash do corpo da função
//! decide se o doc está fresco: mudar um fonte invalida só o doc das funções alteradas.

use crate::query::{self, NotFound};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

/// Versão do prompt: mudar o texto do prompt invalida todos os docs.
const PROMPT_V: &str = "1";
const KINDS: &str = "'user', 'static', 'function', 'method'";

/// Mais de uma função com o nome: o CLI sai com 1 e mostra as candidatas.
#[derive(Debug)]
pub struct Ambiguo(pub String);

impl std::fmt::Display for Ambiguo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "várias funções com o nome; use a chave: {}", self.0)
    }
}

impl std::error::Error for Ambiguo {}

/// Função documentável, com o corpo lido do fonte.
#[derive(Debug, Clone)]
pub struct Alvo {
    pub key: String,
    pub file: String,
    pub line: i64,
    pub end_line: i64,
    pub corpo: String,
    pub hash: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Estado {
    Fresco(String),
    Velho(String),
    Ausente,
}

type Linha = (String, String, i64, i64);

fn linhas(conn: &Connection, filtro: &str, arg: Option<&str>) -> crate::Result<Vec<Linha>> {
    let sql = format!(
        "SELECT key, file, line, end_line FROM symbols WHERE kind IN ({KINDS}) {filtro}
          ORDER BY file, line"
    );
    let mut st = conn.prepare(&sql)?;
    let map = |r: &rusqlite::Row| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?));
    let v = match arg {
        Some(a) => st.query_map([a], map)?.collect::<rusqlite::Result<_>>()?,
        None => st.query_map([], map)?.collect::<rusqlite::Result<_>>()?,
    };
    Ok(v)
}

/// Lê o fonte, confere com o hash do índice e recorta as linhas de cada função.
fn ler_fonte(conn: &Connection, dir: &Path, file: &str, ls: &[Linha]) -> crate::Result<Vec<Alvo>> {
    let raw = std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
    let idx: Option<String> = conn
        .query_row("SELECT hash FROM files WHERE path = ?1", [file], |r| {
            r.get(0)
        })
        .optional()?;
    if idx.as_deref() != Some(crate::hash(&raw).as_str()) {
        let d = dir.display();
        return Err(
            format!("{file}: fonte alterado desde o índice: rode `rastro index {d}`").into(),
        );
    }
    let (text, _) = rastro_parser::decode(&raw);
    let all: Vec<&str> = text.lines().collect();
    Ok(ls
        .iter()
        .map(|(key, file, line, end)| {
            let (a, b) = ((*line - 1).max(0) as usize, (*end as usize).min(all.len()));
            let corpo = all.get(a..b).unwrap_or_default().join("\n");
            Alvo {
                key: key.clone(),
                file: file.clone(),
                line: *line,
                end_line: *end,
                hash: crate::hash(format!("{PROMPT_V}\n{corpo}").as_bytes()),
                corpo,
            }
        })
        .collect())
}

/// Função por chave ou nome (sem diferença de caixa).
pub fn alvo(conn: &Connection, dir: &Path, sym: &str) -> crate::Result<Alvo> {
    let sym = sym.trim();
    let mut ls = linhas(conn, "AND key = ?1 COLLATE NOCASE", Some(sym))?;
    if ls.is_empty() {
        ls = linhas(conn, "AND name = ?1 COLLATE NOCASE", Some(sym))?;
    }
    match ls.len() {
        0 => Err(NotFound(sym.to_string()).into()),
        1 => {
            let file = ls[0].1.clone();
            Ok(ler_fonte(conn, dir, &file, &ls)?.remove(0))
        }
        _ => {
            let c: Vec<String> = ls
                .iter()
                .map(|l| format!("`{}` ({}:{})", l.0, l.1, l.2))
                .collect();
            Err(Ambiguo(c.join(", ")).into())
        }
    }
}

/// Função pelo id do símbolo; `None` se o id não existe ou o kind não é documentável.
pub fn alvo_id(conn: &Connection, dir: &Path, id: i64) -> crate::Result<Option<Alvo>> {
    let ls = linhas(conn, "AND id = CAST(?1 AS INTEGER)", Some(&id.to_string()))?;
    match ls.first() {
        None => Ok(None),
        Some(l) => Ok(Some(ler_fonte(conn, dir, &l.1.clone(), &ls)?.remove(0))),
    }
}

/// Todas as funções documentáveis, por arquivo e linha; cada fonte é lido uma vez.
pub fn alvos(conn: &Connection, dir: &Path) -> crate::Result<Vec<Alvo>> {
    let ls = linhas(conn, "", None)?;
    let mut out = vec![];
    for grupo in ls.chunk_by(|a, b| a.1 == b.1) {
        out.extend(ler_fonte(conn, dir, &grupo[0].1, grupo)?);
    }
    Ok(out)
}

/// Doc em cache: fresco se o hash do corpo bate.
pub fn estado(conn: &Connection, a: &Alvo) -> crate::Result<Estado> {
    let tem = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'docs'",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if !tem {
        return Ok(Estado::Ausente);
    }
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT hash, texto FROM docs WHERE key = ?1 AND file = ?2",
            [&a.key, &a.file],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match row {
        Some((h, t)) if h == a.hash => Estado::Fresco(t),
        Some((_, t)) => Estado::Velho(t),
        None => Estado::Ausente,
    })
}

/// Prompt com o brief (contexto do índice) e o corpo da função.
pub fn prompt(brief: &str, a: &Alvo) -> String {
    format!(
        "Documente a função ADVPL/TLPP abaixo em Markdown, em português do Brasil. Seções: \
         Resumo (2 a 3 frases), Parâmetros, Retorno, Efeitos (tabelas gravadas, telas, \
         variáveis públicas) e Dependências. Use só o que está no código e no contexto; \
         não invente. Não repita o código.\n\n\
         ## Contexto do índice\n\n{brief}\n\n\
         ## Código ({}:{}-{})\n\n```\n{}\n```\n",
        a.file, a.line, a.end_line, a.corpo
    )
}

/// Grava o doc no cache (abre o índice para escrita).
pub fn gravar(dir: &Path, a: &Alvo, modelo: &str, texto: &str) -> crate::Result<()> {
    let conn = Connection::open(dir.join(".rastro/index.db"))?;
    conn.execute_batch(crate::SCHEMA)?;
    conn.execute(
        "INSERT OR REPLACE INTO docs(key, file, hash, modelo, texto, criado)
         VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))",
        params![a.key, a.file, a.hash, modelo, texto],
    )?;
    Ok(())
}

/// Texto da ferramenta MCP `doc`: só lê o cache, nunca chama LLM.
pub fn ler(conn: &Connection, dir: &Path, sym: &str) -> crate::Result<String> {
    let a = alvo(conn, dir, sym)?;
    Ok(match estado(conn, &a)? {
        Estado::Fresco(t) => format!("# doc de {} (fresco)\n\n{t}", a.key),
        Estado::Velho(t) => format!(
            "# doc de {} (velho: a função mudou; gere de novo com `rastro doc {} {}`)\n\n{t}",
            a.key,
            dir.display(),
            a.key
        ),
        Estado::Ausente => format!(
            "sem doc em cache para {}; gere com `rastro doc {} {}`",
            a.key,
            dir.display(),
            a.key
        ),
    })
}

/// Contexto do brief, para o prompt.
pub fn brief(conn: &Connection, a: &Alvo) -> crate::Result<String> {
    query::brief(conn, &a.key)
}
