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
- dictionnaire de symboles JBIG2 commun à une image retirée ;
- glyphe qui affiche autre chose qu'un tracé ou un masque d'un bit ;
- contenu mal formé, de plus de 16 Mo par page une fois décompressé, ou dont une seule opération
  réunit environ un million de valeurs.

**Limites connues, non détectées :**

- Une même grande image, ou un même formulaire, placé différemment sur chaque page. Rien ne le
  distingue d'un logo : la partie hors de la page gardée reste dans le fichier.
- Une planche recopiée en entier dans chaque page, avec le décalage écrit dans le même flux : les
  flux ne sont alors plus identiques.
- Une police incorporée garde la forme des caractères de tout le document, mais pas son texte.
