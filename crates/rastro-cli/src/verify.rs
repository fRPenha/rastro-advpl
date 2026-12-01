//! `rastro verify --fresh [--dir <dir>]`: índice em dia com os fontes e a config (FR-005).

use rastro_index::query;
use std::path::Path;

/// Código de saída: 0 em dia, 1 divergência, 2 uso ou índice ausente.
pub fn run(args: &[String]) -> i32 {
    const USO: &str = "rastro verify --fresh [--dir <dir>]";
    let Some((pos, o)) = crate::opts(args, &["--dir"], &["--fresh"]) else {
        return crate::uso(USO);
    };
    if !pos.is_empty() || !o.contains_key("--fresh") {
        return crate::uso(USO);
    }
    let dir = o.get("--dir").unwrap_or(&".");
    let f = match query::fresh(Path::new(dir)) {
        Ok(f) => f,
        Err(e) => return crate::erro(e),
    };
    if f.is_fresh() {
        println!("índice em dia");
        return 0;
    }
    for (label, list) in [
        ("alterado", &f.changed),
        ("novo", &f.added),
        ("removido", &f.removed),
    ] {
        for p in list {
            println!("{label}: {p}");
        }
    }
    if f.config_changed {
        println!("config: versão, schema ou regras mudaram desde o index");
    }
    println!("índice desatualizado: rode `rastro index {dir}`");
    1
}
