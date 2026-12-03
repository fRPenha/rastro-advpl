//! `rastro serve [--dir <dir>] [--bind <ip:porta>]`: painel e API JSON só leitura (D-011).

use rastro_index::{doc, query};
use serde_json::Value;
use std::net::SocketAddr;
use std::path::Path;
use tiny_http::{Header, Method, Request, Response, Server};

const USO: &str = "rastro serve [--dir <dir>] [--bind <ip:porta>] [--tema <css>]";
const CSP: &str = "default-src 'none'; script-src 'unsafe-inline' 'self'; \
                   style-src 'unsafe-inline' 'self'; connect-src 'self'";

pub fn run(args: &[String]) -> i32 {
    let Some((pos, o)) = crate::opts(args, &["--dir", "--bind", "--tema"], &[]) else {
        return crate::uso(USO);
    };
    if !pos.is_empty() {
        return crate::uso(USO);
    }
    let dir = Path::new(o.get("--dir").unwrap_or(&"."));
    let Ok(bind) = o
        .get("--bind")
        .unwrap_or(&"127.0.0.1:7979")
        .parse::<SocketAddr>()
    else {
        return crate::uso(USO);
    };
    // Índice ausente para aqui, antes de abrir a porta.
    if let Err(e) = query::open(dir) {
        return crate::erro(e);
    }
    let tema = match o.get("--tema").map(std::fs::read_to_string).transpose() {
        Ok(t) => t,
        Err(e) => return crate::erro(e),
    };
    if let Some(a) = aviso(bind) {
        eprintln!("{a}");
    }
    let server = match Server::http(bind) {
        Ok(s) => s,
        Err(e) => return crate::erro(e),
    };
    let addr = server.server_addr().to_ip().unwrap_or(bind);
    eprintln!("rastro serve: http://{addr}/");
    for req in server.incoming_requests() {
        let _ = atender(req, dir, bind, tema.as_deref());
    }
    0
}

/// Aviso no stderr quando o endereço sai do loopback (D11-C).
fn aviso(bind: SocketAddr) -> Option<String> {
    (!bind.ip().is_loopback()).then(|| {
        format!("aviso: {bind} fora do loopback; o painel não tem autenticação e mostra o código")
    })
}

/// Em loopback, só aceita `Host` local: barra DNS rebinding de outra página no navegador.
fn host_local(host: &str) -> bool {
    let h = match host.strip_prefix('[') {
        Some(r) => r.split(']').next().unwrap_or(""),
        None => host.rsplit_once(':').map_or(host, |(h, _)| h),
    };
    matches!(
        h.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

fn atender(req: Request, dir: &Path, bind: SocketAddr, tema: Option<&str>) -> std::io::Result<()> {
    if bind.ip().is_loopback() {
        let host = req
            .headers()
            .iter()
            .find(|h| h.field.equiv("Host"))
            .map(|h| h.value.as_str().to_string())
            .unwrap_or_default();
        if !host_local(&host) {
            return req.respond(texto(403, "Host não permitido"));
        }
    }
    if *req.method() != Method::Get {
        return req.respond(texto(405, "só GET"));
    }
    let url = req.url().to_string();
    let (path, q) = url.split_once('?').unwrap_or((&url, ""));
    let r = match path {
        "/" | "/index.html" => Ok(Some(resposta(
            crate::painel::html(false, tema.is_some()),
            "text/html; charset=utf-8",
            200,
        ))),
        "/tema.css" => Ok(tema.map(|t| resposta(t.to_string(), "text/css; charset=utf-8", 200))),
        _ => api(dir, path, q).map(|v| v.map(|v| resposta(v.to_string(), JSON, 200))),
    };
    req.respond(match r {
        Ok(Some(r)) => r,
        Ok(None) => texto(404, "não encontrado"),
        Err(e) => texto(500, &format!("erro: {e}")),
    })
}

const JSON: &str = "application/json; charset=utf-8";

/// Rotas `/api/`; `None` vira 404. Abre a conexão a cada pedido: segue o `rastro index` novo.
fn api(dir: &Path, path: &str, q: &str) -> rastro_index::Result<Option<Value>> {
    let conn = query::open(dir)?;
    Ok(match path {
        "/api/simbolos" => Some(crate::painel::simbolos(&query::simbolos(&conn, None)?)),
        "/api/dead" => Some(crate::painel::dead(&conn, dir)?),
        "/api/busca" => {
            let arg = |k: &str| {
                q.split('&')
                    .filter_map(|p| p.split_once('='))
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| decodificar(v))
            };
            let limit = arg("limit")
                .and_then(|l| l.parse().ok())
                .unwrap_or(50)
                .min(500);
            Some(crate::painel::busca(
                &conn,
                &arg("q").unwrap_or_default(),
                limit,
            )?)
        }
        _ if path.starts_with("/api/k/") => crate::painel::chave(
            &conn,
            dir,
            &decodificar(&path[7..]),
            true,
            &Default::default(),
        )?,
        _ => match path
            .strip_prefix("/api/s/")
            .and_then(|i| i.parse::<i64>().ok())
        {
            None => None,
            Some(id) => match query::simbolos(&conn, Some(id))?.first() {
                None => None,
                Some(s) => {
                    let a = doc::alvo_id(&conn, dir, id);
                    Some(crate::painel::simbolo(&conn, s, a, true)?)
                }
            },
        },
    })
}

/// Decodifica `+` e `%XX` de um valor de query string; `%` inválido fica como está.
fn decodificar(v: &str) -> String {
    let b = v.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'+', _) => out.push(b' '),
            (b'%', Some(x)) => {
                out.push(x);
                i += 2;
            }
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resposta(corpo: String, tipo: &str, status: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    let h = |k: &str, v: &str| Header::from_bytes(k, v).expect("cabeçalho ASCII");
    Response::from_string(corpo)
        .with_status_code(status)
        .with_header(h("Content-Type", tipo))
        .with_header(h("X-Content-Type-Options", "nosniff"))
        .with_header(h("Content-Security-Policy", CSP))
        .with_header(h("Cache-Control", "no-store"))
}

fn texto(status: u16, msg: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    resposta(msg.to_string(), "text/plain; charset=utf-8", status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodifica_query() {
        assert_eq!(decodificar("MV_RFX%44IAS+x"), "MV_RFXDIAS x");
        assert_eq!(decodificar("%C3%A9"), "é");
        assert_eq!(decodificar("50%"), "50%");
        assert_eq!(decodificar("%zz1"), "%zz1");
    }

    #[test]
    fn host_e_aviso() {
        for h in [
            "127.0.0.1:7979",
            "localhost",
            "LOCALHOST:1",
            "[::1]:7979",
            "[::1]",
        ] {
            assert!(host_local(h), "{h}");
        }
        for h in ["", "evil.example:7979", "127.0.0.1.evil.example", "[::2]:1"] {
            assert!(!host_local(h), "{h}");
        }
        assert!(aviso("127.0.0.1:7979".parse().unwrap()).is_none());
        assert!(aviso("0.0.0.0:7979".parse().unwrap()).is_some());
    }
}
