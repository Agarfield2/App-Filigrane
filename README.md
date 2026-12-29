# Filigrane

Script Python qui ajoute un filigrane sur des PDF et des photos (JPG, PNG).
Le style par défaut s'inspire de FiligraneFacile, le service public français.
Ce n'est pas un outil officiel.

Tout se passe sur ton ordinateur : aucun document n'est envoyé en ligne.

## Contenu du dossier

| Fichier | Rôle |
|---|---|
| `filigrane.py` | le script |
| `requirements.txt` | la liste des modules à installer |
| `README.md` | cette documentation |

## 1. Installation (une seule fois)

Ouvre PowerShell et colle ce bloc :

```powershell
winget install -e --id Python.Python.3.13 --accept-source-agreements --accept-package-agreements
$env:Path = [Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [Environment]::GetEnvironmentVariable("Path","User")
cd C:\chemin\vers\filigrane
py -m pip install -r requirements.txt
```

Si `py --version` affiche déjà un numéro (3.10 ou plus), saute les deux premières lignes.

## 2. Utilisation

### Le plus simple

```powershell
cd C:\chemin\vers\filigrane
py filigrane.py
```

Le script demande le fichier, puis le texte du filigrane.
Astuce : tu peux glisser le fichier dans la fenêtre PowerShell pour écrire son chemin.

### En une ligne

```powershell
py filigrane.py carte.pdf -t "Location appartement - agence Dupont"
```

Si le chemin contient des espaces, mets-le entre guillemets :

```powershell
py filigrane.py "C:\Documents\ma carte.pdf" -t "Dossier de location"
```

### Tout un dossier

```powershell
py filigrane.py mon_dossier -t "Dossier de location" -o sortie
```

Les sous-dossiers ne sont pas traités.

### Où est le résultat ?

À côté de l'original, avec `_filigrane` à la fin : `carte.pdf` donne `carte_filigrane.pdf`.
Une photo donne aussi un PDF. L'option `-o` permet de choisir un autre dossier.

- L'original n'est pas modifié.
- Si tu relances le script, le résultat précédent est remplacé.
- Si un dossier contient `carte.pdf` et `carte.jpg`, tu obtiens `carte_pdf_filigrane.pdf`
  et `carte_jpg_filigrane.pdf`.

### Quel texte mettre ?

Indique le destinataire, la raison et la date, par exemple :
`Location appartement - agence Dupont - décembre 2026`.
Une copie qui circule est alors plus difficile à réutiliser.

## 3. Les deux styles

| | `etat` (par défaut) | `simple` |
|---|---|---|
| Aspect | lignes ondulées en couleurs, halo flou | texte droit, noir, petit et répété |
| Page | aplatie en image | reste un PDF normal |
| Texte du document | plus sélectionnable | toujours sélectionnable |
| Auteur, pièces jointes, texte caché | absents du résultat | **conservés** |
| Retirer le filigrane | difficile | facile |
| Photos JPG et PNG | oui | non |
| Pour | pièces d'identité, justificatifs | brouillons, documents internes |

`--image`, `--unique` et `--dessous` passent automatiquement au style simple.

## 4. Options

| Option | Effet | Par défaut |
|---|---|---|
| `-t`, `--texte` | texte du filigrane | demandé au lancement |
| `-o`, `--sortie` | dossier de sortie | à côté de l'original |
| `--style` | `etat` ou `simple` | `etat` |
| `--opacite` | de 0 (exclu) à 1 ; plus haut = plus foncé | etat : environ 0.55 ; simple : 1 ; `--image` et `--unique` : 0.2 |
| `--taille` | taille du texte, ou largeur de l'image, en points | etat : 13.5 ; simple : 8 |
| `--espacement` | 0.5 = plus serré, 1.5 = plus aéré (minimum 0.3) | 1 |
| `--angle` | inclinaison en degrés | etat : 25 ; simple : 45 |
| `--couleur` | une seule couleur, ex. `"#0000cc"` | etat : plusieurs ; simple : noir |
| `--police` | fichier de police `.ttf` | Arial ou équivalent |
| `--gris` | style etat : tout en gris foncé | non |
| `--dpi` | style etat : finesse, de 50 à 400 | 200 |
| `--unique` | style simple : un seul grand texte au centre | non |
| `--image` | style simple : un logo à la place du texte | non |
| `--dessous` | style simple : derrière le contenu | non |

`py filigrane.py -h` affiche aussi cette liste.

## 5. Exemples

```powershell
# Lignes plus serrées et plus petites
py filigrane.py carte.pdf -t "Dossier de location" --espacement 0.5 --taille 10

# Couleurs plus vives
py filigrane.py carte.pdf -t "Dossier de location" --opacite 0.9

# Tout en bleu
py filigrane.py carte.pdf -t "Dossier de location" --couleur "#0000cc"

# Petit texte noir répété
py filigrane.py contrat.pdf -t "COPIE" --style simple

# Un grand mot au centre
py filigrane.py contrat.pdf -t "BROUILLON" --unique

# Un logo
py filigrane.py contrat.pdf --image logo.png
```

## 6. Sécurité et vie privée

- **Rien n'est envoyé en ligne.** Internet sert seulement à installer Python et les modules.
- **Dossiers synchronisés :** si le dossier est synchronisé par OneDrive, Google Drive ou
  Dropbox, c'est ce service qui met les fichiers en ligne.
- **Photos :** les informations cachées (lieu, appareil, date) ne sont pas recopiées.
- **Limite :** un filigrane décourage la réutilisation, mais ne la rend pas impossible.

Mets les modules à jour de temps en temps :

```powershell
py -m pip install --upgrade -r requirements.txt
```

## 7. Limites

- Un PDF qui demande un mot de passe à l'ouverture est signalé et ignoré.
- Le filigrane peut recouvrir un QR code : vérifie qu'il se scanne encore.
- Le style `etat` donne des fichiers plus lourds (environ 0,7 Mo par page dans les tests).
  Pour les alléger : `--dpi 150`.
- Avec un PDF scanné, `--dessous` cache le filigrane derrière l'image de la page.

## 8. En cas de problème

| Message | Solution |
|---|---|
| `py` n'est pas reconnu | ferme puis rouvre PowerShell ; sinon, refais l'installation |
| `Module manquant : ...` | `py -m pip install -r requirements.txt` |
| `Introuvable : ...` | vérifie le nom et le dossier ; guillemets si le chemin a des espaces |
| `Format non pris en charge` | utilise un PDF, JPG ou PNG ; le style simple n'accepte que les PDF |
| `PDF protégé par un mot de passe` | enregistre d'abord une copie sans mot de passe |
| `Permission denied` | ferme le PDF résultat s'il est ouvert, puis relance |

## Origine

Le rendu du style `etat` est réécrit en Python d'après le code public de l'État,
[MTES-MCT/DossierFacile-Backend](https://github.com/MTES-MCT/DossierFacile-Backend)
(licence MIT, Copyright (c) 2022 Ministères de la Transition écologique
& de la Cohésion des territoires).
