# Developer notes

BillableFlow is a Tauri 2 program: window (`app`), records and billing logic (`core`), screens (`ui`) and installer (`installer`).

- Logic tests: `cargo test -p billableflow-core`
- Window tests (Linux, needs tauri-driver, WebKitWebDriver and xvfb): `cargo build -p billableflow && xvfb-run -a node e2e/run.js`
- Installer: `./build-windows.sh`, output in `dist/`

For a new version, change the version in `app/Cargo.toml`, `core/Cargo.toml` and `app/tauri.conf.json`. If the records layout changes, raise `SCHEMA` in `core/src/store.rs` and upgrade older files in `Store::upgrade`.

## Publishing an update

The program reads `latest.json` from the newest release on GitHub. Each `latest.json` is signed, and the program ignores one that does not match the key in `core/src/online.rs`.

1. Build the installer, `dist/BillableFlow-Setup-X.Y.Z.exe`.
2. Run `./sign-update.sh KEY.pem dist/BillableFlow-Setup-X.Y.Z.exe https://github.com/Comptech-Admin/billableflow/releases/download/vX.Y.Z/BillableFlow-Setup-X.Y.Z.exe "What is new" > latest.json`.
3. Draft a release with the tag `vX.Y.Z` and attach both files. Publish it only when both are there, because the newest release is what the program reads.

Keep the private key out of every repository. Without it, copies already installed cannot be offered updates online.

## Website

The [website](https://comptech-admin.github.io/billableflow/) is made from `site`, plus the fonts and help guide in `ui`. `python3 site/build.py` builds it into `build/site`. The Website workflow publishes it when `site` changes on `main` or a release is published. The version and download link come from the latest release, which must hold exactly one `BillableFlow-Setup-X.Y.Z.exe`.

In the repository settings, **Pages > Source** must be **GitHub Actions**. Pictures must show made-up names and amounts only.

## Rules

A new version is tried on a real PC before its branch is merged into `main`.

The program is not code signed. Never add real client records, exports or backups to this repository.
