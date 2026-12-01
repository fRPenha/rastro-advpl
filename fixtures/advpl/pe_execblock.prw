// rastro-fixture: synthetic
// Caso: ponto de entrada chamado por ExistBlock/ExecBlock (nome em string).
#include "protheus.ch"

User Function RFXPE01()
    Local lRet := .T.
    If ExistBlock("RFXPEX01")
        lRet := ExecBlock("RFXPEX01", .F., .F., {lRet})
    EndIf
Return lRet

User Function RFXPEX01()
Return ParamIxb[1]
