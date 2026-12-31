#!/bin/sh
# Writes the latest.json that tells installed copies about a new version.
# Usage: ./sign-update.sh KEY.pem SETUP.exe DOWNLOAD-URL "What is new" > latest.json
# KEY.pem is the private key. Keep it out of this repository.
set -e
V=$(basename "$2" .exe | sed 's/^BillableFlow-Setup-//')
SIZE=$(wc -c < "$2" | tr -d ' ')
SUM=$(sha256sum "$2" | cut -d' ' -f1)
T=$(mktemp)
trap 'rm -f "$T"' EXIT
printf 'BillableFlow update\n%s\n%s\n%s\n%s\n%s' "$V" "$3" "$SIZE" "$SUM" "$4" > "$T"
SIG=$(openssl pkeyutl -sign -rawin -inkey "$1" -in "$T" | od -An -v -tx1 | tr -d ' \n')
python3 -c 'import json,sys; v,u,s,h,n,g=sys.argv[1:]; print(json.dumps(dict(version=v,url=u,size=int(s),sha256=h,notes=n,signature=g),indent=1))' "$V" "$3" "$SIZE" "$SUM" "$4" "$SIG"
