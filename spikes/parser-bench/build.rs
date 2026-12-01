// Compila a gramática clonada por fetch-public.sh (não versionada: sem LICENSE).
fn main() {
    let src = std::path::Path::new("grammar/src");
    assert!(
        src.join("parser.c").exists(),
        "grammar/ ausente: rode ./fetch-public.sh"
    );
    cc::Build::new()
        .include(src)
        .file(src.join("parser.c"))
        .warnings(false)
        .compile("tree-sitter-advpl");
    println!("cargo:rerun-if-changed=grammar/src/parser.c");
}
