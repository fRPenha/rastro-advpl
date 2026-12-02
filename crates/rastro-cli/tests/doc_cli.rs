//! `rastro doc` contra um servidor HTTP falso em 127.0.0.1 (D-010). Nada sai da máquina.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

const CHAVE: &str = "chave-falsa-d010";

fn setup(name: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/advpl");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let o = rastro(&[], &["index", dir.to_str().unwrap()]);
    assert!(o.status.success(), "{}", err(&o));
    dir
}

/// Servidor que responde `status` e `body` a todo pedido e guarda cabeçalhos e corpo de cada um.
struct Falso {
    url: String,
    pedidos: Arc<Mutex<Vec<String>>>,
}

impl Falso {
    fn novo(status: u16, body: &'static str) -> Falso {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", l.local_addr().unwrap());
        let pedidos = Arc::new(Mutex::new(vec![]));
        let p = pedidos.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut req, mut len) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    req += &line;
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                req += &String::from_utf8_lossy(&b);
                p.lock().unwrap().push(req);
                write!(
                    s,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        Falso { url, pedidos }
    }

    fn n(&self) -> usize {
        self.pedidos.lock().unwrap().len()
    }
}

const ANTHROPIC: &str = r#"{"content":[{"type":"text","text":"DOC ANTHROPIC"}]}"#;
const CHAT: &str = r#"{"choices":[{"message":{"content":"DOC CHAT"}}]}"#;

/// Roda o binário com ambiente limpo de LLM mais `env`.
fn rastro(env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rastro"));
    for k in [
        "RASTRO_LLM",
        "RASTRO_LLM_MODEL",
        "RASTRO_LLM_URL",
        "ANTHROPIC_API_KEY",
        "OPENROUTER_API_KEY",
    ] {
        c.env_remove(k);
    }
    c.envs(env.iter().copied()).args(args).output().unwrap()
}

fn anthropic(url: &str) -> Vec<(&'static str, String)> {
    vec![
        ("RASTRO_LLM", "anthropic".into()),
        ("RASTRO_LLM_MODEL", "modelo-teste".into()),
        ("RASTRO_LLM_URL", url.into()),
        ("ANTHROPIC_API_KEY", CHAVE.into()),
    ]
}

fn com(env: &[(&'static str, String)], args: &[&str]) -> Output {
    let e: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    rastro(&e, args)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn gera_grava_e_usa_o_cache() {
    let dir = setup("doc_cache");
    let d = dir.to_str().unwrap();
    let f = Falso::novo(200, ANTHROPIC);
    let env = anthropic(&f.url);
    // AC-001
    let o = com(&env, &["doc", d, "U_RFXSTA01"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(out(&o).trim(), "DOC ANTHROPIC");
    assert_eq!(f.n(), 1);
    let req = f.pedidos.lock().unwrap()[0].clone();
    let low = req.to_lowercase();
    assert!(low.contains(&format!("x-api-key: {CHAVE}")), "{req}");
    assert!(low.contains("anthropic-version:"), "{req}");
    for t in ["modelo-teste", "# U_RFXSTA01", "Return fSoma(1, 2)"] {
        assert!(req.contains(t), "{t}\n{req}");
    }
    // AC-002: cache fresco, sem pedido.
    let o = com(&env, &["doc", d, "u_rfxsta01"]);
    assert_eq!(out(&o).trim(), "DOC ANTHROPIC");
    assert_eq!(f.n(), 1);
    // `--forcar` gera de novo.
    assert!(
        com(&env, &["doc", d, "U_RFXSTA01", "--forcar"])
            .status
            .success()
    );
    assert_eq!(f.n(), 2);
}

#[test]
fn mudar_uma_funcao_invalida_so_o_doc_dela() {
    let dir = setup("doc_velho");
    let d = dir.to_str().unwrap();
    let f = Falso::novo(200, ANTHROPIC);
    let env = anthropic(&f.url);
    assert!(com(&env, &["doc", d, "U_RFXSTA01"]).status.success());
    assert!(
        com(&env, &["doc", d, "FSOMA@static_function.prw"])
            .status
            .success()
    );
    assert_eq!(f.n(), 2);
    let p = dir.join("static_function.prw");
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, t.replace("Return nA + nB", "Return nA + nB + 0")).unwrap();
    // AC-009: fonte alterado sem reindexar.
    let o = com(&env, &["doc", d, "U_RFXSTA01"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("rastro index"), "{}", err(&o));
    assert_eq!(f.n(), 2);
    // AC-003
    assert!(rastro(&[], &["index", d]).status.success());
    assert!(com(&env, &["doc", d, "U_RFXSTA01"]).status.success());
    assert_eq!(f.n(), 2, "U_RFXSTA01 não mudou");
    assert!(
        com(&env, &["doc", d, "FSOMA@static_function.prw"])
            .status
            .success()
    );
    assert_eq!(f.n(), 3, "fSoma mudou");
}

#[test]
fn sem_llm_nao_envia_nada() {
    let dir = setup("doc_sem_llm");
    let d = dir.to_str().unwrap();
    let f = Falso::novo(200, ANTHROPIC);
    // AC-004
    let o = rastro(&[("RASTRO_LLM_URL", &f.url)], &["doc", d, "U_RFXSTA01"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("RASTRO_LLM"), "{}", err(&o));
    assert_eq!(f.n(), 0);
    // Símbolo inexistente: 1; uso errado: 2.
    let o = rastro(&[], &["doc", d, "U_NAOEXISTE"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(rastro(&[], &["doc", d]).status.code(), Some(2));
    assert_eq!(
        rastro(&[], &["doc", d, "x", "--limite", "1"]).status.code(),
        Some(2)
    );
}

#[test]
fn chat_completions() {
    let dir = setup("doc_chat");
    let d = dir.to_str().unwrap();
    let f = Falso::novo(200, CHAT);
    // AC-005: Ollama, sem chave.
    let env = [
        ("RASTRO_LLM", "ollama"),
        ("RASTRO_LLM_MODEL", "modelo-local"),
        ("RASTRO_LLM_URL", f.url.as_str()),
    ];
    let o = rastro(&env, &["doc", d, "FSOMA@static_function.prw"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(out(&o).trim(), "DOC CHAT");
    let req = f.pedidos.lock().unwrap()[0].clone();
    assert!(req.contains("modelo-local"), "{req}");
    assert!(!req.to_lowercase().contains("authorization:"), "{req}");
}

#[test]
fn todos_conta_e_respeita_o_limite() {
    let dir = setup("doc_todos");
    let d = dir.to_str().unwrap();
    let f = Falso::novo(200, ANTHROPIC);
    let env = anthropic(&f.url);
    // AC-006
    let t = out(&rastro(&[], &["doc", d, "--todos"]));
    let total: usize = t
        .lines()
        .find_map(|l| l.strip_prefix("Documentáveis: "))
        .unwrap_or_else(|| panic!("{t}"))
        .parse()
        .unwrap();
    assert!(total > 2, "{t}");
    assert!(t.contains(&format!("Ausentes: {total}")), "{t}");
    let o = com(&env, &["doc", d, "--todos", "--limite", "2"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(f.n(), 2);
    let t = out(&o);
    assert!(t.contains("Geradas: 2\nEm cache: 2\n"), "{t}");
    assert!(t.contains(&format!("Faltam: {}", total - 2)), "{t}");
    let t = out(&rastro(&[], &["doc", d, "--todos"]));
    assert!(t.contains("Frescos: 2"), "{t}");
}

#[test]
fn erro_http_mostra_status_sem_a_chave() {
    let dir = setup("doc_erro");
    let d = dir.to_str().unwrap();
    let f = Falso::novo(401, r#"{"error":"chave inválida"}"#);
    // AC-008
    let o = com(&anthropic(&f.url), &["doc", d, "U_RFXSTA01"]);
    assert_eq!(o.status.code(), Some(1));
    let e = err(&o);
    assert!(e.contains("401") && e.contains("chave inválida"), "{e}");
    assert!(!e.contains(CHAVE), "{e}");
    // Nada gravado: segue ausente.
    let t = out(&rastro(&[], &["doc", d, "--todos"]));
    assert!(t.contains("Frescos: 0"), "{t}");
}
