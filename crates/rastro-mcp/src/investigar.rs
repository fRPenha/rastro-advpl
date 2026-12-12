use rastro_index::{grafo, query};
use rmcp::ErrorData;
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::HashMap;

const MAX_ACHADOS_POR_TIPO: usize = 2000;
const MAX_EVIDENCIAS: usize = 2;
const MAX_PREVIA: usize = 160;

pub(super) fn tool() -> Tool {
    Tool::new(
        "investigar",
        "Busca um trecho e agrupa ocorrências por símbolo, com arquivo e linha. Aceita proximo_offset como offset da próxima página e impacto opcional. Para buscas simples, use search ou brief.",
        super::obj(json!({
            "type":"object", "additionalProperties":false,
            "properties":{
                "text":{"type":"string","minLength":3,"maxLength":160},
                "limite":{"type":"integer","minimum":1,"maximum":3,"default":2},
                "impacto":{"type":"boolean","default":false},
                "offset":{"type":"integer","minimum":0,"default":0}
            },
            "required":["text"]
        })),
    )
    .with_annotations(ToolAnnotations::new().read_only(true))
}

pub(super) fn args(input: &JsonObject) -> Result<(&str, usize, bool, usize), ErrorData> {
    let erro = ErrorData::invalid_params;
    if input
        .keys()
        .any(|k| !["text", "limite", "impacto", "offset"].contains(&k.as_str()))
    {
        return Err(erro("use apenas text, limite, impacto e offset", None));
    }
    let text = input
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| (3..=160).contains(&t.chars().count()) && !t.chars().any(char::is_control))
        .ok_or_else(|| erro("text precisa ter de 3 a 160 caracteres", None))?;
    let limite = match input.get("limite") {
        None => 2,
        Some(n) => n
            .as_u64()
            .filter(|n| (1..=3).contains(n))
            .ok_or_else(|| erro("limite precisa ser inteiro de 1 a 3", None))?
            as usize,
    };
    let impacto = match input.get("impacto") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| erro("impacto precisa ser booleano", None))?,
    };
    let offset = match input.get("offset") {
        None => 0,
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| erro("offset precisa ser inteiro maior ou igual a 0", None))?,
    };
    Ok((text, limite, impacto, offset))
}

fn evidencia(h: &query::Hit) -> Value {
    let texto = h.text.replace(['\r', '\n'], " ");
    let mut chars = texto.chars();
    let trecho: String = chars.by_ref().take(MAX_PREVIA).collect();
    json!({"arquivo":h.file,"linha":h.line,"tipo":h.kind,"trecho":trecho,
           "trecho_cortado":chars.next().is_some()})
}

fn impacto_do(conn: &Connection, chave: &str, ambiguo: bool) -> rastro_index::Result<Value> {
    if ambiguo {
        return Ok(json!({"status":"chave_ambigua"}));
    }
    let g = grafo::impacto(conn, chave, 2)?;
    let mut contagem = [0usize; 2];
    let mut itens = Vec::new();
    for i in &g.itens {
        let n = (i.nivel - 1) as usize;
        contagem[n] += 1;
        if contagem[n] <= 4 {
            itens.push(json!({"nivel":i.nivel,"chave":i.key,"arquivo":i.file,"linha":i.line}));
        }
    }
    let dinamicos = g.dinamicos + rastro_index::fontes_dinamicas_adicionais(conn)?;
    let mut result = json!({"status":"estatico","itens":itens,"totais_por_nivel":contagem,
                            "fontes_com_chamada_dinamica":dinamicos});
    if itens.is_empty() {
        let motivo = if dinamicos > 0 {
            "Há chamada dinâmica no índice. Ela pode ocultar chamadores."
        } else {
            "Pontos de entrada podem ser acionados externamente, sem chamada no índice."
        };
        result["status"] = json!("sem_chamador_estatico");
        result["aviso"] = json!(format!(
            "Nenhum chamador estático encontrado. {motivo} Referências textuais podem indicar usos fora do grafo."
        ));
    }
    Ok(result)
}

pub(super) fn run(
    conn: &Connection,
    text: &str,
    limite: usize,
    impacto: bool,
    offset: usize,
) -> rastro_index::Result<String> {
    // shortcut: tetos por tipo limitam a janela paginável; evoluir com ranking no SQLite.
    let teto = MAX_ACHADOS_POR_TIPO;
    let mut calls = query::search_calls(conn, text, teto + 1)?;
    let mut texto = query::search_text(conn, text, teto + 1)?;
    let busca_limitada = calls.len() > teto || texto.len() > teto;
    calls.truncate(teto);
    texto.truncate(teto);
    calls.extend(texto);
    let hits = calls;
    let mut grupos = HashMap::<i64, Vec<&query::Hit>>::new();
    let mut sem_dono = Vec::new();
    let mut sem_dono_total = 0;
    for h in &hits {
        if let Some(d) = &h.dono {
            grupos.entry(d.id).or_default().push(h);
        } else {
            sem_dono_total += 1;
            if sem_dono.len() < MAX_EVIDENCIAS {
                sem_dono.push(evidencia(h));
            }
        }
    }

    let mut contar = conn.prepare(
        "SELECT count(DISTINCT src) FROM edges
         WHERE dst = ?1 AND kind IN ('call', 'execauto', 'menu') AND src <> ?2",
    )?;
    let mut ranking = Vec::with_capacity(grupos.len());
    for (id, mut ocorrencias) in grupos {
        ocorrencias.sort_by_key(|h| h.kind != "call");
        let dono = ocorrencias[0].dono.as_ref().unwrap();
        let chamadores: i64 = contar.query_row((&dono.key, id), |r| r.get(0))?;
        ranking.push((
            ocorrencias[0].kind != "call",
            Reverse(chamadores),
            id,
            ocorrencias,
        ));
    }
    ranking.sort_unstable_by_key(|(texto, chamadores, id, _)| (*texto, *chamadores, *id));

    let inicio = offset.min(ranking.len());
    let fim = inicio.saturating_add(limite).min(ranking.len());
    let mut candidatos = Vec::new();
    let mut contar_chave =
        conn.prepare("SELECT count(*) > 1 FROM symbols WHERE key = ?1 COLLATE NOCASE")?;
    for (_, Reverse(chamadores), id, ocorrencias) in &ranking[inicio..fim] {
        let Some(s) = query::simbolos(conn, Some(*id))?.into_iter().next() else {
            continue;
        };
        let evidencias: Vec<_> = ocorrencias
            .iter()
            .take(MAX_EVIDENCIAS)
            .map(|h| evidencia(h))
            .collect();
        let ambiguo: bool = contar_chave.query_row([&s.key], |r| r.get(0))?;
        let mut result = json!({"chave_ambigua":ambiguo,"chave":s.key,"arquivo":s.file,"linha":s.line,
                                "evidencias":evidencias,"ocorrencias_na_amostra":ocorrencias.len(),
                                "chamadores_estaticos":chamadores});
        if impacto {
            result["impacto"] = impacto_do(conn, &s.key, ambiguo)?;
        }
        candidatos.push(result);
    }
    let omitidos = ranking.len() - fim;
    Ok(json!({"candidatos":candidatos,
              "candidatos_omitidos":omitidos,
              "proximo_offset":(omitidos > 0).then_some(fim),
              "busca_limitada":busca_limitada,
              "achados_na_amostra":hits.len(),
              "sem_dono":sem_dono,"sem_dono_total":sem_dono_total})
    .to_string())
}
