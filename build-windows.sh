#!/bin/sh
# Builds the Windows program and installer on Linux.
# Needs: rustup target x86_64-pc-windows-gnu, gcc-mingw-w64-x86-64, nsis.
set -e
cd "$(dirname "$0")"
cargo build --release --target x86_64-pc-windows-gnu -p billableflow
V=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
mkdir -p dist
makensis -V2 -DVERSION="$V" -DBIN="$PWD/target/x86_64-pc-windows-gnu/release" -DOUT="$PWD/dist/BillableFlow-Setup-$V.exe" installer/installer.nsi
