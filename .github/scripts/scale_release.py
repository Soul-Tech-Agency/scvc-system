"""Writes and checks the scale app's release files (release.md steps 4 and 5, ADR 0010 Decision 1).

The output mirrors the update host, so publishing copies the tree as it is:

    <dist>/scale-app/<version>/<installer>, <installer>.sig, SHA256SUMS, download.json, latest.json
    <dist>/scale-app/download.json, latest.json   (the current release; latest.json is published last)

The copies inside the version folder let a rollback restore the previous release's two manifests.
"""

import argparse
import datetime
import hashlib
import json
import re
import shutil
import sys
from pathlib import Path
from urllib.parse import urlsplit

PREFIX = "scale-app"
SCHEMA = 1
VERSION = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
SHA256 = re.compile(r"^[0-9a-f]{64}$")
PLATFORM = "windows-x86_64"


class ReleaseError(Exception):
    pass


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def base_url(value: str) -> str:
    base = value.rstrip("/")
    parts = urlsplit(base)
    if parts.scheme != "https" or not parts.netloc or parts.query or parts.fragment:
        raise ReleaseError(f"the base URL must be https:// without query or fragment: {value!r}")
    return base


def check_version(version: str) -> None:
    if not VERSION.match(version):
        raise ReleaseError(f"the version must be X.Y.Z: {version!r}")


def write(dist: Path, version: str, base: str, installer: Path, pub_date: str) -> Path:
    check_version(version)
    base = base_url(base)
    sig = installer.with_name(installer.name + ".sig")
    if not installer.name.endswith("-setup.exe"):
        raise ReleaseError(f"the installer must end in -setup.exe: {installer.name}")
    if not sig.is_file():
        raise ReleaseError(f"{sig} is missing: the updater artifacts were not built")
    signature = sig.read_text(encoding="utf-8").strip()
    if not signature:
        raise ReleaseError(f"{sig} is empty")

    root = dist / PREFIX
    folder = root / version
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(installer, folder / installer.name)
    shutil.copyfile(sig, folder / sig.name)

    name = installer.name
    url = f"{base}/{version}/{name}"
    sha256 = sha256_of(folder / name)
    (folder / "SHA256SUMS").write_text(f"{sha256}  {name}\n", encoding="utf-8", newline="\n")
    latest = {
        "version": version,
        "notes": "",
        "pub_date": pub_date,
        "platforms": {PLATFORM: {"signature": signature, "url": url}},
    }
    download = {"schema": SCHEMA, "version": version, "file": name, "url": url, "sha256": sha256}
    for target, body in (("latest.json", latest), ("download.json", download)):
        text = json.dumps(body, indent=2) + "\n"
        (folder / target).write_text(text, encoding="utf-8", newline="\n")
        (root / target).write_text(text, encoding="utf-8", newline="\n")
    return root


def read_sums(path: Path) -> dict:
    sums = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        match = re.match(r"^([0-9a-f]{64}) [ *](.+)$", line)
        if not match:
            raise ReleaseError(f"SHA256SUMS has an unreadable line: {line!r}")
        sums[match.group(2)] = match.group(1)
    return sums


def read_json(path: Path) -> dict:
    if not path.is_file():
        raise ReleaseError(f"{path} is missing")
    try:
        body = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise ReleaseError(f"{path} is not valid JSON: {e}") from e
    if not isinstance(body, dict):
        raise ReleaseError(f"{path} is not a JSON object")
    return body


def check(dist: Path, version: str, base: str) -> list:
    """Returns every problem found; an empty list means the files can be published."""
    problems = []
    try:
        check_version(version)
        base = base_url(base)
    except ReleaseError as e:
        return [str(e)]
    root = dist / PREFIX
    folder = root / version
    try:
        download = read_json(folder / "download.json")
        latest = read_json(folder / "latest.json")
        sums = read_sums(folder / "SHA256SUMS")
    except (ReleaseError, OSError) as e:
        return [str(e)]

    if download.get("schema") != SCHEMA:
        problems.append(f"download.json schema is {download.get('schema')!r}, expected {SCHEMA}")
    if set(download) != {"schema", "version", "file", "url", "sha256"}:
        problems.append(f"download.json has the fields {sorted(download)}")
    if download.get("version") != version:
        problems.append(f"download.json version {download.get('version')!r} differs from the tag {version}")

    name = download.get("file")
    url = download.get("url")
    sha256 = download.get("sha256")
    if not isinstance(name, str) or not name.endswith("-setup.exe") or "/" in name:
        problems.append(f"download.json file {name!r} is not an installer name")
        name = None
    if not isinstance(url, str) or not url.startswith(base + "/"):
        problems.append(f"download.json url {url!r} is not under the base URL {base}/")
    elif name and url != f"{base}/{version}/{name}":
        problems.append(f"download.json url {url!r} is not {base}/{version}/{name}")
    if not isinstance(sha256, str) or not SHA256.match(sha256):
        problems.append(f"download.json sha256 {sha256!r} is not 64 lowercase hex")

    if name:
        installer = folder / name
        if not installer.is_file():
            problems.append(f"the installer {name} is not in {folder}")
        else:
            actual = sha256_of(installer)
            if sums.get(name) != actual:
                problems.append(f"the SHA256SUMS line of {name} differs from the file ({actual})")
            if sha256 != actual:
                problems.append(f"download.json sha256 differs from the file ({actual})")
        if set(sums) != {name}:
            problems.append(f"SHA256SUMS lists {sorted(sums)}, expected only {name}")

        platform = latest.get("platforms", {}).get(PLATFORM, {})
        if latest.get("version") != version:
            problems.append(f"latest.json version {latest.get('version')!r} differs from the tag {version}")
        if platform.get("url") != url:
            problems.append(f"latest.json url {platform.get('url')!r} differs from download.json url")
        sig = folder / (name + ".sig")
        signature = platform.get("signature")
        if not signature:
            problems.append("latest.json has an empty signature")
        elif not sig.is_file() or sig.read_text(encoding="utf-8").strip() != signature:
            problems.append(f"latest.json signature differs from {sig.name}")

    for target in ("download.json", "latest.json"):
        current = root / target
        if not current.is_file() or current.read_bytes() != (folder / target).read_bytes():
            problems.append(f"{PREFIX}/{target} differs from {PREFIX}/{version}/{target}")
    return problems


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    w = commands.add_parser("write", help="lay out the release files as the host serves them")
    c = commands.add_parser("check", help="check the files before publishing (release.md step 5)")
    for p in (w, c):
        p.add_argument("--dist", type=Path, required=True)
        p.add_argument("--version", required=True)
        p.add_argument("--base-url", required=True)
    w.add_argument("--installer", type=Path, required=True)
    w.add_argument("--pub-date")
    args = parser.parse_args(argv)
    try:
        if args.command == "write":
            pub_date = args.pub_date or datetime.datetime.now(datetime.timezone.utc).strftime(
                "%Y-%m-%dT%H:%M:%SZ"
            )
            write(args.dist, args.version, args.base_url, args.installer, pub_date)
            return 0
        problems = check(args.dist, args.version, args.base_url)
    except ReleaseError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    if not problems:
        print(f"ok: {PREFIX}/{args.version} is consistent and can be published")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
