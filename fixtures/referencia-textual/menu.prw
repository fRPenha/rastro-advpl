#Include "Protheus.ch"

// rastro-fixture: synthetic. Fixture sintetica: nenhum codigo real. Casos de referencia textual a simbolo.

// Caso 1: menu em string, executado em runtime. Deve virar referencia textual.
User Function DemoMenu()
    Local aRotina := {}
    aAdd(aRotina, {"Cancelar", 'ExecBlock("DEMOCANC")', 0, 2})
    aAdd(aRotina, {"Visualizar", "ExecBlock('U_DEMOVISU',.F.,.F.)", 0, 2})
Return aRotina

// Caso 2: chamada direta de codigo. Continua aresta de chamada (Chamado por).
User Function DemoDire()
    ExecBlock("DEMOALVO")
Return

// Caso 3: so em comentario. Nao deve gerar aresta nem referencia.
User Function DemoCome()
    // ExecBlock("DEMOMORT")
    /*
    ExecBlock("DEMOMORT2")
    */
Return

// Caso 4: nome parcial. DEMOCANCX nao existe; nao pode casar com DEMOCANC.
User Function DemoParc()
    Local aRotina := {{"Outro", 'ExecBlock("DEMOCANCX")', 0, 2}}
Return aRotina

// Caso 5: chamadas dinamicas sem nome resolvivel. Devem entrar na contagem de aviso.
User Function DemoDina(cNome, cExpr)
    ExecBlock(cNome)
    ExecBlock("DEMO" + cNome)
    &(cExpr)
Return

// Alvos
User Function DemoCanc()
Return .T.
User Function DemoVisu()
Return .T.
User Function DemoAlvo()
Return .T.
User Function DemoMort()
Return .T.
User Function DemoMort2()
Return .T.
