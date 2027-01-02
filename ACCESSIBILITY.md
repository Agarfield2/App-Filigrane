# Accessibility

Filigrane should be usable by as many people as possible. We use the
[WCAG 2.2](https://www.w3.org/TR/WCAG22/) level AA criteria as a guide, but the app **has not been
audited**, and we do not claim that it conforms to them.

## Supported environment

64-bit Windows 10 or 11, with the version of Microsoft WebView2 installed on the computer. The
interface is in French only.

## What is in place

- Apart from drawing an area to hide, the features are designed to work with the keyboard: adding
  files, settings, order of the files, pages to keep and zoom.
- The element that has the focus is always outlined.
- Buttons, fields and areas have a text label, and status and error messages are marked up so that
  screen readers can announce them.
- The app follows the light or dark theme of Windows. The text colours have a contrast of at least
  4.5:1 in both.
- The interface remains usable with the high contrast colours of Windows.
- Errors are always explained in words, not only with a colour.

## Known limitations

- **Hiding an area requires a mouse or another pointing device.** An area that is already drawn can
  be removed or repeated with the keyboard.
- The app **has not been tested with a screen reader** such as Narrator or NVDA.
- The preview is an image: a screen reader cannot read the document or the watermark in it.
- With **Pièce d'identité, justificatif** (ID or supporting document), the resulting PDF contains
  only images. Its text can no longer be read by a screen reader. This is intended, to make the
  watermark harder to remove: send the recipient an accessible version if they need one.
- With **Autre PDF** (other PDF), the text remains readable, but we have not checked that the
  accessibility tags of the document are kept.
- The watermark can make a document harder to read. The colour, opacity, size and spacing can be
  changed in the advanced options (*Options avancées*).

## Report a barrier

[Open an accessibility issue](https://github.com/Agarfield2/App-Filigrane/issues/new?template=accessibility.yml),
in English or French. Say what you were trying to do, what blocked you, and which assistive
technology you use, if you wish to share it. Never attach a real document.

Filigrane is maintained by one person in their spare time: there is no guaranteed response time, but
barriers that prevent someone from using the app are treated as bugs.
