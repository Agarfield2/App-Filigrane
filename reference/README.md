# Script d'origine

`filigrane.py` est le script Python dont l'application reprend le rendu. Il sert
encore de point de comparaison ; il n'est pas distribué avec l'application.

- `exporter.py` crée les images de `attendu/`, que les tests Rust comparent à leur rendu.
- `creer_donnees.py` crée les documents fictifs des tests.

```powershell
py -m pip install -r requirements.txt cryptography
py exporter.py
py creer_donnees.py
```

PyMuPDF, utilisé ici seulement, est sous licence AGPL.
