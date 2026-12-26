"""Writes and checks the scale app's release files (release.md steps 4 and 5, ADR 0010 Decision 1 and Amendments 1 to 3).

The output is the set of assets of one GitHub release, in one folder named as the tag:

    <dist>/scale-app-v<version>/<installer>, <installer>.sig, SHA256SUMS, download.json, latest.json

The base URL is the releases URL of the repository that publishes (https://github.com/<owner>/<repo>/releases);
every asset URL is <base>/download/scale-app-v<version>/<file>. Publishing uploads the five files in that
order (latest.json last) to a draft release and publishes it afterwards.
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

TAG_PREFIX = "scale-app-v"
SCHEMA = 1
VERSION = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
ASSET_NAME = re.compile(r"^[A-Za-z0-9._-]+-setup\.exe$")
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
    """The releases URL of the public repository: https://github.com/<owner>/<repo>/releases, no trailing slash."""
    parts = urlsplit(value)
    if (
        parts.scheme != "https"
        or parts.netloc != "github.com"
        or parts.query
        or parts.fragment
        or value.endswith("/")
        or not re.fullmatch(r"/[^/]+/[^/]+/releases", parts.path)
    ):
        raise ReleaseError(
            f"the base URL must be https://github.com/<owner>/<repo>/releases without a trailing slash: {value!r}"
        )
    return value


def repository(base: str) -> str:
    return "/".join(urlsplit(base_url(base)).path.split("/")[1:3])


def plan(update_base: str, this_repository: str, also_here: str) -> dict:
    """Which repositories receive the version: the one of the updates' address and, in the transition, this one too."""
    if also_here not in ("", "true", "false"):
        raise ReleaseError(f"SCALE_RELEASE_ALSO_HERE must be true, false, or unset: {also_here!r}")
    elsewhere = repository(update_base).lower() != this_repository.lower()
    return {"elsewhere": elsewhere, "here": not elsewhere or also_here == "true"}


def tag_of(version: str) -> str:
    return TAG_PREFIX + version


def asset_name(version: str) -> str:
    return f"scvc-balanca_{version}_x64-setup.exe"


def asset_url(base: str, version: str, name: str) -> str:
    return f"{base}/download/{tag_of(version)}/{name}"


def updater_endpoint(base: str) -> str:
    return f"{base_url(base)}/latest/download/latest.json"


def check_version(version: str) -> None:
    if not VERSION.match(version):
        raise ReleaseError(f"the version must be X.Y.Z: {version!r}")


def write(dist: Path, version: str, base: str, installer: Path, pub_date: str) -> Path:
    check_version(version)
    base = base_url(base)
    sig = installer.with_name(installer.name + ".sig")
    if not installer.name.endswith("-setup.exe"):
        raise ReleaseError(f"the installer must end in -setup.exe: {installer.name}")
    # NSIS names the file after productName ("SCVC Balança_1.2.0_x64-setup.exe"); GitHub rewrites such names,
    # so the published asset has a fixed ASCII name. The .sig signs the content, not the name.
    name = asset_name(version)
    if not sig.is_file():
        raise ReleaseError(f"{sig} is missing: the updater artifacts were not built")
    signature = sig.read_text(encoding="utf-8").strip()
    if not signature:
        raise ReleaseError(f"{sig} is empty")

    folder = dist / tag_of(version)
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(installer, folder / name)
    shutil.copyfile(sig, folder / (name + ".sig"))

    url = asset_url(base, version, name)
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
    return folder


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
    folder = dist / tag_of(version)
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
    if not isinstance(name, str) or not ASSET_NAME.match(name):
        problems.append(f"download.json file {name!r} does not match {ASSET_NAME.pattern}")
        name = None
    prefix = f"{base}/download/{tag_of(version)}/"
    if not isinstance(url, str) or not url.startswith(prefix):
        problems.append(f"download.json url {url!r} is not under {prefix}")
    elif name and url != prefix + name:
        problems.append(f"download.json url {url!r} is not {prefix}{name}")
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

    expected = {name, name + ".sig", "SHA256SUMS", "download.json", "latest.json"} if name else None
    if expected and {p.name for p in folder.iterdir()} != expected:
        problems.append(f"{folder.name} holds {sorted(p.name for p in folder.iterdir())}, expected {sorted(expected)}")
    return problems


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    w = commands.add_parser("write", help="lay out the assets of the GitHub release")
    c = commands.add_parser("check", help="check the files before publishing (release.md step 5)")
    for p in (w, c):
        p.add_argument("--dist", type=Path, required=True)
        p.add_argument("--version", required=True)
        p.add_argument("--base-url", required=True)
    e = commands.add_parser("endpoint", help="print the updater endpoint derived from the base URL")
    e.add_argument("--base-url", required=True)
    t = commands.add_parser("plan", help="print elsewhere= and here=, the publish jobs that run")
    t.add_argument("--base-url", required=True)
    t.add_argument("--this-repository", required=True)
    t.add_argument("--also-here", default="")
    w.add_argument("--installer", type=Path, required=True)
    w.add_argument("--pub-date")
    args = parser.parse_args(argv)
    try:
        if args.command == "endpoint":
            print(updater_endpoint(args.base_url))
            return 0
        if args.command == "plan":
            for job, runs in plan(args.base_url, args.this_repository, args.also_here).items():
                print(f"{job}={str(runs).lower()}")
            return 0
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
        print(f"ok: {tag_of(args.version)} is consistent and can be published")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
