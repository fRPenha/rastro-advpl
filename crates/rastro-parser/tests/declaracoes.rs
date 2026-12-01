//! T3: declarações e escopo por fixture (AC-002).

mod common;
use common::*;
use rastro_parser::ir::{FuncKind::*, Scope::*};

#[test]
fn user_function() {
    let ir = fixture("user_function.prw");
    assert_eq!(ir.diagnostics, []);
    assert_eq!(
        funcs(&ir),
        [
            ("RFXUSR01", User, Global, 5, 7),
            ("RFXUSR02", User, Global, 9, 10)
        ]
    );
}

#[test]
fn static_function_tem_escopo_de_arquivo() {
    let ir = fixture("static_function.prw");
    assert_eq!(ir.diagnostics, []);
    assert_eq!(
        funcs(&ir),
        [
            ("RFXSTA01", User, Global, 5, 6),
            ("FSOMA", Static, File, 8, 9),
            ("FNUNCACHAMADA", Static, File, 11, 12),
        ]
    );
}

#[test]
fn classe_tlpp_com_namespace() {
    let ir = fixture("class_namespace.tlpp");
    assert_eq!(ir.diagnostics, []);
    assert_eq!(ir.namespace.as_deref(), Some("rastro.fixture.vendas"));
    let c = &ir.classes[0];
    assert_eq!(
        (c.name.as_str(), c.parent.as_deref(), c.line, c.end_line),
        ("RFXPEDIDO", None, 7, 11)
    );
    assert_eq!(c.methods, ["NEW", "TOTAL"]);
    let pedido = Class("RFXPEDIDO".into());
    assert_eq!(
        funcs(&ir),
        [
            ("NEW", Method, pedido.clone(), 13, 15),
            ("TOTAL", Method, pedido, 17, 18),
            ("RFXTLPP01", User, Global, 20, 22),
        ]
    );
}

#[test]
fn varias_funcoes_no_mesmo_fonte() {
    for (file, n) in [
        ("pe_execblock.prw", 2),
        ("command_translate.prw", 2),
        ("alias_campo.prw", 1),
    ] {
        let ir = fixture(file);
        assert_eq!(ir.diagnostics, [], "{file}");
        assert_eq!(ir.functions.len(), n, "{file}");
    }
}
