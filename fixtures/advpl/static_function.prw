// rastro-fixture: synthetic
// Caso: Static Function visível só no próprio fonte; uma nunca é chamada.
#include "protheus.ch"

User Function RFXSTA01()
Return fSoma(1, 2)

Static Function fSoma(nA, nB)
Return nA + nB

Static Function fNuncaChamada()
Return .T.
