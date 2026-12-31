"""Builds the website into build/site.

    python3 site/build.py

The version, size and download link come from the latest published release on GitHub.
Until there is one, the page points to the releases list instead.
Needs only Python and an internet connection.
"""

import json
import os
import shutil
from pathlib import Path
from string import Template
from urllib.error import HTTPError
from urllib.request import Request, urlopen

HERE = Path(__file__).parent
ROOT = HERE.parent
PROJECT = "Comptech-Admin/billableflow"
REPO = f"https://github.com/{PROJECT}"
URL = "https://comptech-admin.github.io/billableflow/"


def read_release(data: dict) -> dict:
    # A release without exactly one setup file stops the build, so the live page keeps its old link.
    [setup] = [a for a in data["assets"] if a["name"].startswith("BillableFlow-Setup-") and a["name"].endswith(".exe")]
    version = data["tag_name"].removeprefix("v")
    return {
        "setup": setup["browser_download_url"],
        "download": "Download for Windows 11",
        "facts": f"Version {version}, {max(1, round(setup['size'] / 1_000_000))} MB",
    }


NO_RELEASE = {"setup": f"{REPO}/releases", "download": "See the releases", "facts": "The first download is on its way."}


def latest_release() -> dict:
    request = Request(f"https://api.github.com/repos/{PROJECT}/releases/latest")
    if token := os.environ.get("GITHUB_TOKEN"):
        request.add_header("Authorization", f"Bearer {token}")
    try:
        with urlopen(request, timeout=30) as response:
            return read_release(json.load(response))
    except HTTPError as error:
        if error.code == 404:
            return NO_RELEASE
        raise


def build(out: Path, release: dict) -> None:
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    values = {"url": URL, "repo": REPO, **release}
    page = Template((HERE / "page.html").read_text("utf-8")).substitute(values)
    (out / "index.html").write_text(page, "utf-8")
    for file in ("style.css", "icon.svg"):
        shutil.copy(HERE / file, out)
    shutil.copytree(HERE / "images", out / "images")
    # The fonts and the help guide are the ones inside the program.
    shutil.copytree(ROOT / "ui/fonts", out / "fonts")
    shutil.copytree(ROOT / "ui/help", out / "help")


if __name__ == "__main__":
    release = latest_release()
    build(ROOT / "build/site", release)
    print(f"Built build/site: {release['facts']}")
