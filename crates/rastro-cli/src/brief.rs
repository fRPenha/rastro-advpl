//! `rastro brief <símbolo> [--dir <dir>]`: resumo Markdown do símbolo (FR-001 a FR-003).

use rastro_index::query::{self, NotFound};
use std::path::Path;

/// Código de saída: 0 ok, 1 símbolo não encontrado, 2 uso ou índice ausente.
pub fn run(args: &[String]) -> i32 {
    const USO: &str = "rastro brief <símbolo> [--dir <dir>]";
    let Some((pos, o)) = crate::opts(args, &["--dir"], &[]) else {
        return crate::uso(USO);
    };
    let [symbol] = pos[..] else {
        return crate::uso(USO);
    };
    let conn = match query::open(Path::new(o.get("--dir").unwrap_or(&"."))) {
        Ok(c) => c,
        Err(e) => return crate::erro(e),
    };
    match query::brief(&conn, symbol) {
        Ok(b) => {
            print!("{b}");
            0
        }
        Err(e) if e.is::<NotFound>() => {
            eprintln!("{e}");
            1
        }
        Err(e) => crate::erro(e),
    }
}
