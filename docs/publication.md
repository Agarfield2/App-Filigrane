# Publishing a version

1. Put the same number in `Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json`
   and the "À propos" (about) window (`ui/index.html`).
   Do not publish an installer built on a personal PC: the program contains folder paths,
   including the user name.
2. Wait for the GitHub checks to succeed, then download the `installateur-windows` artifact.
3. Try it on a Windows machine **without development tools**: installation without administrator
   rights, a PDF, a photo, a PDF with a password, then uninstallation.
   Also try "Protéger avec Filigrane" (Shift + right-click) on two files, and "Open with".
   The CI checks the registry keys, not what File Explorer displays.
4. Create the release with the installer and `SHA256SUMS.txt`.

## Signing

The installer is not signed: Windows SmartScreen may show a warning.

[SignPath Foundation](https://signpath.org/terms) signs open source projects for free, on
application. According to its terms, as read in December 2026, this requires among other things a
public repository, an open source licence, an automated build from that repository, two-factor
authentication and a page describing the signing policy. The certificate is in the name of
SignPath Foundation. Read the terms again before applying, once a first version has been published.

## Network check

To be repeated at every Tauri update: start the app with the variable
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--log-net-log=C:\path\network.json`, protect a file, close.
The log must contain only `tauri.localhost` and `ipc.localhost`, and no `SOCKET_BYTES_SENT` or
`UDP_BYTES_SENT` event. `UDP_CONNECT` alone is normal: Chromium checks whether the PC has IPv6,
without sending anything.

`--host-resolver-rules` does not cover WebRTC, which `--webrtc-ip-handling-policy` blocks.

This log does not see everything: the Microsoft account module of WebView2 (`oneauth.dll`) connects
through Windows, bypassing Chromium. The `ms…OneAuth…` options prevent it from loading. They are not
documented by Microsoft and may change: also check, with `netstat -ano`, over about ten one-minute
runs, that no `msedgewebview2.exe` process belonging to Filigrane has an outside connection. A
single run is not enough, as the connection is intermittent.

Repeat this check while making WebView2 crash: open the app with `--remote-debugging-port=9333` in
the same variable, then send `Page.crash` and, in another run, `Browser.crash` through that port.
Without the setting in `src-tauri/src/fenetre.rs`, the `crashpad-handler` process immediately
connects to Microsoft to send a report.

## Updating PDFium

PDFium reads files that may be malicious: update it with every version of the app.

The number and the hash are in `outils/pdfium.ps1`. The version must remain the one targeted by
`pdfium-render`. Then run all the tests again.
