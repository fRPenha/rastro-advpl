//! `rastro index` sobre uma cópia das fixtures.

use std::path::Path;
use std::process::Command;

#[test]
fn index_imprime_relatorio_e_e_idempotente() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/advpl");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("index_cli");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, dir.join(p.file_name().unwrap())).unwrap();
        }
    }
    let run = || {
        let o = Command::new(env!("CARGO_BIN_EXE_rastro"))
            .arg("index")
            .arg(&dir)
            .output()
            .unwrap();
        assert!(o.status.success());
        (
            String::from_utf8(o.stdout).unwrap(),
            String::from_utf8(o.stderr).unwrap(),
        )
    };
    // A fixture colisao_10.prw planta a colisão: aviso no stderr, só a contagem no stdout.
    let (first, err) = run();
    assert!(first.contains(" 0 inalterados"), "{first}");
    assert!(first.contains("avisos: 1 (ver stderr)"), "{first}");
    assert!(!first.contains("aviso: colisão"), "{first}");
    assert!(
        err.contains("colisão nos 10 primeiros caracteres: U_RFXCOLID"),
        "{err}"
    );
    let (second, _) = run();
    assert!(
        second.contains("0 novos, 0 alterados, 0 removidos"),
        "{second}"
    );
    assert!(second.contains("linhas gravadas: 0"), "{second}");
    assert_eq!(
        std::fs::read_to_string(dir.join(".rastro/.gitignore")).unwrap(),
        "*\n"
    );
}
