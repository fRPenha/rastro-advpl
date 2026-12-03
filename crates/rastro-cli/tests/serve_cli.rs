//! `rastro serve` e `rastro export-site` sobre as fixtures sintéticas (D-011).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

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
    let o = rastro(&["index", dir.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    dir
}

fn rastro(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rastro"))
        .args(args)
        .output()
        .unwrap()
}

/// Processo do serve; morre no fim do teste.
struct Serve {
    filho: Child,
    addr: String,
    stderr: String,
}

impl Drop for Serve {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
    }
}

fn serve(dir: &Path, bind: &str, extra: &[&str]) -> Serve {
    // Dentro do `Serve` desde já: o `Drop` mata o filho mesmo se o teste falhar aqui.
    let mut s = Serve {
        filho: Command::new(env!("CARGO_BIN_EXE_rastro"))
            .args(["serve", "--dir", dir.to_str().unwrap(), "--bind", bind])
            .args(extra)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
        addr: String::new(),
        stderr: String::new(),
    };
    let mut r = BufReader::new(s.filho.stderr.take().unwrap());
    loop {
        let mut l = String::new();
        assert!(
            r.read_line(&mut l).unwrap() > 0,
            "serve parou: {}",
            s.stderr
        );
        s.stderr += &l;
        if let Some(a) = l.trim().strip_prefix("rastro serve: http://") {
            s.addr = a.trim_end_matches('/').to_string();
            return s;
        }
    }
}

/// Pedido HTTP/1.0 cru: devolve (status, corpo).
fn pedir(s: &Serve, metodo: &str, path: &str, host: &str) -> (u16, String) {
    let (st, _, corpo) = pedir_cab(s, metodo, path, host);
    (st, corpo)
}

/// Como `pedir`, com os cabeçalhos da resposta.
fn pedir_cab(s: &Serve, metodo: &str, path: &str, host: &str) -> (u16, String, String) {
    let mut c = TcpStream::connect(&s.addr).unwrap();
    write!(
        c,
        "{metodo} {path} HTTP/1.0\r\nHost: {host}\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    let mut r = String::new();
    c.read_to_string(&mut r).unwrap();
    let (cab, corpo) = r.split_once("\r\n\r\n").unwrap_or((&r, ""));
    let status = cab.split(' ').nth(1).unwrap().parse().unwrap();
    (status, cab.to_string(), corpo.to_string())
}

fn get(s: &Serve, path: &str) -> (u16, serde_json::Value) {
    let (st, c) = pedir(s, "GET", path, "127.0.0.1");
    (
        st,
        serde_json::from_str(&c).unwrap_or(serde_json::Value::Null),
    )
}

fn id_de(simbolos: &serde_json::Value, key: &str) -> i64 {
    simbolos
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == key)
        .unwrap_or_else(|| panic!("{key} ausente"))["id"]
        .as_i64()
        .unwrap()
}

#[test]
fn api_e_painel() {
    let dir = setup("serve_api");
    let db = dir.join(".rastro/index.db");
    let antes = std::fs::read(&db).unwrap();
    let s = serve(&dir, "127.0.0.1:0", &[]);
    // AC-001
    let (st, html) = pedir(&s, "GET", "/", "localhost");
    assert_eq!(st, 200);
    assert!(html.contains("<title>Rastro</title>") && !html.contains("RASTRO_ESTATICO=true"));
    let (st, sim) = get(&s, "/api/simbolos");
    assert_eq!(st, 200);
    let sta = id_de(&sim, "U_RFXSTA01");
    // AC-002
    let (st, v) = get(&s, &format!("/api/s/{sta}"));
    assert_eq!(st, 200);
    let conn = rastro_index::query::open(&dir).unwrap();
    assert_eq!(
        v["brief"],
        rastro_index::query::brief(&conn, "U_RFXSTA01").unwrap()
    );
    assert!(v["fonte"].as_str().unwrap().contains("fSoma"), "{v}");
    // AC-003: sem cache, depois fresco.
    assert!(v["doc"].is_null(), "{v}");
    let a = rastro_index::doc::alvo(&conn, &dir, "U_RFXSTA01").unwrap();
    rastro_index::doc::gravar(&dir, &a, "modelo-teste", "DOC <script>x</script>").unwrap();
    let antes = std::fs::read(&db).unwrap_or(antes);
    let (_, v) = get(&s, &format!("/api/s/{sta}"));
    assert_eq!(v["doc"]["estado"], "fresco");
    assert_eq!(v["doc"]["texto"], "DOC <script>x</script>");
    // AC-004
    assert_eq!(pedir(&s, "POST", "/api/simbolos", "127.0.0.1").0, 405);
    assert_eq!(get(&s, "/api/s/999999").0, 404);
    assert_eq!(get(&s, "/api/s/abc").0, 404);
    assert_eq!(get(&s, "/nada").0, 404);
    assert_eq!(pedir(&s, "GET", "/api/simbolos", "evil.example").0, 403);
    // AC-007
    let (st, b) = get(&s, "/api/busca?q=MV_RFXDIAS&limit=5");
    assert_eq!(st, 200);
    let b = b.as_array().unwrap();
    assert!(!b.is_empty() && b.len() <= 5);
    assert!(
        b.iter()
            .all(|h| h["text"].as_str().unwrap().contains("MV_RFXDIAS")),
        "{b:?}"
    );
    assert_eq!(get(&s, "/api/busca?q=").1, serde_json::json!([]));
    let (st, d) = get(&s, "/api/dead");
    assert_eq!(st, 200);
    assert!(!d["candidatos"].as_array().unwrap().is_empty(), "{d}");
    // D-013 AC-003: resultado traz a dona; o id dela abre o brief de FSOMA.
    let (_, b) = get(&s, "/api/busca?q=nA%20%2B%20nB");
    let h = b
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["file"] == "static_function.prw")
        .unwrap_or_else(|| panic!("{b}"));
    let (st, f) = get(&s, &format!("/api/s/{}", h["dono"]["id"]));
    assert_eq!(st, 200);
    assert_eq!(f["key"], "FSOMA@static_function.prw");
    // D-013: brief por chave, sem tema, CSP com style-src.
    let (st, k) = get(&s, "/api/k/MV_RFXDIAS");
    assert_eq!(st, 200);
    assert_eq!(
        k["brief"],
        rastro_index::query::brief(&conn, "MV_RFXDIAS").unwrap()
    );
    assert_eq!(
        get(&s, "/api/k/U_RFXSTA01").1["file"],
        "static_function.prw"
    );
    assert_eq!(get(&s, "/api/k/NAO_EXISTE_XYZ").0, 404);
    assert_eq!(get(&s, "/tema.css").0, 404);
    let (_, cab, html) = pedir_cab(&s, "GET", "/", "127.0.0.1");
    assert!(cab.contains("style-src 'unsafe-inline' 'self'"), "{cab}");
    assert!(!html.contains("tema.css"));
    // AC-005
    drop(s);
    assert!(std::fs::read(&db).unwrap() == antes, "index.db mudou");
}

#[test]
fn aviso_fora_do_loopback() {
    let dir = setup("serve_aviso");
    // AC-008
    let mut s = serve(&dir, "0.0.0.0:0", &[]);
    // Windows não conecta em 0.0.0.0 (erro 10049): o pedido vai pelo loopback.
    s.addr = s.addr.replace("0.0.0.0", "127.0.0.1");
    assert!(
        s.stderr.contains("sem autenticação") || s.stderr.contains("não tem autenticação"),
        "{}",
        s.stderr
    );
    // Fora do loopback não há filtro de Host.
    assert_eq!(pedir(&s, "GET", "/api/simbolos", "outro.example").0, 200);
    // Índice ausente: exit 2 antes de abrir porta.
    let vazio = Path::new(env!("CARGO_TARGET_TMPDIR")).join("serve_vazio");
    std::fs::create_dir_all(&vazio).unwrap();
    let o = rastro(&[
        "serve",
        "--dir",
        vazio.to_str().unwrap(),
        "--bind",
        "127.0.0.1:0",
    ]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(rastro(&["serve", "x"]).status.code(), Some(2));
}

#[test]
fn export_site() {
    let dir = setup("site");
    let d = dir.to_str().unwrap();
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (sem, com) = (base.join("site_sem"), base.join("site_com"));
    let _ = std::fs::remove_dir_all(&sem);
    let _ = std::fs::remove_dir_all(&com);
    // AC-006
    let o = rastro(&["export-site", d, "--out", sem.to_str().unwrap()]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("Símbolos: "));
    assert!(
        std::fs::read_to_string(sem.join("index.html"))
            .unwrap()
            .contains("RASTRO_ESTATICO=true")
    );
    let sim = std::fs::read_to_string(sem.join("data/simbolos.js")).unwrap();
    let json = sim
        .strip_prefix("rastro(\"simbolos\", ")
        .unwrap()
        .trim_end()
        .strip_suffix(");")
        .unwrap();
    let id = id_de(&serde_json::from_str(json).unwrap(), "U_RFXSTA01");
    let s = std::fs::read_to_string(sem.join(format!("data/s/{id}.js"))).unwrap();
    assert!(
        s.contains("\"fonte\":null") && !s.contains("fSoma(1, 2)"),
        "{s}"
    );
    assert!(sem.join("data/dead.js").exists());
    // D-013: busca sem linha de código; brief por chave em data/k.
    let busca = std::fs::read_to_string(sem.join("data/busca.js")).unwrap();
    assert!(busca.contains("MV_RFXDIAS") && !busca.contains("\"kind\":\"code\""));
    let ks: Vec<String> = std::fs::read_dir(sem.join("data/k"))
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert!(
        ks.iter().any(|t| t.contains("\"MV_RFXDIAS\"")),
        "{}",
        ks.len()
    );
    assert!(!sem.join("tema.css").exists());
    assert!(
        rastro(&[
            "export-site",
            d,
            "--out",
            com.to_str().unwrap(),
            "--com-fonte"
        ])
        .status
        .success()
    );
    let s = std::fs::read_to_string(com.join(format!("data/s/{id}.js"))).unwrap();
    assert!(s.contains("fSoma(1, 2)"), "{s}");
    let busca = std::fs::read_to_string(com.join("data/busca.js")).unwrap();
    assert!(busca.contains("\"kind\":\"code\""));
    // Tema copiado; tema ausente não grava nada.
    let css = base.join("site_tema.css");
    std::fs::write(&css, ":root{--acc:red}").unwrap();
    let (tm, tx) = (base.join("site_tema"), base.join("site_tema_x"));
    let _ = std::fs::remove_dir_all(&tm);
    let _ = std::fs::remove_dir_all(&tx);
    let o = rastro(&[
        "export-site",
        d,
        "--out",
        tm.to_str().unwrap(),
        "--tema",
        css.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        std::fs::read_to_string(tm.join("tema.css")).unwrap(),
        ":root{--acc:red}"
    );
    assert!(
        std::fs::read_to_string(tm.join("index.html"))
            .unwrap()
            .contains("href=\"tema.css\"")
    );
    let o = rastro(&[
        "export-site",
        d,
        "--out",
        tx.to_str().unwrap(),
        "--tema",
        "/nao/existe.css",
    ]);
    assert_eq!(o.status.code(), Some(2));
    assert!(!tx.join("index.html").exists());
    // Pasta não vazia: recusa e não apaga nada.
    let o = rastro(&["export-site", d, "--out", com.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    assert!(com.join("index.html").exists());
    assert_eq!(rastro(&["export-site", d]).status.code(), Some(2));
}

#[test]
fn serve_com_tema() {
    let dir = setup("serve_tema");
    let css = dir.join("meu.css");
    std::fs::write(&css, ":root{--acc:#c2185b}").unwrap();
    let s = serve(&dir, "127.0.0.1:0", &["--tema", css.to_str().unwrap()]);
    let (st, cab, c) = pedir_cab(&s, "GET", "/tema.css", "127.0.0.1");
    assert_eq!(st, 200);
    assert!(cab.contains("text/css") && c.contains("--acc"), "{cab}");
    assert!(
        pedir(&s, "GET", "/", "127.0.0.1")
            .1
            .contains("href=\"tema.css\"")
    );
    // Tema ausente: exit 2 antes de abrir porta.
    let o = rastro(&[
        "serve",
        "--dir",
        dir.to_str().unwrap(),
        "--tema",
        "/nao/existe.css",
    ]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn chave_do_dicionario() {
    let dir = setup("serve_dict");
    let dict = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/dict");
    let o = rastro(&[
        "index",
        dir.to_str().unwrap(),
        "--dict",
        dict.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let s = serve(&dir, "127.0.0.1:0", &[]);
    // D-013 AC-008
    let b = get(&s, "/api/k/MV_ZZTESTE").1["brief"].to_string();
    for t in ["X6_DESCRIC", "X6_CONTEUD", "Usado por", "U_RFXDIC03"] {
        assert!(b.contains(t), "{t}: {b}");
    }
    let b = get(&s, "/api/k/MV_RFXDIAS").1["brief"].to_string();
    assert!(b.contains("Usado por"), "{b}");
}
