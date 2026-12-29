# Essais PDFium

Réalisés avec PDFium 8125 et `pdfium-render` 0.9.8, sur un PDF fictif.

| Question | Résultat |
|---|---|
| Un texte ajouté dessus ou dessous conserve-t-il signets, liens, métadonnées et pièces jointes ? | Oui, les quatre |
| Le grec et le polonais restent-ils extractibles avec la police embarquée ? | Oui |
| Un JPEG inséré garde-t-il ses octets d'origine ? | Oui, sans recompression |

**Décision :** `pdfium-render` sert à lire et à écrire. Aucune autre bibliothèque PDF.
