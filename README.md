# Filigrane

**English** | [Français](README.fr.md)

A free Windows app that adds a watermark to your PDFs and photos before you send them:
ID documents, supporting documents, rental applications…

**Everything happens on your computer. No document is ever sent online.**

This is not an official tool. The rendering follows the method published by
[DossierFacile](https://github.com/MTES-MCT/DossierFacile-Backend), a French public service.

The app itself is in French. This page gives the French labels you will see on screen, with
their meaning.

## Install

1. Download the `Filigrane_…-setup.exe` file from the
   [Releases](https://github.com/Agarfield2/App-Filigrane/releases) page.
2. Open it and follow the steps. No administrator rights are needed.

You need 64-bit Windows 10 or 11.

**Does Windows say "Windows protected your PC"?** The app is not signed. Check that the file
really comes from the Releases page, then click *More info* and *Run anyway*.

## Use

1. Drop your files or a folder into the window, or click the drop area.
2. Fill in the recipient (**Destinataire**) and the purpose (**Motif**). Today's date is already
   filled in: you can change it or clear it.
3. If some information is none of the recipient's business (social security number, IBAN…), click
   **Masquer une zone** (hide an area) and draw a rectangle over it. You can repeat it on the other
   pages or the other files: if you do, check every page.
4. To send only some pages of a PDF, type their numbers in **Pages à garder** (pages to keep), for
   example `1-2, 5`, or untick **Garder cette page** (keep this page) below the preview.
5. To send a single file (both sides of a card, a complete application…), tick **Réunir en un seul
   PDF** (merge into one PDF) and order the files with ▲ and ▼.
6. Check the preview, zooming in if needed (Ctrl + mouse wheel), then click **Protéger** (protect).

From File Explorer, on a PDF, JPG or PNG:

- **Shift + right-click**, then **Protéger avec Filigrane** (on Windows 10, a right-click is enough);
- or right-click, **Open with**, then **Filigrane**.

The files are added to the window that is already open. Beyond 15 files, Windows may hide the
shortcut: drop the folder into the window instead. Before merging files opened this way, check
their order. If Windows asks which app to use, do not choose *Always*: Filigrane would become the
default app.

The result is saved next to the original: `carte.pdf` becomes `carte_filigrane.pdf`.
Merged files become `dossier_filigrane.pdf`, next to the first one. If one of them fails, no PDF is
created: an incomplete file could pass for a complete one.
The original is never modified and no earlier result is overwritten.

| | **Pièce d'identité, justificatif** (ID or supporting document) | **Autre PDF** (other PDF: contract, quote, course notes…) |
|---|---|---|
| Files | PDF, JPG, PNG | PDF |
| Document text | no longer selectable | still selectable |
| Author, attachments, hidden text, links, scripts | removed | **kept**; if pages are removed, only hidden text and web links remain |
| Hide an area | yes, the information is absent from the result | no |
| Removing the watermark | hard on a card or a photo, **easier on black text** | easy |

## Privacy

- The app sends nothing and has no account, no ads and no analytics.
- Only the appearance settings are remembered. The recipient, the purpose, passwords, hidden
  areas and chosen pages are never saved.
- The display uses Microsoft WebView2, already present on most PCs. The app cuts off its Internet
  access. If it is missing, the installer downloads it from Microsoft.
- If the display crashes, no report is sent to Microsoft. The one Windows keeps on the PC is
  deleted the next time Filigrane starts.
- If your folder is synchronised (OneDrive, Google Drive…), that service itself puts your files
  online.

## Limits

- A watermark discourages the reuse of a document, but does not make it impossible.
- On a document in black text (payslip, tax notice…), a simple brightness adjustment can erase the
  watermark. Tick **Renforcer pour un document en texte noir** (reinforce for a document in black
  text): two lines out of five become solid black and resist. Check the preview, because they can
  make an amount hard to read.
- Copies of the same document with different texts (another recipient, another date) can be
  combined to make the watermark unreadable. For the same person, send the same file again rather
  than creating a new one.
- Hiding an area only affects the result: the original keeps everything, and the file name may
  also contain information.
- Hidden information may appear elsewhere on the page: QR code, barcode, machine-readable zone of
  an ID card. Hide those too.
- The watermark may cover a QR code: check that it still scans.
- A password-protected PDF gives a result **without** a password.
- Only open files you trust: a malicious PDF can make the app close.
- A PDF with an unreadable page is rejected as a whole.
- A watermark that does not fit entirely on a page is rejected: shorten the text or reduce its
  size.
- If you remove pages with **Autre PDF**:
  - bookmarks, links between pages, attachments, scripts and the PDF properties (author, title…)
    are removed;
  - form fields stay visible, but can no longer be filled in;
  - some PDFs are rejected as a precaution: PDFs with layers, some blank forms, very large vector
    drawings, some compressed scans, a large image spread over several pages (a web page printed
    to PDF). In that case, keep all the pages, or choose **Pièce d'identité, justificatif**;
  - what a kept page contains without showing it may remain in the file, for example the cropped
    part of an image, or a large sheet copied in full onto every page;
  - a shared font may reveal which characters the whole document uses, but not its text.

  For a sensitive document, choose **Pièce d'identité, justificatif**: only what is visible is
  kept.
- Arabic, Hebrew and emojis cannot be used as watermark text.

## Develop

The engine is written in Rust, and the window uses [Tauri](https://tauri.app).

| Folder | Role |
|---|---|
| `crates/filigrane-core` | engine: reading, rendering, writing |
| `crates/filigrane-appli` | application logic, without a window |
| `crates/filigrane-cli` | command line |
| `src-tauri`, `ui` | window and interface |
| `reference` | original Python script and comparison images |

You need [Rust](https://rustup.rs) and Node.js 22, then:

```powershell
powershell -ExecutionPolicy Bypass -File outils\pdfium.ps1   # PDFium, verified version
npm install
npm run build
node outils\licences.mjs      # list of licences, included in the app
npm run tauri dev             # start the app
cargo test --workspace        # engine tests
npm test                      # interface tests
npm run tauri build           # create the installer
```

On the command line:

```powershell
$env:PDFIUM_DIR = "vendor\pdfium"
cargo run -p filigrane-cli -- carte.pdf -t "Location - Agence Dupont"
cargo run -p filigrane-cli -- --help
```

Unlike the original script, `--unique` does not write in bold: only one font is embedded.

With the GNU version of Rust, a recent GCC (MSYS2) must come first in the PATH.

## Contribute

Issues and pull requests are welcome, in English or French: see [CONTRIBUTING](CONTRIBUTING.md) and the
[code of conduct](CODE_OF_CONDUCT.md). Report security flaws [privately](SECURITY.md). See also the
[accessibility](ACCESSIBILITY.md) page.

## Licence

[MIT](LICENSE). The components used keep their own licences: see *À propos* (about), then
*Licences des composants* (component licences), in the app.
