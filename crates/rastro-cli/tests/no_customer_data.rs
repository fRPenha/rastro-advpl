//! Guarda anti-vazamento (FR-002): fonte ADVPL só entra no repo como
//! fixture sintética, dentro de um diretório `fixtures/` e com o marcador.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXTENSIONS: [&str; 6] = ["prw", "prx", "tlpp", "ch", "aph", "apw"];
const MARKER: &str = "rastro-fixture: synthetic";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Arquivos rastreados e não rastreados, respeitando o .gitignore.
fn list_files(root: &Path) -> Vec<PathBuf> {
    let git = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .output();
    match git {
        Ok(out) if out.status.success() => out
            .stdout
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| PathBuf::from(String::from_utf8_lossy(p).into_owned()))
            .collect(),
        _ => {
            let mut files = Vec::new();
            walk(root, root, &mut files);
            files
        }
    }
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if ![".git", "target", "corpus", ".rastro"].contains(&name.to_str().unwrap_or("")) {
                walk(root, &path, files);
            }
        } else if let Ok(rel) = path.strip_prefix(root) {
            files.push(rel.to_path_buf());
        }
    }
}

fn is_advpl(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Motivo da violação, ou `None` se o arquivo pode estar no repo.
fn violation(rel: &Path, content: &[u8]) -> Option<&'static str> {
    if !is_advpl(rel) {
        return None;
    }
    if !rel.components().any(|c| c.as_os_str() == "fixtures") {
        return Some("fonte ADVPL fora de fixtures/");
    }
    let marked = content
        .split(|b| *b == b'\n')
        .take(3)
        .any(|line| String::from_utf8_lossy(line).contains(MARKER));
    (!marked).then_some("fixture sem o marcador `rastro-fixture: synthetic` nas 3 primeiras linhas")
}

#[test]
fn repo_sem_fonte_de_cliente() {
    let root = repo_root();
    let problems: Vec<String> = list_files(&root)
        .into_iter()
        .filter(|rel| is_advpl(rel))
        .filter_map(|rel| {
            let content = std::fs::read(root.join(&rel)).unwrap_or_default();
            violation(&rel, &content).map(|why| format!("{}: {why}", rel.display()))
        })
        .collect();
    assert!(
        problems.is_empty(),
        "possível fonte de cliente no repo:\n{}",
        problems.join("\n")
    );
}

#[test]
fn regras_da_guarda() {
    let ok = b"// rastro-fixture: synthetic\nUser Function X()\n";
    assert_eq!(violation(Path::new("fixtures/advpl/a.prw"), ok), None);
    assert_eq!(violation(Path::new("spikes/b/fixtures/a.tlpp"), ok), None);
    assert_eq!(violation(Path::new("src/a.rs"), b""), None);
    assert!(violation(Path::new("A.PRW"), ok).is_some());
    assert!(violation(Path::new("x/a.Ch"), ok).is_some());
    let late = b"\n\n\n// rastro-fixture: synthetic\n";
    assert!(violation(Path::new("fixtures/a.prw"), late).is_some());
}
