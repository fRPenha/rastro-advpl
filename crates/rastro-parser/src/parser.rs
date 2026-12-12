//! Parser tolerante (FR-003 a FR-007): percorre linhas lógicas, mantém pilha de blocos
//! e extrai a IR. Erro vira diagnóstico; a análise segue na próxima linha lógica.

use crate::ir::*;
use crate::lexer::{Kind, Token, lex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    If,
    Loop,
    For,
    Case,
    Seq,
    Try,
}

const UNCLOSED: [&str; 6] = [
    "If sem EndIf",
    "While sem EndDo",
    "For sem Next",
    "Do Case sem EndCase",
    "Begin Sequence sem End Sequence",
    "Try sem EndTry",
];
const ORPHAN: [&str; 6] = [
    "EndIf sem If",
    "EndDo sem While",
    "Next sem For",
    "EndCase sem Do Case",
    "End Sequence sem Begin Sequence",
    "EndTry sem Try",
];
const MISPLACED: [&str; 6] = [
    "Else/ElseIf fora de If",
    "",
    "",
    "Case/Otherwise fora de Do Case",
    "Recover fora de Begin Sequence",
    "Catch/Finally fora de Try",
];
/// Palavras seguidas de `(` que não são chamada de função.
const NOT_CALL: [&str; 7] = ["if", "elseif", "while", "case", "return", "for", "until"];
const MODIFIERS: [&str; 6] = [
    "public",
    "private",
    "protected",
    "static",
    "final",
    "abstract",
];

/// Estado salvo em `#if` para que só o primeiro ramo conte na pilha de blocos.
#[derive(Clone)]
struct State {
    blocks: Vec<(Block, u32)>,
    class: Option<usize>,
}

struct PreIf {
    at_if: State,
    first: Option<State>,
}

struct Parser {
    ir: FileIr,
    st: State,
    pre: Vec<PreIf>,
    func: Option<usize>,
    last_line: u32,
}

fn lower(t: Option<&Token>) -> String {
    t.filter(|t| t.kind == Kind::Ident)
        .map_or(String::new(), |t| t.text.to_ascii_lowercase())
}

fn upper(s: &str) -> String {
    s.to_uppercase()
}

pub fn parse(src: &str, encoding: Encoding) -> FileIr {
    let lexed = lex(src);
    let mut p = Parser {
        ir: FileIr {
            encoding,
            namespace: None,
            includes: vec![],
            functions: vec![],
            classes: vec![],
            calls: vec![],
            fields: vec![],
            strings: vec![],
            opaque: vec![],
            menu_texto: vec![],
            execblock_compostos: vec![],
            diagnostics: lexed.diagnostics,
        },
        st: State {
            blocks: vec![],
            class: None,
        },
        pre: vec![],
        func: None,
        last_line: 0,
    };
    for stmt in lexed
        .tokens
        .split(|t| matches!(t.kind, Kind::Newline | Kind::Semi))
        .filter(|s| !s.is_empty())
    {
        p.statement(stmt);
        p.last_line = stmt.last().map_or(p.last_line, |t| t.end);
    }
    p.close_function();
    p.close_class(None);
    for _ in 0..p.pre.len() {
        p.diag(p.last_line, "#if sem #endif");
    }
    p.ir.diagnostics.sort_by_key(|d| d.line);
    p.ir
}

impl Parser {
    fn diag(&mut self, line: u32, message: &'static str) {
        self.ir.diagnostics.push(Diagnostic { line, message });
    }

    fn statement(&mut self, t: &[Token]) {
        let line = t[0].line;
        match t[0].kind {
            Kind::Directive => return self.directive(&t[0]),
            Kind::Opaque => {
                let kind = t[0].text.split(|c: char| !c.is_alphanumeric()).next();
                self.ir.opaque.push(Opaque {
                    kind: kind.unwrap_or("").to_ascii_lowercase(),
                    text: t[0].text.to_string(),
                    line,
                    end_line: t[0].end,
                });
                return;
            }
            _ => {}
        }
        let w0 = lower(t.first());
        let w1 = lower(t.get(1));
        // `public method x()` no corpo da classe, `public class X` em TLPP.
        let skip = (MODIFIERS.contains(&w0.as_str()) && (w1 == "method" || w1 == "class")) as usize;
        let (k0, k1) = if skip == 1 {
            (w1.as_str(), lower(t.get(2)))
        } else {
            (w0.as_str(), w1.clone())
        };
        let k1 = k1.as_str();

        if let Some((kind, at)) = match (k0, k1) {
            ("function" | "procedure", _) => Some((FuncKind::Function, 1)),
            ("static", "function" | "procedure") => Some((FuncKind::Static, 2)),
            ("user", "function") => Some((FuncKind::User, 2)),
            ("main", "function") => Some((FuncKind::Main, 2)),
            _ => None,
        } {
            return self.function(t, kind, at, None);
        }
        match k0 {
            "class" if t.get(1 + skip).is_some_and(|x| x.kind == Kind::Ident) => {
                return self.class(t, 1 + skip);
            }
            "endclass" => return self.close_class(Some(line)),
            "end" if k1 == "class" => return self.close_class(Some(line)),
            "method" => return self.method(t, 1 + skip),
            "wsmethod" => {
                let svc = t
                    .iter()
                    .position(|x| x.text.eq_ignore_ascii_case("wsservice"));
                if let Some(svc) = svc {
                    let class = t.get(svc + 1).map(|x| upper(x.text));
                    self.function(t, FuncKind::WsMethod, 1, class);
                }
                return;
            }
            "namespace" => {
                self.ir.namespace = Some(t[1..].iter().map(|x| x.text).collect());
                return;
            }
            _ => {}
        }
        if self.st.class.is_some() {
            return; // `Data`, `ClassData` e afins no corpo da classe.
        }
        self.block(t, k0, k1, line);
        self.balance(t);
        self.extract(t);
        self.menu_texto(t);
    }

    fn directive(&mut self, tok: &Token) {
        let body = tok.text[1..].trim_start();
        let word: String = body
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect::<String>()
            .to_ascii_lowercase();
        match word.as_str() {
            "include" => {
                let path = body[word.len()..]
                    .trim()
                    .trim_matches(|c| matches!(c, '"' | '\'' | '<' | '>'));
                self.ir.includes.push(Include {
                    path: path.to_string(),
                    line: tok.line,
                });
            }
            "if" | "ifdef" | "ifndef" => self.pre.push(PreIf {
                at_if: self.st.clone(),
                first: None,
            }),
            "else" | "elif" | "elseif" => match self.pre.last_mut() {
                Some(p) => {
                    if p.first.is_none() {
                        p.first = Some(self.st.clone());
                    }
                    self.st = p.at_if.clone();
                }
                None => self.diag(tok.line, "#else sem #if"),
            },
            "endif" => match self.pre.pop() {
                Some(p) => {
                    if let Some(first) = p.first {
                        self.st = first;
                    }
                }
                None => self.diag(tok.line, "#endif sem #if"),
            },
            // #define, #undef, #command, #xcommand, #translate, #xtranslate, #pragma...
            _ => {}
        }
    }

    fn close_function(&mut self) {
        if let Some(f) = self.func.take() {
            self.ir.functions[f].end_line = self.last_line;
        }
        for (b, line) in std::mem::take(&mut self.st.blocks) {
            self.diag(line, UNCLOSED[b as usize]);
        }
    }

    /// `at` = linha do `EndClass`; `None` quando outra declaração fecha a classe.
    fn close_class(&mut self, at: Option<u32>) {
        match (self.st.class.take(), at) {
            (Some(c), Some(line)) => self.ir.classes[c].end_line = line,
            (Some(c), None) => {
                self.ir.classes[c].end_line = self.last_line;
                self.diag(self.ir.classes[c].line, "Class sem EndClass");
            }
            (None, Some(line)) => self.diag(line, "EndClass sem Class"),
            (None, None) => {}
        }
    }

    fn function(&mut self, t: &[Token], kind: FuncKind, at: usize, class: Option<String>) {
        let Some(name) = t.get(at).filter(|x| x.kind == Kind::Ident) else {
            return self.diag(t[0].line, "declaração sem nome");
        };
        self.close_function();
        self.close_class(None);
        let scope = match (kind, class) {
            (_, Some(c)) => Scope::Class(c),
            (FuncKind::Static, _) => Scope::File,
            _ => Scope::Global,
        };
        self.func = Some(self.ir.functions.len());
        self.ir.functions.push(Function {
            name: upper(name.text),
            kind,
            scope,
            line: t[0].line,
            end_line: t[0].line,
        });
    }

    fn class(&mut self, t: &[Token], at: usize) {
        self.close_function();
        self.close_class(None);
        let parent = t
            .iter()
            .position(|x| x.text.eq_ignore_ascii_case("from") || x.text.eq_ignore_ascii_case("of"))
            .and_then(|i| t.get(i + 1))
            .map(|x| upper(x.text));
        self.st.class = Some(self.ir.classes.len());
        self.ir.classes.push(Class {
            name: upper(t[at].text),
            parent,
            methods: vec![],
            line: t[0].line,
            end_line: t[0].line,
        });
    }

    /// Protótipo no corpo da classe ou implementação `Method x() Class Y`.
    fn method(&mut self, t: &[Token], at: usize) {
        let Some(name) = t.get(at).filter(|x| x.kind == Kind::Ident) else {
            return self.diag(t[0].line, "declaração sem nome");
        };
        let mut depth = 0i32;
        let mut owner = None;
        for (i, x) in t.iter().enumerate().skip(at + 1) {
            match x.kind {
                Kind::LParen => depth += 1,
                Kind::RParen => depth -= 1,
                Kind::Ident if depth == 0 && x.text.eq_ignore_ascii_case("class") => {
                    owner = t.get(i + 1).map(|c| upper(c.text));
                    break;
                }
                _ => {}
            }
        }
        match (self.st.class, owner) {
            (Some(c), None) => self.ir.classes[c].methods.push(upper(name.text)),
            (_, Some(owner)) => self.function(t, FuncKind::Method, at, Some(owner)),
            (None, None) => {
                let owner = self.ir.classes.last().map(|c| c.name.clone());
                self.function(t, FuncKind::Method, at, Some(owner.unwrap_or_default()))
            }
        }
    }

    fn block(&mut self, t: &[Token], k0: &str, k1: &str, line: u32) {
        use Block::*;
        let alone = t.len() == 1;
        match (k0, k1) {
            ("if", _) if !is_iif(t) => self.st.blocks.push((If, line)),
            ("while", _) | ("do", "while") => self.st.blocks.push((Loop, line)),
            ("for", _) => self.st.blocks.push((For, line)),
            ("do", "case") => self.st.blocks.push((Case, line)),
            ("begin", "sequence") => self.st.blocks.push((Seq, line)),
            ("try", _) if alone => self.st.blocks.push((Try, line)),
            ("else" | "elseif", _) => self.inside(If, line),
            ("case" | "otherwise", _) => self.inside(Case, line),
            ("recover", _) => self.inside(Seq, line),
            ("catch" | "finally", _) => self.inside(Try, line),
            ("endif", _) | ("end", "if") => self.close(If, line),
            ("enddo" | "endwhile", _) | ("end", "do" | "while") => self.close(Loop, line),
            ("next", _) => self.close(For, line),
            ("endcase", _) | ("end", "case") => self.close(Case, line),
            ("endsequence", _) | ("end", "sequence") => self.close(Seq, line),
            ("endtry", _) | ("end", "try") => self.close(Try, line),
            ("end", _) if alone => match self.st.blocks.pop() {
                Some(_) => {}
                None => self.diag(line, "End sem bloco aberto"),
            },
            ("do", _) if t.get(1).is_some_and(|x| x.kind == Kind::Ident) => {
                self.call(upper(t[1].text), CallKind::Do, line, vec![])
            }
            _ => {}
        }
    }

    fn inside(&mut self, b: Block, line: u32) {
        if self.st.blocks.last().map(|x| x.0) != Some(b) {
            self.diag(line, MISPLACED[b as usize]);
        }
    }

    /// Fecha `b`; blocos abertos acima dele viram diagnóstico e são descartados.
    fn close(&mut self, b: Block, line: u32) {
        match self.st.blocks.iter().rposition(|x| x.0 == b) {
            Some(p) => {
                for (o, l) in self.st.blocks.split_off(p).into_iter().skip(1) {
                    self.diag(l, UNCLOSED[o as usize]);
                }
            }
            None => self.diag(line, ORPHAN[b as usize]),
        }
    }

    fn balance(&mut self, t: &[Token]) {
        let mut open = vec![];
        for x in t {
            let want = match x.kind {
                Kind::LParen | Kind::LBracket | Kind::LBrace => {
                    open.push(x.kind);
                    continue;
                }
                Kind::RParen => Kind::LParen,
                Kind::RBracket => Kind::LBracket,
                Kind::RBrace => Kind::LBrace,
                _ => continue,
            };
            if open.pop() != Some(want) {
                return self.diag(x.line, "parêntese/colchete/chave sem par");
            }
        }
        if !open.is_empty() {
            self.diag(t[0].line, "parêntese/colchete/chave não fechado");
        }
    }

    fn call(&mut self, name: String, kind: CallKind, line: u32, args: Vec<Option<String>>) {
        self.ir.calls.push(Call {
            name,
            kind,
            line,
            caller: self.func,
            args,
        });
    }

    fn menu_texto(&mut self, t: &[Token]) {
        if !self.pre.is_empty() {
            return;
        }
        let ident =
            |x: &Token<'_>, nome: &str| x.kind == Kind::Ident && x.text.eq_ignore_ascii_case(nome);
        let rot = |x| ident(x, "arotina");
        let rows = match t {
            [add, open, array, comma, row @ .., close]
                if ident(add, "aadd")
                    && open.kind == Kind::LParen
                    && rot(array)
                    && comma.kind == Kind::Comma
                    && close.kind == Kind::RParen
                    && row.len() == 9 =>
            {
                row
            }
            [array, op, open, rows @ .., close] | [_, array, op, open, rows @ .., close]
                if rot(array)
                    && matches!(op.text, ":=" | "=")
                    && open.kind == Kind::LBrace
                    && close.kind == Kind::RBrace
                    && (ident(&t[0], "local") || rot(&t[0])) =>
            {
                rows
            }
            _ => return,
        };
        // shortcut: ações em linhas de quatro campos literais, evoluir com fixtures de menus de outro formato.
        for chunk in rows.chunks(10) {
            use Kind::*;
            let row = match chunk {
                [row @ .., comma] if chunk.len() == 10 && comma.kind == Comma => row,
                row if row.len() == 9 => row,
                _ => break,
            };
            if row.iter().map(|x| x.kind).ne([
                LBrace, Str, Comma, Str, Comma, Number, Comma, Number, RBrace,
            ]) {
                break;
            }
            let action = &row[3];
            let texto = action.text.trim();
            let (nome, execblock) = if nome_simbolo(texto) {
                (texto, false)
            } else {
                let inner = lex(texto);
                let [call, open, alvo, rest @ .., close] = inner.tokens.as_slice() else {
                    continue;
                };
                if !inner.diagnostics.is_empty()
                    || !ident(call, "execblock")
                    || open.kind != LParen
                    || alvo.kind != Str
                    || close.kind != RParen
                    || !texto.ends_with(')')
                    || !nome_simbolo(alvo.text)
                    || rest.len() > 4
                    || rest.len() % 2 != 0
                    || rest.as_chunks::<2>().0.iter().any(|pair| {
                        pair[0].kind != Comma
                            || !matches!(pair[1].text.to_ascii_uppercase().as_str(), ".T." | ".F.")
                    })
                {
                    continue;
                }
                (alvo.text, true)
            };
            self.ir.menu_texto.push(crate::ir::MenuTexto {
                nome: upper(nome),
                linha: action.line,
                chamador: self.func,
                execblock,
            });
        }
    }

    fn extract(&mut self, t: &[Token]) {
        for (i, x) in t.iter().enumerate() {
            match x.kind {
                Kind::Str => self.ir.strings.push(StrLit {
                    value: x.text.to_string(),
                    line: x.line,
                }),
                Kind::Ident => {
                    let prev = i.checked_sub(1).map(|j| t[j].text);
                    if prev == Some("->") {
                        if let Some(a) = i
                            .checked_sub(2)
                            .map(|j| t[j])
                            .filter(|a| a.kind == Kind::Ident)
                        {
                            self.ir.fields.push(Field {
                                alias: upper(a.text),
                                field: upper(x.text),
                                line: x.line,
                            });
                        }
                        continue;
                    }
                    if t.get(i + 1).map(|n| n.kind) != Some(Kind::LParen) {
                        continue;
                    }
                    let name = upper(x.text);
                    let a = args(t, i + 1);
                    // Codeblock literal no 1º argumento já é extraído; `Eval` com variável roda
                    // um bloco criado em outro lugar (literal ou `&`), então não conta.
                    let named = t.get(i + 2).is_some_and(|a| {
                        !matches!(a.kind, Kind::Str | Kind::LBrace | Kind::RParen)
                    });
                    if matches!(name.as_str(), "EXECBLOCK" | "EXISTBLOCK") && named {
                        self.call("U_*".into(), CallKind::Dynamic, x.line, vec![]);
                    }
                    if matches!(prev, Some(":" | "::")) {
                        self.call(name, CallKind::Method, x.line, a);
                    } else if name == "EXECBLOCK"
                        && t.get(i + 2).is_some_and(|a| a.kind == Kind::Str)
                    {
                        if matches!(a.first(), Some(None)) {
                            self.ir.execblock_compostos.push((self.func, x.line));
                        }
                        self.call(
                            format!("U_{}", upper(t[i + 2].text)),
                            CallKind::ExecBlock,
                            x.line,
                            a,
                        );
                    } else if !NOT_CALL.iter().any(|k| k.eq_ignore_ascii_case(x.text)) {
                        self.call(name, CallKind::Function, x.line, a);
                    }
                }
                // Macro: `&cVar`, `&cVar.()`, `&(expr)`.
                Kind::Op if x.text == "&" => {
                    let next = t.get(i + 1).map(|n| n.kind);
                    if matches!(next, Some(Kind::Ident | Kind::LParen)) {
                        let user = next == Some(Kind::LParen)
                            && t.get(i + 2).is_some_and(|s| {
                                s.kind == Kind::Str && upper(s.text).starts_with("U_")
                            });
                        let name = if user { "U_*" } else { "*" };
                        self.call(name.into(), CallKind::Dynamic, x.line, vec![]);
                    }
                }
                _ => {}
            }
        }
    }
}

fn nome_simbolo(s: &str) -> bool {
    let mut bytes = s.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Literal string de cada argumento da chamada cujo `(` está em `t[open]`.
/// Argumento que não é um único literal string vira `None`; `Foo()` dá lista vazia.
fn args(t: &[Token], open: usize) -> Vec<Option<String>> {
    let lit = |a: &[Token]| match a {
        [x] if x.kind == Kind::Str => Some(x.text.to_string()),
        _ => None,
    };
    let mut out = vec![];
    let mut depth = 0;
    let mut start = open + 1;
    for (j, x) in t.iter().enumerate().skip(open) {
        match x.kind {
            Kind::LParen | Kind::LBracket | Kind::LBrace => depth += 1,
            Kind::RParen | Kind::RBracket | Kind::RBrace => {
                depth -= 1;
                if depth == 0 {
                    if j > open + 1 || !out.is_empty() {
                        out.push(lit(&t[start..j]));
                    }
                    break;
                }
            }
            Kind::Comma if depth == 1 => {
                out.push(lit(&t[start..j]));
                start = j + 1;
            }
            _ => {}
        }
    }
    out
}

/// `If(cond, a, b)` com vírgula no primeiro nível dos parênteses é expressão, não bloco.
fn is_iif(t: &[Token]) -> bool {
    if t.get(1).map(|x| x.kind) != Some(Kind::LParen) {
        return false;
    }
    let mut depth = 0;
    for x in &t[1..] {
        match x.kind {
            Kind::LParen | Kind::LBracket | Kind::LBrace => depth += 1,
            Kind::RParen | Kind::RBracket | Kind::RBrace => {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            Kind::Comma if depth == 1 => return true,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ir(src: &str) -> FileIr {
        parse(src, Encoding::Utf8)
    }

    fn diags(src: &str) -> Vec<(u32, &'static str)> {
        ir(src)
            .diagnostics
            .iter()
            .map(|d| (d.line, d.message))
            .collect()
    }

    #[test]
    fn blocos_bem_formados_sem_diagnostico() {
        let src = "User Function A()\nIf x\n While y\n  For i := 1 To 2\n  Next\n EndDo\nElseIf z\n Do Case\n Case a\n Otherwise\n EndCase\nElse\n Begin Sequence\n Recover\n End Sequence\nEndIf\nIf(a, b(), c())\nIf x ; y() ; EndIf\nReturn\n";
        assert_eq!(diags(src), []);
    }

    #[test]
    fn end_sozinho_fecha_qualquer_bloco() {
        assert_eq!(diags("Function A()\nIf x\nWhile y\nEnd\nEnd\nReturn"), []);
        assert_eq!(
            diags("Function A()\nBegin Transaction\nEnd Transaction\n"),
            []
        );
    }

    #[test]
    fn bloco_nao_fechado_recupera_na_proxima_funcao() {
        let r = ir("Function A()\nIf x\nReturn\nStatic Function B()\nReturn\n");
        assert_eq!(
            r.diagnostics,
            [Diagnostic {
                line: 2,
                message: "If sem EndIf"
            }]
        );
        let f: Vec<_> = r
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f.scope.clone(), f.line, f.end_line))
            .collect();
        assert_eq!(f, [("A", Scope::Global, 1, 3), ("B", Scope::File, 4, 5)]);
    }

    #[test]
    fn fechamento_orfao_e_fora_de_lugar() {
        assert_eq!(
            diags("Function A()\nEndIf\nElse\n"),
            [(2, "EndIf sem If"), (3, "Else/ElseIf fora de If")]
        );
        assert_eq!(
            diags("Function A()\nIf x\nWhile y\nEndIf\n"),
            [(3, "While sem EndDo")]
        );
    }

    #[test]
    fn parenteses_desbalanceados() {
        assert_eq!(
            diags("x := Foo(a, b\ny := 1)"),
            [
                (1, "parêntese/colchete/chave não fechado"),
                (2, "parêntese/colchete/chave sem par")
            ]
        );
        assert_eq!(diags("x := Foo(a, ;\n b)"), []);
    }

    #[test]
    fn ifdef_conta_so_o_primeiro_ramo() {
        let src = "Function A()\n#ifdef TOP\nIf x .And. y\n#else\nIf x\n#endif\nEndIf\nReturn";
        assert_eq!(diags(src), []);
        assert_eq!(diags("#ifdef X\nFunction A()\n"), [(2, "#if sem #endif")]);
    }

    #[test]
    fn classe_metodos_e_prototipos() {
        let src = "Class Pai From Avo\n Data cX\n Method New() Constructor\n public method Soma()\nEndClass\n\nMethod New() Class Pai\nReturn Self\n";
        let r = ir(src);
        assert_eq!(r.diagnostics, []);
        assert_eq!(r.classes[0].name, "PAI");
        assert_eq!(r.classes[0].parent.as_deref(), Some("AVO"));
        assert_eq!(r.classes[0].methods, ["NEW", "SOMA"]);
        assert_eq!((r.classes[0].line, r.classes[0].end_line), (1, 5));
        assert_eq!(r.functions[0].scope, Scope::Class("PAI".into()));
        assert_eq!(r.functions[0].kind, FuncKind::Method);
        assert_eq!(
            diags("Class A\nMethod X()\nFunction B()\n"),
            [(1, "Class sem EndClass")]
        );
    }

    #[test]
    fn wsmethod_implementacao_e_prototipo() {
        let r = ir(
            "WSSERVICE Svc\n WSMETHOD Get DESCRIPTION \"x\"\nENDWSSERVICE\nWSMETHOD Get WSRECEIVE a WSSEND b WSSERVICE Svc\nReturn .T.\n",
        );
        assert_eq!(r.functions.len(), 1);
        assert_eq!(
            (r.functions[0].kind, r.functions[0].scope.clone()),
            (FuncKind::WsMethod, Scope::Class("SVC".into()))
        );
    }

    #[test]
    fn chamadas_campos_e_strings() {
        let r = ir(
            "User Function A()\nx := SA1->A1_COD + Foo(1) + o:Bar() + ::Baz()\nExecBlock(\"PE01\", .F.)\nU_B()\nDo Proc With 1\nSA1->(DbSeek(\"k\"))\nIf(x, 1, 2)\nReturn(x)\n",
        );
        let c: Vec<_> = r
            .calls
            .iter()
            .map(|c| (c.name.as_str(), c.kind, c.line, c.caller))
            .collect();
        assert_eq!(
            c,
            [
                ("FOO", CallKind::Function, 2, Some(0)),
                ("BAR", CallKind::Method, 2, Some(0)),
                ("BAZ", CallKind::Method, 2, Some(0)),
                ("U_PE01", CallKind::ExecBlock, 3, Some(0)),
                ("U_B", CallKind::Function, 4, Some(0)),
                ("PROC", CallKind::Do, 5, Some(0)),
                ("DBSEEK", CallKind::Function, 6, Some(0)),
            ]
        );
        assert_eq!(
            r.fields,
            [Field {
                alias: "SA1".into(),
                field: "A1_COD".into(),
                line: 2
            }]
        );
        assert_eq!(
            r.strings
                .iter()
                .map(|s| s.value.as_str())
                .collect::<Vec<_>>(),
            ["PE01", "k"]
        );
    }

    #[test]
    fn argumentos_literais() {
        let r = ir(
            "x := RetSqlName(\"SA1\") + GetMV(cPar, 'MV_Y') + Foo() + Bar(\"a\" + \"b\", {1, \"c\"}, \"d\")\nExecBlock(\"PE01\", .F.)\n",
        );
        let a: Vec<_> = r
            .calls
            .iter()
            .map(|c| (c.name.as_str(), c.args.clone()))
            .collect();
        let s = |v: &str| Some(v.to_string());
        assert_eq!(
            a,
            [
                ("RETSQLNAME", vec![s("SA1")]),
                ("GETMV", vec![None, s("MV_Y")]),
                ("FOO", vec![]),
                ("BAR", vec![None, None, s("d")]),
                ("U_PE01", vec![s("PE01"), None]),
            ]
        );
    }

    #[test]
    fn include_namespace_e_opaco() {
        let r = ir(
            "#include \"protheus.ch\"\n#Include <tbiconn.ch>\nnamespace a.b.c\nBeginSQL Alias x\nSELECT 1\nEndSQL\n",
        );
        assert_eq!(
            r.includes
                .iter()
                .map(|i| (i.path.as_str(), i.line))
                .collect::<Vec<_>>(),
            [("protheus.ch", 1), ("tbiconn.ch", 2)]
        );
        assert_eq!(r.namespace.as_deref(), Some("a.b.c"));
        assert_eq!(
            (
                r.opaque[0].kind.as_str(),
                r.opaque[0].line,
                r.opaque[0].end_line
            ),
            ("beginsql", 4, 6)
        );
    }
}
