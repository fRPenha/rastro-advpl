//! Dicionário SX e menu por CSV (D-008): leitor CSV e símbolos `sx2|sx3|six|sx6|sx7|sx9|menu`.

use rastro_rules::Rules;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// CSV inválido (coluna obrigatória ausente): o CLI sai com 2.
#[derive(Debug)]
pub struct DictError(pub String);

impl std::fmt::Display for DictError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DictError {}

/// Arquivo, colunas obrigatórias e colunas com expressão ADVPL (FR-005).
pub const FILES: [(&str, &[&str], &[&str]); 7] = [
    ("sx2", &["X2_CHAVE", "X2_NOME"], &[]),
    (
        "sx3",
        &["X3_ARQUIVO", "X3_CAMPO", "X3_TIPO", "X3_TAMANHO"],
        &["X3_VALID", "X3_VLDUSER", "X3_RELACAO", "X3_WHEN"],
    ),
    ("six", &["INDICE", "ORDEM", "CHAVE"], &[]),
    ("sx6", &["X6_VAR"], &[]),
    (
        "sx7",
        &["X7_CAMPO", "X7_SEQUENC", "X7_REGRA", "X7_CDOMIN"],
        &["X7_REGRA", "X7_CONDIC"],
    ),
    ("sx9", &["X9_DOM", "X9_CDOM"], &[]),
    ("menu", &["MODULO", "CAMINHO", "FUNCAO"], &[]),
];

/// Colunas com texto descritivo: entram na busca.
const TEXTS: [&str; 6] = [
    "X2_NOME",
    "X3_TITULO",
    "X3_DESCRIC",
    "X6_DESCRIC",
    "DESCRICAO",
    "CAMINHO",
];

/// CSVs conhecidos em `dir` (nome sem diferença de caixa), em ordem de `FILES`:
/// `(tipo, caminho, chave em files.path)`.
pub fn list(dir: &Path) -> Vec<(&'static str, PathBuf, String)> {
    let found: HashMap<String, PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .map(|p| {
            (
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
                p,
            )
        })
        .collect();
    FILES
        .iter()
        .filter_map(|(kind, _, _)| {
            let name = format!("{kind}.csv");
            found
                .get(&name)
                .map(|p| (*kind, p.clone(), format!("dict:{name}")))
        })
        .collect()
}

/// Registros com a linha onde começam (cabeçalho = linha 1). Separador `;` se o cabeçalho
/// tiver `;`, senão `,`. Aspas com escape `""` e quebra de linha dentro de aspas.
pub fn parse_csv(text: &str) -> Vec<(i64, Vec<String>)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let sep = if text.lines().next().unwrap_or("").contains(';') {
        ';'
    } else {
        ','
    };
    let (mut out, mut rec, mut field) = (vec![], vec![], String::new());
    let (mut line, mut start, mut quoted) = (1i64, 1i64, false);
    let mut push = |rec: &mut Vec<String>, field: &mut String, start: i64| {
        rec.push(std::mem::take(field).trim().to_string());
        let rec = std::mem::take(rec);
        if !(rec.len() == 1 && rec[0].is_empty()) {
            out.push((start, rec));
        }
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (false, '"') => quoted = true,
            (false, '\r') => {}
            (false, '\n') => {
                push(&mut rec, &mut field, start);
                line += 1;
                start = line;
            }
            (false, c) if c == sep => rec.push(std::mem::take(&mut field).trim().to_string()),
            (_, c) => {
                if c == '\n' {
                    line += 1;
                }
                field.push(c);
            }
        }
    }
    if !field.is_empty() || !rec.is_empty() {
        push(&mut rec, &mut field, start);
    }
    out
}

/// Expressão do dicionário dentro de função sintética: reusa a extração de chamadas (D8-5).
fn expr_ir(expr: &str) -> rastro_parser::FileIr {
    let src = format!(
        "Static Function _D()\nx := {}\nReturn\n",
        expr.replace(['\r', '\n'], " ")
    );
    rastro_parser::parse(&src, rastro_parser::ir::Encoding::Utf8)
}

/// Grava um CSV do dicionário já registrado em `files` com id `fid`.
pub(crate) fn store(
    tx: &Connection,
    kind: &str,
    rel: &str,
    fid: i64,
    raw: &[u8],
    rules: &Rules,
) -> crate::Result<()> {
    let (req, exprs) = FILES
        .iter()
        .find(|(k, _, _)| *k == kind)
        .map(|(_, r, e)| (*r, *e))
        .unwrap_or_default();
    let (text, _) = rastro_parser::decode(raw);
    let mut recs = parse_csv(&text).into_iter();
    let cols: Vec<String> = recs
        .next()
        .map(|(_, h)| h.iter().map(|c| c.to_uppercase()).collect())
        .unwrap_or_default();
    let file = rel.trim_start_matches("dict:");
    for r in req {
        if !cols.iter().any(|c| c == r) {
            return Err(DictError(format!("{file}: coluna obrigatória ausente: {r}")).into());
        }
    }
    let mut sym = tx.prepare_cached(
        "INSERT INTO symbols(kind, name, key, scope, file, line, end_line)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
    )?;
    let mut attr = tx.prepare_cached("INSERT INTO dict_attrs(symbol, k, v) VALUES (?1, ?2, ?3)")?;
    let mut fts =
        tx.prepare_cached("INSERT INTO fts(text, kind, file, line) VALUES (?1, 'dict', ?2, ?3)")?;
    let mut edge = tx.prepare_cached(
        "INSERT INTO edges(src, dst, kind, file, line) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (line, row) in recs {
        let g = |c: &str| {
            cols.iter()
                .position(|x| x == c)
                .and_then(|i| row.get(i))
                .map_or("", String::as_str)
        };
        let (name, key, scope): (String, String, String) = match kind {
            "sx2" => (g("X2_CHAVE").into(), g("X2_CHAVE").into(), "dict".into()),
            "sx3" => (
                g("X3_CAMPO").into(),
                g("X3_CAMPO").into(),
                g("X3_ARQUIVO").into(),
            ),
            "six" => (
                g("INDICE").into(),
                format!("{}#{}", g("INDICE"), g("ORDEM")),
                "dict".into(),
            ),
            "sx6" => {
                let (var, fil) = (g("X6_VAR"), g("X6_FIL"));
                let key = if fil.is_empty() {
                    var.into()
                } else {
                    format!("{var}@{fil}")
                };
                (var.into(), key, "dict".into())
            }
            "sx7" => (
                g("X7_CAMPO").into(),
                format!("{}#{}", g("X7_CAMPO"), g("X7_SEQUENC")),
                "dict".into(),
            ),
            "sx9" => (
                g("X9_DOM").into(),
                format!("{}>{}#{}", g("X9_DOM"), g("X9_CDOM"), g("X9_IDENT")),
                g("X9_CDOM").into(),
            ),
            _ => {
                let key = format!("{} > {}", g("MODULO"), g("CAMINHO"));
                (key.clone(), key, "dict".into())
            }
        };
        if key.is_empty() {
            continue;
        }
        sym.execute(params![kind, name, key, scope, rel, line])?;
        let id = tx.last_insert_rowid();
        fts.execute(params![key, fid, line])?;
        for (c, v) in cols.iter().zip(&row) {
            if v.is_empty() {
                continue;
            }
            attr.execute(params![id, c, v])?;
            if TEXTS.contains(&c.as_str()) {
                fts.execute(params![v, fid, line])?;
            }
        }
        if kind == "menu" {
            edge.execute(params![id, g("FUNCAO").to_uppercase(), "menu", fid, line])?;
        }
        for col in exprs {
            let e = g(col);
            if e.is_empty() {
                continue;
            }
            let sub = format!("{key}:{col}");
            sym.execute(params!["expr", sub, sub, "dict", rel, line])?;
            let sid = tx.last_insert_rowid();
            attr.execute(params![sid, "expr", e])?;
            for ed in rules.apply(&expr_ir(e)) {
                edge.execute(params![sid, ed.dst, ed.kind, fid, line])?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(t: &str) -> Vec<(i64, Vec<String>)> {
        parse_csv(t)
    }

    #[test]
    fn ponto_e_virgula_virgula_e_aspas() {
        let r = rows("A;B\n1; x \n");
        assert_eq!(r[1], (2, vec!["1".into(), "x".into()]));
        let r = rows("A,B\r\n\"a,b\",\"di \"\"x\"\"\"\r\n\r\n3,4");
        assert_eq!(r.len(), 3);
        assert_eq!(r[1].1, ["a,b", "di \"x\""]);
        assert_eq!(r[2], (4, vec!["3".into(), "4".into()]));
    }

    #[test]
    fn quebra_de_linha_entre_aspas_conta_linha() {
        let r = rows("\u{feff}A;B\n\"l1\nl2\";x\ny;z\n");
        assert_eq!(r[0].1, ["A", "B"]);
        assert_eq!(r[1], (2, vec!["l1\nl2".into(), "x".into()]));
        assert_eq!(r[2].0, 4);
    }

    #[test]
    fn expressao_vira_chamada() {
        let ir = expr_ir("U_RFXDIC01(M->ZZ1_COD)\n.And. .T.");
        let e = Rules::base().apply(&ir);
        assert!(
            e.iter()
                .any(|e| e.kind == "call" && e.dst == "U_RFXDIC01" && e.src == Some(0)),
            "{e:?}"
        );
    }

    #[test]
    fn expressao_com_atribuicao_e_indice() {
        let ir = expr_ir(r#"FwFldGet("ZZ1_NOME") := U_RFXDIC04(FwFldGet("ZZ1_COD"))[3]"#);
        let e = Rules::base().apply(&ir);
        assert!(e.iter().any(|e| e.dst == "U_RFXDIC04"), "{e:?}");
    }
}
