"""Produit les images de référence du style « etat » avec des tirages connus.

    python exporter.py          (Pillow, numpy, et les modules de filigrane.py)

Les mêmes valeurs figurent dans crates/filigrane-core/tests/rendu_etat.rs.
"""
from argparse import Namespace
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

import filigrane

ICI = Path(__file__).parent
POLICE = ICI.parent / "crates/filigrane-core/assets/LiberationSans-Regular.ttf"
OPACITE, DIVISIONS, DECALAGE = 0.56, 9.0, 0.5
UNITES = ImageFont.truetype(str(POLICE), 2048, layout_engine=ImageFont.Layout.BASIC)

_text = ImageDraw.ImageDraw.text


def texte_lineaire(self, xy, texte, font, fill, anchor):
    """Pillow arrondit chaque avance au pixel ; on place les lettres exactement."""
    x, y = xy
    for i, c in enumerate(texte):
        if x > self.im.size[0]:
            break
        _text(self, (x, y), c, font=font, fill=fill, anchor=anchor)
        paire = texte[i:i + 2]
        avance = UNITES.getlength(paire) - (UNITES.getlength(paire[1]) if len(paire) > 1 else 0)
        x += avance * font.size / 2048


def exporter(nom, taille, **options):
    page = Image.new("RGB", taille, "white")
    ImageDraw.Draw(page).rectangle((100, 100, 399, 499), fill=(200, 220, 240))
    tirages = iter([DIVISIONS, DECALAGE])
    filigrane.random = Namespace(uniform=lambda a, b: next(tirages),
                                 sample=lambda t, n: list(reversed(t)))
    opt = Namespace(texte="Location - Agence Dupont - 29/12/2026", police=POLICE, opacite=OPACITE,
                    taille=19 * filigrane.A4[0] / min(taille),  # 19 pixels tout rond
                    espacement=1.0, couleurs=True, couleur="#202020", angle=25)
    vars(opt).update(options)
    filigrane.filigraner_image(page, opt).save(ICI / "attendu" / f"{nom}.png", optimize=True)


ImageDraw.ImageDraw.text = texte_lineaire
(ICI / "attendu").mkdir(exist_ok=True)
exporter("portrait", (827, 1169))
exporter("paysage", (1169, 827))
exporter("gris", (827, 1169), couleurs=False)
exporter("serre", (827, 1169), espacement=0.5)
