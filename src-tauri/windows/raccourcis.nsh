; Raccourcis de l'Explorateur, pour le compte Windows de la personne seulement :
; « Protéger avec Filigrane » au clic droit, et Filigrane dans « Ouvrir avec ».
;
; La valeur par défaut d'une extension n'est jamais écrite : Filigrane se propose, sans
; devenir l'application par défaut. Les extensions servent aussi à d'autres programmes.

!define CLASSES "Software\Classes"
!define PROGRAMME "Applications\filigrane-app.exe"

!macro PREVENIR_EXPLORATEUR
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro AJOUTER_EXTENSION E
  WriteRegStr HKCU "${CLASSES}\${PROGRAMME}\SupportedTypes" "${E}" ""
  WriteRegStr HKCU "${CLASSES}\${E}\OpenWithProgids" "Filigrane.Document" ""
  WriteRegStr HKCU "${CLASSES}\SystemFileAssociations\${E}\shell\Filigrane" "" "Prot${U+00E9}ger avec Filigrane"
  WriteRegStr HKCU "${CLASSES}\SystemFileAssociations\${E}\shell\Filigrane" "Icon" "$INSTDIR\filigrane-app.exe"
  WriteRegStr HKCU "${CLASSES}\SystemFileAssociations\${E}\shell\Filigrane\command" "" '"$INSTDIR\filigrane-app.exe" "%1"'
!macroend

; Supprime une clé sans sous-clé ni valeur : un autre programme peut s'en servir
!macro RETIRER_SI_VIDE CLE
  Push $0
  EnumRegKey $0 HKCU "${CLE}" 0
  ${If} $0 == ""
    ClearErrors
    EnumRegValue $0 HKCU "${CLE}" 0
    ${If} ${Errors}
      DeleteRegKey HKCU "${CLE}"
    ${EndIf}
  ${EndIf}
  ClearErrors
  Pop $0
!macroend

!macro RETIRER_EXTENSION E
  DeleteRegValue HKCU "${CLASSES}\${E}\OpenWithProgids" "Filigrane.Document"
  !insertmacro RETIRER_SI_VIDE "${CLASSES}\${E}\OpenWithProgids"
  !insertmacro RETIRER_SI_VIDE "${CLASSES}\${E}"
  DeleteRegKey HKCU "${CLASSES}\SystemFileAssociations\${E}\shell\Filigrane"
  !insertmacro RETIRER_SI_VIDE "${CLASSES}\SystemFileAssociations\${E}\shell"
  !insertmacro RETIRER_SI_VIDE "${CLASSES}\SystemFileAssociations\${E}"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "${CLASSES}\Filigrane.Document" "" "Document"
  WriteRegStr HKCU "${CLASSES}\Filigrane.Document\Application" "ApplicationName" "Filigrane"
  WriteRegStr HKCU "${CLASSES}\Filigrane.Document\shell\open\command" "" '"$INSTDIR\filigrane-app.exe" "%1"'
  WriteRegStr HKCU "${CLASSES}\${PROGRAMME}" "FriendlyAppName" "Filigrane"
  WriteRegStr HKCU "${CLASSES}\${PROGRAMME}\shell\open\command" "" '"$INSTDIR\filigrane-app.exe" "%1"'
  !insertmacro AJOUTER_EXTENSION ".pdf"
  !insertmacro AJOUTER_EXTENSION ".jpg"
  !insertmacro AJOUTER_EXTENSION ".jpeg"
  !insertmacro AJOUTER_EXTENSION ".png"
  !insertmacro PREVENIR_EXPLORATEUR
!macroend

; Après, et non avant : la personne peut encore annuler quand Filigrane est ouverte
!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro RETIRER_EXTENSION ".pdf"
  !insertmacro RETIRER_EXTENSION ".jpg"
  !insertmacro RETIRER_EXTENSION ".jpeg"
  !insertmacro RETIRER_EXTENSION ".png"
  DeleteRegKey HKCU "${CLASSES}\Filigrane.Document"
  DeleteRegKey HKCU "${CLASSES}\${PROGRAMME}"
  !insertmacro PREVENIR_EXPLORATEUR
!macroend
