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
#[test]
fn investigar_por_stdio() {
    use serde_json::{Value, json};
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp_investigar");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("fluxo.prw"),
        "User Function RBase()\n Local c := 'MARCADOR_UNICO_X'\nReturn c\n\nUser Function RCaller()\n U_RBase()\nReturn Nil\n",
    ).unwrap();
    std::fs::write(
        dir.join("a.prw"),
        "User Function RDup()\n Local c := 'MARCADOR_DUPLICADO'\nReturn c\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("b.prw"),
        "User Function RDup()\n Local c := 'MARCADOR_DUPLICADO'\nReturn c\n",
    )
    .unwrap();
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
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |id: usize, method: &str, params: Value| -> Value {
        if id == 2 {
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","method":"notifications/initialized"})
            )
            .unwrap();
        }
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    rpc(
        1,
        "initialize",
        json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"teste","version":"0"}}),
    );
    let tools = rpc(2, "tools/list", json!({}));
    assert!(
        tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["name"] == "investigar" && x["annotations"]["readOnlyHint"] == true)
    );
    let mut call = |id, args| {
        rpc(
            id,
            "tools/call",
            json!({"name":"investigar","arguments":args}),
        )
    };
    let parse = |v: Value| {
        serde_json::from_str::<Value>(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let found = parse(call(3, json!({"text":"MARCADOR_UNICO_X","impacto":true})));
    let first = &found["candidatos"][0];
    assert_eq!(first["chave"], "U_RBASE");
    assert_eq!(first["arquivo"], "fluxo.prw");
    assert_eq!(first["evidencias"][0]["linha"], 2);
    assert_eq!(first["impacto"]["itens"][0]["chave"], "U_RCALLER");
    assert_eq!(first["impacto"]["itens"][0]["arquivo"], "fluxo.prw");
    let empty = parse(call(4, json!({"text":"SEM_ACHADO_XYZ"})));
    assert_eq!(empty["candidatos"], json!([]));
    assert!(call(5, json!({"text":"xy"}))["error"].is_object());
    assert!(call(6, json!({"text":"MARCADOR","limite":1000}))["error"].is_object());
    assert!(call(7, json!({"text":"MARCADOR","codigo":"não permitido"}))["error"].is_object());
    let dup = parse(call(8, json!({"text":"MARCADOR_DUPLICADO","impacto":true})));
    assert_eq!(dup["candidatos"].as_array().unwrap().len(), 2);
    for d in dup["candidatos"].as_array().unwrap() {
        assert_eq!(d["chave_ambigua"], true);
        assert_eq!(d["impacto"]["status"], "chave_ambigua");
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}
