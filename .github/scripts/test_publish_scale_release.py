import json
import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

import scale_release as release

HERE = Path(__file__).resolve().parent
THIS = "Example-Org/system"
OTHER = "Example-Org/installers"
VERSION = "1.2.0"
TAG = "scale-app-v1.2.0"

# A stand-in for `gh`: one release kept in $STATE. It reads only what the script asks for.
GH = r'''#!/usr/bin/env python3
import json, os, pathlib, shutil, sys
state = pathlib.Path(os.environ["STATE"])
args = sys.argv[1:]
with (state / "calls").open("a") as log:
    log.write(json.dumps([os.environ.get("GH_TOKEN"), *args]) + "\n")
assets = state / "assets"
if args[0] == "release":
    if args[1] == "create":
        assets.mkdir()
    elif args[1] == "upload":
        shutil.copy(args[3], assets)
    sys.exit(0)
path = next(a for a in args[1:] if a.startswith("repos/")).split("/", 3)
rest = path[3] if len(path) > 3 else ""
names = sorted(p.name for p in assets.iterdir()) if assets.exists() else []
if rest == "":
    if os.environ.get("NO_ACCESS"): sys.exit(1)
    print(os.environ.get("VISIBILITY", "public"))
elif rest == "tags":
    print(os.environ.get("OLD_TAG", ""), end="")
elif rest == "releases":
    if assets.exists() or os.environ.get("OLD_RELEASE"): print(7)
elif rest == "releases/7":
    for i, name in enumerate(names): print(f"{i}:{name}")
else:
    sys.stdout.buffer.write((assets / names[int(rest.rsplit("/", 1)[1])]).read_bytes())
'''
CURL = '#!/bin/sh\n[ -z "$GH_TOKEN" ] || exit 1\necho "$@" >> "$STATE/read"\ncat "$STATE/assets/download.json"\n'


class PublishScaleReleaseTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        for name, body in (("gh", GH), ("curl", CURL)):
            tool = self.tmp / "bin" / name
            tool.parent.mkdir(exist_ok=True)
            tool.write_text(body)
            tool.chmod(tool.stat().st_mode | stat.S_IXUSR)
        self.installer = self.tmp / "SCVC Balança_1.2.0_x64-setup.exe"
        self.installer.write_bytes(b"installer bytes")
        self.installer.with_name(self.installer.name + ".sig").write_text("c2ln\n")

    def publish(self, repository, **env):
        base = f"https://github.com/{repository}/releases"
        dist = self.tmp / "dist"
        release.write(dist, VERSION, base, self.installer, "2026-10-31T12:00:00Z")
        self.state = Path(tempfile.mkdtemp(dir=self.tmp))
        path = f"{self.tmp / 'bin'}{os.pathsep}{os.environ['PATH']}"
        given = {"GH_TOKEN": "token", "GITHUB_REPOSITORY": THIS, "VERSION": VERSION, "BASE_URL": base, "DIST": str(dist)}
        return subprocess.run(
            ["bash", str(HERE / "publish-scale-release.sh")],
            env={"PATH": path, "HOME": str(self.tmp), "STATE": str(self.state), **given, **env},
            capture_output=True,
            text=True,
        )

    def calls(self, *command):
        lines = (self.state / "calls").read_text().splitlines() if (self.state / "calls").exists() else []
        return [call for call in map(json.loads, lines) if call[1 : 1 + len(command)] == list(command)]

    def test_publishes_here_on_the_tag_that_started_the_run(self):
        done = self.publish(THIS)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        (create,) = self.calls("release", "create", TAG)
        self.assertIn("--verify-tag", create)
        self.assertEqual(create[create.index("--repo") + 1], THIS)
        self.assertEqual(self.calls("api", f"repos/{THIS}"), [])

    def test_publishes_in_another_repository_that_creates_the_tag(self):
        done = self.publish(OTHER)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        (create,) = self.calls("release", "create", TAG)
        self.assertNotIn("--verify-tag", create)
        self.assertIn("--draft", create)
        for call in self.calls("release"):
            self.assertEqual(call[call.index("--repo") + 1], OTHER)
        uploads = [Path(call[4]).name for call in self.calls("release", "upload")]
        self.assertEqual(uploads[-1], "latest.json")
        self.assertEqual(len(uploads), 5)
        self.assertEqual(self.calls("release")[-1][1:4], ["release", "edit", TAG])
        self.assertIn(f"https://github.com/{OTHER}/releases/latest/download/download.json", (self.state / "read").read_text())

    def test_stops_before_a_draft(self):
        for repository, env, message in (
            (OTHER, {"VISIBILITY": "private"}, "must be public"),
            (OTHER, {"NO_ACCESS": "1"}, "Cannot read"),
            (OTHER, {"OLD_TAG": TAG}, "already exists"),
            (OTHER, {"OLD_RELEASE": "1"}, "already exists"),
            (THIS, {"OLD_RELEASE": "1"}, "already exists"),
            (OTHER, {"GH_TOKEN": ""}, "GH_TOKEN is not set"),
            (OTHER, {"BASE_URL": f"https://github.com/{THIS}/releases"}, "is not under"),
        ):
            with self.subTest(repository=repository, env=env):
                done = self.publish(repository, **env)
                self.assertNotEqual(done.returncode, 0)
                self.assertIn(message, done.stdout + done.stderr)
                self.assertEqual(self.calls("release"), [])


if __name__ == "__main__":
    unittest.main()
