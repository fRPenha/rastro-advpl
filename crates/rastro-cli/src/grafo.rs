//! `rastro impacto|caminho|hubs`: perguntas de grafo (D-014). Saída: 0 ok, 1 não encontrado
//! ou sem caminho, 2 uso ou erro.

use rastro_index::grafo;
use rastro_index::query::{self, NotFound};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::Path;

fn abrir(o: &HashMap<&str, &str>) -> Result<Connection, i32> {
    query::open(Path::new(o.get("--dir").unwrap_or(&"."))).map_err(crate::erro)
}

/// Número de opção; ausente = `padrao`, inválido = `None`.
fn num(o: &HashMap<&str, &str>, k: &str, padrao: usize) -> Option<usize> {
    o.get(k).map_or(Some(padrao), |v| v.parse().ok())
}

fn falha(e: Box<dyn std::error::Error>) -> i32 {
    if e.is::<NotFound>() {
        eprintln!("{e}");
        1
    } else {
        crate::erro(e)
    }
}

pub fn impacto(args: &[String]) -> i32 {
    const USO: &str = "rastro impacto <símbolo> [--dir <dir>] [--niveis N] [--limit N] [--json]";
    let Some((pos, o)) = crate::opts(args, &["--dir", "--niveis", "--limit"], &["--json"]) else {
        return crate::uso(USO);
    };
    let ([alvo], Some(niveis), Some(limit)) =
        (&pos[..], num(&o, "--niveis", 2), num(&o, "--limit", 30))
    else {
        return crate::uso(USO);
    };
    let conn = match abrir(&o) {
        Ok(c) => c,
        Err(n) => return n,
    };
    match grafo::impacto(&conn, alvo, niveis as i64) {
        Ok(i) if o.contains_key("--json") => print!("{}", grafo::impacto_json(&i, limit)),
        Ok(i) => print!("{}", grafo::impacto_text(&i, limit)),
        Err(e) => return falha(e),
    }
    0
}

pub fn caminho(args: &[String]) -> i32 {
    const USO: &str = "rastro caminho <de> <para> [--dir <dir>] [--max N] [--json]";
    let Some((pos, o)) = crate::opts(args, &["--dir", "--max"], &["--json"]) else {
        return crate::uso(USO);
    };
    let ([a, b], Some(max)) = (&pos[..], num(&o, "--max", 10)) else {
        return crate::uso(USO);
    };
    let conn = match abrir(&o) {
        Ok(c) => c,
        Err(n) => return n,
    };
    match grafo::caminho(&conn, a, b, max) {
        Ok(Some(v)) if o.contains_key("--json") => print!("{}", grafo::caminho_json(&v)),
        Ok(Some(v)) => print!("{}", grafo::caminho_text(&v)),
        Ok(None) => {
            eprintln!("sem caminho de {a} até {b} em até {max} salto(s)");
            return 1;
        }
        Err(e) => return falha(e),
    }
    0
}

pub fn hubs(args: &[String]) -> i32 {
    const USO: &str = "rastro hubs [--dir <dir>] [--top N] [--json]";
    let Some((pos, o)) = crate::opts(args, &["--dir", "--top"], &["--json"]) else {
        return crate::uso(USO);
    };
    let ([], Some(top)) = (&pos[..], num(&o, "--top", 20)) else {
        return crate::uso(USO);
    };
    let conn = match abrir(&o) {
        Ok(c) => c,
        Err(n) => return n,
    };
    match grafo::hubs(&conn, top) {
        Ok(v) if o.contains_key("--json") => print!("{}", grafo::hubs_json(&v)),
        Ok(v) => print!("{}", grafo::hubs_text(&v)),
        Err(e) => return crate::erro(e),
    }
    0
}
