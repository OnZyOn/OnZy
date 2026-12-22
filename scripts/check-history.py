#!/usr/bin/env python3
"""Reject OnZy profile data in a Git tree, staging folder or ZIP."""
import subprocess
import sys
import zipfile
from pathlib import Path

PRIVATE = set("""
runs review-costs.json dictation-draft.json dictionary.json routing-stats.json prompts.json scripts.json script-fixes.json learned-procedures.json usage.jsonl settings.json auth.json credentials.json
bookmarks.json home-assistant.json phone-link.json legacy-apps.json setup.json slozky.json .imported-v03 onzy-accounts
snimky photos shots projekty grafy .onzy
""".split())


def check(names):
    for name in names:
        parts = name.replace("\\", "/").casefold().split("/")
        if PRIVATE.intersection(parts) or name.lower().endswith(".jsonl"):
            raise SystemExit("Vydání zastaveno. Odeberte osobní data z balíčku nebo commitu.")


def main(args):
    if not args:
        raise SystemExit("Zadejte --git REV, složku nebo ZIP.")
    if args[0] == "--git":
        for rev in args[1:]:
            names = subprocess.check_output(["git", "ls-tree", "-rz", "--name-only", rev])
            check(names.decode("utf-8", "surrogateescape").split("\0"))
        return
    for name in args:
        path = Path(name)
        if path.is_dir():
            check(str(p.relative_to(path)) for p in path.rglob("*"))
        else:
            with zipfile.ZipFile(path) as archive:
                check(archive.namelist())


if __name__ == "__main__":
    main(sys.argv[1:])
