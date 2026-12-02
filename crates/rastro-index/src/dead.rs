//! Candidatos a código morto (D-009): `user` e `static` sem chamador, com nível e motivo.

use rusqlite::Connection;
use std::collections::HashSet;
use std::path::Path;

/// Janela mínima do log de uso para subir `user` sem execução a alto (RB-002).
const JANELA: i64 = 90;

/// Confiança de que o símbolo está morto. A ordem permite filtrar por nível mínimo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Baixo,
    Medio,
    Alto,
}

impl Nivel {
    /// `alto|medio|baixo` (também aceita `médio`).
    pub fn parse(s: &str) -> Option<Nivel> {
        match s.to_lowercase().as_str() {
            "alto" => Some(Nivel::Alto),
            "medio" | "médio" => Some(Nivel::Medio),
            "baixo" => Some(Nivel::Baixo),
            _ => None,
        }
    }

    /// Valor no JSON: sem acento, como no `--nivel`.
    pub fn id(self) -> &'static str {
        match self {
            Nivel::Alto => "alto",
            Nivel::Medio => "medio",
            Nivel::Baixo => "baixo",
        }
    }

    fn titulo(self) -> &'static str {
        match self {
            Nivel::Alto => "Alto",
            Nivel::Medio => "Médio",
            Nivel::Baixo => "Baixo",
        }
    }
}

#[derive(Debug)]
pub struct Candidato {
    pub nivel: Nivel,
    pub chave: String,
    pub arquivo: String,
    pub linha: i64,
    pub motivo: String,
}

#[derive(Debug, Default)]
pub struct Dead {
    /// Ordem: arquivo e linha.
    pub list: Vec<Candidato>,
    /// Sem chamador, mas com execução no log de uso.
    pub com_uso: usize,
    /// Excluídos por `[[entrada]]` nas regras do projeto.
    pub entradas: usize,
    /// Fontes com aresta `dynamic`.
    pub dinamicos: usize,
}

/// Padrões `[[entrada]]` de `<dir>/.rastro/rules/*.toml`.
fn padroes(dir: &Path) -> crate::Result<Vec<String>> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir.join(".rastro/rules")) else {
        return Ok(out);
    };
    let mut files: Vec<_> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    for p in files {
        let src = std::fs::read_to_string(&p)?;
        out.extend(rastro_rules::entradas(&src).map_err(|e| format!("{}: {e}", p.display()))?);
    }
    Ok(out)
}

/// Lista os candidatos do índice aberto em `conn` para o projeto `dir`.
pub fn dead(conn: &Connection, dir: &Path) -> crate::Result<Dead> {
    let pats = padroes(dir)?;
    let dyn_files: HashSet<String> = conn
        .prepare(
            "SELECT DISTINCT f.path FROM edges e JOIN files f ON f.id = e.file
             WHERE e.kind = 'dynamic'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let dyn_user = conn
        .query_row(
            "SELECT 1 FROM edges WHERE kind = 'dynamic' AND dst = 'U_*' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .is_ok();
    let dict = conn
        .query_row(
            "SELECT 1 FROM files WHERE path LIKE 'dict:%' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .is_ok();
    let log = conn
        .query_row(
            "SELECT 1 FROM files WHERE path LIKE 'uso:%' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .is_ok();
    let dias: Option<i64> = conn.query_row(
        "SELECT CAST(julianday(max(data)) - julianday(min(data)) AS INTEGER) FROM usage",
        [],
        |r| r.get(0),
    )?;
    let usados: HashSet<String> = conn
        .prepare("SELECT DISTINCT rotina FROM usage")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;

    let base = if dict {
        "sem chamador em fontes, dicionário e menu"
    } else {
        "sem chamador em fontes; dicionário e menu não indexados"
    };
    let uso_txt = match (log, dias) {
        (false, _) => "sem log de uso".to_string(),
        (true, None) => "log de uso sem data".to_string(),
        (true, Some(n)) if n >= JANELA => format!("sem execução em {n} dias de log"),
        (true, Some(n)) => format!("log cobre {n} dias (< {JANELA})"),
    };

    let mut d = Dead {
        dinamicos: dyn_files.len(),
        ..Default::default()
    };
    let mut st = conn.prepare(
        "SELECT s.kind, s.name, s.key, s.file, s.line FROM symbols s
          WHERE s.kind IN ('user', 'static')
            AND NOT EXISTS (SELECT 1 FROM edges e
                             WHERE e.dst = s.key AND e.kind IN ('call', 'execauto', 'menu')
                               AND (e.src IS NULL OR e.src <> s.id))
          ORDER BY s.file, s.line",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    for row in rows {
        let (kind, name, key, file, line) = row?;
        if pats.iter().any(|p| rastro_rules::glob(p, &name)) {
            d.entradas += 1;
            continue;
        }
        let user = kind == "user";
        if user && usados.contains(&key) {
            d.com_uso += 1;
            continue;
        }
        let dynamic = dyn_files.contains(&file);
        let mut motivo = vec![base.to_string()];
        let nivel = if user {
            motivo.push(uso_txt.clone());
            if dynamic {
                motivo.push("fonte com chamada dinâmica".into());
            }
            if dyn_user && !log {
                motivo.push("há chamada dinâmica a U_* no índice".into());
            }
            match dias {
                Some(n) if n >= JANELA => Nivel::Alto,
                _ if dynamic || (dyn_user && !log) => Nivel::Baixo,
                _ => Nivel::Medio,
            }
        } else if dynamic {
            motivo.push("fonte com chamada dinâmica".into());
            Nivel::Medio
        } else {
            Nivel::Alto
        };
        d.list.push(Candidato {
            nivel,
            chave: key,
            arquivo: file,
            linha: line,
            motivo: motivo.join("; "),
        });
    }
    Ok(d)
}

/// Markdown agrupado por nível (do alto ao baixo), com rodapé de contagens.
pub fn text(d: &Dead, min: Nivel) -> String {
    let n = d.list.iter().filter(|c| c.nivel >= min).count();
    let mut out = format!("# Código morto: {n} candidato(s)\n");
    for nv in [Nivel::Alto, Nivel::Medio, Nivel::Baixo] {
        if nv < min {
            continue;
        }
        let it: Vec<_> = d.list.iter().filter(|c| c.nivel == nv).collect();
        if it.is_empty() {
            continue;
        }
        out += &format!("\n## {}\n\n", nv.titulo());
        for c in it {
            out += &format!(
                "- `{}` ({}:{}): {}\n",
                c.chave, c.arquivo, c.linha, c.motivo
            );
        }
    }
    out += &format!(
        "\nCom uso real: {}\nExcluídos por padrão de entrada: {}\nFontes com chamada dinâmica: {}\n",
        d.com_uso, d.entradas, d.dinamicos
    );
    out
}

/// Uma linha JSON por candidato: `{nivel, chave, arquivo, linha, motivo}`.
pub fn json(d: &Dead, min: Nivel) -> String {
    d.list
        .iter()
        .filter(|c| c.nivel >= min)
        .map(|c| {
            serde_json::json!({
                "nivel": c.nivel.id(),
                "chave": c.chave,
                "arquivo": c.arquivo,
                "linha": c.linha,
                "motivo": c.motivo,
            })
            .to_string()
                + "\n"
        })
        .collect()
}
