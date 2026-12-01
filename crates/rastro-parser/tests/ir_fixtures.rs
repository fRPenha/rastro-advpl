//! T4: chamadas, campos, includes, literais e trechos opacos por fixture (AC-002).

mod common;
use common::*;
use rastro_parser::ir::{CallKind::*, Encoding};

#[test]
fn chamada_entre_user_functions() {
    let ir = fixture("user_function.prw");
    assert_eq!(
        calls(&ir),
        [
            ("U_RFXUSR02", Function, 6, Some("RFXUSR01")),
            ("UPPER", Function, 10, Some("RFXUSR02"))
        ]
    );
    assert_eq!(ir.strings[0].value, "ola");
}

#[test]
fn chamada_a_static_function() {
    let ir = fixture("static_function.prw");
    assert_eq!(calls(&ir), [("FSOMA", Function, 6, Some("RFXSTA01"))]);
}

#[test]
fn alias_campo() {
    let ir = fixture("alias_campo.prw");
    let f: Vec<_> = ir
        .fields
        .iter()
        .map(|f| (f.alias.as_str(), f.field.as_str(), f.line))
        .collect();
    assert_eq!(f, [("SA1", "A1_NOME", 10), ("SA1", "A1_NREDUZ", 12)]);
    let names: Vec<_> = calls(&ir).into_iter().map(|c| c.0).collect();
    assert_eq!(
        names,
        [
            "DBSELECTAREA",
            "DBSETORDER",
            "DBSEEK",
            "XFILIAL",
            "RECLOCK",
            "LEFT",
            "MSUNLOCK"
        ]
    );
}

#[test]
fn execblock_vira_chamada_u_() {
    let ir = fixture("pe_execblock.prw");
    assert_eq!(
        calls(&ir),
        [
            ("EXISTBLOCK", Function, 7, Some("RFXPE01")),
            ("U_RFXPEX01", ExecBlock, 8, Some("RFXPE01")),
        ]
    );
}

#[test]
fn includes() {
    let ir = fixture("include_directive.prw");
    let i: Vec<_> = ir
        .includes
        .iter()
        .map(|i| (i.path.as_str(), i.line))
        .collect();
    assert_eq!(i, [("protheus.ch", 3), ("rastro_fixture.ch", 4)]);
    assert_eq!(fixture("rastro_fixture.ch").diagnostics, []);
}

#[test]
fn beginsql_fica_opaco() {
    let ir = fixture("beginsql.prw");
    assert_eq!(ir.diagnostics, []);
    let o = &ir.opaque[0];
    assert_eq!((o.kind.as_str(), o.line, o.end_line), ("beginsql", 7, 13));
    assert!(o.text.contains("%table:SA1%"));
    // Nada do SQL vira chamada ou campo.
    let names: Vec<_> = calls(&ir).into_iter().map(|c| c.0).collect();
    assert_eq!(names, ["GETNEXTALIAS", "DBCLOSEAREA"]);
    assert_eq!(ir.fields, []);
}

#[test]
fn command_e_translate_pulados_sem_diagnostico() {
    let ir = fixture("command_translate.prw");
    assert_eq!(ir.diagnostics, []);
    // A chamada a U_RFXCMD02 está escondida no #command: o parser não expande diretivas.
    let names: Vec<_> = calls(&ir).into_iter().map(|c| c.0).collect();
    assert_eq!(names, ["CVALTOCHAR", "RFXDOBRO"]);
}

#[test]
fn cp1252_decodificado() {
    let ir = fixture("cp1252.prw");
    assert_eq!(ir.encoding, Encoding::Cp1252);
    assert_eq!(ir.diagnostics, []);
    assert_eq!(ir.strings[0].value, "Operação concluída: açúcar e pão");
}

#[test]
fn metodo_e_construtor_tlpp() {
    let ir = fixture("class_namespace.tlpp");
    assert_eq!(
        calls(&ir),
        [
            ("RFXPEDIDO", Function, 21, Some("RFXTLPP01")),
            ("NEW", Method, 21, Some("RFXTLPP01")),
            ("TOTAL", Method, 22, Some("RFXTLPP01")),
        ]
    );
}
