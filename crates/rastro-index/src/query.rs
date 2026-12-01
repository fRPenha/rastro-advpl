//! Consultas sobre `.rastro/index.db` para CLI (D-005) e MCP (D-006): `brief`, `search`,
//! `fresh`. Só leitura; funcionam com conexão `SQLITE_OPEN_READ_ONLY`.

use crate::Result;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;

/// Itens por seção do brief antes de "… e mais K".
const MAX_ITENS: usize = 10;
/// Teto do brief: < 2 mil tokens por `bytes / 4` (FR-002).
pub const MAX_BYTES: usize = 8000;

/// Símbolo sem definição no índice: o CLI sai com 1.
#[derive(Debug)]
pub struct NotFound(pub String);

impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "símbolo não encontrado: {}", self.0)
    }
}

impl std::error::Error for NotFound {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub file: String,
    pub line: i64,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Freshness {
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Versão ou regras mudaram desde o `index`.
    pub config_changed: bool,
}

impl Freshness {
    pub fn is_fresh(&self) -> bool {
        self.changed.is_empty()
            && self.added.is_empty()
            && self.removed.is_empty()
            && !self.config_changed
    }
}

/// Abre `<dir>/.rastro/index.db` só leitura; índice ausente ou de schema anterior é erro
/// (não cria arquivo).
pub fn open(dir: &Path) -> Result<Connection> {
    let conn = open_any(dir)?;
    // Schema 0.1.0 não tem `files.id` (D-012 T4): consulta falharia com erro de SQL.
    if conn.prepare("SELECT id FROM files LIMIT 0").is_err() {
        let d = dir.display();
        return Err(format!("índice de versão anterior em {d}: rode `rastro index {d}`").into());
    }
    Ok(conn)
}

fn open_any(dir: &Path) -> Result<Connection> {
    if !dir.join(".rastro/index.db").is_file() {
        let d = dir.display();
        return Err(format!("índice ausente em {d}: rode `rastro index {d}`").into());
    }
    Ok(Connection::open_with_flags(
        dir.join(".rastro/index.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?)
}

struct Sym {
    id: i64,
    kind: String,
    key: String,
    file: String,
    line: i64,
    end_line: i64,
}

/// Brief em Markdown de `symbol` (chave P10 ou nome sem escopo). Nunca traz código-fonte
/// (RB-004). Vários símbolos com o nome: lista as candidatas. Nenhum: `Err(NotFound)`.
pub fn brief(conn: &Connection, symbol: &str) -> Result<String> {
    let symbol = symbol.trim();
    let cols = "SELECT id, kind, key, file, line, end_line FROM symbols";
    let mut found = syms(
        conn,
        &format!("{cols} WHERE key = ?1 COLLATE NOCASE"),
        symbol,
    )?;
    if found.is_empty() {
        found = syms(
            conn,
            &format!("{cols} WHERE name = ?1 COLLATE NOCASE"),
            symbol,
        )?;
    }
    let s = match found.len() {
        0 => return external(conn, symbol),
        1 => found.remove(0),
        n => {
            let mut out =
                format!("# {symbol}: {n} candidatas\n\nUse a chave para escolher uma.\n\n");
            let items = found
                .iter()
                .map(|s| format!("`{}` ({}, {}:{})", s.key, s.kind, s.file, s.line));
            section(&mut out, "Candidatas", items);
            return Ok(cap(out));
        }
    };

    let mut out = format!(
        "# {}\n\n- tipo: {}\n- arquivo: {}\n- linhas: {}-{}\n",
        s.key, s.kind, s.file, s.line, s.end_line
    );
    let callers = rows(
        conn,
        "SELECT coalesce(s.key, '-'), f.path, e.line FROM edges e
         JOIN files f ON f.id = e.file LEFT JOIN symbols s ON s.id = e.src
         WHERE e.dst = ?1 AND e.kind IN ('call', 'execauto')
         ORDER BY f.path, e.line",
        params![s.key],
    )?;
    section(
        &mut out,
        "Chamado por",
        callers.iter().map(|(k, f, l)| format!("`{k}` ({f}:{l})")),
    );
    let used = rows(
        conn,
        "SELECT kind, dst, min(line) FROM edges
         WHERE src = ?1
            OR (src IS NULL AND kind = 'include' AND file = (SELECT id FROM files WHERE path = ?2))
         GROUP BY kind, dst ORDER BY kind, dst",
        params![s.id, s.file],
    )?;
    let mut by_kind: Vec<(String, Vec<String>)> = vec![];
    for (kind, dst, line) in used {
        let item = format!("`{dst}` (linha {line})");
        match by_kind.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, v)) => v.push(item),
            None => by_kind.push((kind, vec![item])),
        }
    }
    let label = |k: &str| match k {
        "call" => "Chama".to_string(),
        "table" => "Tabelas".into(),
        "field" => "Campos".into(),
        "param" => "Parâmetros MV_".into(),
        "execauto" => "ExecAuto".into(),
        "include" => "Includes".into(),
        other => format!("Usa ({other})"),
    };
    // Ordem fixa das seções do FR-001; tipos de regra local no fim.
    let order = ["call", "table", "field", "param", "execauto", "include"];
    by_kind.sort_by_key(|(k, _)| order.iter().position(|o| o == k).unwrap_or(order.len()));
    for (kind, items) in by_kind {
        section(&mut out, &label(&kind), items.into_iter());
    }
    let mut st = conn.prepare(
        "SELECT prefix, keys FROM warnings
         WHERE ',' || keys || ',' LIKE '%,' || ?1 || ',%' ORDER BY prefix",
    )?;
    let warns: Vec<String> = st
        .query_map([&s.key], |r| {
            Ok(format!(
                "colisão nos 10 primeiros caracteres `{}`: {}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?.replace(',', ", ")
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    section(&mut out, "Avisos", warns.into_iter());
    Ok(cap(out))
}

/// Brief de nome sem definição nos fontes, montado pelas arestas que chegam nele (D-012
/// FR-001). Sem aresta: `Err(NotFound)`.
fn external(conn: &Connection, symbol: &str) -> Result<String> {
    // As regras gravam `edges.dst` em maiúsculas: igualdade exata usa o índice `edges_dst`.
    let dst = symbol.to_uppercase();
    let edges = rows(
        conn,
        "SELECT e.kind, printf('`%s` (%s:%d)', coalesce(s.key, '-'), f.path, e.line), e.line
         FROM edges e JOIN files f ON f.id = e.file LEFT JOIN symbols s ON s.id = e.src
         WHERE e.dst = ?1 ORDER BY f.path, e.line",
        params![dst],
    )?;
    if edges.is_empty() {
        return Err(Box::new(NotFound(symbol.to_string())));
    }
    let mut out = format!("# {dst}: externo (não definido nos fontes indexados)\n");
    let title = |k: &str| match k {
        "call" | "execauto" => "Chamado por".to_string(),
        other => format!("Usado por ({other})"),
    };
    let mut by_title: Vec<(String, Vec<String>)> = vec![];
    for (kind, item, _) in edges {
        let t = title(&kind);
        match by_title.iter_mut().find(|(k, _)| *k == t) {
            Some((_, v)) => v.push(item),
            None => by_title.push((t, vec![item])),
        }
    }
    let order = ["call", "table", "field", "param", "include", "method"].map(title);
    by_title.sort_by_key(|(t, _)| order.iter().position(|o| o == t).unwrap_or(order.len()));
    for (t, mut items) in by_title {
        // `call` e `execauto` na mesma linha viram um item só.
        items.dedup();
        section(&mut out, &t, items.into_iter());
    }
    Ok(cap(out))
}

fn syms(conn: &Connection, sql: &str, arg: &str) -> Result<Vec<Sym>> {
    let mut st = conn.prepare(&format!("{sql} ORDER BY key, file, line"))?;
    let v = st
        .query_map([arg], |r| {
            Ok(Sym {
                id: r.get(0)?,
                kind: r.get(1)?,
                key: r.get(2)?,
                file: r.get(3)?,
                line: r.get(4)?,
                end_line: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

fn rows(
    conn: &Connection,
    sql: &str,
    p: impl rusqlite::Params,
) -> Result<Vec<(String, String, i64)>> {
    let mut st = conn.prepare(sql)?;
    let v = st
        .query_map(p, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

/// Seção com no máximo `MAX_ITENS`; vazia não aparece.
fn section(out: &mut String, title: &str, items: impl Iterator<Item = String>) {
    let items: Vec<String> = items.collect();
    if items.is_empty() {
        return;
    }
    let _ = write!(out, "\n## {title}\n\n");
    for i in items.iter().take(MAX_ITENS) {
        let _ = writeln!(out, "- {i}");
    }
    if items.len() > MAX_ITENS {
        let _ = writeln!(out, "- … e mais {}", items.len() - MAX_ITENS);
    }
}

/// Rede de segurança do FR-002 para caminhos muito longos.
fn cap(mut out: String) -> String {
    const TAIL: &str = "\n… (cortado no limite de tamanho)\n";
    if out.len() >= MAX_BYTES {
        let mut cut = MAX_BYTES - TAIL.len() - 1;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str(TAIL);
    }
    out
}

/// Busca `text` como frase FTS5 (aspas escapadas: pontuação não quebra a consulta) e,
/// depois, chamadas cujo nome começa com `text` (D-012 FR-003), tudo dentro de `limit`.
pub fn search(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    let phrase = format!("\"{}\"", text.replace('"', "\"\""));
    let hit = |r: &rusqlite::Row| {
        Ok(Hit {
            file: r.get(0)?,
            line: r.get(1)?,
            kind: r.get(2)?,
            text: r.get(3)?,
        })
    };
    let mut st = conn.prepare(
        "SELECT f.path, fts.line, fts.kind, fts.text FROM fts JOIN files f ON f.id = fts.file
         WHERE fts MATCH ?1 ORDER BY fts.rank, f.path, fts.line LIMIT ?2",
    )?;
    let mut v: Vec<Hit> = st
        .query_map(params![phrase, limit as i64], hit)?
        .collect::<rusqlite::Result<_>>()?;
    let prefix = text.trim().to_uppercase();
    if v.len() < limit && !prefix.is_empty() {
        // Faixa de prefixo sobre `edges.dst` (maiúsculas): usa o índice `edges_dst`.
        let mut st = conn.prepare(
            "SELECT f.path, e.line, 'call', e.dst FROM edges e JOIN files f ON f.id = e.file
             WHERE e.dst >= ?1 AND e.dst < ?1 || char(1114111) AND e.kind IN ('call', 'execauto')
             GROUP BY f.path, e.line, e.dst ORDER BY f.path, e.line, e.dst LIMIT ?2",
        )?;
        let rest = (limit - v.len()) as i64;
        for h in st.query_map(params![prefix, rest], hit)? {
            v.push(h?);
        }
    }
    Ok(v)
}

/// Compara os fontes de `dir` com `files.hash` e o hash de config com `meta` (FR-005).
pub fn fresh(dir: &Path) -> Result<Freshness> {
    let conn = open_any(dir)?;
    let (_, config) = crate::config(dir)?;
    let old: Option<String> = conn
        .query_row("SELECT v FROM meta WHERE k = 'config'", [], |r| r.get(0))
        .ok();
    let mut known: HashMap<String, String> = {
        let mut st = conn.prepare("SELECT path, hash FROM files")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut f = Freshness {
        config_changed: old.as_deref() != Some(config.as_str()),
        ..Default::default()
    };
    let mut list = vec![];
    crate::sources(dir, &mut list);
    for (path, _) in list {
        let rel = crate::rel(dir, &path);
        let hash = crate::hash(&std::fs::read(&path)?);
        match known.remove(&rel) {
            None => f.added.push(rel),
            Some(h) if h != hash => f.changed.push(rel),
            Some(_) => {}
        }
    }
    f.removed = known.into_keys().collect();
    f.removed.sort();
    Ok(f)
}
