//! `rastro bench`: mede o parser num diretório de fontes (FR-008, gate P3).
//! O relatório traz só números agregados e mensagens de diagnóstico, nunca trecho,
//! nome ou caminho do corpus.

use regex::Regex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const GATE_SEM_DIAG: f64 = 95.0;
const GATE_RECALL: f64 = 99.0;
/// Faixas de tamanho em linhas: [limite inferior, próximo limite).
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

/// Nomes de função/método pelo grep de referência, em minúsculas.
fn nomes_grep(src: &str) -> HashSet<String> {
    let f = RE_FUNC.captures_iter(src).map(|c| c[2].to_lowercase());
    let m = RE_METHOD.captures_iter(src).map(|c| c[1].to_lowercase());
    f.chain(m).collect()
}

/// Fonte com as linhas dos trechos opacos (BeginSQL, BeginContent) em branco:
/// o `function` de JavaScript dentro de BeginContent não é declaração ADVPL.
fn sem_opacos(src: &str, ir: &rastro_parser::FileIr) -> String {
    let opaca = |n: u32| ir.opaque.iter().any(|o| (o.line..=o.end_line).contains(&n));
    src.lines()
        .enumerate()
        .map(|(i, l)| if opaca(i as u32 + 1) { "" } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Funções declaradas mais protótipos de método, em minúsculas.
fn nomes_parser(ir: &rastro_parser::FileIr) -> HashSet<String> {
    let f = ir.functions.iter().map(|f| f.name.to_lowercase());
    let m = ir
        .classes
        .iter()
        .flat_map(|c| c.methods.iter().map(|m| m.to_lowercase()));
    f.chain(m).collect()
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

/// Retorna o código de saída: 0 se o gate passou, 1 se não, 2 em erro de uso.
pub fn run(args: &[String]) -> i32 {
    let listar = args.iter().any(|a| a == "--list-failures");
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("RASTRO_BENCH_OUT").map(PathBuf::from))
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache/rastro-bench")
        });
    let dir = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--out"));
    let Some((_, dir)) = dir else {
        eprintln!("uso: rastro bench <dir> [--out <dir>] [--list-failures]");
        return 2;
    };

    let mut arquivos = vec![];
    rastro_index::sources(Path::new(dir), &mut arquivos);
    let (mut total, mut sem_diag, mut bytes) = (0usize, 0usize, 0u64);
    let (mut cmd_total, mut cmd_diag) = (0usize, 0usize);
    let (mut ref_total, mut achados, mut extras) = (0usize, 0usize, 0usize);
    let (mut bruto_total, mut bruto_achados) = (0usize, 0usize);
    let mut por_faixa: Vec<(&str, (usize, usize))> =
        FAIXAS.iter().map(|(_, f)| (*f, (0, 0))).collect();
    let mut por_ext: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut tipos: HashMap<&'static str, usize> = HashMap::new();
    let mut falhas: Vec<(PathBuf, Vec<String>)> = vec![];
    let inicio = std::time::Instant::now();

    for (path, ext) in arquivos {
        let raw = match std::fs::read(&path) {
            Ok(b) => b,
            Err(err) => {
                eprintln!("aviso: leitura falhou ({err})");
                continue;
            }
        };
        bytes += raw.len() as u64;
        let (src, _) = rastro_parser::decode(&raw);
        let ir = rastro_parser::parse(&src, rastro_parser::ir::Encoding::Utf8);
        let bruto = nomes_grep(&src);
        let grep = nomes_grep(&sem_opacos(&src, &ir));
        bruto_total += bruto.len();
        bruto_achados += bruto.intersection(&nomes_parser(&ir)).count();
        let parser = nomes_parser(&ir);
        let mut perdidos: Vec<String> = grep.difference(&parser).cloned().collect();
        perdidos.sort();

        total += 1;
        ref_total += grep.len();
        achados += grep.len() - perdidos.len();
        extras += parser.difference(&grep).count();
        let fx = &mut por_faixa
            .iter_mut()
            .find(|(f, _)| *f == faixa(src.lines().count()))
            .unwrap()
            .1;
        let ex = por_ext.entry(ext).or_default();
        fx.0 += 1;
        ex.0 += 1;
        let com_diag = !ir.diagnostics.is_empty();
        if RE_CMD.is_match(&src) {
            cmd_total += 1;
            cmd_diag += com_diag as usize;
        }
        if com_diag {
            fx.1 += 1;
            ex.1 += 1;
            for d in &ir.diagnostics {
                *tipos.entry(d.message).or_default() += 1;
            }
        } else {
            sem_diag += 1;
        }
        if com_diag || !perdidos.is_empty() {
            falhas.push((path, perdidos));
        }
    }

    let mut top: Vec<_> = tipos.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    top.truncate(10);

    let pct_sem_diag = pct(sem_diag, total);
    let pct_recall = pct(achados, ref_total);
    let passou = pct_sem_diag >= GATE_SEM_DIAG && pct_recall >= GATE_RECALL;
    let rel = json!({
        "arquivos": total,
        "bytes": bytes,
        "segundos": (inicio.elapsed().as_secs_f64() * 100.0).round() / 100.0,
        "sem_diagnostico": sem_diag,
        "pct_sem_diagnostico": pct_sem_diag,
        "recall": { "referencia": ref_total, "achados": achados, "pct": pct_recall, "so_no_parser": extras, "bruto": { "referencia": bruto_total, "achados": bruto_achados, "pct": pct(bruto_achados, bruto_total) } },
        "command_translate": { "arquivos": cmd_total, "com_diagnostico": cmd_diag, "pct_com_diagnostico": pct(cmd_diag, cmd_total) },
        "por_faixa_linhas": por_faixa.iter().map(|(k, (t, e))| json!({"faixa": k, "arquivos": t, "com_diagnostico": e})).collect::<Vec<_>>(),
        "por_extensao": por_ext.iter().map(|(k, (t, e))| (k.clone(), json!({"arquivos": t, "com_diagnostico": e}))).collect::<serde_json::Map<_, _>>(),
        "top10_diagnosticos": top.iter().map(|(k, v)| json!({"mensagem": k, "ocorrencias": v})).collect::<Vec<_>>(),
        "gate": { "pct_sem_diagnostico_min": GATE_SEM_DIAG, "recall_min": GATE_RECALL, "passou": passou },
    });

    if let Err(e) = std::fs::create_dir_all(&out)
        .and_then(|_| {
            std::fs::write(
                out.join("report.json"),
                serde_json::to_string_pretty(&rel).unwrap(),
            )
        })
        .and_then(|_| std::fs::write(out.join("REPORT.md"), markdown(&rel)))
    {
        eprintln!("erro ao gravar relatório: {e}");
        return 2;
    }
    println!("{}", markdown(&rel));
    eprintln!("relatório em {}", out.display());
    if listar {
        // Caminhos só no terminal, nunca em arquivo.
        for (f, perdidos) in &falhas {
            eprintln!("FALHA {} perdidas={perdidos:?}", f.display());
        }
    }
    println!(
        "Gate P3: {} (sem diagnóstico {pct_sem_diag}% >= {GATE_SEM_DIAG}%, recall {pct_recall}% >= {GATE_RECALL}%)",
        if passou { "PASSOU" } else { "FALHOU" }
    );
    if passou { 0 } else { 1 }
}

fn markdown(r: &Value) -> String {
    let mut s = String::from("## Métricas\n\n| Métrica | Valor |\n|---|---|\n");
    s += &format!(
        "| Arquivos | {} |\n| Bytes | {} |\n| Tempo de parse (s) | {} |\n",
        r["arquivos"], r["bytes"], r["segundos"]
    );
    s += &format!(
        "| Arquivos sem diagnóstico | {} ({}%) |\n",
        r["sem_diagnostico"], r["pct_sem_diagnostico"]
    );
    let rc = &r["recall"];
    s += &format!(
        "| Recall de funções (parser ∩ grep / grep, grep fora de trecho opaco) | {}/{} ({}%) |\n| Recall bruto (grep no arquivo inteiro) | {}/{} ({}%) |\n| Nomes só no parser (fora do grep) | {} |\n",
        rc["achados"],
        rc["referencia"],
        rc["pct"],
        rc["bruto"]["achados"],
        rc["bruto"]["referencia"],
        rc["bruto"]["pct"],
        rc["so_no_parser"]
    );
    let c = &r["command_translate"];
    s += &format!(
        "| Arquivos com #command/#translate | {} |\n| … desses, com diagnóstico | {} ({}%) |\n",
        c["arquivos"], c["com_diagnostico"], c["pct_com_diagnostico"]
    );
    s += "\n## Por faixa de linhas\n\n| Linhas | Arquivos | Com diagnóstico |\n|---|---|---|\n";
    for v in r["por_faixa_linhas"].as_array().unwrap() {
        s += &format!(
            "| {} | {} | {} |\n",
            v["faixa"].as_str().unwrap(),
            v["arquivos"],
            v["com_diagnostico"]
        );
    }
    s += "\n## Por extensão\n\n| Extensão | Arquivos | Com diagnóstico |\n|---|---|---|\n";
    for (k, v) in r["por_extensao"].as_object().unwrap() {
        s += &format!("| {k} | {} | {} |\n", v["arquivos"], v["com_diagnostico"]);
    }
    s += "\n## Top 10 diagnósticos\n\n| Mensagem | Ocorrências |\n|---|---|\n";
    for t in r["top10_diagnosticos"].as_array().unwrap() {
        s += &format!(
            "| {} | {} |\n",
            t["mensagem"].as_str().unwrap(),
            t["ocorrencias"]
        );
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grep_e_parser_concordam_na_fixture_sintetica() {
        let src = "User Function ZTeste1()\nReturn\nStatic Function ZTeste2()\nReturn\nClass ZC\n Method New()\nEndClass\nMethod New() Class ZC\nReturn Self\n";
        let ir = rastro_parser::parse(src, rastro_parser::ir::Encoding::Utf8);
        let esperado = HashSet::from(["zteste1".into(), "zteste2".into(), "new".into()]);
        assert_eq!(nomes_grep(src), esperado);
        assert_eq!(nomes_parser(&ir), esperado);
    }

    #[test]
    fn grep_ignora_function_de_javascript_em_begincontent() {
        let src = "User Function A()\nBeginContent var cJs\nfunction b() {}\nEndContent\nReturn\n";
        let ir = rastro_parser::parse(src, rastro_parser::ir::Encoding::Utf8);
        assert_eq!(nomes_grep(src).len(), 2);
        assert_eq!(
            nomes_grep(&sem_opacos(src, &ir)),
            HashSet::from(["a".into()])
        );
    }

    #[test]
    fn faixas_e_pct() {
        assert_eq!(
            (faixa(0), faixa(99), faixa(100), faixa(10000)),
            ("<100", "<100", "100-499", ">=10000")
        );
        assert_eq!((pct(1, 3), pct(0, 0)), (33.33, 100.0));
    }
}
