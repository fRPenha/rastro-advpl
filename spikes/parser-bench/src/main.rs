//! Spike D-002: mede a gramática tree-sitter-advpl num diretório de fontes.
//! Uso: parser-bench <dir> [--out <dir>] [--list-failures]
//! O relatório traz só números agregados e tipos de nó, nunca trecho, nome ou caminho.

use regex::Regex;
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;
use tree_sitter::{Node, Parser};

extern "C" {
    fn tree_sitter_advpl() -> *const ();
}

const EXTS: [&str; 6] = ["prw", "prx", "tlpp", "ch", "aph", "apw"];
const KINDS_FUNCAO: [&str; 3] = [
    "function_definition",
    "method_definition",
    "wsmethod_definition",
];
// Faixas de tamanho em linhas: [limite inferior, próximo limite).
const FAIXAS: [(usize, &str); 5] = [
    (0, "<100"),
    (100, "100-499"),
    (500, "500-1999"),
    (2000, "2000-9999"),
    (10000, ">=10000"),
];

static RE_FUNC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^\s*(static\s+|user\s+|main\s+)?function\s+(\w+)").unwrap());
static RE_METHOD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^\s*method\s+(\w+)").unwrap());
static RE_CMD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^\s*#\s*(x?command|x?translate)\b").unwrap());

fn parser() -> Parser {
    let lang: tree_sitter::Language =
        unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_advpl) }.into();
    let mut p = Parser::new();
    p.set_language(&lang)
        .expect("ABI da gramática incompatível");
    p
}

/// UTF-8 se válido; senão cp1252 (padrão dos fontes Protheus).
fn decodifica(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Nomes de função/método pelo grep de referência (FR-002), em minúsculas.
fn nomes_grep(src: &str) -> HashSet<String> {
    let f = RE_FUNC.captures_iter(src).map(|c| c[2].to_lowercase());
    let m = RE_METHOD.captures_iter(src).map(|c| c[1].to_lowercase());
    f.chain(m).collect()
}

/// (nomes do grep achados pelo parser, nomes que só o parser achou).
fn recall(grep: &HashSet<String>, parser: &HashSet<String>) -> (usize, usize) {
    (
        grep.intersection(parser).count(),
        parser.difference(grep).count(),
    )
}

struct Resultado {
    com_erro: bool,
    nomes: HashSet<String>,
    erros: Vec<String>, // tipo de construção de cada nó ERROR/MISSING
}

fn analisa(p: &mut Parser, src: &str) -> Resultado {
    let tree = p.parse(src, None).expect("parse retornou None");
    let root = tree.root_node();
    let mut r = Resultado {
        com_erro: root.has_error(),
        nomes: HashSet::new(),
        erros: vec![],
    };
    visita(root, src.as_bytes(), &mut r);
    r
}

fn visita(n: Node, src: &[u8], r: &mut Resultado) {
    if KINDS_FUNCAO.contains(&n.kind()) {
        if let Some(nome) = n
            .child_by_field_name("name")
            .and_then(|c| c.utf8_text(src).ok())
        {
            r.nomes.insert(nome.trim().to_lowercase()); // o nó inclui espaço à esquerda
        }
    }
    if n.is_missing() {
        r.erros.push(format!("MISSING {}", n.kind()));
    } else if n.is_error() {
        // Sem texto do fonte: folha vira o caractere de pontuação que o lexer rejeitou;
        // nó interno vira tipo do pai + primeiro filho (ERROR aninhado não conta de novo).
        let pai = n.parent().map_or("raiz", |p| p.kind());
        match n.child(0) {
            None => {
                let c = src.get(n.start_byte()).copied().unwrap_or(b' ');
                let c = if c.is_ascii_punctuation() {
                    (c as char).to_string()
                } else {
                    "outro".into()
                };
                r.erros.push(format!("ERROR folha: caractere '{c}'"));
            }
            Some(_) if pai == "ERROR" => {}
            Some(f) => r
                .erros
                .push(format!("ERROR em {pai} (começa com {})", f.kind())),
        }
    }
    let mut c = n.walk();
    for filho in n.children(&mut c) {
        visita(filho, src, r);
    }
}

fn faixa(linhas: usize) -> &'static str {
    FAIXAS
        .iter()
        .rev()
        .find(|(min, _)| linhas >= *min)
        .unwrap()
        .1
}

fn pct(a: usize, b: usize) -> f64 {
    if b == 0 {
        100.0
    } else {
        (a as f64 * 10000.0 / b as f64).round() / 100.0
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let listar = args.iter().any(|a| a == "--list-failures");
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("RASTRO_BENCH_OUT")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
                        .join(".cache/rastro-bench")
                })
        });
    let dir = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--out"));
    let Some((_, dir)) = dir else {
        eprintln!("uso: parser-bench <dir> [--out <dir>] [--list-failures]");
        std::process::exit(2);
    };

    let mut p = parser();
    let (mut total, mut sem_erro, mut bytes) = (0usize, 0usize, 0u64);
    let (mut cmd_total, mut cmd_erro) = (0usize, 0usize);
    let (mut ref_total, mut achados, mut extras) = (0usize, 0usize, 0usize);
    let mut por_faixa: Vec<(&str, (usize, usize))> =
        FAIXAS.iter().map(|(_, f)| (*f, (0, 0))).collect();
    let mut por_ext: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut tipos: HashMap<String, usize> = HashMap::new();
    let mut falhas: Vec<PathBuf> = vec![];
    let inicio = std::time::Instant::now();

    for e in walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
    {
        let path = e.path();
        let Some(ext) = path
            .extension()
            .and_then(|x| x.to_str())
            .map(str::to_lowercase)
        else {
            continue;
        };
        if !e.file_type().is_file() || !EXTS.contains(&ext.as_str()) {
            continue;
        }
        let raw = match std::fs::read(path) {
            Ok(b) => b,
            Err(err) => {
                eprintln!("aviso: leitura falhou ({err})");
                continue;
            }
        };
        bytes += raw.len() as u64;
        let src = decodifica(&raw);
        let r = analisa(&mut p, &src);
        let grep = nomes_grep(&src);

        total += 1;
        ref_total += grep.len();
        let (a, x) = recall(&grep, &r.nomes);
        achados += a;
        extras += x;
        let fx = &mut por_faixa
            .iter_mut()
            .find(|(f, _)| *f == faixa(src.lines().count()))
            .unwrap()
            .1;
        let ex = por_ext.entry(ext).or_default();
        fx.0 += 1;
        ex.0 += 1;
        if RE_CMD.is_match(&src) {
            cmd_total += 1;
            cmd_erro += r.com_erro as usize;
        }
        if r.com_erro {
            fx.1 += 1;
            ex.1 += 1;
            falhas.push(path.to_path_buf());
            for t in r.erros {
                *tipos.entry(t).or_default() += 1;
            }
        } else {
            sem_erro += 1;
        }
    }

    let mut top: Vec<_> = tipos.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(10);

    let rel = json!({
        "arquivos": total,
        "bytes": bytes,
        "segundos": (inicio.elapsed().as_secs_f64() * 100.0).round() / 100.0,
        "sem_erro": sem_erro,
        "pct_sem_erro": pct(sem_erro, total),
        "recall": { "referencia": ref_total, "achados": achados, "pct": pct(achados, ref_total), "so_no_parser": extras },
        "command_translate": { "arquivos": cmd_total, "com_erro": cmd_erro, "pct_com_erro": pct(cmd_erro, cmd_total) },
        "por_faixa_linhas": por_faixa.iter().map(|(k, (t, e))| json!({"faixa": k, "arquivos": t, "com_erro": e})).collect::<Vec<_>>(),
        "por_extensao": por_ext.iter().map(|(k, (t, e))| (k.clone(), json!({"arquivos": t, "com_erro": e}))).collect::<serde_json::Map<_, _>>(),
        "top10_erros": top.iter().map(|(k, v)| json!({"tipo": k, "nos": v})).collect::<Vec<_>>(),
    });

    std::fs::create_dir_all(&out).expect("criar diretório de saída");
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&rel).unwrap(),
    )
    .expect("gravar report.json");
    std::fs::write(out.join("REPORT.md"), markdown(&rel)).expect("gravar REPORT.md");
    println!("{}", markdown(&rel));
    eprintln!("relatório em {}", out.display());

    if listar {
        // FR-005: caminhos só no terminal, nunca em arquivo.
        for f in &falhas {
            eprintln!("ERRO {}", f.display());
        }
    }
}

fn markdown(r: &serde_json::Value) -> String {
    let mut s = String::from("## Métricas\n\n| Métrica | Valor |\n|---|---|\n");
    s += &format!(
        "| Arquivos | {} |\n| Bytes | {} |\n| Tempo de parse (s) | {} |\n",
        r["arquivos"], r["bytes"], r["segundos"]
    );
    s += &format!(
        "| Arquivos sem nó ERROR/MISSING | {} ({}%) |\n",
        r["sem_erro"], r["pct_sem_erro"]
    );
    let rc = &r["recall"];
    s += &format!(
        "| Recall de funções (parser ∩ grep / grep) | {}/{} ({}%) |\n",
        rc["achados"], rc["referencia"], rc["pct"]
    );
    s += &format!(
        "| Nomes só no parser (fora do grep) | {} |\n",
        rc["so_no_parser"]
    );
    let c = &r["command_translate"];
    s += &format!(
        "| Arquivos com #command/#translate | {} |\n| … desses, com erro | {} ({}%) |\n",
        c["arquivos"], c["com_erro"], c["pct_com_erro"]
    );
    s += "\n## Por faixa de linhas\n\n| Linhas | Arquivos | Com erro |\n|---|---|---|\n";
    for v in r["por_faixa_linhas"].as_array().unwrap() {
        s += &format!(
            "| {} | {} | {} |\n",
            v["faixa"].as_str().unwrap(),
            v["arquivos"],
            v["com_erro"]
        );
    }
    s += "\n## Por extensão\n\n| Extensão | Arquivos | Com erro |\n|---|---|---|\n";
    for (k, v) in r["por_extensao"].as_object().unwrap() {
        s += &format!("| {k} | {} | {} |\n", v["arquivos"], v["com_erro"]);
    }
    s += "\n## Top 10 tipos de erro (por tipo de nó)\n\n| Tipo | Nós |\n|---|---|\n";
    for t in r["top10_erros"].as_array().unwrap() {
        s += &format!("| {} | {} |\n", t["tipo"].as_str().unwrap(), t["nos"]);
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    // Fixture sintética própria (não vem de corpus nenhum).
    const FIXTURE: &str = "#include \"protheus.ch\"\n\
        User Function ZTeste1()\n  Local nX := 1\nReturn nX\n\n\
        Static Function ZTeste2(cPar)\nReturn cPar\n\n\
        Class ZClasse\n  Method New() Constructor\nEndClass\n\n\
        Method New() Class ZClasse\nReturn Self\n";

    fn conhecidas() -> HashSet<String> {
        HashSet::from(["zteste1".into(), "zteste2".into(), "new".into()])
    }

    #[test]
    fn recall_fixture_sintetica_100() {
        let grep = nomes_grep(FIXTURE);
        assert_eq!(grep, conhecidas());
        assert_eq!(recall(&grep, &conhecidas()), (3, 0));
        assert_eq!(
            recall(&grep, &HashSet::from(["zteste1".into(), "outra".into()])),
            (1, 1)
        );
    }

    // Achado do spike, não meta: a gramática lê `Static Function X` como `Static <var Function>`.
    // Se este teste quebrar, a gramática mudou e o relatório precisa ser refeito.
    #[test]
    fn gramatica_perde_static_function() {
        let r = analisa(&mut parser(), FIXTURE);
        assert_eq!(
            recall(&nomes_grep(FIXTURE), &r.nomes).0,
            2,
            "parser achou {:?}",
            r.nomes
        );
        assert!(!r.nomes.contains("zteste2"));
    }

    #[test]
    fn decodifica_cp1252() {
        assert_eq!(decodifica(b"Fun\xe7\xe3o"), "Função");
        assert_eq!(decodifica("Função".as_bytes()), "Função");
    }

    #[test]
    fn faixas_de_tamanho() {
        assert_eq!(
            (faixa(0), faixa(99), faixa(100), faixa(10000)),
            ("<100", "<100", "100-499", ">=10000")
        );
    }
}
