// rastro-fixture: synthetic
// Caso: tabela por RetSqlName, campo por alias->campo e parâmetro MV_ por SuperGetMV/GetMV.
#include "protheus.ch"

User Function RFXTAB01()
    Local cTab := RetSqlName("SA1")
    Local nDias := SuperGetMV("MV_RFXDIAS", .F., 30)
    Local cCod := SA1->A1_COD
    If GetMV("MV_RFXATIV")
        cCod := cCod + cValToChar(nDias)
    EndIf
Return cTab + cCod
