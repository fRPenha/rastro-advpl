//! `rastro index <dir> [--dict <dir>]`: grava `<dir>/.rastro/index.db` (FR-001, D-008).

use std::path::Path;

/// Código de saída: 0 ok, 1 erro, 2 uso.
pub fn run(args: &[String]) -> i32 {
    let Some(([dir], o)) = crate::opts(args, &["--dict"], &[]).and_then(|(p, o)| {
        let p: [&str; 1] = p.try_into().ok()?;
        Some((p, o))
    }) else {
        eprintln!("uso: rastro index <dir> [--dict <dir>]");
        return 2;
    };
    let inicio = std::time::Instant::now();
    let dict = o.get("--dict").map(Path::new);
    let r = match rastro_index::index_dict(Path::new(dir), dict) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("erro: {err}");
            // CSV inválido é erro de entrada, como uso errado.
            return if err.is::<rastro_index::dict::DictError>() {
                2
            } else {
                1
            };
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
    if !r.dict.is_empty() {
        let d: Vec<String> = r.dict.iter().map(|(f, n)| format!("{f} {n}")).collect();
        println!("dicionário: {}", d.join(", "));
    }
    for w in &r.warnings {
        eprintln!("aviso: colisão nos 10 primeiros caracteres: {w}");
    }
    if !r.warnings.is_empty() {
        println!("avisos: {} (ver stderr)", r.warnings.len());
    }
    0
}
