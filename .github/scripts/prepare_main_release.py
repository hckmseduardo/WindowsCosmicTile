#!/usr/bin/env python3
"""Prepare the next Windows preview version for a push to main.

Prints GitHub Actions outputs:
  release_sha, version, tag, publish, bumped
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
CARGO_VERSION_RE = re.compile(r'(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"$')
LOCK_PACKAGE_RE = re.compile(
    r'(name = "windows-cosmic-tile"\nversion = ")([0-9]+\.[0-9]+\.[0-9]+)(")'
)
RELEASE_COMMIT_RE = re.compile(r"^chore: release v([0-9]+\.[0-9]+\.[0-9]+)\b")


def run(args: list[str], check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(args, check=check, text=True, capture_output=True)


def git(*args: str, check: bool = True) -> str:
    result = run(["git", *args], check=check)
    return result.stdout.strip()


def fail(message: str) -> None:
    print(message, file=sys.stderr)
    raise SystemExit(1)


def parse_version(value: str) -> tuple[int, int, int]:
    if not VERSION_RE.fullmatch(value):
        fail(f"unsupported version: {value}")
    major, minor, patch = value.split(".")
    return int(major), int(minor), int(patch)


def bump_patch(value: str) -> str:
    major, minor, patch = parse_version(value)
    return f"{major}.{minor}.{patch + 1}"


def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def write_text(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8")


def current_version(root: Path) -> str:
    match = CARGO_VERSION_RE.search(read_text(root / "Cargo.toml"))
    if not match:
        fail("package version not found in Cargo.toml")
    return match.group(1)


def tag_commit(tag: str) -> str | None:
    result = run(["git", "rev-parse", "-q", "--verify", f"refs/tags/{tag}^{{commit}}"], check=False)
    if result.returncode != 0:
        return None
    return result.stdout.strip()


def release_exists(tag: str) -> bool:
    result = run(["gh", "release", "view", tag], check=False)
    return result.returncode == 0


def head_commit_message() -> str:
    return git("log", "-1", "--pretty=%s")


def replace_once(text: str, pattern: re.Pattern[str], replacement: str, label: str) -> str:
    updated, count = pattern.subn(replacement, text, count=1)
    if count != 1:
        fail(f"expected one {label} replacement, found {count}")
    return updated


def roll_changelog(text: str, version: str) -> tuple[str, str]:
    existing = re.search(
        rf"^## {re.escape(version)}\s*\n(.*?)(?=^## |\Z)",
        text,
        re.M | re.S,
    )
    if existing:
        notes = existing.group(1).strip() or f"- Preview release {version}."
        return text, notes

    unreleased = re.search(r"^## Unreleased\s*\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    if unreleased:
        notes = unreleased.group(1).strip() or f"- Preview release {version}."
        updated = text[: unreleased.start()] + f"## {version}\n\n{notes}\n\n" + text[unreleased.end() :]
        return updated, notes

    notes = f"- Preview release {version}."
    heading = re.search(r"^## ", text, re.M)
    insertion = f"## {version}\n\n{notes}\n\n"
    if heading:
        return text[: heading.start()] + insertion + text[heading.start() :], notes
    return text.rstrip() + "\n\n" + insertion, notes


def apply_version(root: Path, old: str, new: str) -> None:
    cargo = root / "Cargo.toml"
    cargo_text = read_text(cargo)
    match = CARGO_VERSION_RE.search(cargo_text)
    if not match or match.group(1) != old:
        fail(f"Cargo.toml version is not {old}")
    write_text(cargo, replace_once(cargo_text, CARGO_VERSION_RE, f'version = "{new}"', "Cargo.toml version"))

    lock = root / "Cargo.lock"
    lock_text = read_text(lock)
    lock_match = LOCK_PACKAGE_RE.search(lock_text)
    if not lock_match or lock_match.group(2) != old:
        fail(f"Cargo.lock package version is not {old}")
    write_text(lock, replace_once(lock_text, LOCK_PACKAGE_RE, rf"\g<1>{new}\g<3>", "Cargo.lock version"))

    readme = root / "README.md"
    readme_text = read_text(readme)
    if old not in readme_text:
        fail(f"README.md does not mention {old}")
    write_text(readme, readme_text.replace(old, new))

    changelog = root / "CHANGELOG.md"
    updated_changelog, notes = roll_changelog(read_text(changelog), new)
    write_text(changelog, updated_changelog)

    notes_path = root / "docs/RELEASE_NOTES.md"
    write_text(notes_path, f"# CosmicTile v{new} for Windows\n\n{notes.strip()}\n")


def write_outputs(values: dict[str, str]) -> None:
    output = os.environ.get("GITHUB_OUTPUT")
    lines = [f"{key}={value}" for key, value in values.items()]
    if output:
        with open(output, "a", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    for line in lines:
        print(line)


def ensure_tag(tag: str, sha: str) -> None:
    existing = tag_commit(tag)
    if existing:
        if existing != sha:
            fail(f"{tag} already points at {existing}, not {sha}")
        return
    git("tag", tag, sha)
    git("push", "origin", f"refs/tags/{tag}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    root = Path.cwd()
    git("fetch", "origin", "main", "--tags")
    sha = git("rev-parse", "HEAD")
    version = current_version(root)
    tag = f"v{version}"
    head_tag = tag_commit(tag)
    release_commit = bool(RELEASE_COMMIT_RE.match(head_commit_message()))

    if head_tag == sha and release_exists(tag):
        write_outputs(
            {
                "release_sha": sha,
                "version": version,
                "tag": tag,
                "publish": "false",
                "bumped": "false",
            }
        )
        print(f"{tag} is already published for {sha}")
        return

    bumped = False
    old_version = version
    if head_tag and head_tag != sha:
        version = bump_patch(version)
        tag = f"v{version}"
        if tag_commit(tag):
            fail(f"{tag} already exists; refusing to reuse it")
        bumped = True
    elif not head_tag and release_commit:
        pass
    elif not head_tag:
        pass

    if args.dry_run:
        write_outputs(
            {
                "release_sha": sha,
                "version": version,
                "tag": tag,
                "publish": "true",
                "bumped": "true" if bumped else "false",
            }
        )
        return

    if bumped:
        apply_version(root, old_version, version)
        git("config", "user.name", "github-actions[bot]")
        git("config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com")
        git(
            "add",
            "Cargo.toml",
            "Cargo.lock",
            "README.md",
            "CHANGELOG.md",
            "docs/RELEASE_NOTES.md",
        )
        if git("diff", "--cached", "--name-only"):
            git("commit", "-m", f"chore: release v{version}")
            git("push", "origin", "HEAD:main")
        sha = git("rev-parse", "HEAD")

    ensure_tag(tag, sha)
    write_outputs(
        {
            "release_sha": sha,
            "version": version,
            "tag": tag,
            "publish": "true",
            "bumped": "true" if bumped else "false",
        }
    )


if __name__ == "__main__":
    main()
