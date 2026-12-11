# Resultado esperado (fixture fontes/menu.prw)

| Símbolo | Chamado por | Referenciado por texto |
|---|---|---|
| U_DEMOCANC | — | U_DEMOMENU (string de menu, aspas simples) |
| U_DEMOVISU | — | U_DEMOMENU (string de menu, aspas duplas, com U_) |
| U_DEMOALVO | U_DEMODIRE | — |
| U_DEMOMORT, U_DEMOMORT2 | — | — (só em comentário) |
| `DEMOCANCX` (inexistente) | — | não pode casar com U_DEMOCANC (nome parcial) |

Aviso de chamada dinâmica sem nome resolvido: 3 em U_DEMODINA
(`ExecBlock(cNome)`, `ExecBlock("DEMO"+cNome)`, `&(cExpr)`).

