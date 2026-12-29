#!/usr/bin/env python3
"""Ajoute un filigrane sur un PDF, une photo, ou tous ceux d'un dossier.

Le style par défaut ("etat") s'inspire de FiligraneFacile, le service public
français : lignes inclinées et ondulées, halo flou, page aplatie en image.
Méthode reprise du code public MTES-MCT/DossierFacile-Backend (licence MIT).

Installation :
    pip install pymupdf numpy pillow pypdf reportlab

Exemples :
    python filigrane.py                                  (mode questions/réponses)
    python filigrane.py carte.pdf -t "Location appartement - agence Dupont"
    python filigrane.py photo.jpg -t "Dossier de location" --espacement 0.5
    python filigrane.py carte.pdf -t "COPIE" --gris
    python filigrane.py contrat.pdf -t "COPIE" --style simple
    python filigrane.py contrat.pdf -t "COPIE" --unique
    python filigrane.py contrat.pdf --image logo.png
    python filigrane.py mon_dossier -t "BROUILLON" -o sortie

Les fichiers d'origine ne sont jamais modifiés.
"""
import argparse
import io
import math
import os
import random
import sys
import tempfile
from pathlib import Path

try:
    import numpy as np
    import pymupdf
    from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageOps
    from pypdf import PdfReader, PdfWriter, Transformation
    import reportlab
    from reportlab.lib.colors import HexColor
    from reportlab.lib.utils import ImageReader
    from reportlab.pdfbase import pdfmetrics
    from reportlab.pdfbase.ttfonts import TTFont
    from reportlab.pdfgen import canvas
except ImportError as e:
    sys.exit(f"Module manquant : {e.name}\nLance : pip install pymupdf numpy pillow pypdf reportlab")

SUFFIXE = "_filigrane"
PHOTOS = {".jpg", ".jpeg", ".png"}
A4 = (595.28, 841.89)
PIXELS_MAX = 16_000_000  # par page, pour ne pas saturer la mémoire
COTE_MAX = 5000
# Teintes des lignes : gris, noir, bleu nuit, rouge
TEINTES = [(64, 64, 64, 255), (32, 32, 32, 220), (0, 0, 0, 110),
           (0, 0, 91, 170), (255, 0, 0, 170)]


def enregistrer(donnees, destination):
    """Écrit à côté puis renomme : jamais de fichier à moitié écrit, et un
    lien placé à cet endroit est remplacé au lieu d'être suivi."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    fd, temporaire = tempfile.mkstemp(dir=destination.parent, suffix=".tmp")
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(donnees)
        os.replace(temporaire, destination)
    except BaseException:
        os.unlink(temporaire)
        raise


# ---------- Style "etat" ----------

def charger_police(chemin, taille):
    candidats = [chemin] if chemin else [
        "arial.ttf", "Arial.ttf", "LiberationSans-Regular.ttf", "DejaVuSans.ttf",
        str(Path(reportlab.__file__).parent / "fonts" / "Vera.ttf")]
    for c in candidats:
        try:
            return ImageFont.truetype(str(c), taille)
        except OSError:
            pass
    raise ValueError("aucune police utilisable, indique-en une avec --police")


def onduler(calque):
    """Fait onduler les lignes : gêne l'effacement automatique."""
    px = np.asarray(calque.convert("RGBa"))  # prémultiplié : pas de liseré
    h, l = px.shape[:2]
    res = np.empty_like(px)
    amplitude = 28 * l / 2148  # 28 pixels pour une page A4 à 150 dpi
    col = np.arange(l)
    vague = np.sin(col * 12 / l) ** 2
    for debut in range(0, h, 128):  # par bandes, pour économiser la mémoire
        y = np.arange(debut, min(debut + 128, h))[:, None]
        src = np.clip(y + amplitude * np.sin(y * 8 / h) * vague, 0, h - 1)
        y0 = src.astype(int)
        y1 = np.minimum(y0 + 1, h - 1)
        f = (src - y0)[..., None]
        res[debut:debut + 128] = np.rint(px[y0, col] * (1 - f) + px[y1, col] * f)
    return Image.frombytes("RGBa", (l, h), res.tobytes()).convert("RGBA")


def filigraner_image(page, opt):
    """Applique le filigrane "etat" sur une page déjà convertie en image."""
    largeur, hauteur = page.size
    cote = min(largeur, hauteur)
    diag = math.ceil(math.hypot(largeur, hauteur))
    pt = cote / A4[0]  # pixels par point, ramené à une page A4
    police = charger_police(opt.police, max(6, round((opt.taille or 13.5) * pt)))
    opacite = opt.opacite or random.uniform(0.52, 0.60)

    motif = opt.texte.strip() + "   "
    ligne = motif * (math.ceil(diag / max(1, police.getlength(motif))) + 1)
    pas = diag / random.uniform(8, 10) * opt.espacement

    calque = Image.new("RGBA", (diag, diag), (0, 0, 0, 0))
    d = ImageDraw.Draw(calque)
    base = Image.new("RGB", (1, 1), opt.couleur).getpixel((0, 0)) + (255,)
    y = pas * random.uniform(0.3, 0.7)
    teintes = []
    while y < diag:
        if not teintes:  # chaque couleur passe avant de se répéter
            teintes = random.sample(TEINTES, len(TEINTES))
        r, v, b, al = teintes.pop() if opt.couleurs else base
        d.text((0, y), ligne, font=police, fill=(r, v, b, round(al * opacite)), anchor="lm")
        y += pas

    # Halo : le même texte, très flou, qui ternit légèrement le fond
    halo = calque.convert("RGBa").filter(
        ImageFilter.GaussianBlur(18 * diag / 2148)).convert("RGBA")
    calque = Image.alpha_composite(onduler(calque), halo)
    calque = calque.rotate(opt.angle, resample=Image.BICUBIC)
    x0, y0 = (diag - largeur) // 2, (diag - hauteur) // 2
    calque = calque.crop((x0, y0, x0 + largeur, y0 + hauteur))
    return Image.alpha_composite(page.convert("RGBA"), calque).convert("RGB")


def lire_pages(source, opt):
    """Donne chaque page sous la forme (image, largeur, hauteur en points)."""
    if source.suffix.lower() in PHOTOS:
        with Image.open(source, formats=["JPEG", "PNG"]) as brut:
            photo = ImageOps.exif_transpose(brut).convert("RGBA")
        lp, hp = A4 if photo.height >= photo.width else A4[::-1]
        px = opt.dpi / 72
        page = Image.new("RGB", (round(lp * px), round(hp * px)), "white")
        photo = ImageOps.contain(photo, page.size)
        page.paste(photo, ((page.width - photo.width) // 2,
                           (page.height - photo.height) // 2), photo)
        yield page, lp, hp
        return
    with pymupdf.open(source, filetype="pdf") as doc:
        if doc.needs_pass:
            raise ValueError("PDF protégé par un mot de passe")
        for p in doc:
            l, h = p.rect.width, p.rect.height
            # Le calque est un carré dont le côté est la diagonale de la page
            zoom = min(opt.dpi / 72, COTE_MAX / math.hypot(l, h),
                       math.sqrt(PIXELS_MAX / (l * h)))
            pix = p.get_pixmap(matrix=pymupdf.Matrix(zoom, zoom), alpha=False)
            yield (Image.frombytes("RGB", (pix.width, pix.height), pix.samples),
                   p.rect.width, p.rect.height)


def filigraner_etat(source, destination, opt):
    with pymupdf.open() as sortie:
        for image, l, h in lire_pages(source, opt):
            tampon = io.BytesIO()
            filigraner_image(image, opt).save(tampon, "JPEG", quality=90)
            page = sortie.new_page(width=l, height=h)
            page.insert_image(page.rect, stream=tampon.getvalue())
        n = len(sortie)
        enregistrer(sortie.tobytes(), destination)
    return n


# ---------- Style "simple" ----------


def creer_calque(largeur, hauteur, opt):
    """Fabrique une page transparente contenant seulement le filigrane."""
    tampon = io.BytesIO()
    c = canvas.Canvas(tampon, pagesize=(largeur, hauteur))
    c.setFillAlpha(opt.opacite)
    c.setStrokeAlpha(opt.opacite)

    # Dimensions du motif (texte ou image)
    a = math.radians(opt.angle)
    cos, sin = abs(math.cos(a)), abs(math.sin(a))
    if opt.image:
        image = ImageReader(str(opt.image))
        iw, ih = image.getSize()
        ratio = ih / iw
    else:
        ratio = 1 / pdfmetrics.stringWidth(opt.texte, opt.police, 1)

    # Largeur maximale pour que le motif incliné tienne dans la page
    maxi = min(largeur / (cos + ratio * sin), hauteur / (sin + ratio * cos))
    if opt.taille:
        w = opt.taille if opt.image else opt.taille / ratio
    else:
        if opt.unique:
            w = maxi * 0.8
        else:
            w = 60 if opt.image else 8 / ratio  # petit : texte en 8 points
    h = w * ratio

    def dessiner(x, y):
        c.saveState()
        c.translate(x, y)
        c.rotate(opt.angle)
        if opt.image:
            c.drawImage(image, -w / 2, -h / 2, w, h, mask="auto")
        else:
            c.setFillColor(HexColor(opt.couleur), alpha=opt.opacite)
            c.setFont(opt.police, h)
            c.drawCentredString(0, -h * 0.35, opt.texte)
        c.restoreState()

    if not opt.unique:
        # Lignes inclinées, serrées et décalées une sur deux
        pas_x = w + max(h, 12) * 1.5 * opt.espacement
        pas_y = h * (1.3 if opt.image else 2.8) * opt.espacement
        rayon = math.hypot(largeur, hauteur) / 2
        nx = math.ceil(rayon / pas_x) + 1
        ny = math.ceil(rayon / pas_y) + 1
        for j in range(-ny, ny + 1):
            for i in range(-nx, nx + 1):
                u = (i + (j % 2) / 2) * pas_x
                v = j * pas_y
                dessiner(largeur / 2 + u * math.cos(a) - v * math.sin(a),
                         hauteur / 2 + u * math.sin(a) + v * math.cos(a))
    else:
        dessiner(largeur / 2, hauteur / 2)

    c.save()
    tampon.seek(0)
    return PdfReader(tampon).pages[0]


def filigraner_simple(source, destination, opt):
    lecteur = PdfReader(str(source))
    if lecteur.is_encrypted and not lecteur.decrypt(""):
        raise ValueError("PDF protégé par un mot de passe")

    sortie = PdfWriter(clone_from=lecteur)  # garde signets, liens et métadonnées
    calques = {}  # un seul calque par format de page
    for page in sortie.pages:
        zone = page.cropbox
        w, h = float(zone.width), float(zone.height)
        rot = (page.rotation or 0) % 360
        # Format tel qu'affiché à l'écran (les pages peuvent être pivotées)
        vw, vh = (h, w) if rot in (90, 270) else (w, h)
        cle = (round(vw, 1), round(vh, 1))
        if cle not in calques:
            calques[cle] = creer_calque(vw, vh, opt)
        dx, dy = {0: (0, 0), 90: (w, 0), 180: (w, h), 270: (0, h)}[rot]
        placement = Transformation().rotate(rot).translate(
            dx + float(zone.left), dy + float(zone.bottom))
        page.merge_transformed_page(calques[cle], placement, over=not opt.dessous)

    tampon = io.BytesIO()
    sortie.write(tampon)
    enregistrer(tampon.getvalue(), destination)
    return len(sortie.pages)


def lire_options():
    p = argparse.ArgumentParser(description="Ajoute un filigrane sur des PDF.")
    p.add_argument("source", nargs="?", help="PDF, photo (JPG, PNG) ou dossier")
    p.add_argument("--style", choices=["etat", "simple"], default="etat",
                   help="etat = comme FiligraneFacile (défaut) ; simple = texte droit")
    p.add_argument("--gris", action="store_true",
                   help="style etat : tout en gris foncé, sans couleurs")
    p.add_argument("--dpi", type=int, default=200,
                   help="style etat : finesse de l'image (défaut : 200)")
    p.add_argument("-t", "--texte", help="texte du filigrane")
    p.add_argument("--image", type=Path, help="image à utiliser (PNG, JPG)")
    p.add_argument("-o", "--sortie", type=Path, help="dossier de sortie")
    p.add_argument("--opacite", type=float, help="0 à 1 (défaut : selon le style)")
    p.add_argument("--angle", type=float, help="inclinaison (défaut : 25, ou 45 en style simple)")
    p.add_argument("--couleur", help='ex. "#cc0000" pour une seule couleur')
    p.add_argument("--taille", type=float,
                   help="taille du texte ou largeur de l'image, en points (défaut : auto)")
    p.add_argument("--police", type=Path, help="fichier de police .ttf")
    p.add_argument("--espacement", type=float, default=1,
                   help="0.7 = plus serré, 1.5 = plus aéré (défaut : 1)")
    p.add_argument("--unique", action="store_true",
                   help="un seul grand filigrane au centre")
    p.add_argument("--dessous", action="store_true", help="place derrière le contenu")
    opt = p.parse_args()

    if not opt.source:
        opt.source = input("Fichier (PDF, photo) ou dossier : ").strip().strip("\"'")
        if not opt.source:
            p.error("aucun fichier indiqué")
    if not opt.texte and not opt.image:
        opt.texte = input("Texte du filigrane [CONFIDENTIEL] : ").strip() or "CONFIDENTIEL"

    opt.source = Path(opt.source).expanduser()
    if opt.texte and opt.image:
        p.error("choisis --texte ou --image, pas les deux")
    if opt.image and not opt.image.is_file():
        p.error(f"image introuvable : {opt.image}")
    if opt.image or opt.unique or opt.dessous:
        opt.style = "simple"
    etat = opt.style == "etat"
    if opt.angle is None:
        opt.angle = 25 if etat else 45
    # Lignes multicolores, sauf si une seule couleur est demandée
    opt.couleurs = etat and not opt.gris and not opt.couleur
    opt.couleur = opt.couleur or ("#202020" if etat else "#000000")
    if not 50 <= opt.dpi <= 400:
        p.error("--dpi doit être entre 50 et 400")
    if opt.opacite is None and not etat:
        opt.opacite = 0.2 if opt.image or opt.unique else 1
    if opt.opacite is not None and not 0 < opt.opacite <= 1:
        p.error("--opacite doit être entre 0 et 1")
    if opt.taille is not None and opt.taille <= 0:
        p.error("--taille doit être positive")
    if opt.espacement < 0.3:
        p.error("--espacement doit être d'au moins 0.3")
    try:
        HexColor(opt.couleur)
    except ValueError:
        p.error('--couleur doit ressembler à "#cc0000"')
    if etat:
        if opt.police and not opt.police.is_file():
            p.error(f"police introuvable : {opt.police}")
    elif opt.police:
        try:
            pdfmetrics.registerFont(TTFont("PolicePerso", str(opt.police)))
        except Exception as e:
            p.error(f"police illisible : {e}")
        opt.police = "PolicePerso"
    else:
        opt.police = "Helvetica-Bold" if opt.unique else "Helvetica"
    return opt


def main():
    opt = lire_options()
    types = {".pdf"} | (PHOTOS if opt.style == "etat" else set())
    traiter = filigraner_etat if opt.style == "etat" else filigraner_simple
    if opt.source.is_dir():
        fichiers = sorted(f for f in opt.source.iterdir()
                          if f.suffix.lower() in types and not f.stem.endswith(SUFFIXE))
    elif opt.source.is_file():
        if opt.source.suffix.lower() not in types:
            sys.exit(f"Format non pris en charge : {opt.source.name}")
        fichiers = [opt.source]
    else:
        sys.exit(f"Introuvable : {opt.source}")
    if not fichiers:
        sys.exit("Aucun fichier à traiter.")

    if opt.style == "simple":
        print("Attention : le style simple garde le texte, les métadonnées et les "
              "pièces jointes du PDF, et son filigrane s'enlève facilement.\n"
              "Pour une pièce d'identité, utilise plutôt le style par défaut.")

    erreurs = 0
    for f in fichiers:
        # carte.jpg et carte.pdf ne doivent pas donner le même fichier
        doublon = sum(g.stem == f.stem for g in fichiers) > 1
        nom = f"{f.stem}_{f.suffix[1:]}" if doublon else f.stem
        destination = (opt.sortie or f.parent) / f"{nom}{SUFFIXE}.pdf"
        try:
            n = traiter(f, destination, opt)
            print(f"OK      {f.name} -> {destination} ({n} page(s))")
        except Exception as e:
            erreurs += 1
            print(f"ERREUR  {f.name} : {e}", file=sys.stderr)
    sys.exit(1 if erreurs else 0)


if __name__ == "__main__":
    main()
