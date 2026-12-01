//! FR-001: UTF-8 se válido; senão cp1252 (padrão dos fontes Protheus).

use crate::ir::Encoding;
use std::borrow::Cow;

pub fn decode(bytes: &[u8]) -> (Cow<'_, str>, Encoding) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (
            Cow::Borrowed(s.strip_prefix('\u{feff}').unwrap_or(s)),
            Encoding::Utf8,
        ),
        Err(_) => (
            encoding_rs::WINDOWS_1252
                .decode_without_bom_handling(bytes)
                .0,
            Encoding::Cp1252,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_cp1252_e_bom() {
        assert_eq!(
            decode(b"Fun\xe7\xe3o"),
            (Cow::from("Função"), Encoding::Cp1252)
        );
        assert_eq!(
            decode("Função".as_bytes()),
            (Cow::from("Função"), Encoding::Utf8)
        );
        assert_eq!(decode(b"\xef\xbb\xbfx").0, "x");
    }
}
