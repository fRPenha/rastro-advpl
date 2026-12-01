//! Parser de fontes ADVPL/TLPP: lexer próprio e parser recursivo tolerante (D-003).

mod decode;
pub mod ir;
pub mod lexer;
mod parser;

pub use decode::decode;
pub use ir::FileIr;
pub use parser::parse;

/// Decodifica (UTF-8, senão cp1252) e analisa um fonte.
pub fn parse_bytes(bytes: &[u8]) -> FileIr {
    let (src, enc) = decode(bytes);
    parse(&src, enc)
}
