# Filigrane

[English](README.md) | **Français**

Application Windows gratuite qui ajoute un filigrane sur tes PDF et tes photos
avant de les envoyer : pièce d'identité, justificatif, dossier de location…

**Tout se passe sur ton ordinateur. Aucun document n'est envoyé en ligne.**

Ce n'est pas un outil officiel. Le rendu reprend la méthode publiée par
[DossierFacile](https://github.com/MTES-MCT/DossierFacile-Backend), un service public français.

## Installer

1. Télécharge le fichier `Filigrane_…-setup.exe` depuis la page
   [Releases](https://github.com/Agarfield2/App-Filigrane/releases).
2. Ouvre-le et suis les étapes. Aucun droit administrateur n'est nécessaire.

Il faut Windows 10 ou 11 en 64 bits.

**Windows affiche « Windows a protégé votre ordinateur » ?** L'application n'est pas
signée. Vérifie que le fichier vient bien de la page Releases, puis clique sur
*Informations complémentaires* et *Exécuter quand même*.

## Utiliser

1. Dépose tes fichiers ou un dossier dans la fenêtre, ou clique sur la zone de dépôt.
2. Indique le destinataire et le motif. La date du jour est déjà remplie : tu peux la changer
   ou l'effacer.
3. Si une information ne regarde pas le destinataire (numéro de sécurité sociale, IBAN…), clique
   sur **Masquer une zone** et trace un rectangle dessus. Tu peux le répéter sur les autres pages
   ou les autres fichiers : vérifie alors chaque page.
4. Pour n'envoyer que certaines pages d'un PDF, écris leurs numéros dans **Pages à garder**, par
   exemple `1-2, 5`, ou décoche **Garder cette page** sous l'aperçu.
5. Pour envoyer un seul fichier (recto et verso d'une carte, dossier complet…), coche **Réunir en
   un seul PDF** et range les fichiers avec ▲ et ▼.
6. Contrôle l'aperçu, en zoomant si besoin (Ctrl + molette), puis clique sur **Protéger**.

Depuis l'Explorateur, sur un PDF, un JPG ou un PNG :

- **Maj + clic droit**, puis **Protéger avec Filigrane** (sous Windows 10, un clic droit suffit) ;
- ou clic droit, **Ouvrir avec**, puis **Filigrane**.

Les fichiers rejoignent la fenêtre déjà ouverte. Au-delà de 15 fichiers, Windows peut masquer le
raccourci : dépose plutôt le dossier dans la fenêtre. Avant de réunir des fichiers ouverts ainsi,
vérifie leur ordre. Si Windows demande quelle application utiliser, ne choisis pas *Toujours* :
Filigrane deviendrait l'application par défaut.

Le résultat s'enregistre à côté de l'original : `carte.pdf` donne `carte_filigrane.pdf`.
Des fichiers réunis donnent `dossier_filigrane.pdf`, à côté du premier. Si l'un d'eux échoue, aucun
PDF n'est créé : un dossier incomplet pourrait passer pour complet.
L'original n'est jamais modifié et aucun résultat précédent n'est écrasé.

| | Pièce d'identité, justificatif | Autre PDF (contrat, devis, cours…) |
|---|---|---|
| Fichiers | PDF, JPG, PNG | PDF |
| Texte du document | plus sélectionnable | toujours sélectionnable |
| Auteur, pièces jointes, texte caché, liens, scripts | retirés | **conservés** ; si des pages sont retirées, seuls restent le texte caché et les liens web |
| Masquer une zone | oui, l'information est absente du résultat | non |
| Retirer le filigrane | difficile sur une carte ou une photo, **plus facile sur du texte noir** | facile |

## Vie privée

- L'application n'envoie rien et ne contient ni compte, ni publicité, ni statistiques.
- Seuls les réglages d'aspect sont retenus. Le destinataire, le motif, les mots de
  passe, les zones masquées et les pages choisies ne sont jamais enregistrés.
- L'affichage utilise Microsoft WebView2, déjà présent sur la plupart des PC. L'application
  lui coupe l'accès à Internet. S'il manque, l'installateur le télécharge chez Microsoft.
- Si l'affichage plante, aucun rapport n'est envoyé à Microsoft. Celui que Windows garde sur le
  PC est effacé au lancement suivant de Filigrane.
- Si ton dossier est synchronisé (OneDrive, Google Drive…), ce service met lui-même
  tes fichiers en ligne.

## Limites

- Un filigrane décourage la réutilisation d'un document, sans la rendre impossible.
- Sur un document en texte noir (fiche de paie, avis d'imposition…), un simple réglage de
  luminosité peut effacer le filigrane. Coche **Renforcer pour un document en texte noir** :
  deux lignes sur cinq passent en noir plein et résistent. Contrôle l'aperçu, car elles
  peuvent gêner la lecture d'un montant.
- Des copies du même document avec des textes différents (autre destinataire, autre date)
  peuvent être combinées pour le rendre illisible. À une même personne, renvoie le même
  fichier plutôt que d'en créer un nouveau.
- Masquer une zone n'agit que sur le résultat : l'original garde tout, et le nom du fichier peut
  lui aussi contenir une information.
- Une information masquée peut se trouver ailleurs sur la page : QR code, code-barres, bande de
  lecture d'une carte d'identité. Masque-les aussi.
- Le filigrane peut recouvrir un QR code : vérifie qu'il se scanne encore.
- Un PDF protégé par mot de passe donne un résultat **sans** mot de passe.
- N'ouvre que des fichiers de confiance : un PDF piégé peut faire fermer l'application.
- Un PDF dont une page est illisible est refusé en entier.
- Un filigrane qui ne tient pas en entier sur une page est refusé : raccourcis le texte ou réduis la
  taille.
- Si tu retires des pages en « Autre PDF » :
  - les signets, les liens entre pages, les pièces jointes, les scripts et les propriétés du PDF
    (auteur, titre…) sont retirés ;
  - les champs de formulaire restent visibles, mais ne peuvent plus être remplis ;
  - certains PDF sont refusés par prudence : PDF à calques, certains formulaires vierges, très
    grands plans vectoriels, certains scans compressés, grande image étalée sur plusieurs
    pages (page web imprimée en PDF). Garde alors toutes les pages, ou choisis « Pièce
    d'identité, justificatif » ;
  - ce qu'une page gardée contient sans le montrer peut rester dans le fichier, par exemple la
    partie rognée d'une image, ou une planche recopiée en entier sur chaque page ;
  - une police partagée peut révéler quels caractères le document entier utilise, pas son texte.

  Pour un document sensible, choisis « Pièce d'identité, justificatif » : seul ce qui est visible
  est gardé.
- L'arabe, l'hébreu et les emojis ne peuvent pas servir de texte de filigrane.

## Développer

Le moteur est en Rust, la fenêtre utilise [Tauri](https://tauri.app).

| Dossier | Rôle |
|---|---|
| `crates/filigrane-core` | moteur : lecture, rendu, écriture |
| `crates/filigrane-appli` | logique de l'application, sans fenêtre |
| `crates/filigrane-cli` | ligne de commande |
| `src-tauri`, `ui` | fenêtre et interface |
| `reference` | script Python d'origine et images de comparaison |

Il faut [Rust](https://rustup.rs) et Node.js 22, puis :

```powershell
powershell -ExecutionPolicy Bypass -File outils\pdfium.ps1   # PDFium, version vérifiée
npm install
npm run build
node outils\licences.mjs      # liste des licences, incluse dans l'application
npm run tauri dev             # lancer l'application
cargo test --workspace        # tests du moteur
npm test                      # tests de l'interface
npm run tauri build           # créer l'installateur
```

En ligne de commande :

```powershell
$env:PDFIUM_DIR = "vendor\pdfium"
cargo run -p filigrane-cli -- carte.pdf -t "Location - Agence Dupont"
cargo run -p filigrane-cli -- --help
```

Contrairement au script d'origine, `--unique` n'écrit pas en gras : une seule police est incorporée.

Avec la version GNU de Rust, il faut un GCC récent (MSYS2) en tête du PATH.

## Contribuer

Les signalements et les propositions sont les bienvenus, en français ou en anglais : voir
[CONTRIBUTING](CONTRIBUTING.md) et le [code de conduite](CODE_OF_CONDUCT.md). Signale une faille de
sécurité [en privé](SECURITY.md). Voir aussi la page [accessibilité](ACCESSIBILITY.md). Ces documents
sont en anglais.

## Licence

[MIT](LICENSE). Les composants utilisés gardent leur propre licence : voir *À propos*,
puis *Licences des composants*, dans l'application.
