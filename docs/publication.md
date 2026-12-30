# Publier une version

1. Mettre le même numéro dans `Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json`
   et la fenêtre « À propos » (`ui/index.html`).
   Ne pas publier un installateur construit sur un PC personnel : le programme contient
   des chemins de dossiers, dont le nom d'utilisateur.
2. Attendre que les vérifications GitHub réussissent, puis récupérer l'artefact
   `installateur-windows`.
3. L'essayer sur un Windows **sans outils de développement** : installation sans droits
   administrateur, un PDF, une photo, un PDF avec mot de passe, puis désinstallation.
   Essayer aussi « Protéger avec Filigrane » (Maj + clic droit) sur deux fichiers, et
   « Ouvrir avec ». La CI contrôle les clés du registre, pas ce que l'Explorateur affiche.
4. Créer la Release avec l'installateur et `SHA256SUMS.txt`.

## Signature

L'installateur n'est pas signé : Windows SmartScreen peut afficher un avertissement.

[SignPath Foundation](https://signpath.org/terms) signe gratuitement des projets open
source, sur dossier. D'après ses conditions, consultées en décembre 2026, il faut
notamment un dépôt public, une licence open source, une construction automatisée depuis
ce dépôt, l'authentification à deux facteurs et une page décrivant la politique de
signature. Le certificat est au nom de SignPath Foundation. Relire les conditions avant
de postuler, une fois une première version publiée.

## Contrôle réseau

À refaire à chaque mise à jour de Tauri : lancer l'application avec la variable
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--log-net-log=C:\chemin\reseau.json`, protéger un
fichier, fermer. Le journal ne doit contenir que `tauri.localhost` et `ipc.localhost`,
et aucun événement `SOCKET_BYTES_SENT` ou `UDP_BYTES_SENT`. `UDP_CONNECT` seul est normal :
Chromium regarde si le PC a l'IPv6, sans rien envoyer.

`--host-resolver-rules` ne couvre pas WebRTC, que ferme `--webrtc-ip-handling-policy`.

Ce journal ne voit pas tout : le module de compte Microsoft de WebView2 (`oneauth.dll`) se
connecte par Windows, sans passer par Chromium. Les options `ms…OneAuth…` l'empêchent de se
charger. Elles ne sont pas documentées par Microsoft et peuvent changer : vérifier aussi, avec
`netstat -ano`, sur une dizaine de lancements d'une minute, qu'aucun processus
`msedgewebview2.exe` de Filigrane n'a de connexion extérieure. Un seul lancement ne suffit pas,
la connexion est intermittente.

Refaire ce contrôle en faisant planter WebView2 : ouvrir l'application avec
`--remote-debugging-port=9333` dans la même variable, puis envoyer `Page.crash` et, à un autre
lancement, `Browser.crash` par ce port. Sans le réglage de `src-tauri/src/fenetre.rs`, le processus
`crashpad-handler` se connecte aussitôt à Microsoft pour envoyer un rapport.

## Mettre PDFium à jour

PDFium lit des fichiers qui peuvent être piégés : le mettre à jour à chaque version de
l'application.

Le numéro et l'empreinte sont dans `outils/pdfium.ps1`. La version doit rester celle que
vise `pdfium-render`. Relancer ensuite tous les tests.
