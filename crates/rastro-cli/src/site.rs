//! `rastro export-site <dir> --out <pasta> [--com-fonte]`: painel estático, só leitura (D-011).

use rastro_index::{doc, query};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

const USO: &str = "rastro export-site <dir> --out <pasta> [--com-fonte] [--tema <css>]";

pub fn run(args: &[String]) -> i32 {
    let Some((pos, o)) = crate::opts(args, &["--out", "--tema"], &["--com-fonte"]) else {
        return crate::uso(USO);
    };
    let ([dir], Some(out)) = (pos.as_slice(), o.get("--out")) else {
        return crate::uso(USO);
    };
    match exportar(
        Path::new(dir),
        Path::new(out),
        o.contains_key("--com-fonte"),
        o.get("--tema").map(Path::new),
    ) {
        Ok(n) => {
            println!("Símbolos: {n}");
            0
        }
        Err(e) => crate::erro(e),
    }
}

fn exportar(
    dir: &Path,
    out: &Path,
    com_fonte: bool,
    tema: Option<&Path>,
) -> rastro_index::Result<usize> {
    // Não mistura com arquivo antigo nem apaga nada do usuário.
    if out.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} não está vazia", out.display()).into());
    }
    let conn = query::open(dir)?;
    let simbolos = query::simbolos(&conn, None)?;
    let mut alvos: HashMap<(String, String, i64), doc::Alvo> = doc::alvos(&conn, dir)?
        .into_iter()
        .map(|a| ((a.key.clone(), a.file.clone(), a.line), a))
        .collect();
    // Lê o tema antes de gravar: tema ausente não deixa site pela metade.
    let tema = tema.map(std::fs::read).transpose()?;
    std::fs::create_dir_all(out.join("data/s"))?;
    std::fs::create_dir_all(out.join("data/k"))?;
    std::fs::write(
        out.join("index.html"),
        crate::painel::html(true, tema.is_some()),
    )?;
    if let Some(t) = tema {
        std::fs::write(out.join("tema.css"), t)?;
    }
    // Busca no cliente (D13-B): sem --com-fonte, nenhuma linha `code`.
    let linhas = query::linhas_fts(&conn, com_fonte)?;
    gravar(
        &out.join("data/busca.js"),
        "busca",
        &linhas.iter().map(crate::painel::hit).collect(),
    )?;
    // Símbolos primeiro: o brief por chave reaproveita o JSON e não relê o fonte.
    let mut pronto = HashMap::new();
    for s in &simbolos {
        let a = alvos.remove(&(s.key.clone(), s.file.clone(), s.line));
        let v = crate::painel::simbolo(&conn, s, Ok(a), com_fonte)?;
        gravar(
            &out.join(format!("data/s/{}.js", s.id)),
            &format!("s/{}", s.id),
            &v,
        )?;
        pronto.insert(s.id, v);
    }
    // Brief por chave (D13-D): um arquivo por hash; o objeto {chave: brief} resolve colisão.
    let mut k: HashMap<String, serde_json::Map<String, Value>> = HashMap::new();
    let textos: std::collections::BTreeSet<&str> = linhas
        .iter()
        .filter(|h| h.kind != "code")
        .map(|h| h.text.as_str())
        .collect();
    for t in textos {
        if let Some(v) = crate::painel::chave(&conn, dir, t, com_fonte, &pronto)? {
            k.entry(crate::painel::fnv(t))
                .or_default()
                .insert(t.to_string(), v);
        }
    }
    for (h, m) in k {
        gravar(
            &out.join(format!("data/k/{h}.js")),
            &format!("k/{h}"),
            &Value::Object(m),
        )?;
    }
    gravar(
        &out.join("data/simbolos.js"),
        "simbolos",
        &crate::painel::simbolos(&simbolos),
    )?;
    gravar(
        &out.join("data/dead.js"),
        "dead",
        &crate::painel::dead(&conn, dir)?,
    )?;
    Ok(simbolos.len())
}

/// `rastro("nome", json);`: o painel carrega por `<script>`, que abre em `file://` sem servidor.
fn gravar(p: &Path, nome: &str, v: &Value) -> std::io::Result<()> {
    // `</` escapado: o JSON nunca fecha a tag de script.
    let j = v.to_string().replace("</", "<\\/");
    std::fs::write(p, format!("rastro({nome:?}, {j});\n"))
}
