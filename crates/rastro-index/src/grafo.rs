//! Perguntas de grafo (D-014): impacto em N níveis, caminho mais curto e símbolos centrais.

use crate::query::NotFound;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, VecDeque};
use std::fmt::Write;

#[derive(Debug)]
pub struct Item {
    pub nivel: i64,
    pub key: String,
    pub kind: String,
    pub file: String,
    pub line: i64,
}

#[derive(Debug)]
pub struct Impacto {
    pub alvo: String,
    pub niveis: i64,
    /// Ordem: nível, arquivo e linha.
    pub itens: Vec<Item>,
    /// Fontes com aresta `dynamic`: o resultado pode estar incompleto (FR-004).
    pub dinamicos: usize,
}

#[derive(Debug)]
pub struct Salto {
    pub de: String,
    pub para: String,
    pub file: String,
    pub line: i64,
}

#[derive(Debug)]
pub struct Hub {
    pub key: String,
    pub kind: String,
    pub file: String,
    pub line: i64,
    pub chamadores: i64,
    pub chamadas: i64,
}

/// Chave do alvo como o `brief` resolve (FR-003): key, depois name. Várias: erro com a lista.
/// Nenhuma: o texto em maiúsculas (função padrão, tabela, campo, `MV_`).
fn resolver(conn: &Connection, alvo: &str) -> crate::Result<String> {
    let alvo = alvo.trim();
    let busca = |col: &str| -> crate::Result<Vec<(String, String, String, i64)>> {
        let mut st = conn.prepare(&format!(
            "SELECT key, kind, file, line FROM symbols WHERE {col} = ?1 COLLATE NOCASE
              ORDER BY key, file, line"
        ))?;
        let v = st
            .query_map([alvo], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    };
    let mut c = busca("key")?;
    // Tabela, campo ou `MV_` sem SX: a aresta vale antes de um name igual (relação SX9).
    if c.is_empty()
        && conn
            .query_row(
                "SELECT 1 FROM edges WHERE dst = ?1 LIMIT 1",
                [alvo.to_uppercase()],
                |_| Ok(()),
            )
            .optional()?
            .is_some()
    {
        return Ok(alvo.to_uppercase());
    }
    if c.is_empty() {
        c = busca("name")?;
    }
    c.dedup_by(|a, b| a.0 == b.0);
    match &c[..] {
        [] => Ok(alvo.to_uppercase()),
        [(k, ..)] => Ok(k.clone()),
        // Uma linha da SX6 por filial: as arestas apontam para o nome do parâmetro.
        v if v.iter().all(|s| s.1 == "sx6") => Ok(alvo.to_uppercase()),
        v => {
            let l: Vec<String> = v
                .iter()
                .map(|(k, kind, f, l)| format!("`{k}` ({kind}, {f}:{l})"))
                .collect();
            Err(format!(
                "{alvo}: {} candidatas; use a chave.\n{}",
                v.len(),
                l.join("\n")
            )
            .into())
        }
    }
}

/// Quem é afetado por mudar `alvo`, por nível (FR-001, D14-1). Alvo sem símbolo nem
/// aresta: `Err(NotFound)`.
pub fn impacto(conn: &Connection, alvo: &str, niveis: i64) -> crate::Result<Impacto> {
    let key = resolver(conn, alvo)?;
    let mut st = conn.prepare(
        "WITH RECURSIVE imp(id, nivel) AS (
           SELECT DISTINCT e.src, 1 FROM edges e
            WHERE e.dst = ?1 AND e.src IS NOT NULL AND e.kind <> 'include'
           UNION
           SELECT e.src, i.nivel + 1 FROM imp i
             JOIN symbols s ON s.id = i.id
             JOIN edges e ON e.dst = s.key AND e.kind IN ('call', 'execauto', 'menu')
            WHERE i.nivel < ?2 AND e.src IS NOT NULL)
         SELECT s.key, s.kind, s.file, s.line, min(nivel) FROM imp JOIN symbols s ON s.id = imp.id
          WHERE s.key <> ?1
          GROUP BY imp.id ORDER BY 5, s.file, s.line",
    )?;
    let itens: Vec<Item> = st
        .query_map(params![key, niveis.max(1)], |r| {
            Ok(Item {
                key: r.get(0)?,
                kind: r.get(1)?,
                file: r.get(2)?,
                line: r.get(3)?,
                nivel: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    if itens.is_empty()
        && conn
            .query_row("SELECT 1 FROM symbols WHERE key = ?1", [&key], |_| Ok(()))
            .optional()?
            .is_none()
    {
        return Err(Box::new(NotFound(alvo.trim().to_string())));
    }
    let dinamicos: i64 = conn.query_row(
        "SELECT count(DISTINCT file) FROM edges WHERE kind = 'dynamic'",
        [],
        |r| r.get(0),
    )?;
    Ok(Impacto {
        alvo: key,
        niveis: niveis.max(1),
        itens,
        dinamicos: dinamicos as usize,
    })
}

/// Markdown por nível; `limit` por nível (0 = todos), sempre com o total (FR-002).
pub fn impacto_text(i: &Impacto, limit: usize) -> String {
    let mut out = format!(
        "# Impacto de `{}`: {} símbolo(s) em até {} nível(is)\n",
        i.alvo,
        i.itens.len(),
        i.niveis
    );
    if i.itens.is_empty() {
        out += "\nNenhum símbolo usa o alvo.\n";
    }
    for n in 1..=i.niveis {
        let v: Vec<&Item> = i.itens.iter().filter(|x| x.nivel == n).collect();
        if v.is_empty() {
            continue;
        }
        let _ = write!(out, "\n## Nível {n} ({})\n\n", v.len());
        for x in cortar(&v, limit) {
            let _ = writeln!(out, "- `{}` ({}, {}:{})", x.key, x.kind, x.file, x.line);
        }
        mais(&mut out, v.len(), limit);
    }
    if i.dinamicos > 0 {
        let _ = write!(
            out,
            "\nAviso: {} fonte(s) com chamada dinâmica; o impacto pode estar incompleto.\n",
            i.dinamicos
        );
    }
    out
}

/// Uma linha JSON por item `{nivel, chave, tipo, arquivo, linha}`, com o mesmo corte por nível.
/// A última linha é o resumo `{total, mostrados, limite, por_nivel, fontes_dinamicas}`.
pub fn impacto_json(i: &Impacto, limit: usize) -> String {
    let mut out = String::new();
    let mut mostrados = 0;
    let mut por_nivel = vec![];
    for n in 1..=i.niveis {
        let v: Vec<&Item> = i.itens.iter().filter(|x| x.nivel == n).collect();
        let c = cortar(&v, limit);
        for x in c {
            out += &serde_json::json!({
                "nivel": x.nivel, "chave": x.key, "tipo": x.kind, "arquivo": x.file, "linha": x.line,
            })
            .to_string();
            out.push('\n');
        }
        mostrados += c.len();
        por_nivel.push(serde_json::json!({"nivel": n, "total": v.len(), "mostrados": c.len()}));
    }
    // Última linha sempre presente: quem lê o JSON sabe se houve corte (benchmark, lacuna 6).
    out += &serde_json::json!({
        "total": i.itens.len(), "mostrados": mostrados, "limite": limit,
        "por_nivel": por_nivel, "fontes_dinamicas": i.dinamicos,
    })
    .to_string();
    out.push('\n');
    out
}

fn cortar<T>(v: &[T], limit: usize) -> &[T] {
    &v[..if limit == 0 {
        v.len()
    } else {
        v.len().min(limit)
    }]
}

fn mais(out: &mut String, total: usize, limit: usize) {
    if limit > 0 && total > limit {
        let _ = writeln!(out, "- … e mais {} (use --limit 0)", total - limit);
    }
}

/// Caminho mais curto de chamadas de `a` até `b`, em até `max` saltos (FR-005, D14-2).
/// `a` precisa ser símbolo do índice; `b` pode ser externo (tabela, campo, `MV_`).
pub fn caminho(
    conn: &Connection,
    a: &str,
    b: &str,
    max: usize,
) -> crate::Result<Option<Vec<Salto>>> {
    let ka = resolver(conn, a)?;
    let kb = resolver(conn, b)?;
    let inicio: Vec<i64> = conn
        .prepare("SELECT id FROM symbols WHERE key = ?1")?
        .query_map([&ka], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if inicio.is_empty() {
        return Err(Box::new(NotFound(a.trim().to_string())));
    }
    let mut chegada = conn.prepare(
        "SELECT f.path, e.line FROM edges e JOIN files f ON f.id = e.file
          WHERE e.src = ?1 AND e.dst = ?2 AND e.kind <> 'include' ORDER BY f.path, e.line LIMIT 1",
    )?;
    let mut viz = conn.prepare(
        "SELECT s.id, f.path, e.line FROM edges e JOIN symbols s ON s.key = e.dst
           JOIN files f ON f.id = e.file
          WHERE e.src = ?1 AND e.kind IN ('call', 'execauto', 'menu') ORDER BY f.path, e.line",
    )?;
    // id -> (anterior, arquivo, linha) da aresta que chegou nele.
    let mut veio: HashMap<i64, Option<(i64, String, i64)>> = HashMap::new();
    let mut fila = VecDeque::new();
    for id in inicio {
        veio.insert(id, None);
        fila.push_back((id, 0usize));
    }
    while let Some((id, d)) = fila.pop_front() {
        if d >= max {
            continue;
        }
        if let Some((f, l)) = chegada
            .query_row(params![id, kb], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))
            .optional()?
        {
            let mut v = vec![(kb.clone(), f, l)];
            let mut cur = id;
            while let Some(Some((ant, f, l))) = veio.get(&cur) {
                v.push((chave(conn, cur)?, f.clone(), *l));
                cur = *ant;
            }
            let mut de = chave(conn, cur)?;
            let mut out = vec![];
            for (para, file, line) in v.into_iter().rev() {
                out.push(Salto {
                    de: std::mem::replace(&mut de, para.clone()),
                    para,
                    file,
                    line,
                });
            }
            return Ok(Some(out));
        }
        if d + 1 >= max {
            continue;
        }
        let prox: Vec<(i64, String, i64)> = viz
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (n, f, l) in prox {
            if let std::collections::hash_map::Entry::Vacant(e) = veio.entry(n) {
                e.insert(Some((id, f, l)));
                fila.push_back((n, d + 1));
            }
        }
    }
    Ok(None)
}

fn chave(conn: &Connection, id: i64) -> crate::Result<String> {
    Ok(conn.query_row("SELECT key FROM symbols WHERE id = ?1", [id], |r| r.get(0))?)
}

pub fn caminho_text(v: &[Salto]) -> String {
    let mut out = format!(
        "# Caminho de `{}` até `{}`: {} salto(s)\n\n",
        v[0].de,
        v[v.len() - 1].para,
        v.len()
    );
    for (n, s) in v.iter().enumerate() {
        let _ = writeln!(
            out,
            "{}. `{}` → `{}` ({}:{})",
            n + 1,
            s.de,
            s.para,
            s.file,
            s.line
        );
    }
    out
}

pub fn caminho_json(v: &[Salto]) -> String {
    v.iter()
        .map(|s| {
            serde_json::json!({"de": s.de, "para": s.para, "arquivo": s.file, "linha": s.line})
                .to_string()
                + "\n"
        })
        .collect()
}

/// Os `top` símbolos de fonte com mais chamadores distintos (FR-006); desempate pelas
/// chamadas que o símbolo faz.
pub fn hubs(conn: &Connection, top: usize) -> crate::Result<Vec<Hub>> {
    let mut st = conn.prepare(
        "SELECT s.key, s.kind, s.file, s.line, count(DISTINCT e.src) AS n,
                (SELECT count(*) FROM edges o WHERE o.src = s.id AND o.kind IN ('call', 'execauto')) AS m
           FROM symbols s
           JOIN edges e ON e.dst = s.key AND e.kind IN ('call', 'execauto')
                       AND e.src IS NOT NULL AND e.src <> s.id
          WHERE s.file NOT LIKE 'dict:%'
          GROUP BY s.id ORDER BY n DESC, m DESC, s.key LIMIT ?1",
    )?;
    let v = st
        .query_map([top as i64], |r| {
            Ok(Hub {
                key: r.get(0)?,
                kind: r.get(1)?,
                file: r.get(2)?,
                line: r.get(3)?,
                chamadores: r.get(4)?,
                chamadas: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

pub fn hubs_text(v: &[Hub]) -> String {
    let mut out = format!(
        "# Hubs: {} símbolo(s) com mais chamadores distintos\n\n",
        v.len()
    );
    for h in v {
        let _ = writeln!(
            out,
            "- `{}` ({}, {}:{}): {} chamador(es), faz {} chamada(s)",
            h.key, h.kind, h.file, h.line, h.chamadores, h.chamadas
        );
    }
    out
}

pub fn hubs_json(v: &[Hub]) -> String {
    v.iter()
        .map(|h| {
            serde_json::json!({
                "chave": h.key, "tipo": h.kind, "arquivo": h.file, "linha": h.line,
                "chamadores": h.chamadores, "chamadas": h.chamadas,
            })
            .to_string()
                + "\n"
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Índice mínimo: A → B → C, ciclo C → A, B usa a tabela ZZ9.
    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE files(id INTEGER PRIMARY KEY, path TEXT);
             CREATE TABLE symbols(id INTEGER PRIMARY KEY, kind TEXT, name TEXT, key TEXT,
               file TEXT, line INTEGER);
             CREATE TABLE edges(src INTEGER, dst TEXT, kind TEXT, file INTEGER, line INTEGER);
             INSERT INTO files VALUES (1, 'x.prw');
             INSERT INTO symbols VALUES (1, 'user', 'A', 'U_A', 'x.prw', 1),
               (2, 'user', 'B', 'U_B', 'x.prw', 5), (3, 'user', 'C', 'U_C', 'x.prw', 9);
             INSERT INTO edges VALUES (1, 'U_B', 'call', 1, 2), (2, 'U_C', 'call', 1, 6),
               (2, 'ZZ9', 'table', 1, 7), (3, 'U_A', 'call', 1, 10);",
        )
        .unwrap();
        c
    }

    #[test]
    fn impacto_por_nivel_com_ciclo() {
        let c = conn();
        let i = impacto(&c, "c", 2).unwrap();
        let v: Vec<_> = i.itens.iter().map(|x| (x.key.as_str(), x.nivel)).collect();
        assert_eq!(v, [("U_B", 1), ("U_A", 2)]);
        let i = impacto(&c, "U_C", 9).unwrap();
        assert_eq!(
            i.itens.len(),
            2,
            "o ciclo não repete nem traz o próprio alvo"
        );
        assert_eq!(impacto(&c, "zz9", 1).unwrap().itens[0].key, "U_B");
        assert!(impacto(&c, "NADA", 2).unwrap_err().is::<NotFound>());
    }

    #[test]
    fn caminho_mais_curto_e_externo() {
        let c = conn();
        let v = caminho(&c, "U_A", "U_C", 10).unwrap().unwrap();
        assert_eq!(
            caminho_text(&v).lines().nth(2),
            Some("1. `U_A` → `U_B` (x.prw:2)")
        );
        assert_eq!(v.len(), 2);
        assert_eq!(caminho(&c, "U_A", "ZZ9", 10).unwrap().unwrap().len(), 2);
        assert!(caminho(&c, "U_A", "U_C", 1).unwrap().is_none());
    }

    #[test]
    fn hubs_e_corte() {
        let c = conn();
        c.execute("INSERT INTO edges VALUES (3, 'U_B', 'call', 1, 11)", [])
            .unwrap();
        assert_eq!(hubs(&c, 1).unwrap()[0].key, "U_B");
        let t = impacto_text(&impacto(&c, "U_B", 1).unwrap(), 1);
        assert!(t.contains("- … e mais 1 (use --limit 0)"), "{t}");
    }
}
