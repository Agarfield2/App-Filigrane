# Installe Filigrane, contrôle les raccourcis de l'Explorateur, réinstalle, désinstalle.
#   ./outils/essai-installateur.ps1 chemin\Filigrane_x.y.z_x64-setup.exe
# Prévu pour une machine neuve : refuse de démarrer si Filigrane est déjà installée.
param([Parameter(Mandatory)][string]$Installateur)
$ErrorActionPreference = 'Stop'

$classes = 'HKCU:\Software\Classes'
$desinstallation = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Filigrane'
$extensions = '.pdf', '.jpg', '.jpeg', '.png'
$temoin = 'Autre.Programme'

if ((Test-Path $desinstallation) -and -not $env:CI) {
  throw 'Filigrane est déjà installée : cet essai la remplacerait, puis la retirerait.'
}

function Get-Valeur($cle, $nom) {
  if (Test-Path "$classes\$cle") { (Get-Item "$classes\$cle").GetValue($nom) }
}

function Confirm-Egal($quoi, $obtenu, $attendu) {
  if ($obtenu -cne $attendu) { throw "$quoi : « $obtenu » au lieu de « $attendu »" }
}

function Get-Defauts { ($extensions | ForEach-Object { "$_=$(Get-Valeur $_ '')" }) -join ' ' }

function Confirm-Voisins($defauts) {
  Confirm-Egal 'applications par défaut' (Get-Defauts) $defauts
  foreach ($e in $extensions) {
    Confirm-Egal "$e, autre programme" (Get-Valeur "$e\OpenWithProgids" $temoin) ''
    Confirm-Egal "$e, autre raccourci" (Get-Valeur "SystemFileAssociations\$e\shell\$temoin" '') 'Autre'
  }
}

function Confirm-Raccourcis {
  $dossier = (Get-ItemProperty $desinstallation).InstallLocation.Trim('"')
  $programme = Join-Path $dossier 'filigrane-app.exe'
  if (-not (Test-Path $programme)) { throw "Programme absent : $programme" }
  $commande = "`"$programme`" `"%1`""
  $attendus = @(
    , @('Filigrane.Document', '', 'Document')
    , @('Filigrane.Document\Application', 'ApplicationName', 'Filigrane')
    , @('Filigrane.Document\shell\open\command', '', $commande)
    , @('Applications\filigrane-app.exe', 'FriendlyAppName', 'Filigrane')
    , @('Applications\filigrane-app.exe\shell\open\command', '', $commande)
  )
  foreach ($e in $extensions) {
    $raccourci = "SystemFileAssociations\$e\shell\Filigrane"
    $attendus += , @('Applications\filigrane-app.exe\SupportedTypes', $e, '')
    $attendus += , @("$e\OpenWithProgids", 'Filigrane.Document', '')
    $attendus += , @($raccourci, '', 'Protéger avec Filigrane')
    $attendus += , @($raccourci, 'Icon', $programme)
    $attendus += , @("$raccourci\command", '', $commande)
  }
  foreach ($a in $attendus) { Confirm-Egal "$($a[0]) [$($a[1])]" (Get-Valeur $a[0] $a[1]) $a[2] }
}

function Install-Filigrane {
  $p = Start-Process $Installateur '/S' -Wait -PassThru
  Confirm-Egal "code de l'installateur" $p.ExitCode 0
}

function Uninstall-Filigrane {
  Start-Process (Get-ItemProperty $desinstallation).UninstallString.Trim('"') '/S' -Wait
  # Le programme de désinstallation se recopie ailleurs et rend la main aussitôt
  $fin = (Get-Date).AddMinutes(1)
  # Les deux dernières clés qu'il retire, dans cet ordre
  $dernieres = "$classes\Filigrane.Document", "$classes\Applications\filigrane-app.exe"
  while ((@($desinstallation) + $dernieres | Where-Object { Test-Path $_ })) {
    if ((Get-Date) -gt $fin) { throw 'La désinstallation ne se termine pas, ou oublie des clés.' }
    Start-Sleep -Milliseconds 200
  }
}

$defauts = Get-Defauts
# Sinon, Windows ou un autre programme se sert déjà de cette clé
$pngNeuve = -not (Test-Path "$classes\.png")
try {
  foreach ($e in $extensions) {
    foreach ($cle in "$e\OpenWithProgids", "SystemFileAssociations\$e\shell\$temoin") {
      if (-not (Test-Path "$classes\$cle")) { New-Item "$classes\$cle" -Force | Out-Null }
    }
    New-ItemProperty "$classes\$e\OpenWithProgids" -Name $temoin -Value '' -Force | Out-Null
    Set-Item "$classes\SystemFileAssociations\$e\shell\$temoin" -Value 'Autre'
  }

  foreach ($passage in 'installation', 'réinstallation') {
    Install-Filigrane
    Confirm-Raccourcis
    Confirm-Voisins $defauts
    "$passage : raccourcis présents"
  }

  # Une extension sans autre raccourci : ses clés parentes doivent disparaître aussi
  Remove-Item "$classes\SystemFileAssociations\.png\shell\$temoin" -Recurse
  Remove-ItemProperty "$classes\.png\OpenWithProgids" -Name $temoin
  Uninstall-Filigrane
  if ($pngNeuve -and (Test-Path "$classes\.png")) { throw 'Clé vide oubliée : .png' }
  if (-not (Test-Path "$classes\.png\OpenWithProgids")) { New-Item "$classes\.png\OpenWithProgids" -Force | Out-Null }
  New-ItemProperty "$classes\.png\OpenWithProgids" -Name $temoin -Value '' -Force | Out-Null
  if (Test-Path "$classes\SystemFileAssociations\.png") { throw 'Clé vide oubliée : SystemFileAssociations\.png' }
  New-Item "$classes\SystemFileAssociations\.png\shell\$temoin" -Force -Value 'Autre' | Out-Null
  Confirm-Voisins $defauts
  foreach ($e in $extensions) {
    if (Test-Path "$classes\SystemFileAssociations\$e\shell\Filigrane") { throw "Raccourci oublié : $e" }
    Confirm-Egal "$e, « Ouvrir avec »" (Get-Valeur "$e\OpenWithProgids" 'Filigrane.Document') $null
  }
  'désinstallation : aucune trace, autres programmes intacts'
} finally {
  foreach ($e in $extensions) {
    Remove-ItemProperty "$classes\$e\OpenWithProgids" -Name $temoin -ErrorAction SilentlyContinue
    Remove-Item "$classes\SystemFileAssociations\$e\shell\$temoin" -Recurse -ErrorAction SilentlyContinue
  }
}
