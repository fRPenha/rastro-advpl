// rastro-fixture: synthetic
// Caso: rotina automática chamada por MsExecAuto com codeblock.
#include "protheus.ch"

User Function RFXEXA01()
    Local aCab := {}
    Local aItens := {}
    Private lMsErroAuto := .F.
    MSExecAuto({|x, y, z| MATA410(x, y, z)}, aCab, aItens, 3)
    If lMsErroAuto
        MostraErro()
    EndIf
Return !lMsErroAuto
