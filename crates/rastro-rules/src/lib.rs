//! Motor de regras P9: regras TOML casam itens da IR (`call`, `field`, `literal`) e geram
//! arestas. Casos fora do formato TOML ficam em [`builtin`]. Sem SQL.

use rastro_parser::FileIr;
use rastro_parser::ir::CallKind;
use serde::Deserialize;

/// Regras base embutidas no binário (DEC-003).
pub const BASE: &str = include_str!("../../../rules/base.toml");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// Índice em `FileIr::functions` de quem referencia; `None` fora de função.
    pub src: Option<usize>,
    /// Alvo em maiúsculas: nome de função, tabela, campo, parâmetro, include.
    pub dst: String,
    pub kind: String,
    pub line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Match {
    Call,
    Field,
    Literal,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    #[serde(rename = "match")]
    pub on: Match,
    /// `call`: nomes da função; `field`: aliases (vazio = qualquer). Ignorado em `literal`.
    #[serde(default)]
    pub name: Vec<String>,
    /// `call`: índice do argumento que precisa ser literal; preenche `{arg}`.
    pub arg: Option<usize>,
    /// `literal`: prefixo do valor, sem diferenciar maiúsculas.
    pub prefix: Option<String>,
    pub edge: String,
    pub target: String,
}

#[derive(Deserialize)]
struct RuleFile {
    #[serde(default)]
    rule: Vec<Rule>,
    #[serde(default)]
    entrada: Vec<Entrada>,
}

/// Ponto de entrada declarado (D-009): `[[entrada]] padrao = "MT*"`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entrada {
    padrao: String,
}

/// Padrões `[[entrada]]` de um TOML de regra, em maiúsculas.
pub fn entradas(src: &str) -> Result<Vec<String>, toml::de::Error> {
    Ok(toml::from_str::<RuleFile>(src)?
        .entrada
        .into_iter()
        .map(|e| e.padrao.to_uppercase())
        .collect())
}

/// Glob só com `*` e `?`, sem diferença de caixa (`pat` já em maiúsculas).
pub fn glob(pat: &str, name: &str) -> bool {
    fn m(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|i| m(rest, &n[i..])),
            Some((c, rest)) => n.first().is_some_and(|x| *c == '?' || x == c) && m(rest, &n[1..]),
        }
    }
    let p: Vec<char> = pat.chars().collect();
    m(&p, &name.to_uppercase().chars().collect::<Vec<_>>())
}

#[derive(Debug, Clone, Default)]
pub struct Rules(pub Vec<Rule>);

impl Rules {
    pub fn base() -> Self {
        Self::parse(BASE).expect("rules/base.toml válido")
    }

    pub fn parse(src: &str) -> Result<Self, toml::de::Error> {
        let mut rules = toml::from_str::<RuleFile>(src)?.rule;
        for r in &mut rules {
            r.name.iter_mut().for_each(|n| *n = n.to_uppercase());
            r.prefix = r.prefix.take().map(|p| p.to_uppercase());
        }
        Ok(Self(rules))
    }

    pub fn extend(&mut self, other: Rules) {
        self.0.extend(other.0);
    }

    fn on(&self, m: Match) -> impl Iterator<Item = &Rule> {
        self.0.iter().filter(move |r| r.on == m)
    }

    pub fn apply(&self, ir: &FileIr) -> Vec<Edge> {
        let mut out = vec![];
        let mut push = |src, target: &str, vars: &[(&str, &str)], kind: &str, line| {
            let dst = vars
                .iter()
                .fold(target.to_string(), |t, (k, v)| t.replace(k, v));
            out.push(Edge {
                src,
                dst: dst.to_uppercase(),
                kind: kind.to_string(),
                line,
            });
        };
        for c in &ir.calls {
            if c.kind == CallKind::Dynamic {
                push(c.caller, &c.name, &[], "dynamic", c.line);
                continue;
            }
            let mut hit = false;
            for r in self.on(Match::Call).filter(|r| r.name.contains(&c.name)) {
                let arg = match r.arg.map(|i| c.args.get(i)) {
                    None => "",
                    Some(Some(Some(a))) => a.as_str(),
                    Some(_) => continue,
                };
                let vars = [("{arg}", arg), ("{name}", c.name.as_str())];
                push(c.caller, &r.target, &vars, &r.edge, c.line);
                hit = true;
            }
            if !hit {
                // Método fica sem resolução: o tipo do objeto não está na IR.
                let kind = if c.kind == CallKind::Method {
                    "method"
                } else {
                    "call"
                };
                push(c.caller, &c.name, &[], kind, c.line);
            }
        }
        for f in &ir.fields {
            let src = caller_at(ir, f.line);
            for r in self.on(Match::Field) {
                if r.name.is_empty() || r.name.contains(&f.alias) {
                    let vars = [("{alias}", f.alias.as_str()), ("{field}", f.field.as_str())];
                    push(src, &r.target, &vars, &r.edge, f.line);
                }
            }
        }
        for s in &ir.strings {
            let up = s.value.to_uppercase();
            for r in self.on(Match::Literal) {
                if r.prefix.as_ref().is_none_or(|p| up.starts_with(p)) {
                    let vars = [("{value}", s.value.as_str())];
                    push(caller_at(ir, s.line), &r.target, &vars, &r.edge, s.line);
                }
            }
        }
        builtin::apply(ir, &mut out);
        out
    }
}

/// Função que contém a linha; `None` fora de função.
fn caller_at(ir: &FileIr, line: u32) -> Option<usize> {
    ir.functions
        .iter()
        .rposition(|f| (f.line..=f.end_line).contains(&line))
}

/// Regras em Rust para o que o formato TOML não expressa (P9).
pub mod builtin {
    use super::Edge;
    use rastro_parser::FileIr;
    use rastro_parser::ir::CallKind;

    pub fn apply(ir: &FileIr, out: &mut Vec<Edge>) {
        for i in &ir.includes {
            out.push(Edge {
                src: None,
                dst: i.path.to_uppercase(),
                kind: "include".into(),
                line: i.line,
            });
        }
        // `MsExecAuto({|x, y| MATA410(x, y)}, ...)`: a rotina é a chamada seguinte na IR,
        // que vem do codeblock do 1º argumento.
        // shortcut: exige a rotina na mesma linha e erra se o 1º argumento for variável e
        // outro argumento chamar função; trocar por posição de argumento na IR se aparecer.
        for (k, c) in ir.calls.iter().enumerate() {
            if c.name != "MSEXECAUTO" {
                continue;
            }
            if let Some(r) = ir.calls.get(k + 1).filter(|r| {
                r.line == c.line && r.kind == CallKind::Function && c.args.first() == Some(&None)
            }) {
                out.push(Edge {
                    src: c.caller,
                    dst: r.name.clone(),
                    kind: "execauto".into(),
                    line: c.line,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rastro_parser::ir::Encoding;

    fn edges(rules: &Rules, src: &str) -> Vec<(String, String)> {
        let ir = rastro_parser::parse(src, Encoding::Utf8);
        rules
            .apply(&ir)
            .into_iter()
            .map(|e| (e.kind, e.dst))
            .collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn regras_base() {
        let src = "#include \"protheus.ch\"\nUser Function A()\nIf ExistBlock(\"PE1\")\nExecBlock(\"PE1\")\nEndIf\nx := RetSqlName(\"sa1\") + SA1->A1_COD\ny := SuperGetMV(\"MV_X\", .F., 1) + GetMV(cVar)\nMsExecAuto({|a, b| MATA410(a, b)}, aCab, 3)\no:Foo()\nReturn\n";
        assert_eq!(
            edges(&Rules::base(), src),
            pairs(&[
                ("call", "U_PE1"),
                ("call", "U_PE1"),
                ("table", "SA1"),
                ("param", "MV_X"),
                ("call", "GETMV"),
                ("call", "MSEXECAUTO"),
                ("call", "MATA410"),
                ("method", "FOO"),
                ("table", "SA1"),
                ("field", "A1_COD"),
                ("include", "PROTHEUS.CH"),
                ("execauto", "MATA410"),
            ])
        );
    }

    #[test]
    fn execauto_com_variavel_nao_inventa_rotina() {
        let src = "Function A()\nMsExecAuto(bExec, aCab, 3)\nMostraErro()\nReturn\n";
        let e = edges(&Rules::base(), src);
        assert!(!e.iter().any(|(k, _)| k == "execauto"), "{e:?}");
    }

    #[test]
    fn chamada_dinamica() {
        let src = "User Function A(cF)\nx := &cF.()\ny := &(\"U_\" + cF + \"()\")\nExecBlock(cF, .F.)\nExistBlock(\"PE1\")\nEval({|| B()})\nEval(bX)\nz := a && comentario\nReturn\n";
        let e = edges(&Rules::base(), src);
        let dynamic: Vec<_> = e.iter().filter(|(k, _)| k == "dynamic").collect();
        assert_eq!(
            dynamic,
            [
                &("dynamic".to_string(), "*".to_string()),
                &("dynamic".to_string(), "U_*".to_string()),
                &("dynamic".to_string(), "U_*".to_string()),
            ],
            "{e:?}"
        );
    }

    #[test]
    fn regra_literal_com_prefixo() {
        let r = Rules::parse(
            "[[rule]]\nid = \"x\"\nmatch = \"literal\"\nprefix = \"mv_\"\nedge = \"param\"\ntarget = \"{value}\"\n",
        )
        .unwrap();
        assert_eq!(
            edges(&r, "x := {\"mv_a\", \"b\"}\n"),
            pairs(&[("param", "MV_A")])
        );
    }

    #[test]
    fn campo_desconhecido_na_regra_e_erro() {
        assert!(
            Rules::parse("[[rule]]\nid=\"x\"\nmatch=\"call\"\nedge=\"a\"\ntarget=\"b\"\nfoo=1\n")
                .is_err()
        );
    }

    #[test]
    fn entrada_e_glob() {
        let src = "[[entrada]]\npadrao = \"rfxpe*\"\n[[entrada]]\npadrao = \"MT?10\"\n";
        assert_eq!(entradas(src).unwrap(), ["RFXPE*", "MT?10"]);
        assert!(Rules::parse(src).unwrap().0.is_empty());
        assert!(glob("RFXPE*", "rfxpe01") && glob("RFXPE*", "RFXPE"));
        assert!(!glob("RFXPE*", "RFXP01") && glob("MT?10", "MTA10") && !glob("MT?10", "MT10"));
        assert!(entradas("[[entrada]]\npadrao = \"X\"\nfoo = 1\n").is_err());
    }
}
