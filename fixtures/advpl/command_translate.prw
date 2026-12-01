// rastro-fixture: synthetic
// Caso: #command e #translate criam sintaxe que esconde chamadas.
#include "protheus.ch"

#xcommand RFX LOG <cMsg> => ConOut("[RFX] " + <cMsg>)
#command RFX SOMA <a> COM <b> TO <v> => <v> := U_RFXCMD02(<a>, <b>)
#translate RFXDOBRO(<x>) => (<x> * 2)

User Function RFXCMD01()
    Local nTotal := 0
    RFX SOMA 1 COM 2 TO nTotal
    RFX LOG cValToChar(RFXDOBRO(nTotal))
Return nTotal

User Function RFXCMD02(nA, nB)
Return nA + nB
