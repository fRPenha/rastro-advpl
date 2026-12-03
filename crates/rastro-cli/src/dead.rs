//! `rastro dead-code <dir> [--nivel alto|medio|baixo] [--limit N] [--resumo] [--json]`:
//! candidatos a código morto (D-009, limite e resumo na D-014).

use rastro_index::dead::{self, Nivel};
use rastro_index::query;
use std::path::Path;

/// Código de saída: 0 com ou sem candidatos, 2 uso ou índice ausente.
pub fn run(args: &[String]) -> i32 {
    const USO: &str =
        "rastro dead-code <dir> [--nivel alto|medio|baixo] [--limit N] [--resumo] [--json]";
    let Some((pos, o)) = crate::opts(args, &["--nivel", "--limit"], &["--json", "--resumo"]) else {
        return crate::uso(USO);
    };
    let ([dir], Some(limit)) = (
        &pos[..],
        o.get("--limit").map_or(Some(100), |v| v.parse().ok()),
    ) else {
        return crate::uso(USO);
    };
    let Some(min) = o
        .get("--nivel")
        .map_or(Some(Nivel::Baixo), |n| Nivel::parse(n))
    else {
        return crate::uso(USO);
    };
    let dir = Path::new(dir);
    let d = match query::open(dir).and_then(|c| dead::dead(&c, dir)) {
        Ok(d) => d,
        Err(e) => return crate::erro(e),
    };
    if o.contains_key("--resumo") {
        print!("{}", dead::resumo(&d, min));
    } else if o.contains_key("--json") {
        print!("{}", dead::json(&d, min, limit));
    } else {
        print!("{}", dead::text(&d, min, limit));
    }
    0
}
