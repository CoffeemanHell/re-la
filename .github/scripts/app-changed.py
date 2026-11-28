#!/usr/bin/env python3
"""Prints "true" when the app (desktop or Android) has to be built for the change from BASE to HEAD (both git revs,
arguments), "false" when only the relay changed. Cargo.lock counts only where it changes a package other than
re-with itself: a relay-only dependency leaves the app's build as it was. Anything it cannot tell says "true"."""
import subprocess
import sys
import tomllib

RELAY_ONLY = ("relay/", "docs/", ".github/workflows/relay.yml", ".github/workflows/security.yml")


def git(*a):
    return subprocess.run(["git", *a], capture_output=True, text=True, check=True).stdout


def packages(rev):
    lock = tomllib.loads(git("show", f"{rev}:Cargo.lock"))
    return {(p["name"], p["version"], p.get("source")): sorted(p.get("dependencies", []))
            for p in lock["package"] if p["name"] != "re-with"}


def app_changed(base, head):
    files = [f for f in git("diff", "--name-only", base, head).splitlines() if f]
    for f in files:
        if f == "Cargo.lock" or f.startswith(RELAY_ONLY):
            continue
        if f == "Cargo.toml" or f.startswith(("crates/", "android/", ".github/")) or "/" not in f:
            return True
    return "Cargo.lock" in files and packages(base) != packages(head)


if __name__ == "__main__":
    try:
        print("true" if app_changed(sys.argv[1], sys.argv[2]) else "false")
    except Exception as e:  # a first push, a shallow clone: build
        print(f"cannot tell ({e}): building", file=sys.stderr)
        print("true")
