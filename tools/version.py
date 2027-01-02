#!/usr/bin/env python3
"""Version of the whole workspace, worked out from Conventional Commits.

cog 7.0 cannot read this repository, because it uses SHA-256 objects. Rules: AGENTS.md.

  version.py next    next version, or nothing when there is no reason for a release
  version.py auto    the same, but only when something new for the user waits, not just fixes
  version.py set V   writes version V to Cargo.toml and Cargo.lock
  version.py notes   release notes in Markdown
"""

import re
import subprocess
import sys
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parent.parent
HEADER = re.compile(r"(?P<type>[a-z]+)(\((?P<scope>[a-z]+)\))?(?P<bang>!)?: (?P<text>.+)")
BREAKING = re.compile(r"^BREAKING[- ]CHANGE: *(?P<text>.+)", re.M)
CARGO_VERSION = re.compile(r'(\[workspace\.package\]\nversion = ")(\d+\.\d+\.\d+)(")')
LOCK_VERSION = re.compile(r'(name = "muzykant-[a-z]+"\nversion = ")(\d+\.\d+\.\d+)(")')
SECTIONS = [("feat", "Nowości"), ("fix", "Poprawki"), ("perf", "Szybciej"), ("revert", "Cofnięte")]


class Commit(NamedTuple):
    type: str
    scope: str | None
    text: str
    breaking: str | None


def parse(message: str) -> Commit | None:
    """None for messages from before the convention, such as "initial commit"."""
    first, _, body = message.strip().partition("\n")
    m = HEADER.fullmatch(first.strip())
    if not m:
        return None
    footer = BREAKING.search(body)
    breaking = footer["text"] if footer else m["text"] if m["bang"] else None
    return Commit(m["type"], m["scope"], m["text"], breaking)


def bumped(version: str, commits: list[Commit]) -> str | None:
    """Before 1.0 a breaking change raises the minor number, like a feature."""
    major, minor, patch = map(int, version.split("."))
    if any(c.breaking for c in commits):
        return f"{major + 1}.0.0" if major else f"0.{minor + 1}.0"
    if any(c.type == "feat" for c in commits):
        return f"{major}.{minor + 1}.0"
    if any(c.type in ("fix", "perf", "revert") for c in commits):
        return f"{major}.{minor}.{patch + 1}"
    return None


def is_feature(commits: list[Commit]) -> bool:
    return any(c.type == "feat" or c.breaking for c in commits)


def notes(commits: list[Commit], first: bool = False) -> str:
    def line(c: Commit, text: str) -> str:
        return f"- **{c.scope}:** {text}" if c.scope else f"- {text}"

    parts = []
    breaking = [line(c, c.breaking) for c in commits if c.breaking]
    # Before the first release there was nothing to break.
    if breaking and not first:
        parts.append("## Zmiany niezgodne\n\n" + "\n".join(breaking))
    for kind, title in SECTIONS:
        lines = [line(c, c.text) for c in commits if c.type == kind]
        if lines:
            parts.append(f"## {title}\n\n" + "\n".join(lines))
    return "\n\n".join(parts) + "\n"


def git(*args: str) -> str:
    run = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True)
    return run.stdout


def last_tag() -> str | None:
    tags = git("tag", "--merged", "HEAD", "--list", "v[0-9]*", "--sort=-v:refname").split()
    return tags[0] if tags else None


def commits_since(tag: str | None) -> list[Commit]:
    span = f"{tag}..HEAD" if tag else "HEAD"
    log = git("log", "--no-merges", "--format=%B%x00", span)
    return [c for c in map(parse, log.split("\0")) if c]


def cargo_version() -> str:
    m = CARGO_VERSION.search((ROOT / "Cargo.toml").read_text())
    if not m:
        sys.exit("no workspace version in Cargo.toml")
    return m[2]


def next_version() -> str | None:
    tag = last_tag()
    # The first release takes the version that is already written down.
    return bumped(tag[1:], commits_since(tag)) if tag else cargo_version()


def set_version(version: str) -> None:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"not a version: {version!r}")
    for name, pattern in [("Cargo.toml", CARGO_VERSION), ("Cargo.lock", LOCK_VERSION)]:
        path = ROOT / name
        text, count = pattern.subn(rf"\g<1>{version}\g<3>", path.read_text())
        if not count:
            sys.exit(f"no version in {name}")
        path.write_text(text)


def main(command: str, *rest: str) -> None:
    if command == "set" and len(rest) == 1:
        return set_version(rest[0])
    if rest:
        sys.exit(__doc__)
    tag = last_tag()
    if command == "next":
        print(next_version() or "")
    elif command == "auto":
        wanted = is_feature(commits_since(tag))
        print(next_version() or "" if wanted else "")
    elif command == "notes":
        print(notes(commits_since(tag), first=tag is None), end="")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(*(sys.argv[1:] or [""]))
