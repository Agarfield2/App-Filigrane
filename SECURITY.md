# Security policy

## Supported versions

Only the [latest version](https://github.com/Agarfield2/App-Filigrane/releases/latest) receives
fixes. The app does not update itself: download the new version from the Releases page.

## Report a vulnerability

**Do not open a public issue.** Use the
[private report form](https://github.com/Agarfield2/App-Filigrane/security/advisories/new), in
English or French. Only the maintainer can read it.

If the form is not available, open an issue that says only that you want to report a vulnerability,
**without any detail**, and you will be given a private way to do it.

Please include:

- the version of Filigrane (shown under *À propos*) and of Windows;
- the steps to reproduce the problem;
- what an attacker could do, or what information is exposed;
- if possible, a **made-up** file that shows the problem. Never send a real document.

Filigrane is maintained by one person in their spare time: there is no guaranteed response time and
no reward. Please allow time for a fix before publishing the details.

## What counts as a vulnerability

- Information that should be gone is still in the result: a hidden area, a removed page, or, for
  **Pièce d'identité, justificatif** (ID or supporting document), metadata or hidden text.
- The app sends something over the network.
- The recipient, the purpose, a password or a hidden area is saved on the disk.
- A malicious file does more than close the app, such as running code or writing elsewhere.
- The installer or the published files have been tampered with.

## Known limits

These are described in the [README](README.md#limits) and are not vulnerabilities:

- a watermark can be removed with enough effort, and easily with **Autre PDF** (other PDF);
- a malicious PDF can make the app close;
- with **Autre PDF**, a kept page may still contain things it does not show;
- the installer is not signed.

## Check your download

Each release comes with `SHA256SUMS.txt`. In PowerShell, compare its content with:

```powershell
Get-FileHash .\Filigrane_*_x64-setup.exe -Algorithm SHA256
```

This shows that the file was not damaged or replaced on the way, not who created it.
