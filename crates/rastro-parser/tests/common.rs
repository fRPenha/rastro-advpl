// Helpers compartilhados pelos testes de fixture.
#![allow(dead_code)]

use rastro_parser::ir::*;

pub fn fixture(name: &str) -> FileIr {
    let path = format!("{}/../../fixtures/advpl/{name}", env!("CARGO_MANIFEST_DIR"));
    rastro_parser::parse_bytes(&std::fs::read(path).unwrap())
}

/// (nome, tipo, escopo, linha, linha final)
pub fn funcs(ir: &FileIr) -> Vec<(&str, FuncKind, Scope, u32, u32)> {
    ir.functions
        .iter()
        .map(|f| (f.name.as_str(), f.kind, f.scope.clone(), f.line, f.end_line))
        .collect()
}

/// (nome, tipo, linha, função chamadora)
pub fn calls(ir: &FileIr) -> Vec<(&str, CallKind, u32, Option<&str>)> {
    ir.calls
        .iter()
        .map(|c| {
            let caller = c.caller.map(|i| ir.functions[i].name.as_str());
            (c.name.as_str(), c.kind, c.line, caller)
        })
        .collect()
}
