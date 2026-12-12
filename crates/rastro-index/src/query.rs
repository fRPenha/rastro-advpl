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
    /// Símbolo do mesmo arquivo cujo intervalo contém a linha, o menor (D-013 FR-003).
    pub dono: Option<Dono>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dono {
    pub id: i64,
    pub key: String,
    pub kind: String,
}

/// Trecho mínimo do tokenizer trigram (D-013 FR-002).
pub const MIN_BUSCA: usize = 3;

impl Hit {
    /// `arquivo:linha  tipo  texto  (em CHAVE)`: formato do `rastro search` e do MCP.
    pub fn linha(&self) -> String {
        let t = self.text.replace(['\r', '\n'], " ");
        let em = self
            .dono
            .as_ref()
            .map(|d| format!("  (em {})", d.key))
            .unwrap_or_default();
        format!("{}:{}  {}  {t}{em}", self.file, self.line, self.kind)
    }
}

/// `LEFT JOIN` da dona de `(f.path, <linha>)`.
const DONO: &str = "LEFT JOIN symbols s ON s.id = (SELECT id FROM symbols
  WHERE file = f.path AND line <= LINHA AND end_line >= LINHA ORDER BY end_line - line, id LIMIT 1)";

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
    // Schema 0.1.0 não tem `files.id` (D-012 T4) nem `dict_attrs` (D-008): consulta
    // falharia com erro de SQL.
    if conn.prepare("SELECT id FROM files LIMIT 0").is_err()
        || conn
            .prepare("SELECT symbol FROM dict_attrs LIMIT 0")
            .is_err()
    {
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
        // Uma linha da SX6 por filial: brief único do parâmetro, sem lista de candidatas.
        _ if found.iter().all(|c| c.kind == "sx6") => return param_brief(conn, &found),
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

    if s.file.starts_with("dict:") {
        return dict_brief(conn, &s);
    }
    let mut out = format!(
        "# {}\n\n- tipo: {}\n- arquivo: {}\n- linhas: {}-{}\n",
        s.key, s.kind, s.file, s.line, s.end_line
    );
    let callers = rows(
        conn,
        "SELECT coalesce(s.key, '-'), f.path, e.line FROM edges e
         JOIN files f ON f.id = e.file LEFT JOIN symbols s ON s.id = e.src
         WHERE e.dst = ?1 AND e.kind IN ('call', 'execauto')
         ORDER BY f.path NOT LIKE 'dict:%', f.path, e.line",
        params![s.key],
    )?;
    section(
        &mut out,
        "Chamado por",
        callers.iter().map(|(k, f, l)| format!("`{k}` ({f}:{l})")),
    );
    referencias_textuais(conn, &s, &mut out)?;
    let menu = rows(
        conn,
        "SELECT s.key, f.path, e.line FROM edges e
         JOIN files f ON f.id = e.file JOIN symbols s ON s.id = e.src
         WHERE e.dst = ?1 AND e.kind = 'menu' ORDER BY f.path, e.line",
        params![s.key.to_uppercase()],
    )?;
    section(
        &mut out,
        "Menu",
        menu.iter().map(|(k, f, l)| format!("`{k}` ({f}:{l})")),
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

fn referencias_textuais(conn: &Connection, s: &Sym, out: &mut String) -> Result<()> {
    let tem_tabela = crate::tem_referencias_textuais(conn)?;
    let extras = if tem_tabela {
        conn.query_row(
            "SELECT count(*) FROM referencias_textuais WHERE src = ?1 AND kind = 'dinamico'",
            [s.id],
            |r| r.get::<_, i64>(0),
        )?
    } else {
        0
    };
    let dinamicas = extras
        + conn.query_row(
            "SELECT count(*) FROM edges WHERE src = ?1 AND kind = 'dynamic'",
            [s.id],
            |r| r.get::<_, i64>(0),
        )?;
    if dinamicas > 0 {
        let _ = writeln!(
            out,
            "\nAviso: {dinamicas} chamadas dinâmicas com destino não resolvido."
        );
    }
    if !tem_tabela {
        return Ok(());
    }
    for (kind, titulo) in [
        ("execblock", "Referenciado por texto"),
        ("nome", "Nome em ação de menu (baixa certeza)"),
    ] {
        let refs = rows(
            conn,
            "SELECT coalesce(origem.key, '-'), f.path, r.line
         FROM referencias_textuais r JOIN files f ON f.id = r.file
         LEFT JOIN symbols origem ON origem.id = r.src
         JOIN symbols alvo ON alvo.id = ?1 AND alvo.scope = 'global'
         WHERE r.kind = ?2 AND r.dst = alvo.key
           AND (r.kind = 'nome' OR alvo.kind = 'user')
           AND (SELECT count(*) FROM symbols s WHERE s.key = r.dst) = 1
         AND NOT EXISTS (SELECT 1 FROM warnings w WHERE w.kind = 'colisao10'
                         AND w.prefix = substr(alvo.key, 1, 10))
         ORDER BY f.path, r.line, origem.key",
            params![s.id, kind],
        )?;
        section(
            out,
            titulo,
            refs.into_iter().map(|(k, f, l)| format!("`{k}` ({f}:{l})")),
        );
    }
    Ok(())
}

/// Brief de nome sem definição nos fontes, montado pelas arestas que chegam nele (D-012
/// FR-001). Sem aresta: `Err(NotFound)`.
fn external(conn: &Connection, symbol: &str) -> Result<String> {
    // As regras gravam `edges.dst` em maiúsculas: igualdade exata usa o índice `edges_dst`.
    let dst = symbol.to_uppercase();
    let edges = incoming(conn, &dst)?;
    if edges.is_empty() {
        return Err(Box::new(NotFound(symbol.to_string())));
    }
    let mut out = format!("# {dst}: externo (não definido nos fontes indexados)\n");
    usage(&mut out, edges);
    Ok(cap(out))
}

/// Seções de uso a partir das arestas `(kind, item, linha)` que chegam num nome.
fn usage(out: &mut String, edges: Vec<(String, String, i64)>) {
    let title = |k: &str| match k {
        "call" | "execauto" => "Chamado por".to_string(),
        "menu" => "Menu".to_string(),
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
        section(out, &t, items.into_iter());
    }
}

/// Arestas que chegam em `dst`, já no formato de item do brief.
fn incoming(conn: &Connection, dst: &str) -> Result<Vec<(String, String, i64)>> {
    rows(
        conn,
        "SELECT e.kind, printf('`%s` (%s:%d)', coalesce(s.key, '-'), f.path, e.line), e.line
         FROM edges e JOIN files f ON f.id = e.file LEFT JOIN symbols s ON s.id = e.src
         WHERE e.dst = ?1 ORDER BY f.path NOT LIKE 'dict:%', f.path, e.line",
        params![dst],
    )
}

/// Brief de símbolo do dicionário (D-008): atributos do CSV, índices, campos, gatilhos e
/// relacionamentos ligados a ele, e o uso nos fontes.
fn dict_brief(conn: &Connection, s: &Sym) -> Result<String> {
    let what = match s.kind.as_str() {
        "sx2" => "tabela (SX2)",
        "sx3" => "campo (SX3)",
        "six" => "índice (SIX)",
        "sx6" => "parâmetro (SX6)",
        "sx7" => "gatilho (SX7)",
        "sx9" => "relacionamento (SX9)",
        "menu" => "item de menu",
        _ => "expressão do dicionário",
    };
    let mut out = format!(
        "# {}\n\n- tipo: {what}\n- origem: {}:{}\n",
        s.key, s.file, s.line
    );
    let mut st = conn.prepare("SELECT k, v FROM dict_attrs WHERE symbol = ?1 ORDER BY rowid")?;
    let attrs: Vec<(String, String)> = st
        .query_map([s.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (k, v) in attrs {
        let _ = writeln!(out, "- {k}: {}", short(v));
    }
    let list = |sql: &str| rows(conn, sql, params![s.key]);
    let item = |(k, v, _): &(String, String, i64)| format!("`{k}`: {v}");
    match s.kind.as_str() {
        "sx2" => {
            let n: i64 = conn.query_row(
                "SELECT count(*) FROM symbols WHERE kind = 'sx3' AND scope = ?1",
                [&s.key],
                |r| r.get(0),
            )?;
            let _ = writeln!(out, "- campos (SX3): {n}");
            let idx = list(
                "SELECT s.key, coalesce(a.v, ''), s.line FROM symbols s
                 LEFT JOIN dict_attrs a ON a.symbol = s.id AND a.k = 'CHAVE'
                 WHERE s.kind = 'six' AND s.name = ?1 ORDER BY s.key",
            )?;
            section(&mut out, "Índices", idx.iter().map(item));
            let rel = list(
                "SELECT s.key, coalesce(group_concat(a.k || '=' || a.v, ', '), ''), s.line
                 FROM symbols s LEFT JOIN dict_attrs a ON a.symbol = s.id
                   AND a.k IN ('X9_EXPDOM', 'X9_EXPCDOM')
                 WHERE s.kind = 'sx9' AND (s.name = ?1 OR s.scope = ?1)
                 GROUP BY s.id ORDER BY s.key",
            )?;
            section(&mut out, "Relacionamentos (SX9)", rel.iter().map(item));
        }
        "sx3" => {
            let trig = list(
                "SELECT s.key, coalesce(group_concat(a.k || '=' || a.v, ', '), ''), s.line
                 FROM symbols s LEFT JOIN dict_attrs a ON a.symbol = s.id
                   AND a.k IN ('X7_REGRA', 'X7_CDOMIN')
                 WHERE s.kind = 'sx7' AND s.name = ?1 GROUP BY s.id ORDER BY s.key",
            )?;
            section(&mut out, "Gatilhos (SX7)", trig.iter().map(item));
        }
        _ => {}
    }
    if ["sx2", "sx3", "sx6"].contains(&s.kind.as_str()) {
        // Os fontes citam o nome sem filial: `MV_X@01` é usado como `MV_X`.
        let name = s.key.split('@').next().unwrap_or(&s.key).to_uppercase();
        usage(&mut out, incoming(conn, &name)?);
    }
    Ok(cap(out))
}

/// Valor longo (expressão, descrição) é cortado: o brief não é cópia do dicionário.
fn short(v: String) -> String {
    let v = match v.char_indices().nth(120) {
        Some((i, _)) => format!("{}…", &v[..i]),
        None => v,
    };
    v.replace('\n', " ")
}

/// Parâmetro com uma linha por filial (`MV_X@01`, `MV_X@02`...): atributos da primeira
/// linha e o conteúdo agrupado por valor.
fn param_brief(conn: &Connection, found: &[Sym]) -> Result<String> {
    let first = &found[0];
    let name = first
        .key
        .split('@')
        .next()
        .unwrap_or(&first.key)
        .to_uppercase();
    let mut out = format!(
        "# {name}\n\n- tipo: parâmetro (SX6)\n- origem: {}\n- linhas: {} (uma por filial; \
         use `{name}@<filial>` para ver uma)\n",
        first.file,
        found.len()
    );
    let attrs = rows(
        conn,
        "SELECT k, v, 0 FROM dict_attrs
         WHERE symbol = ?1 AND k IN ('X6_TIPO', 'X6_DESCRIC') ORDER BY rowid",
        params![first.id],
    )?;
    for (k, v, _) in attrs {
        let _ = writeln!(out, "- {k}: {}", short(v));
    }
    let by_value = rows(
        conn,
        "SELECT coalesce(c.v, ''), group_concat(
                  CASE WHEN instr(s.key, '@') > 0 THEN substr(s.key, instr(s.key, '@') + 1)
                       ELSE '(sem filial)' END, ', '), count(*)
         FROM symbols s LEFT JOIN dict_attrs c ON c.symbol = s.id AND c.k = 'X6_CONTEUD'
         WHERE s.kind = 'sx6' AND s.name = ?1 COLLATE NOCASE
         GROUP BY 1 ORDER BY 3 DESC, 1",
        params![name],
    )?;
    section(
        &mut out,
        "Conteúdo por filial",
        by_value
            .into_iter()
            .map(|(v, fils, n)| format!("`{}` em {n}: {}", short(v), short(fils))),
    );
    usage(&mut out, incoming(conn, &name)?);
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

/// Linha `(path, line, kind, text, s.id, s.key, s.kind)` vira `Hit`.
fn hit(r: &rusqlite::Row) -> rusqlite::Result<Hit> {
    Ok(Hit {
        file: r.get(0)?,
        line: r.get(1)?,
        kind: r.get(2)?,
        text: r.get(3)?,
        dono: match r.get::<_, Option<i64>>(4)? {
            Some(id) => Some(Dono {
                id,
                key: r.get(5)?,
                kind: r.get(6)?,
            }),
            None => None,
        },
    })
}

/// Todas as linhas do FTS com a dona, para a busca do site estático (D-013 FR-006).
/// Sem `com_code`, fica de fora `kind = 'code'` (corpo das funções).
pub fn linhas_fts(conn: &Connection, com_code: bool) -> Result<Vec<Hit>> {
    let mut st = conn.prepare(&format!(
        "SELECT f.path, fts.line, fts.kind, fts.text, s.id, s.key, s.kind
         FROM fts JOIN files f ON f.id = fts.file {}
         WHERE ?1 OR fts.kind <> 'code' ORDER BY f.path, fts.line",
        DONO.replace("LINHA", "fts.line")
    ))?;
    let v = st
        .query_map([com_code], hit)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

/// Busca `text` como frase FTS5 trigram (substring sem diferença de caixa; aspas escapadas)
/// e, depois, chamadas cujo nome começa com `text` (D-012 FR-003), tudo dentro de `limit`.
/// Menos de `MIN_BUSCA` caracteres: vazio (D-013 FR-002).
pub fn search(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    if text.trim().chars().count() < MIN_BUSCA {
        return Ok(vec![]);
    }
    let mut hits = search_text(conn, text, limit)?;
    if hits.len() < limit {
        hits.extend(search_calls(conn, text, limit - hits.len())?);
    }
    Ok(hits)
}

/// Ocorrências textuais ordenadas por relevância FTS.
pub fn search_text(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    let phrase = format!("\"{}\"", text.replace('"', "\"\""));
    let mut st = conn.prepare(&format!(
        "SELECT f.path, fts.line, fts.kind, fts.text, s.id, s.key, s.kind
         FROM fts JOIN files f ON f.id = fts.file {}
         WHERE fts MATCH ?1 ORDER BY fts.rank, f.path, fts.line LIMIT ?2",
        DONO.replace("LINHA", "fts.line")
    ))?;
    let v: Vec<Hit> = st
        .query_map(params![phrase, limit as i64], hit)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

/// Chamadas por prefixo, com limite independente das ocorrências textuais.
pub fn search_calls(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    let prefix = text.trim().to_uppercase();
    // Faixa de prefixo sobre `edges.dst` (maiúsculas): usa o índice `edges_dst`.
    let mut st = conn.prepare(&format!(
        "SELECT f.path, e.line, 'call', e.dst, s.id, s.key, s.kind
             FROM edges e JOIN files f ON f.id = e.file {}
             WHERE e.dst >= ?1 AND e.dst < ?1 || char(1114111) AND e.kind IN ('call', 'execauto')
             GROUP BY f.path, e.line, e.dst ORDER BY f.path, e.line, e.dst LIMIT ?2",
        DONO.replace("LINHA", "e.line")
    ))?;
    Ok(st
        .query_map(params![prefix, limit as i64], hit)?
        .collect::<rusqlite::Result<_>>()?)
}

/// Símbolo do índice, para listas e para o painel (D-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simbolo {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub key: String,
    pub file: String,
    pub line: i64,
    pub end_line: i64,
}

/// Todos os símbolos (ordem: chave, arquivo, linha) ou só o de `id`.
pub fn simbolos(conn: &Connection, id: Option<i64>) -> Result<Vec<Simbolo>> {
    let mut st = conn.prepare(
        "SELECT id, kind, name, key, file, line, end_line FROM symbols
         WHERE ?1 IS NULL OR id = ?1 ORDER BY key, file, line",
    )?;
    let v = st
        .query_map([id], |r| {
            Ok(Simbolo {
                id: r.get(0)?,
                kind: r.get(1)?,
                name: r.get(2)?,
                key: r.get(3)?,
                file: r.get(4)?,
                line: r.get(5)?,
                end_line: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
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
    let dict: Option<String> = conn
        .query_row("SELECT v FROM meta WHERE k = 'dict'", [], |r| r.get(0))
        .ok();
    for (_, path, rel) in dict
        .map(|d| crate::dict::list(Path::new(&d)))
        .unwrap_or_default()
    {
        let hash = crate::hash(&std::fs::read(&path)?);
        match known.remove(&rel) {
            None => f.added.push(rel),
            Some(h) if h != hash => f.changed.push(rel),
            Some(_) => {}
        }
    }
    let uso: Option<String> = conn
        .query_row("SELECT v FROM meta WHERE k = 'uso'", [], |r| r.get(0))
        .ok();
    if let Some((path, rel)) = uso.and_then(|u| crate::uso::file(Path::new(&u))) {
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
