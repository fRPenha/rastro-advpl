//! JSON comum ao `serve` e ao `export-site` (D-011) e o HTML do painel.

use rastro_index::doc::{self, Alvo, Estado};
use rastro_index::query::{self, Simbolo};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

const HTML: &str = include_str!("painel.html");

/// Painel; `estatico` faz o JS ler `data/*.js` em vez de `api/`.
/// `tema`: o HTML liga `tema.css` depois do estilo padrão, que ele sobrepõe (D13-F).
pub fn html(estatico: bool, tema: bool) -> String {
    let modo = if estatico {
        "<script>window.RASTRO_ESTATICO=true</script>"
    } else {
        ""
    };
    let tema = if tema {
        r#"<link rel="stylesheet" href="tema.css">"#
    } else {
        ""
    };
    HTML.replace("<!--MODO-->", modo)
        .replace("<!--TEMA-->", tema)
}

/// FNV-1a 32 bits em hex: nome do arquivo `data/k/<hash>.js`; o painel calcula igual em JS.
pub fn fnv(s: &str) -> String {
    let h = s.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    format!("{h:08x}")
}

pub fn simbolos(v: &[Simbolo]) -> Value {
    v.iter()
        .map(|s| json!({"id": s.id, "kind": s.kind, "name": s.name, "key": s.key, "file": s.file, "line": s.line}))
        .collect()
}

/// Detalhe do símbolo: brief, doc em cache e, se `com_fonte`, o corpo. Erro do alvo vira `aviso`.
pub fn simbolo(
    conn: &Connection,
    s: &Simbolo,
    alvo: rastro_index::Result<Option<Alvo>>,
    com_fonte: bool,
) -> rastro_index::Result<Value> {
    let brief = query::brief(conn, &s.key).unwrap_or_else(|e| format!("erro: {e}"));
    let (mut d, mut fonte, mut aviso) = (Value::Null, Value::Null, Value::Null);
    match alvo {
        Ok(Some(a)) => {
            d = match doc::estado(conn, &a)? {
                Estado::Fresco(t) => json!({"estado": "fresco", "texto": t}),
                Estado::Velho(t) => json!({"estado": "velho", "texto": t}),
                Estado::Ausente => Value::Null,
            };
            if com_fonte {
                fonte = a.corpo.into();
            }
        }
        Ok(None) => {}
        Err(e) => aviso = e.to_string().into(),
    }
    Ok(json!({
        "id": s.id, "kind": s.kind, "name": s.name, "key": s.key, "file": s.file,
        "line": s.line, "end_line": s.end_line,
        "brief": brief, "doc": d, "fonte": fonte, "aviso": aviso,
    }))
}

pub fn dead(conn: &Connection, dir: &Path) -> rastro_index::Result<Value> {
    let d = rastro_index::dead::dead(conn, dir)?;
    let c: Vec<Value> = d
        .list
        .iter()
        .map(|c| json!({"nivel": c.nivel.id(), "chave": c.chave, "arquivo": c.arquivo, "linha": c.linha, "motivo": c.motivo}))
        .collect();
    Ok(
        json!({"candidatos": c, "com_uso": d.com_uso, "entradas": d.entradas, "dinamicos": d.dinamicos}),
    )
}

/// Busca FTS; `q` vazio devolve lista vazia.
pub fn busca(conn: &Connection, q: &str, limit: usize) -> rastro_index::Result<Value> {
    if q.trim().is_empty() {
        return Ok(json!([]));
    }
    Ok(query::search(conn, q, limit)?
        .into_iter()
        .map(|h| hit(&h))
        .collect())
}

/// Achado com a dona (`null` fora de símbolo).
pub fn hit(h: &query::Hit) -> Value {
    let dono = h
        .dono
        .as_ref()
        .map(|d| json!({"id": d.id, "key": d.key, "kind": d.kind}));
    json!({"file": h.file, "line": h.line, "kind": h.kind, "text": h.text, "dono": dono})
}

/// Brief por chave (D13-D). Chave de um símbolo só: o mesmo JSON de `simbolo`. Senão o
/// brief de `query::brief` (externo, candidatas, SX6 por filial), sem fonte. `None`: chave
/// desconhecida. `pronto`: JSON de símbolo já montado por id (o export não relê o fonte).
pub fn chave(
    conn: &Connection,
    dir: &Path,
    k: &str,
    com_fonte: bool,
    pronto: &std::collections::HashMap<i64, Value>,
) -> rastro_index::Result<Option<Value>> {
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM symbols WHERE key = ?1 COLLATE NOCASE")?
        .query_map([k.trim()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if let [id] = ids[..] {
        if let Some(v) = pronto.get(&id) {
            return Ok(Some(v.clone()));
        }
        if let Some(s) = query::simbolos(conn, Some(id))?.first() {
            return simbolo(conn, s, doc::alvo_id(conn, dir, id), com_fonte).map(Some);
        }
    }
    match query::brief(conn, k) {
        Ok(b) => Ok(Some(
            json!({"key": k.trim(), "brief": b, "doc": null, "fonte": null, "aviso": null}),
        )),
        Err(e) if e.is::<query::NotFound>() => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fnv_igual_ao_js() {
        // Valores de referência do FNV-1a 32 bits.
        assert_eq!(super::fnv(""), "811c9dc5");
        assert_eq!(super::fnv("a"), "e40c292c");
        assert_eq!(super::fnv("foobar"), "bf9cf968");
    }
}
