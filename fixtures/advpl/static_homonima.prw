// rastro-fixture: synthetic
// Caso: Static Function com o mesmo nome de outra em static_function.prw.
#include "protheus.ch"

User Function RFXHOM01()
Return fSoma(10, 20)

Static Function fSoma(nA, nB)
Return nA + nB + 1
