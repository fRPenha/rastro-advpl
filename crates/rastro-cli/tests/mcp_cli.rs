//! `rastro mcp` responde a `initialize` por stdio (AC-005 da D-006).

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

#[test]
fn mcp_responde_initialize() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/advpl");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp_cli");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let bin = env!("CARGO_BIN_EXE_rastro");
    assert!(
        Command::new(bin)
            .arg("index")
            .arg(&dir)
            .status()
            .unwrap()
            .success()
    );

    let mut child = Command::new(bin)
        .args(["mcp", "--dir"])
        .arg(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"teste","version":"0"}}}}}}"#
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    drop(stdin); // EOF encerra o servidor.
    assert!(child.wait().unwrap().success());
    let v: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["id"], 1, "{line}");
    assert_eq!(v["result"]["serverInfo"]["name"], "rastro", "{line}");
    assert!(v["result"]["capabilities"]["tools"].is_object(), "{line}");
}

#[test]
fn mcp_sem_indice_sai_com_2() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp_cli_vazio");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_rastro"))
        .args(["mcp", "--dir"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("índice ausente"));
    assert!(!dir.join(".rastro").exists());
}
