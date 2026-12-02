//! Log de uso real em JSON Lines (D-009): `{"rotina": "...", "fonte": "...", "data": "AAAA-MM-DD"}`.

use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

/// Arquivo de log existente e a chave em `files.path` (`uso:<nome>`). Sumiu do disco: `None`.
pub fn file(p: &Path) -> Option<(PathBuf, String)> {
    p.is_file().then(|| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        (p.to_path_buf(), format!("uso:{name}"))
    })
}

/// `AAAA-MM-DD` no começo do texto (aceita data e hora ISO).
fn date(s: &str) -> Option<&str> {
    let d = s.get(..10)?;
    let ok = d.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        _ => b.is_ascii_digit(),
    });
    ok.then_some(d)
}

/// Grava as execuções do log já registrado em `files` com id `fid`. Devolve os avisos de linha
/// inválida (sem `rotina` ou JSON quebrado), que não param o índice.
pub(crate) fn store(
    tx: &Connection,
    fid: i64,
    rel: &str,
    raw: &[u8],
) -> crate::Result<Vec<String>> {
    let (text, _) = rastro_parser::decode(raw);
    let file = rel.trim_start_matches("uso:");
    let mut ins =
        tx.prepare_cached("INSERT INTO usage(file, rotina, fonte, data) VALUES (?1, ?2, ?3, ?4)")?;
    let mut avisos = vec![];
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Option<serde_json::Value> = serde_json::from_str(line).ok();
        let s = |k: &str| {
            v.as_ref()
                .and_then(|v| v.get(k))
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|x| !x.is_empty())
        };
        let Some(rotina) = s("rotina") else {
            avisos.push(format!("{file}:{}: linha inválida", i + 1));
            continue;
        };
        ins.execute(params![
            fid,
            rotina.to_uppercase(),
            s("fonte"),
            s("data").and_then(date)
        ])?;
    }
    Ok(avisos)
}

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn data_iso_com_ou_sem_hora() {
        assert_eq!(date("2026-08-01"), Some("2026-08-01"));
        assert_eq!(date("2026-08-01T10:00:00"), Some("2026-08-01"));
        assert_eq!(date("01/08/2026"), None);
        assert_eq!(date("2026"), None);
    }
}
