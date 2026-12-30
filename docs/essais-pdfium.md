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
cite, et ses champs deviennent de simples tampons, avec la même apparence. Un PDF avec des calques,
un champ rempli sans apparence à jour, ou un glyphe qui affiche une image est refusé.
