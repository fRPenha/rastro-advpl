//! `rastro index <dir> [--dict <dir>] [--uso <arq>]`: grava `<dir>/.rastro/index.db` (FR-001, D-008).

use std::path::Path;

/// Código de saída: 0 ok, 1 erro, 2 uso.
pub fn run(args: &[String]) -> i32 {
    let Some(([dir], o)) = crate::opts(args, &["--dict", "--uso"], &[]).and_then(|(p, o)| {
        let p: [&str; 1] = p.try_into().ok()?;
        Some((p, o))
    }) else {
        eprintln!("uso: rastro index <dir> [--dict <dir>] [--uso <arquivo.jsonl>]");
        return 2;
    };
    let inicio = std::time::Instant::now();
    let dict = o.get("--dict").map(Path::new);
    let uso = o.get("--uso").map(Path::new);
    let r = match rastro_index::index_full(Path::new(dir), dict, uso) {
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
    if let Some(n) = r.uso {
        println!("uso: {n} execuções");
    }
    for w in &r.uso_avisos {
        eprintln!("aviso: {w}");
    }
    for w in &r.warnings {
        eprintln!("aviso: colisão nos 10 primeiros caracteres: {w}");
    }
    let avisos = r.warnings.len() + r.uso_avisos.len();
    if avisos > 0 {
        println!("avisos: {avisos} (ver stderr)");
    }
    0
}
