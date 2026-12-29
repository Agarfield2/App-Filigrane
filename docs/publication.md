# Publier une version

1. Mettre le même numéro dans `Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json`
   et la fenêtre « À propos » (`ui/index.html`).
2. Attendre que les vérifications GitHub réussissent, puis récupérer l'artefact
   `installateur-windows`.
3. L'essayer sur un Windows **sans outils de développement** : installation sans droits
   administrateur, un PDF, une photo, un PDF avec mot de passe, puis désinstallation.
4. Créer la Release avec l'installateur et `SHA256SUMS.txt`.

## Signature

L'installateur n'est pas signé : Windows SmartScreen peut afficher un avertissement.

[SignPath Foundation](https://signpath.org/terms) signe gratuitement des projets open
source, sur dossier. D'après ses conditions, consultées en décembre 2026, il faut
notamment un dépôt public, une licence open source, une construction automatisée depuis
ce dépôt, l'authentification à deux facteurs et une page décrivant la politique de
signature. Le certificat est au nom de SignPath Foundation. Relire les conditions avant
de postuler, une fois une première version publiée.

## Mettre PDFium à jour

Le numéro et l'empreinte sont dans `outils/pdfium.ps1`. La version doit rester celle que
vise `pdfium-render`. Relancer ensuite tous les tests.
