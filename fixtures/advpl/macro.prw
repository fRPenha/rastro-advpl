// rastro-fixture: synthetic
// Caso: chamada dinâmica por macro; os candidatos do fonte ficam rebaixados.
#include "protheus.ch"

User Function RFXMAC01(cFun)
    Local xRet := &(cFun + "()")
    Local cAlias := "SA1"
    (&cAlias)->(dbGoTop())
Return xRet

Static Function fMacroSemUso()
Return .T.
