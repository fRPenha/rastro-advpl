mod bench;
mod brief;
mod dead;
mod doc;
mod grafo;
mod index;
mod llm;
mod painel;
mod search;
mod serve;
mod site;
mod verify;

use std::collections::HashMap;

const USO: &str = "uso:
  rastro index <dir> [--dict <dir>] [--uso <arq>]  indexa os fontes (dicionário SX em CSV, log de uso)
  rastro brief <símbolo> [--dir <dir>]             resumo Markdown de um símbolo
  rastro search <texto> [--dir <dir>] [--limit N]  busca texto nos fontes indexados
  rastro impacto <símbolo> [--niveis N] [--limit N] [--dir <dir>] [--json]  quem é afetado, por nível
  rastro caminho <de> <para> [--max N] [--dir <dir>] [--json]  caminho mais curto de chamadas
  rastro hubs [--top N] [--dir <dir>] [--json]     símbolos com mais chamadores
  rastro dead-code <dir> [--nivel N] [--limit N] [--resumo] [--json]  candidatos a código morto
  rastro doc <dir> <símbolo> [--forcar]            documentação por LLM, em cache (--todos [--limite N])
  rastro verify --fresh [--dir <dir>]              confere se o índice está em dia
  rastro mcp [--dir <dir>]                         servidor MCP por stdio
  rastro serve [--dir <dir>] [--bind <ip:porta>]   painel e API JSON em http://127.0.0.1:7979/
  rastro export-site <dir> --out <pasta> [--com-fonte]  painel estático em HTML
  rastro bench <dir> [--out <dir>] [--list-failures]  mede o parser num diretório
  rastro --version | --help";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => println!("rastro {}", env!("CARGO_PKG_VERSION")),
        Some("bench") => std::process::exit(bench::run(&args[1..])),
        Some("index") => std::process::exit(index::run(&args[1..])),
        Some("brief") => std::process::exit(brief::run(&args[1..])),
        Some("impacto") => std::process::exit(grafo::impacto(&args[1..])),
        Some("caminho") => std::process::exit(grafo::caminho(&args[1..])),
        Some("hubs") => std::process::exit(grafo::hubs(&args[1..])),
        Some("dead-code") => std::process::exit(dead::run(&args[1..])),
        Some("doc") => std::process::exit(doc::run(&args[1..])),
        Some("search") => std::process::exit(search::run(&args[1..])),
        Some("verify") => std::process::exit(verify::run(&args[1..])),
        Some("serve") => std::process::exit(serve::run(&args[1..])),
        Some("export-site") => std::process::exit(site::run(&args[1..])),
        Some("mcp") => std::process::exit(mcp(&args[1..])),
        Some("--help" | "-h") => println!("{USO}"),
        _ => {
            eprintln!("{USO}");
            std::process::exit(2);
        }
    }
}

/// Posicionais e flags: `valued` levam valor, `bools` não. Flag desconhecida ou sem valor: `None`.
fn opts<'a>(
    args: &'a [String],
    valued: &[&str],
    bools: &[&str],
) -> Option<(Vec<&'a str>, HashMap<&'a str, &'a str>)> {
    let (mut pos, mut map) = (vec![], HashMap::new());
    let mut it = args.iter().map(String::as_str);
    while let Some(a) = it.next() {
        if valued.contains(&a) {
            map.insert(a, it.next()?);
        } else if bools.contains(&a) {
            map.insert(a, "");
        } else if a.starts_with("--") {
            return None;
        } else {
            pos.push(a);
        }
    }
    Some((pos, map))
}

/// `rastro mcp [--dir <dir>]`: servidor MCP por stdio (D-006).
fn mcp(args: &[String]) -> i32 {
    match opts(args, &["--dir"], &[]) {
        Some((pos, o)) if pos.is_empty() => {
            let dir = std::path::Path::new(o.get("--dir").unwrap_or(&"."));
            rastro_mcp::serve(&dir.join(".rastro/index.db"))
        }
        _ => uso("rastro mcp [--dir <dir>]"),
    }
}

/// Uso errado: exit 2.
fn uso(msg: &str) -> i32 {
    eprintln!("uso: {msg}");
    2
}

/// Índice ausente ou erro de banco: exit 2 (FR-006).
fn erro(e: impl std::fmt::Display) -> i32 {
    eprintln!("erro: {e}");
    2
}
