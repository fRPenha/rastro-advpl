// rastro-fixture: synthetic
// Caso: acesso a campo por alias->campo e alias->(expressão).
#include "protheus.ch"

User Function RFXALI01()
    Local cNome := ""
    DbSelectArea("SA1")
    SA1->(DbSetOrder(1))
    If SA1->(DbSeek(xFilial("SA1") + "000001"))
        cNome := SA1->A1_NOME
        RecLock("SA1", .F.)
        SA1->A1_NREDUZ := Left(cNome, 20)
        MsUnlock()
    EndIf
Return cNome
