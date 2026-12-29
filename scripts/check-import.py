"""Check indexed blobs and the built inspector without printing matched data."""
import os
from pathlib import Path
import re
import subprocess
import sys

BANNED = set("wld swd lst bob lbm bbm dat idx rtx ger exe sam sng gog gou".split())
LOCAL = re.compile(
    rb"(?:/(?:home|Users|root|tmp|private/tmp|var/folders|mnt/[a-z])/"
    rb"|[a-z]:[\\/]+(?:Users|Documents and Settings|GOG Games|Program Files(?: \(x86\))?)[\\/]+"
    rb"|file:/{2,3})", re.I
)


def check(name, data):
    if name.rsplit(".", 1)[-1].lower() in BANNED:
        raise ValueError("gesperrte Dateiendung")
    if LOCAL.search(data) or LOCAL.search(os.fsencode(name)):
        raise ValueError("lokaler Pfad")
    if data.startswith((b"WORLD_V1.0", b"MZ")) or (
        data.startswith(b"FORM") and data[8:12] in (b"ILBM", b"PBM ", b"XMID")
    ):
        raise ValueError("unerwartete Dateisignatur")


def audit():
    # Read the staged version, even if a different file exists on disk.
    index = subprocess.check_output(["git", "ls-files", "-s", "-z"])
    count = 0
    for entry in index.split(b"\0"):
        if not entry:
            continue
        meta, name = entry.split(b"\t", 1)
        mode, sha, stage = meta.split()
        if mode not in (b"100644", b"100755") or stage != b"0":
            raise ValueError("unerwarteter Indexeintrag")
        check(os.fsdecode(name), subprocess.check_output(["git", "cat-file", "blob", sha]))
        count += 1
    dist = Path("web/dist")
    if dist.is_symlink() or not dist.is_dir():
        raise ValueError("Produktionsbuild fehlt")
    built = 0
    for path in dist.rglob("*"):
        if path.is_symlink():
            raise ValueError("symbolischer Link im Build")
        if path.is_file():
            check(str(path), path.read_bytes())
            built += 1
    if not built:
        raise ValueError("Produktionsbuild leer")
    print(f"Geprüft: {count} Indexdateien, {built} Builddateien")


if __name__ == "__main__":
    try:
        audit()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"Importprüfung fehlgeschlagen: {error}")
