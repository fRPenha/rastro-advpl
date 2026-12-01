// rastro-fixture: synthetic
// Caso: funções chamadas pelo dicionário (validação, gatilho) e pelo menu.
#include "protheus.ch"

User Function RFXDIC01(cCod)
Return !Empty(cCod)

User Function RFXDIC02(cCod)
Return Upper(cCod)

User Function RFXDIC03()
    Local nDias := SuperGetMV("MV_ZZTESTE", .F., 5)
    Local cTab := RetSqlName("ZZ1")
Return nDias
