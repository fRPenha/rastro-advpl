//! Índice SQLite (P11) em `<dir>/.rastro/index.db` (P13): símbolos com chave P10, arestas das
//! regras (P9), FTS5 sobre chaves e literais, avisos de colisão nos 10 primeiros caracteres.

use rastro_parser::FileIr;
use rastro_parser::ir::{Encoding, FuncKind, Scope};
use rastro_rules::Rules;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub mod dead;
pub mod dict;
pub mod doc;
pub mod grafo;
pub mod query;
pub mod uso;

fn tem_referencias_textuais(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'referencias_textuais')",
        [],
        |r| r.get(0),
    )
}

/// Fontes com diagnóstico de dispatch dinâmico fora das arestas legadas.
pub fn fontes_dinamicas_adicionais(conn: &Connection) -> rusqlite::Result<usize> {
    Ok(if crate::tem_referencias_textuais(conn)? {
        conn.query_row(
            "SELECT count(DISTINCT r.file) FROM referencias_textuais r
             WHERE r.kind = 'dinamico' AND NOT EXISTS
                (SELECT 1 FROM edges e WHERE e.file = r.file AND e.kind = 'dynamic')",
            [],
            |r| r.get::<_, i64>(0),
        )? as usize
    } else {
        0
    })
}

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Extensões de fonte (as mesmas do `bench`).
pub const EXTS: [&str; 6] = ["prw", "prx", "tlpp", "ch", "aph", "apw"];

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS files(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, hash TEXT NOT NULL,
  encoding TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS symbols(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL,
  key TEXT NOT NULL, scope TEXT NOT NULL, file TEXT NOT NULL, line INTEGER NOT NULL, end_line INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS symbols_key ON symbols(key);
CREATE INDEX IF NOT EXISTS symbols_file ON symbols(file);
CREATE TABLE IF NOT EXISTS edges(src INTEGER, dst TEXT NOT NULL, kind TEXT NOT NULL,
  file INTEGER NOT NULL, line INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS edges_dst ON edges(dst, kind);
CREATE INDEX IF NOT EXISTS edges_file ON edges(file);
CREATE INDEX IF NOT EXISTS edges_src ON edges(src);
CREATE TABLE IF NOT EXISTS referencias_textuais(file INTEGER NOT NULL, src INTEGER, line INTEGER NOT NULL,
  dst TEXT NOT NULL, kind TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS referencias_file ON referencias_textuais(file);
CREATE INDEX IF NOT EXISTS referencias_dst ON referencias_textuais(dst, kind);
CREATE INDEX IF NOT EXISTS referencias_src ON referencias_textuais(src, kind);
CREATE TABLE IF NOT EXISTS warnings(kind TEXT NOT NULL, prefix TEXT NOT NULL, keys TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS dict_attrs(symbol INTEGER NOT NULL, k TEXT NOT NULL, v TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS dict_attrs_symbol ON dict_attrs(symbol);
CREATE TABLE IF NOT EXISTS usage(file INTEGER NOT NULL, rotina TEXT NOT NULL, fonte TEXT, data TEXT);
CREATE INDEX IF NOT EXISTS usage_rotina ON usage(rotina);
CREATE TABLE IF NOT EXISTS docs(key TEXT NOT NULL, file TEXT NOT NULL, hash TEXT NOT NULL,
  modelo TEXT NOT NULL, texto TEXT NOT NULL, criado TEXT NOT NULL, PRIMARY KEY(key, file));
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(text, kind UNINDEXED, file UNINDEXED, line UNINDEXED,
  tokenize='trigram');
";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub new: usize,
    pub changed: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub symbols: usize,
    pub edges: usize,
    /// Linhas gravadas no banco nesta execução (0 = nada regravado).
    pub writes: u64,
    /// `prefixo: chave1, chave2`.
    pub warnings: Vec<String>,
    /// Registros por CSV do dicionário (`sx3.csv`, linhas), na ordem de `dict::FILES`.
    pub dict: Vec<(String, usize)>,
    /// Execuções no log de uso (`--uso`), se houver log.
    pub uso: Option<usize>,
    /// Linhas inválidas do log de uso: `uso.jsonl:2: linha inválida`.
    pub uso_avisos: Vec<String>,
}

/// Fontes sob `dir` em ordem estável. Não desce em pasta oculta (`.rastro`, `.git`, `.claude`
/// com worktrees que duplicariam os fontes) e respeita `.gitignore` e `.ignore`.
pub fn sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let walk = ignore::WalkBuilder::new(dir)
        .require_git(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .build();
    for e in walk {
        let Ok(e) = e else {
            eprintln!("aviso: diretório ilegível");
            continue;
        };
        if !e.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let ext = e
            .path()
            .extension()
            .and_then(|x| x.to_str())
            .map(str::to_lowercase);
        if let Some(ext) = ext.filter(|x| EXTS.contains(&x.as_str())) {
            out.push((e.into_path(), ext));
        }
    }
}

/// Regras base + `<dir>/.rastro/rules/*.toml`, e o texto de todas (entra no hash de config).
fn load_rules(dir: &Path) -> Result<(Rules, String)> {
    let mut rules = Rules::base();
    let mut text = rastro_rules::BASE.to_string();
    if let Ok(rd) = std::fs::read_dir(dir.join(".rastro/rules")) {
        let mut files: Vec<_> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for f in files {
            let src = std::fs::read_to_string(&f)?;
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            rules.extend(Rules::parse(&src).map_err(|e| format!("regra local {name}: {e}"))?);
            text.push_str(&src);
        }
    }
    Ok((rules, text))
}

/// Regras e hash de configuração (versão + schema + texto das regras): mudou, reindexa tudo.
fn config(dir: &Path) -> Result<(Rules, String)> {
    let (rules, text) = load_rules(dir)?;
    let v = format!("{}\n{SCHEMA}\n{text}", env!("CARGO_PKG_VERSION"));
    Ok((rules, hash(v.as_bytes())))
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Caminho relativo a `dir`, com `/`: é a chave de `files.path`.
fn rel(dir: &Path, path: &Path) -> String {
    path.strip_prefix(dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub fn index(dir: &Path) -> Result<Report> {
    index_dict(dir, None)
}

/// Indexa fontes e, se houver, o dicionário em CSV (D-008). Sem `dict`, reusa o diretório da
/// última execução (`meta 'dict'`).
pub fn index_dict(dir: &Path, dict: Option<&Path>) -> Result<Report> {
    index_full(dir, dict, None)
}

/// Caminho guardado em `meta` (`dict`, `uso`).
fn meta_path(conn: &Connection, k: &str) -> Option<PathBuf> {
    conn.query_row("SELECT v FROM meta WHERE k = ?1", [k], |r| {
        r.get::<_, String>(0)
    })
    .ok()
    .map(PathBuf::from)
}

/// Grava em `meta` o caminho canônico informado na linha de comando.
fn set_meta_path(tx: &Connection, k: &str, p: &Path) -> Result<PathBuf> {
    let p = std::fs::canonicalize(p).map_err(|e| format!("--{k} {}: {e}", p.display()))?;
    tx.execute(
        "INSERT OR REPLACE INTO meta(k, v) VALUES (?1, ?2)",
        params![k, p.to_string_lossy()],
    )?;
    Ok(p)
}

/// Fontes, dicionário (D-008) e log de uso real (D-009). Sem `dict` ou `uso`, reusa o caminho
/// da última execução.
pub fn index_full(dir: &Path, dict: Option<&Path>, uso: Option<&Path>) -> Result<Report> {
    let root = dir.join(".rastro");
    std::fs::create_dir_all(&root)?;
    let ignore = root.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n")?;
    }
    let (rules, config) = config(dir)?;

    let mut conn = Connection::open(root.join("index.db"))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.execute_batch(SCHEMA)?;
    let before = conn.total_changes();
    let tx = conn.transaction()?;

    // Versão, schema ou regras mudaram: tabelas recriadas (schema antigo não migra) e tudo
    // é reindexado.
    let old_config: Option<String> = tx
        .query_row("SELECT v FROM meta WHERE k = 'config'", [], |r| r.get(0))
        .ok();
    let rebuilt = old_config.as_deref() != Some(config.as_str());
    if rebuilt {
        for t in [
            "files",
            "symbols",
            "edges",
            "fts",
            "warnings",
            "referencias_textuais",
            "dict_attrs",
            "usage",
        ] {
            tx.execute(&format!("DROP TABLE {t}"), [])?;
        }
        tx.execute_batch(SCHEMA)?;
        tx.execute(
            "INSERT OR REPLACE INTO meta(k, v) VALUES ('config', ?1)",
            [&config],
        )?;
    }

    let mut known: HashMap<String, (i64, String)> = {
        let mut st = tx.prepare("SELECT path, id, hash FROM files")?;
        st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut rep = Report::default();
    let mut list = vec![];
    sources(dir, &mut list);
    for (path, _) in list {
        let rel = rel(dir, &path);
        let raw = match std::fs::read(&path) {
            Ok(b) => b,
            Err(err) => {
                eprintln!("aviso: leitura falhou ({err})");
                continue;
            }
        };
        let hash = hash(&raw);
        match known.remove(&rel) {
            None => rep.new += 1,
            Some((_, old)) if old == hash => {
                rep.unchanged += 1;
                continue;
            }
            Some((id, _)) => {
                rep.changed += 1;
                forget(&tx, id, &rel)?;
            }
        }
        let text = rastro_parser::decode(&raw).0;
        store(
            &tx,
            &rel,
            &hash,
            &rastro_parser::parse_bytes(&raw),
            &text,
            &rules,
        )?;
    }
    let dict = match dict {
        Some(d) => Some(set_meta_path(&tx, "dict", d)?),
        None => meta_path(&tx, "dict"),
    };
    for (kind, path, rel) in dict.as_deref().map(dict::list).unwrap_or_default() {
        let raw = std::fs::read(&path)?;
        let hash = hash(&raw);
        match known.remove(&rel) {
            None => rep.new += 1,
            Some((_, old)) if old == hash => {
                rep.unchanged += 1;
                continue;
            }
            Some((id, _)) => {
                rep.changed += 1;
                forget(&tx, id, &rel)?;
            }
        }
        let (_, enc) = rastro_parser::decode(&raw);
        tx.execute(
            "INSERT INTO files(path, hash, encoding) VALUES (?1, ?2, ?3)",
            params![rel, hash, enc_name(enc)],
        )?;
        dict::store(&tx, kind, &rel, tx.last_insert_rowid(), &raw, &rules)?;
    }
    let uso = match uso {
        Some(u) => Some(set_meta_path(&tx, "uso", u)?),
        None => meta_path(&tx, "uso"),
    };
    // Log que sumiu do disco: sai do índice (fica em `known`).
    if let Some((path, rel)) = uso.as_deref().and_then(uso::file) {
        let raw = std::fs::read(&path)?;
        let hash = hash(&raw);
        let fresh = match known.remove(&rel) {
            None => {
                rep.new += 1;
                true
            }
            Some((_, old)) if old == hash => {
                rep.unchanged += 1;
                false
            }
            Some((id, _)) => {
                rep.changed += 1;
                forget(&tx, id, &rel)?;
                true
            }
        };
        if fresh {
            tx.execute(
                "INSERT INTO files(path, hash, encoding) VALUES (?1, ?2, 'utf8')",
                params![rel, hash],
            )?;
            rep.uso_avisos = uso::store(&tx, tx.last_insert_rowid(), &rel, &raw)?;
        }
    }
    for (rel, (id, _)) in &known {
        rep.removed += 1;
        forget(&tx, *id, rel)?;
    }
    if rep.new + rep.changed + rep.removed > 0 {
        // Menu pode citar a User Function sem `U_`; roda depois dos fontes para valer também
        // quando só o fonte mudou.
        tx.execute(
            "UPDATE edges SET dst = 'U_' || dst WHERE kind = 'menu' AND dst NOT LIKE 'U\\_%' ESCAPE '\\'
               AND EXISTS (SELECT 1 FROM symbols s WHERE s.kind = 'user' AND s.key = 'U_' || edges.dst)",
            [],
        )?;
        tx.execute(
            "UPDATE usage SET rotina = 'U_' || rotina WHERE rotina NOT LIKE 'U\\_%' ESCAPE '\\'
               AND EXISTS (SELECT 1 FROM symbols s WHERE s.kind = 'user' AND s.key = 'U_' || usage.rotina)",
            [],
        )?;
        tx.execute("DELETE FROM warnings", [])?;
        // Protheus guarda só 10 caracteres do nome compilado: `U_` conta.
        tx.execute(
            "INSERT INTO warnings(kind, prefix, keys)
             SELECT 'colisao10', substr(key, 1, 10), group_concat(DISTINCT key)
             FROM symbols WHERE scope = 'global' GROUP BY substr(key, 1, 10)
             HAVING count(DISTINCT key) > 1",
            [],
        )?;
    }
    tx.commit()?;
    rep.writes = conn.total_changes() - before;
    if rebuilt && old_config.is_some() {
        // Devolve ao disco as páginas do índice anterior.
        conn.execute_batch("VACUUM")?;
    }
    let count = |t: &str| -> rusqlite::Result<i64> {
        conn.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
    };
    rep.symbols = count("symbols")? as usize;
    rep.edges = count("edges")? as usize;
    let mut st = conn.prepare(
        "SELECT substr(f.path, 6), (SELECT count(*) FROM symbols s
           WHERE s.file = f.path AND s.kind <> 'expr')
         FROM files f WHERE f.path LIKE 'dict:%' ORDER BY f.path",
    )?;
    rep.dict = st
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?
        .collect::<rusqlite::Result<_>>()?;
    let n = count("usage")? as usize;
    rep.uso = conn
        .query_row(
            "SELECT 1 FROM files WHERE path LIKE 'uso:%'",
            [],
            |_| Ok(()),
        )
        .is_ok()
        .then_some(n);
    let mut st = conn.prepare("SELECT prefix, keys FROM warnings ORDER BY prefix")?;
    rep.warnings = st
        .query_map([], |r| {
            Ok(format!(
                "{}: {}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?.replace(',', ", ")
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rep)
}

fn forget(tx: &Connection, id: i64, rel: &str) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM dict_attrs WHERE symbol IN (SELECT id FROM symbols WHERE file = ?1)",
        [rel],
    )?;
    for t in [
        "files WHERE id",
        "edges WHERE file",
        "referencias_textuais WHERE file",
        "fts WHERE file",
        "usage WHERE file",
    ] {
        tx.execute(&format!("DELETE FROM {t} = ?1"), [id])?;
    }
    tx.execute("DELETE FROM symbols WHERE file = ?1", [rel])?;
    Ok(())
}

/// Chave P10: `U_NOME` para User Function, `NOME@arquivo` para Static, `CLASSE:METODO` para
/// método; o resto é o nome global.
fn key_scope(name: &str, kind: FuncKind, scope: &Scope, rel: &str) -> (String, String) {
    match (kind, scope) {
        (_, Scope::Class(c)) => (format!("{c}:{name}"), format!("class:{c}")),
        (FuncKind::Static, _) => (format!("{name}@{rel}"), format!("file:{rel}")),
        (FuncKind::User, _) => (format!("U_{name}"), "global".into()),
        _ => (name.to_string(), "global".into()),
    }
}

fn store(
    tx: &Connection,
    rel: &str,
    hash: &str,
    ir: &FileIr,
    text: &str,
    rules: &Rules,
) -> Result<()> {
    let enc = enc_name(ir.encoding);
    tx.execute(
        "INSERT INTO files(path, hash, encoding) VALUES (?1, ?2, ?3)",
        params![rel, hash, enc],
    )?;
    // `edges.file` e `fts.file` guardam `files.id`: o caminho repetido pesava ~1/3 do banco.
    let fid = tx.last_insert_rowid();
    let mut sym = tx.prepare_cached(
        "INSERT INTO symbols(kind, name, key, scope, file, line, end_line)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let mut fts =
        tx.prepare_cached("INSERT INTO fts(text, kind, file, line) VALUES (?1, ?2, ?3, ?4)")?;
    for c in &ir.classes {
        sym.execute(params![
            "class", c.name, c.name, "global", rel, c.line, c.end_line
        ])?;
        fts.execute(params![c.name, "symbol", fid, c.line])?;
    }
    let mut ids = Vec::with_capacity(ir.functions.len());
    let mut statics = HashMap::new();
    for f in &ir.functions {
        let (key, scope) = key_scope(&f.name, f.kind, &f.scope, rel);
        let kind = serde_kind(f.kind);
        sym.execute(params![kind, f.name, key, scope, rel, f.line, f.end_line])?;
        ids.push(tx.last_insert_rowid());
        fts.execute(params![key, "symbol", fid, f.line])?;
        if f.kind == FuncKind::Static {
            statics.insert(f.name.as_str(), key);
        }
    }
    if !ir.menu_texto.is_empty() || !ir.execblock_compostos.is_empty() {
        let mut refs = tx.prepare_cached(
            "INSERT INTO referencias_textuais(file, src, line, dst, kind) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for r in &ir.menu_texto {
            let key = if r.execblock && !r.nome.starts_with("U_") {
                format!("U_{}", r.nome)
            } else {
                r.nome.clone()
            };
            let kind = if r.execblock { "execblock" } else { "nome" };
            refs.execute(params![fid, r.chamador.map(|i| ids[i]), r.linha, key, kind])?;
        }
        for &(src, linha) in &ir.execblock_compostos {
            // O diagnóstico fica fora do grafo para preservar as arestas legadas.
            refs.execute(params![fid, src.map(|i| ids[i]), linha, "", "dinamico"])?;
        }
    }
    let mut gravados = std::collections::HashSet::new();
    for s in &ir.strings {
        fts.execute(params![s.value, "string", fid, s.line])?;
        gravados.insert((s.line, s.value.as_str()));
    }
    // D-013: cada linha aparada com 3+ caracteres, para busca por trecho (trigram).
    for (n, l) in text.lines().enumerate() {
        let (l, n) = (l.trim(), n as u32 + 1);
        if l.chars().count() >= 3 && !gravados.contains(&(n, l)) {
            fts.execute(params![l, "code", fid, n])?;
        }
    }
    let mut edge = tx.prepare_cached(
        "INSERT INTO edges(src, dst, kind, file, line) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for e in rules.apply(ir) {
        // FR-008: Static do mesmo arquivo antes do global.
        let dst = match statics.get(e.dst.as_str()) {
            Some(k) if e.kind == "call" || e.kind == "execauto" => k.as_str(),
            _ => e.dst.as_str(),
        };
        let src = e.src.map(|i| ids[i]);
        edge.execute(params![src, dst, e.kind, fid, e.line])?;
    }
    Ok(())
}

fn enc_name(e: Encoding) -> &'static str {
    match e {
        Encoding::Utf8 => "utf8",
        Encoding::Cp1252 => "cp1252",
    }
}

fn serde_kind(k: FuncKind) -> &'static str {
    match k {
        FuncKind::Function => "function",
        FuncKind::Static => "static",
        FuncKind::User => "user",
        FuncKind::Main => "main",
        FuncKind::Method => "method",
        FuncKind::WsMethod => "ws_method",
    }
}
