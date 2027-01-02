# Essais PDFium

Réalisés avec PDFium 8125 et `pdfium-render` 0.9.8, sur un PDF fictif.

| Question | Résultat |
|---|---|
| Un texte ajouté dessus ou dessous conserve-t-il signets, liens, métadonnées et pièces jointes ? | Oui, les quatre |
| Le grec et le polonais restent-ils extractibles avec la police embarquée ? | Oui |
| Un JPEG inséré garde-t-il ses octets d'origine ? | Oui, sans recompression |

**Décision :** `pdfium-render` sert à lire et à écrire.

## Copier quelques pages dans un PDF neuf

Essai du 30/12/2026 : trois pages qui partagent un seul dictionnaire de ressources, dont on ne
garde que la première avec `copy_pages_from_document`, sans autre traitement.

| Cas | Ce qui reste des pages retirées |
|---|---|
| Ressources partagées | Les images des pages 2 et 3, dans tous les cas |
| Lien interne | Seulement ces images : la page visée n'est pas copiée |
| Champ présent sur deux pages | Seulement ces images, mais le champ ne s'affiche plus |
| Annotation avec `Kids`, `IRT` ou `Popup` | La valeur d'un champ d'une autre page |
| Métadonnées d'une image | Leur contenu, qui peut citer une autre page |
| Signets, pièce jointe, titre | Rien |
| Calques | L'état des calques est perdu : un contenu masqué devient visible |

Autre surprise : PDFium ne met pas à jour les références `Parent`, `Prev` et `First`. Dans la
copie, elles visent un objet au hasard.

**Décision :** `lopdf` nettoie la copie. Chaque page ne garde que les ressources que son contenu
cite, et ses champs deviennent de simples tampons, avec la même apparence.

**Refusés**, car la copie pourrait garder un reste ou changer l'aspect d'une page :

- calques ;
- champ visible sans apparence à jour, ou case à cocher sans état enregistré ;
- contenu commun à une page retirée, si le cadre ou les contenus qui le précèdent diffèrent
  (planche découpée en pages). Un en-tête commun, dessiné en premier, est accepté, ainsi
  qu'un petit contenu qui affiche un objet différent sur chaque page, comme pour les scans ;
- image, formulaire ou motif tracé qui dépasse de la partie visible d'une page gardée, et qu'une page retirée
  montre ailleurs : les navigateurs placent ainsi une image haute, entière, sur chaque page. Le
  même objet enregistré plusieurs fois compte aussi. Un débord de 10 points (5 % du petit côté
  sur une très petite page) est accepté, comme un fond placé au même endroit, à un point près.
  Un emplacement impossible à calculer est refusé si une page retirée montre l'objet, comme un
  PDF aux dessins trop nombreux à comparer ;
- image dont l'espace de couleurs est un nom à chercher dans les ressources de la page, même seul
  dans un tableau ;
- dictionnaire de symboles JBIG2 commun à une image retirée ;
- glyphe qui affiche autre chose qu'un tracé ou un masque d'un bit ;
- contenu mal formé, de plus de 16 Mo par page une fois décompressé, ou dont une seule opération
  réunit environ un million de valeurs.
- petit fichier démesuré une fois lu : plus de 64 Mo de contenus (et 30 fois sa taille), d'immenses
  ressources héritées par beaucoup de pages, ou une même longue annotation citée sans fin.

Les métadonnées sont retirées partout, même dans les polices. Une liste de propriétés du contenu ne
garde que ce qui décrit le texte de la page (`ActualText`, langue).

**Limites connues, non détectées :**

- Une image ou un formulaire découpé à l'intérieur de la page, sans en dépasser : rien ne le
  distingue d'un logo, et la partie cachée reste dans le fichier.
- Une image qui dépasse d'une page gardée sans servir à une page retirée, ou au même endroit : sa
  partie hors de la page reste dans le fichier.
- Une planche recopiée en entier dans chaque page, avec le décalage écrit dans le même flux : les
  flux ne sont alors plus identiques.
- Une police incorporée garde la forme des caractères de tout le document, mais pas son texte.
