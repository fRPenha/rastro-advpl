// rastro-fixture: synthetic
// Caso: Embedded SQL entre BeginSQL e EndSQL, com %table% e %exp%.
#include "protheus.ch"

User Function RFXSQL01(cCliente)
    Local cAlias := GetNextAlias()
    BeginSQL Alias cAlias
        SELECT A1_COD, A1_NOME
        FROM %table:SA1% SA1
        WHERE A1_FILIAL = %xFilial:SA1%
          AND A1_COD = %exp:cCliente%
          AND SA1.%notDel%
    EndSQL
    (cAlias)->(DbCloseArea())
Return
