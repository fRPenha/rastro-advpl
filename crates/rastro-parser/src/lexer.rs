//! Lexer ADVPL/TLPP (FR-002): tokens com linha; comentários descartados.
//! Diretivas `#` e blocos `BeginSQL`/`BeginContent` saem como um token só (texto cru).

use crate::ir::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ident,
    Number,
    /// Texto sem as aspas (ou sem os colchetes, em `[texto]`).
    Str,
    /// `.T.`, `.F.`, `.and.`, `.or.`, `.not.` ...
    Logic,
    Op,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    /// `;` no meio da linha separa comandos; no fim da linha é continuação e some.
    Semi,
    Newline,
    /// Linha `#...` inteira, com as continuações.
    Directive,
    /// `BeginSQL ... EndSQL` ou `BeginContent ... EndContent`, do início ao fim.
    Opaque,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    pub line: u32,
    /// Linha final (difere de `line` só em diretiva com continuação e bloco opaco).
    pub end: u32,
}

pub struct Lexed<'a> {
    pub tokens: Vec<Token<'a>>,
    pub diagnostics: Vec<Diagnostic>,
}

const OPS2: [&str; 17] = [
    ":=", "::", "->", "==", "!=", "<>", "<=", ">=", "+=", "-=", "*=", "/=", "^=", "%=", "++", "--",
    "**",
];
const OPAQUE: [(&str, &str, &str); 2] = [
    ("beginsql", "endsql", "BeginSQL sem EndSQL"),
    ("begincontent", "endcontent", "BeginContent sem EndContent"),
];
/// Depois destas palavras, `[` abre string e não índice.
const NOT_OPERAND: [&str; 5] = ["return", "if", "elseif", "while", "case"];

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

fn line_end(b: &[u8], i: usize) -> usize {
    b[i..]
        .iter()
        .position(|&c| c == b'\n')
        .map_or(b.len(), |p| i + p)
}

struct Lexer<'a> {
    src: &'a str,
    b: &'a [u8],
    i: usize,
    line: u32,
    logical_start: bool,
    prev_operand: bool,
    out: Lexed<'a>,
}

pub fn lex(src: &str) -> Lexed<'_> {
    let mut lx = Lexer {
        src,
        b: src.as_bytes(),
        i: 0,
        line: 1,
        logical_start: true,
        prev_operand: false,
        out: Lexed {
            tokens: Vec::with_capacity(src.len() / 4),
            diagnostics: vec![],
        },
    };
    lx.run();
    lx.out
}

impl<'a> Lexer<'a> {
    fn push(&mut self, kind: Kind, start: usize, end: usize, end_line: u32) {
        let text = &self.src[start..end];
        self.prev_operand = match kind {
            Kind::Ident => !NOT_OPERAND.iter().any(|k| k.eq_ignore_ascii_case(text)),
            Kind::Logic => matches!(text.len(), 3),
            Kind::Number | Kind::Str | Kind::RParen | Kind::RBracket | Kind::RBrace => true,
            _ => false,
        };
        self.logical_start = kind == Kind::Newline;
        self.out.tokens.push(Token {
            kind,
            text,
            line: self.line,
            end: end_line,
        });
    }

    fn diag(&mut self, line: u32, message: &'static str) {
        self.out.diagnostics.push(Diagnostic { line, message });
    }

    fn peek(&self, k: usize) -> u8 {
        self.b.get(self.i + k).copied().unwrap_or(0)
    }

    fn run(&mut self) {
        let b = self.b;
        while self.i < b.len() {
            let c = b[self.i];
            let n = self.peek(1);
            match c {
                b'\n' => {
                    self.push(Kind::Newline, self.i, self.i + 1, self.line);
                    self.line += 1;
                    self.i += 1;
                }
                // \r, tab, Ctrl-Z de editor DOS e demais controles contam como espaço.
                _ if c <= b' ' => self.i += 1,
                b'/' if n == b'/' => self.i = line_end(b, self.i),
                b'&' if n == b'&' => self.i = line_end(b, self.i),
                b'*' if self.logical_start => self.i = line_end(b, self.i),
                b'/' if n == b'*' => self.block_comment(),
                b'#' if self.logical_start => self.directive(),
                b'"' | b'\'' => self.string(c),
                b'[' if !self.prev_operand && b[self.i..line_end(b, self.i)].contains(&b']') => {
                    self.string(b']')
                }
                b';' => self.semicolon(),
                b'0'..=b'9' => self.number(),
                b'.' if n.is_ascii_digit() => self.number(),
                b'.' if self.logic() => {}
                _ if is_ident(c) => self.ident(),
                _ => self.op(),
            }
        }
    }

    fn block_comment(&mut self) {
        let start_line = self.line;
        match self.src[self.i + 2..].find("*/") {
            Some(p) => {
                let end = self.i + 2 + p + 2;
                self.line += self.b[self.i..end].iter().filter(|&&c| c == b'\n').count() as u32;
                self.i = end;
            }
            None => {
                self.line += self.b[self.i..].iter().filter(|&&c| c == b'\n').count() as u32;
                self.i = self.b.len();
                self.diag(start_line, "comentário /* sem */");
            }
        }
    }

    /// Diretiva até o fim da linha física; `;` no fim continua na próxima.
    fn directive(&mut self) {
        let start = self.i;
        let start_line = self.line;
        let mut end = line_end(self.b, self.i);
        while self.src[start..end].trim_end().ends_with(';') && end < self.b.len() {
            self.line += 1;
            end = line_end(self.b, end + 1);
        }
        let end_line = self.line;
        self.line = start_line;
        self.push(Kind::Directive, start, end, end_line);
        self.line = end_line;
        self.i = end;
    }

    /// String até `close` na mesma linha (ADVPL não tem escape nem string multilinha).
    fn string(&mut self, close: u8) {
        let start = self.i + 1;
        let end_line = line_end(self.b, start);
        match self.b[start..end_line].iter().position(|&c| c == close) {
            Some(p) => {
                self.push(Kind::Str, start, start + p, self.line);
                self.i = start + p + 1;
            }
            None => {
                let end = self.src[start..end_line].trim_end_matches('\r').len() + start;
                self.push(Kind::Str, start, end, self.line);
                self.diag(self.line, "string não terminada");
                self.i = end_line;
            }
        }
    }

    fn semicolon(&mut self) {
        let b = self.b;
        let mut j = self.i + 1;
        while j < b.len() && b[j] != b'\n' && b[j] <= b' ' {
            j += 1;
        }
        if b[j..].starts_with(b"//") || b[j..].starts_with(b"&&") {
            j = line_end(b, j);
        }
        if j >= b.len() || b[j] == b'\n' {
            // Continuação: a linha lógica segue na próxima linha física.
            self.line += (j < b.len()) as u32;
            self.i = j + 1;
        } else {
            self.push(Kind::Semi, self.i, self.i + 1, self.line);
            self.i += 1;
        }
    }

    fn number(&mut self) {
        let start = self.i;
        self.i += 1;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c.is_ascii_alphanumeric()
                || c == b'_'
                || (c == b'.' && self.peek(1).is_ascii_digit())
            {
                self.i += 1;
            } else {
                break;
            }
        }
        self.push(Kind::Number, start, self.i, self.line);
    }

    /// `.T.`, `.and.` etc. Devolve `false` se não for operador lógico.
    fn logic(&mut self) -> bool {
        let len = self.b[self.i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        let word = &self.src[self.i + 1..self.i + 1 + len];
        if self.peek(len + 1) != b'.'
            || !["t", "f", "y", "n", "and", "or", "not"]
                .iter()
                .any(|w| w.eq_ignore_ascii_case(word))
        {
            return false;
        }
        self.push(Kind::Logic, self.i, self.i + len + 2, self.line);
        self.i += len + 2;
        true
    }

    fn ident(&mut self) {
        let start = self.i;
        let first = self.logical_start;
        while self.i < self.b.len() && is_ident(self.b[self.i]) {
            self.i += 1;
        }
        let word = &self.src[start..self.i];
        let opaque = OPAQUE.iter().find(|(o, _, _)| o.eq_ignore_ascii_case(word));
        if let (true, Some(&(_, close, msg))) = (first, opaque) {
            return self.opaque(start, close, msg);
        }
        self.push(Kind::Ident, start, self.i, self.line);
    }

    /// FR-004: do `BeginSQL` até o fim da linha que começa com `EndSQL`, sem análise.
    fn opaque(&mut self, start: usize, close: &str, msg: &'static str) {
        let b = self.b;
        let start_line = self.line;
        let mut end = line_end(b, self.i);
        let found = loop {
            if end >= b.len() {
                break false;
            }
            self.line += 1;
            let ls = end + 1;
            end = line_end(b, ls);
            let t = self.src[ls..end].trim_start();
            if t.len() >= close.len()
                && t.as_bytes()[..close.len()].eq_ignore_ascii_case(close.as_bytes())
                && !t.as_bytes().get(close.len()).is_some_and(|&c| is_ident(c))
            {
                break true;
            }
        };
        if !found {
            self.diag(start_line, msg);
        }
        let end_line = self.line;
        self.line = start_line;
        self.push(Kind::Opaque, start, end, end_line);
        self.line = end_line;
        self.i = end;
    }

    fn op(&mut self) {
        let start = self.i;
        let kind = match self.b[start] {
            b'(' => Kind::LParen,
            b')' => Kind::RParen,
            b'[' => Kind::LBracket,
            b']' => Kind::RBracket,
            b'{' => Kind::LBrace,
            b'}' => Kind::RBrace,
            b',' => Kind::Comma,
            _ => Kind::Op,
        };
        let two = self.src.get(start..start + 2).unwrap_or("");
        self.i += if kind == Kind::Op && OPS2.contains(&two) {
            2
        } else {
            1
        };
        self.push(kind, start, self.i, self.line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;

    fn kinds(src: &str) -> Vec<(Kind, &str, u32)> {
        lex(src)
            .tokens
            .iter()
            .map(|t| (t.kind, t.text, t.line))
            .collect()
    }

    #[test]
    fn strings_numeros_idents_e_seta() {
        assert_eq!(
            kinds("x := SA1->A1_COD + \"a'b\" + 'c' + 1.5"),
            [
                (Ident, "x", 1),
                (Op, ":=", 1),
                (Ident, "SA1", 1),
                (Op, "->", 1),
                (Ident, "A1_COD", 1),
                (Op, "+", 1),
                (Str, "a'b", 1),
                (Op, "+", 1),
                (Str, "c", 1),
                (Op, "+", 1),
                (Number, "1.5", 1),
            ]
        );
    }

    #[test]
    fn comentarios_todos_os_tipos() {
        let src = "* linha toda\na := 1 // fim\nb := 2 && fim\n/* bloco\n */ c := 3";
        let idents: Vec<_> = kinds(src)
            .into_iter()
            .filter(|t| t.0 == Ident)
            .map(|t| (t.1, t.2))
            .collect();
        assert_eq!(idents, [("a", 2), ("b", 3), ("c", 5)]);
        assert!(lex(src).diagnostics.is_empty());
    }

    #[test]
    fn asterisco_no_meio_e_multiplicacao() {
        assert_eq!(kinds("a * b")[1], (Op, "*", 1));
    }

    #[test]
    fn ponto_e_virgula_continua_ou_separa() {
        let k = kinds("a := 1 + ; // comentário\n  2\nb := 1; c := 2");
        assert!(!k.iter().any(|t| t.0 == Newline && t.2 == 1), "{k:?}");
        assert_eq!(k[4], (Number, "2", 2));
        assert!(k.iter().any(|t| t.0 == Semi && t.2 == 3));
    }

    #[test]
    fn codeblock_macro_e_logicos() {
        let k: Vec<_> = kinds("{|x| x .and. !&cVar .or. .T.} @ \\ ?")
            .into_iter()
            .map(|t| t.1)
            .collect();
        assert_eq!(
            k,
            [
                "{", "|", "x", "|", "x", ".and.", "!", "&", "cVar", ".or.", ".T.", "}", "@", "\\",
                "?"
            ]
        );
    }

    #[test]
    fn colchete_string_ou_indice() {
        assert_eq!(kinds("x := [a\"b]")[2], (Str, "a\"b", 1));
        assert_eq!(kinds("aX[1]")[1], (LBracket, "[", 1));
        assert_eq!(kinds("Return [ok]")[1], (Str, "ok", 1));
    }

    #[test]
    fn diretiva_com_continuacao_vira_um_token() {
        let l = lex("#xcommand A <x> => ;\n   B(<x>)\nC()");
        assert_eq!(
            (l.tokens[0].kind, l.tokens[0].line, l.tokens[0].end),
            (Directive, 1, 2)
        );
        assert_eq!((l.tokens[2].text, l.tokens[2].line), ("C", 3));
        // `#` no meio da linha é o operador "diferente".
        assert_eq!(kinds("a # b")[1], (Op, "#", 1));
    }

    #[test]
    fn beginsql_opaco() {
        let l = lex("BeginSQL Alias c\n SELECT 'x\n EndSQL\nFoo()");
        assert_eq!(
            (l.tokens[0].kind, l.tokens[0].line, l.tokens[0].end),
            (Opaque, 1, 3)
        );
        assert_eq!((l.tokens[2].text, l.tokens[2].line), ("Foo", 4));
        assert!(l.diagnostics.is_empty());
        assert_eq!(
            lex("BeginSQL\nSELECT 1").diagnostics[0].message,
            "BeginSQL sem EndSQL"
        );
    }

    #[test]
    fn erros_lexicos_viram_diagnostico() {
        let msgs = |s| {
            lex(s)
                .diagnostics
                .iter()
                .map(|d| d.message)
                .collect::<Vec<_>>()
        };
        assert_eq!(msgs("x := \"abc\ny := 1"), ["string não terminada"]);
        assert_eq!(msgs("/* aberto"), ["comentário /* sem */"]);
        assert_eq!(lex("x := \"abc\ny").tokens[4].line, 2);
    }
}
