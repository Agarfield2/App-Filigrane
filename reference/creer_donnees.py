"""Crée les documents fictifs des tests : python creer_donnees.py [dossier]

Demande pypdf, reportlab, pillow et cryptography.
"""
import io
import sys
from pathlib import Path

from PIL import Image, ImageDraw
from pypdf import PdfReader, PdfWriter
from pypdf.generic import RectangleObject
from reportlab.pdfgen import canvas

A4 = (595.28, 841.89)
SORTIE = Path(sys.argv[1] if len(sys.argv) > 1 else
              Path(__file__).parent.parent / "crates/filigrane-core/tests/donnees")


def pdf(tailles, dessiner=None):
    tampon = io.BytesIO()
    c = canvas.Canvas(tampon, invariant=1)
    for i, (l, h) in enumerate(tailles):
        c.setPageSize((l, h))
        c.setFont("Helvetica", 12)
        c.drawString(20, h / 2, f"Page fictive {i + 1}")
        if dessiner:
            dessiner(c, i)
        c.showPage()
    c.save()
    return tampon.getvalue()


def modifier(donnees, action):
    w = PdfWriter(clone_from=PdfReader(io.BytesIO(donnees)))
    action(w)
    tampon = io.BytesIO()
    w.write(tampon)
    return tampon.getvalue()


def ecrire(nom, donnees):
    (SORTIE / nom).write_bytes(donnees)


def rogner(w):
    # Zone visible 300 x 400, décalée de l'origine
    w.pages[0].cropbox = RectangleObject((100, 200, 400, 600))


def complet(c, i):
    if i == 0:
        c.setAuthor("Auteur Fictif")
        c.setTitle("Titre fictif")
        c.bookmarkPage("a")
        c.addOutlineEntry("Signet fictif", "a")
        c.linkURL("https://example.org", (20, 400, 200, 440))
        c.setFillColorRGB(1, 0.9, 0.2)
        c.rect(150, 100, 300, 200, fill=1, stroke=0)


def formulaire(c, _):
    c.acroForm.textfield(name="nom", value="MMMMMMMM", x=100, y=600, width=200,
                         height=30, borderWidth=0, forceBorder=False)


SORTIE.mkdir(parents=True, exist_ok=True)
a4 = pdf([A4])
ecrire("a4.pdf", a4)
ecrire("pivote.pdf", modifier(a4, lambda w: w.pages[0].rotate(90)))
ecrire("rogne.pdf", modifier(a4, rogner))
ecrire("melange.pdf", pdf([A4, (400, 300), (300, 300)]))
ecrire("geant.pdf", pdf([(5000, 5000)]))
ecrire("minuscule.pdf", pdf([(20, 20)]))
ecrire("formulaire.pdf", pdf([A4], formulaire))
ecrire("chiffre.pdf", modifier(a4, lambda w: w.encrypt("secret", algorithm="AES-256")))
ecrire("tronque.pdf", a4[:200])
ecrire("complet.pdf", modifier(pdf([A4, A4], complet),
                               lambda w: w.add_attachment("piece.txt", b"bonjour")))
ecrire("long.pdf", pdf([(200, 200)] * 300))

# Photo prise téléphone tourné : bande rouge en haut une fois redressée
photo = Image.new("RGB", (300, 400), "white")
ImageDraw.Draw(photo).rectangle((0, 0, 300, 60), fill="red")
exif = Image.Exif()
exif[0x0112] = 6
photo.rotate(90, expand=True).save(SORTIE / "exif.jpg", exif=exif, quality=95)

logo = Image.new("RGBA", (200, 100), (0, 0, 0, 0))
ImageDraw.Draw(logo).ellipse((50, 0, 150, 100), fill=(0, 0, 200, 255))
logo.save(SORTIE / "transparent.png")
