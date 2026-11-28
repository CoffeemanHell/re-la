#!/usr/bin/env python3
"""Prints "true" when the app (desktop or Android) has to be built for the change from BASE to HEAD (both git revs,
arguments), "false" when only the relay changed. Cargo.lock counts only where it changes a package other than
re-with itself and what only re-with pulls in: a relay-only dependency leaves the app's build as it was. Anything it
cannot tell says "true"."""
import subprocess
import sys
import tomllib

RELAY_ONLY = ("relay/", "docs/", ".github/workflows/relay.yml", ".github/workflows/security.yml")
ROOT_DOCS = (".md", ".txt", "LICENSE")  # a file at the root ending so is prose, not a build input


def git(*a):
    return subprocess.run(["git", *a], capture_output=True, text=True, check=True).stdout


def packages(rev):
    """The lock's packages the app builds: from the workspace crates other than re-with, through their dependencies."""
    pkgs = tomllib.loads(git("show", f"{rev}:Cargo.lock"))["package"]
    by_name = {}
    for p in pkgs:
        by_name.setdefault(p["name"], []).append(p)

    def find(dep):  # "name", "name version" or "name version (source)"
        name, *rest = dep.split(" ", 2)
        source = rest[1].strip("()") if len(rest) > 1 else None
        return [p for p in by_name.get(name, [])
                if (not rest or p["version"] == rest[0])
                and (source is None or (p.get("source") or "").split("#")[0] == source.split("#")[0])]  # git: no #commit in an edge

    # re-with: rela-core's tests run it, and relay.yml runs those tests for relay changes
    todo = [p for p in pkgs if "source" not in p and p["name"] != "re-with"]
    seen = {}
    while todo:
        p = todo.pop()
        key = (p["name"], p["version"], p.get("source"))
        if key not in seen:
            deps = [q for d in p.get("dependencies", []) for q in find(d) if q["name"] != "re-with"]
            # what they resolve to, not how the lock spells them ("dep" becomes "dep 1.0.0" when a second one comes)
            seen[key] = sorted((q["name"], q["version"], q.get("source") or "", q.get("checksum") or "") for q in deps)
            todo.extend(deps)
    return seen


def app_changed(base, head):
    # no renames: a file moved out of the app counts as gone from it
    files = [f for f in git("diff", "-z", "--no-renames", "--name-only", base, head).split("\0") if f]  # -z: no quoting
    for f in files:
        if f == "Cargo.lock" or f.startswith(RELAY_ONLY) or ("/" not in f and f.endswith(ROOT_DOCS)):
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
