# Original script

`filigrane.py` is the Python script whose rendering the app reproduces. It is still used as a
point of comparison; it is not distributed with the app.

- `exporter.py` creates the images in `attendu/`, which the Rust tests compare with their own
  rendering.
- `creer_donnees.py` creates the fictitious documents used by the tests.

```powershell
py -m pip install -r requirements.txt cryptography
py exporter.py
py creer_donnees.py
```

PyMuPDF, used only here, is under the AGPL licence.
