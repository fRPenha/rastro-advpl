//! IR P9 por arquivo. Mensagens de diagnóstico são estáticas: nunca carregam trecho do fonte.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    Utf8,
    Cp1252,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub line: u32,
    pub message: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FuncKind {
    Function,
    Static,
    User,
    Main,
    Method,
    WsMethod,
}

/// Escopo P10: `Static Function` vale só no arquivo; método pertence à classe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    File,
    Global,
    Class(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Function {
    /// Em maiúsculas.
    pub name: String,
    pub kind: FuncKind,
    pub scope: Scope,
    pub line: u32,
    pub end_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Class {
    pub name: String,
    pub parent: Option<String>,
    /// Protótipos declarados entre `Class` e `EndClass`.
    pub methods: Vec<String>,
    pub line: u32,
    pub end_line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallKind {
    Function,
    Method,
    /// `ExecBlock("X")` vira chamada a `U_X`.
    ExecBlock,
    /// `Do X [With ...]`.
    Do,
    /// Nome só em tempo de execução: macro `&` ou `ExecBlock`/`ExistBlock` com nome em
    /// variável. `name` é `U_*` quando o alvo é User Function, senão `*`.
    Dynamic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Call {
    pub name: String,
    pub kind: CallKind,
    pub line: u32,
    /// Índice em `FileIr::functions`; `None` fora de função.
    pub caller: Option<usize>,
    /// Literal string de cada argumento (sem aspas); `None` se o argumento não for literal.
    pub args: Vec<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Field {
    pub alias: String,
    pub field: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StrLit {
    pub value: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Include {
    pub path: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opaque {
    /// `beginsql` ou `begincontent`.
    pub kind: String,
    pub text: String,
    pub line: u32,
    pub end_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileIr {
    pub encoding: Encoding,
    pub namespace: Option<String>,
    pub includes: Vec<Include>,
    pub functions: Vec<Function>,
    pub classes: Vec<Class>,
    pub calls: Vec<Call>,
    pub fields: Vec<Field>,
    pub strings: Vec<StrLit>,
    pub menu_texto: Vec<MenuTexto>,
    pub execblock_compostos: Vec<(Option<usize>, u32)>,
    pub opaque: Vec<Opaque>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MenuTexto {
    pub nome: String,
    pub linha: u32,
    pub chamador: Option<usize>,
    pub execblock: bool,
}
