//! `rastro index <dir>`: grava `<dir>/.rastro/index.db` (FR-001).

use std::path::Path;

/// Código de saída: 0 ok, 1 erro, 2 uso.
pub fn run(args: &[String]) -> i32 {
    let [dir] = args else {
        eprintln!("uso: rastro index <dir>");
        return 2;
    };
    let inicio = std::time::Instant::now();
    let r = match rastro_index::index(Path::new(dir)) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("erro: {err}");
            return 1;
        }
    };
    println!(
        "arquivos: {} novos, {} alterados, {} removidos, {} inalterados",
        r.new, r.changed, r.removed, r.unchanged
    );
    println!(
        "símbolos: {}, arestas: {}, linhas gravadas: {}, tempo: {} ms",
        r.symbols,
        r.edges,
        r.writes,
        inicio.elapsed().as_millis()
    );
    for w in &r.warnings {
        eprintln!("aviso: colisão nos 10 primeiros caracteres: {w}");
    }
    if !r.warnings.is_empty() {
        println!("avisos: {} (ver stderr)", r.warnings.len());
    }
    0
}
