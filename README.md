# BillableFlow
**Time tracking for drafters**, for Windows 11. Records drawing time, revisions and rates by client and project, and reminds you to start the timer when you draw in CAD.

Tauri 2 window (`app`), records and billing logic (`core`), screens (`ui`), installer (`installer`).

- Logic tests: `cargo test -p billableflow-core`
- Window tests (Linux, needs tauri-driver, WebKitWebDriver, xvfb): `cargo build -p billableflow && xvfb-run -a node e2e/run.js`
- Installer: `./build-windows.sh`, output in `dist/`

For a new version, change the version in `app/Cargo.toml`, `core/Cargo.toml` and `app/tauri.conf.json`. If the records layout changes, raise `SCHEMA` in `core/src/store.rs` and upgrade older files in `Store::open`.
The program is not code signed.
