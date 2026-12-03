//! `rastro search <texto> [--dir <dir>] [--limit N]`: busca no FTS5 (FR-004).

use rastro_index::query;
use std::path::Path;

/// Código de saída: 0 ok (mesmo sem resultado), 2 uso ou índice ausente.
pub fn run(args: &[String]) -> i32 {
    const USO: &str = "rastro search <texto> [--dir <dir>] [--limit N]";
    let Some((pos, o)) = crate::opts(args, &["--dir", "--limit"], &[]) else {
        return crate::uso(USO);
    };
    let [text] = pos[..] else {
        return crate::uso(USO);
    };
    let Ok(limit) = o.get("--limit").unwrap_or(&"20").parse::<usize>() else {
        return crate::uso(USO);
    };
    let conn = match query::open(Path::new(o.get("--dir").unwrap_or(&"."))) {
        Ok(c) => c,
        Err(e) => return crate::erro(e),
    };
    if text.trim().chars().count() < query::MIN_BUSCA {
        eprintln!("digite {} ou mais caracteres", query::MIN_BUSCA);
        return 0;
    }
    match query::search(&conn, text, limit) {
        Ok(hits) => {
            for h in hits {
                println!("{}", h.linha());
            }
            0
        }
        Err(e) => crate::erro(e),
    }
}
