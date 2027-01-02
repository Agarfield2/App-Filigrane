# Contributing

Thank you for your interest in Filigrane. Issues and pull requests are welcome in **English or
French**. By taking part, you agree to follow the [code of conduct](CODE_OF_CONDUCT.md).

## Never share a real document

Filigrane is used on ID cards, payslips and contracts. Issues and pull requests are public: **never
attach a real document**, even watermarked or cropped. Use a made-up file, and check that your
screenshots show no name, address or folder path.

## Report a problem or suggest an idea

[Open an issue](https://github.com/Agarfield2/App-Filigrane/issues/new/choose) and pick a form.
For a security or privacy flaw, do not open an issue: follow the [security policy](SECURITY.md).

## Change the code

For anything larger than a small fix, open an issue first, so that we can agree before you spend
time on it.

1. Fork the repository and create a branch from `main`.
2. Set up the project: see [Develop](README.md#develop) in the README.
3. Write a test that fails, then the change that makes it pass.
4. Run the checks below.
5. Open a pull request. The same checks run on GitHub, along with a check for known flaws in the
   Rust components and a full test of the installer.

```powershell
npm run build
node outils\licences.mjs
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
npm test
```

## What to keep in mind

- **Nothing leaves the computer.** No network access, account, ads or analytics.
- **Nothing personal is saved.** Only the appearance settings are remembered.
- **When in doubt, refuse.** It is better to reject a file with a clear message than to create a
  result that keeps hidden information or looks complete when it is not.
- **The original file is never modified.**
- The interface, the code comments and the commit messages are in French. If you do not write
  French, use English: the wording can be adapted during the review.
- Messages are short and say what to do. They contain no folder path and no technical detail.
- If you change `README.md`, change `README.fr.md` too. Say so if you need help with the
  translation.
- A new component must have a licence compatible with [MIT](LICENSE).
