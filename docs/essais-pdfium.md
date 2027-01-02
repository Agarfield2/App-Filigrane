# PDFium experiments

Carried out with PDFium 8125 and `pdfium-render` 0.9.8, on a fictitious PDF.

| Question | Result |
|---|---|
| Does text added above or below keep bookmarks, links, metadata and attachments? | Yes, all four |
| Can Greek and Polish still be extracted with the embedded font? | Yes |
| Does an inserted JPEG keep its original bytes? | Yes, without recompression |

**Decision:** `pdfium-render` is used for both reading and writing.

## Copying a few pages into a new PDF

Experiment of 30 December 2026: three pages sharing a single resource dictionary, of which only the
first is kept with `copy_pages_from_document`, with no other processing.

| Case | What remains of the removed pages |
|---|---|
| Shared resources | The images of pages 2 and 3, in every case |
| Internal link | Only those images: the target page is not copied |
| Field present on two pages | Only those images, but the field is no longer displayed |
| Annotation with `Kids`, `IRT` or `Popup` | The value of a field from another page |
| Metadata of an image | Its content, which may quote another page |
| Bookmarks, attachment, title | Nothing |
| Layers | The layer state is lost: hidden content becomes visible |

Another surprise: PDFium does not update the `Parent`, `Prev` and `First` references. In the copy,
they point to an arbitrary object.

**Decision:** `lopdf` cleans the copy. Each page keeps only the resources its content refers to, and
its fields become plain stamps with the same appearance.

**Rejected**, because the copy could keep a remnant or change the look of a page:

- layers;
- a visible field without an up-to-date appearance, or a checkbox without a saved state;
- content shared with a removed page, if the page box or the contents before it differ (a large
  sheet cut into pages). A shared header, drawn first, is accepted, and so is a small content stream
  that displays a different object on each page, as in scans;
- an image, form or vector pattern that extends beyond the visible part of a kept page, and that a
  removed page shows elsewhere: this is how browsers place a tall image, in full, on every page.
  The same object saved several times also counts. An overflow of 10 points (5% of the short side on
  a very small page) is accepted, as is a background placed in the same position, to within one
  point. A position that cannot be computed is rejected if a removed page shows the object, as is a
  PDF with too many drawings to compare;
- an image whose colour space is a name to look up in the page resources, even alone in an array;
- a JBIG2 symbol dictionary shared with a removed image;
- a glyph that displays anything other than a path or a one-bit mask;
- malformed content, content over 16 MB per page once decompressed, or content in which a single
  operation gathers about one million values;
- a small file that becomes huge once read: more than 64 MB of content (and 30 times its size),
  immense resources inherited by many pages, or the same long annotation referenced endlessly.

Metadata is removed everywhere, even in fonts. A property list in the content keeps only what
describes the text of the page (`ActualText`, language).

**Known limits, not detected:**

- An image or form clipped inside the page, without extending beyond it: nothing distinguishes it
  from a logo, and the hidden part remains in the file.
- An image that extends beyond a kept page without being used by a removed page, or in the same
  position: the part outside the page remains in the file.
- A large sheet copied in full into each page, with the offset written in the same stream: the
  streams are then no longer identical.
- An embedded font keeps the shapes of the characters of the whole document, but not its text.
