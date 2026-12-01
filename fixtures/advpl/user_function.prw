// rastro-fixture: synthetic
// Caso: User Function simples, com chamada a outra User Function.
#include "protheus.ch"

User Function RFXUSR01()
    Local cMsg := U_RFXUSR02("ola")
Return cMsg

User Function RFXUSR02(cTexto)
Return Upper(cTexto)
