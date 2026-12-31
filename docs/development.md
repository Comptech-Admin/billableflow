# Developer notes

BillableFlow is a Tauri 2 program: window (`app`), records and billing logic (`core`), screens (`ui`) and installer (`installer`).

- Logic tests: `cargo test -p billableflow-core`
- Window tests (Linux, needs tauri-driver, WebKitWebDriver and xvfb): `cargo build -p billableflow && xvfb-run -a node e2e/run.js`
- Installer: `./build-windows.sh`, output in `dist/`

For a new version, change the version in `app/Cargo.toml`, `core/Cargo.toml` and `app/tauri.conf.json`. If the records layout changes, raise `SCHEMA` in `core/src/store.rs` and upgrade older files in `Store::upgrade`.

## Publishing an update

The program reads `latest.json` from the public `billableflow-download` repository, which holds installers only. Each `latest.json` is signed, and the program ignores one that does not match the key in `core/src/online.rs`.

1. Build the installer and publish it in `billableflow-download`.
2. Run `./sign-update.sh KEY.pem dist/BillableFlow-Setup-X.Y.Z.exe DOWNLOAD-URL "What is new" > latest.json`.
3. Publish `latest.json` last, so nobody is offered a file that is not there yet.

Keep the private key out of every repository. Without it, copies already installed cannot be offered updates online.

## Rules

A new version is tried on a real PC before its branch is merged into `main`.

The program is not code signed. Never add real client records, exports or backups to this repository.
