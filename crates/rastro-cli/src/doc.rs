//! `rastro doc <dir> <símbolo> [--forcar]` e `rastro doc <dir> --todos [--limite N] [--forcar]`:
//! documentação gerada por LLM, em cache no índice (D-010).

use crate::llm::{self, Llm};
use rastro_index::doc::{self, Alvo, Ambiguo, Estado};
use rastro_index::query::{self, NotFound};
use std::path::Path;

const USO: &str =
    "rastro doc <dir> <símbolo> [--forcar] | rastro doc <dir> --todos [--limite N] [--forcar]";
const SEM_LLM: &str = "sem LLM configurado: defina RASTRO_LLM (anthropic, openrouter ou ollama) \
                       e RASTRO_LLM_MODEL; veja docs/doc.md";

/// Código de saída: 0 ok; 1 símbolo ausente ou ambíguo, sem LLM ou erro do LLM; 2 uso ou índice.
pub fn run(args: &[String]) -> i32 {
    let Some((pos, o)) = crate::opts(args, &["--limite"], &["--todos", "--forcar"]) else {
        return crate::uso(USO);
    };
    let forcar = o.contains_key("--forcar");
    let todos = o.contains_key("--todos");
    let limite = match o.get("--limite").map(|n| n.parse::<usize>()) {
        None => None,
        Some(Ok(n)) if todos => Some(n),
        _ => return crate::uso(USO),
    };
    let (dir, sym) = match (&pos[..], todos) {
        ([d], true) => (Path::new(*d), None),
        ([d, s], false) => (Path::new(*d), Some(*s)),
        _ => return crate::uso(USO),
    };
    let conn = match query::open(dir) {
        Ok(c) => c,
        Err(e) => return crate::erro(e),
    };
    let llm = || match llm::config() {
        Ok(Some(l)) => Ok(l),
        Ok(None) => {
            eprintln!("{SEM_LLM}");
            Err(1)
        }
        Err(e) => Err(crate::uso(&e)),
    };
    let gerar = |l: &Llm, a: &Alvo| -> Result<String, String> {
        let brief = doc::brief(&conn, a).map_err(|e| e.to_string())?;
        let texto = l.gerar(&doc::prompt(&brief, a))?;
        doc::gravar(dir, a, &l.modelo, &texto).map_err(|e| e.to_string())?;
        Ok(texto)
    };

    let Some(sym) = sym else {
        let alvos = match doc::alvos(&conn, dir) {
            Ok(v) => v,
            Err(e) => return crate::erro(e),
        };
        let mut pend = vec![];
        let (mut fr, mut ve, mut au) = (0, 0, 0);
        for a in alvos {
            match doc::estado(&conn, &a) {
                Ok(Estado::Fresco(_)) => fr += 1,
                Ok(Estado::Velho(_)) => ve += 1,
                Ok(Estado::Ausente) => au += 1,
                Err(e) => return crate::erro(e),
            }
            pend.push(a);
        }
        let total = pend.len();
        if !forcar {
            pend.retain(|a| !matches!(doc::estado(&conn, a), Ok(Estado::Fresco(_))));
        }
        let Some(n) = limite else {
            println!("Documentáveis: {total}\nFrescos: {fr}\nVelhos: {ve}\nAusentes: {au}");
            return 0;
        };
        let l = match llm() {
            Ok(l) => l,
            Err(c) => return c,
        };
        let mut feitas = 0;
        let mut falha = None;
        for a in pend.iter().take(n) {
            match gerar(&l, a) {
                Ok(_) => feitas += 1,
                Err(e) => {
                    falha = Some(format!("{}: {e}", a.key));
                    break;
                }
            }
        }
        let cache = if forcar { feitas } else { fr + feitas };
        println!(
            "Geradas: {feitas}\nEm cache: {cache}\nFaltam: {}",
            pend.len() - feitas
        );
        return match falha {
            Some(e) => {
                eprintln!("erro: {e}");
                1
            }
            None => 0,
        };
    };

    let a = match doc::alvo(&conn, dir, sym) {
        Ok(a) => a,
        Err(e) if e.is::<NotFound>() || e.is::<Ambiguo>() => {
            eprintln!("{e}");
            return 1;
        }
        Err(e) => return crate::erro(e),
    };
    match doc::estado(&conn, &a) {
        Ok(Estado::Fresco(t)) if !forcar => {
            println!("{t}");
            return 0;
        }
        Ok(_) => {}
        Err(e) => return crate::erro(e),
    }
    let l = match llm() {
        Ok(l) => l,
        Err(c) => return c,
    };
    match gerar(&l, &a) {
        Ok(t) => {
            println!("{t}");
            0
        }
        Err(e) => {
            eprintln!("erro: {e}");
            1
        }
    }
}
