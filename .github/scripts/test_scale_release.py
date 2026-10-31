import json
import shutil
import tempfile
import unittest
from pathlib import Path

import scale_release as release

BASE = "https://downloads.example.com/scale-app"
VERSION = "1.2.0"
NAME = "scvc-balanca_1.2.0_x64-setup.exe"


class ScaleReleaseTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        bundle = self.tmp / "bundle"
        bundle.mkdir()
        self.installer = bundle / NAME
        self.installer.write_bytes(b"installer bytes")
        (bundle / (NAME + ".sig")).write_text("dW50cnVzdGVkIGNvbW1lbnQ=\n")
        self.dist = self.tmp / "dist"
        self.root = release.write(self.dist, VERSION, BASE + "/", self.installer, "2026-10-31T12:00:00Z")
        self.folder = self.root / VERSION

    def edit(self, target, change):
        for path in (self.root / target, self.folder / target):
            body = json.loads(path.read_text())
            change(body)
            path.write_text(json.dumps(body, indent=2) + "\n")

    def test_writes_the_download_manifest_next_to_the_updater_one(self):
        sha256 = release.sha256_of(self.installer)
        download = json.loads((self.root / "download.json").read_text())
        self.assertEqual(
            download,
            {
                "schema": 1,
                "version": VERSION,
                "file": NAME,
                "url": f"{BASE}/{VERSION}/{NAME}",
                "sha256": sha256,
            },
        )
        self.assertEqual((self.folder / "SHA256SUMS").read_text(), f"{sha256}  {NAME}\n")
        latest = json.loads((self.root / "latest.json").read_text())
        self.assertEqual(
            latest["platforms"]["windows-x86_64"],
            {"signature": "dW50cnVzdGVkIGNvbW1lbnQ=", "url": download["url"]},
        )
        self.assertEqual(latest["version"], VERSION)
        for target in ("download.json", "latest.json"):
            self.assertEqual((self.root / target).read_bytes(), (self.folder / target).read_bytes())
        self.assertEqual(
            sorted(p.name for p in self.folder.iterdir()),
            sorted([NAME, NAME + ".sig", "SHA256SUMS", "download.json", "latest.json"]),
        )

    def test_a_consistent_release_passes_the_check(self):
        self.assertEqual(release.check(self.dist, VERSION, BASE), [])
        self.assertEqual(release.main(["check", "--dist", str(self.dist), "--version", VERSION, "--base-url", BASE]), 0)

    def test_the_check_refuses_a_hash_that_differs_from_the_file(self):
        self.edit("download.json", lambda b: b.update(sha256="0" * 64))
        self.assertTrue(any("sha256 differs from the file" in p for p in release.check(self.dist, VERSION, BASE)))

    def test_the_check_refuses_a_sums_line_that_differs_from_the_file(self):
        (self.folder / NAME).write_bytes(b"another installer")
        problems = release.check(self.dist, VERSION, BASE)
        self.assertTrue(any("SHA256SUMS line" in p for p in problems))
        self.assertTrue(any("download.json sha256 differs" in p for p in problems))

    def test_the_check_refuses_a_version_other_than_the_tag(self):
        self.assertTrue(release.check(self.dist, "1.2.1", BASE))
        self.edit("download.json", lambda b: b.update(version="1.1.9"))
        self.assertTrue(any("differs from the tag" in p for p in release.check(self.dist, VERSION, BASE)))

    def test_the_check_refuses_a_url_outside_the_base(self):
        for url in (
            f"https://evil.example.com/scale-app/{VERSION}/{NAME}",
            f"http://downloads.example.com/scale-app/{VERSION}/{NAME}",
            f"https://downloads.example.com/scale-app-old/{VERSION}/{NAME}",
            f"https://downloads.example.com/scale-app/../{VERSION}/{NAME}",
            f"https://downloads.example.com/scale-app/1.1.0/{NAME}",
        ):
            with self.subTest(url=url):
                self.edit("download.json", lambda b: b.update(url=url))
                self.assertTrue(any("url" in p for p in release.check(self.dist, VERSION, BASE)))

    def test_the_check_refuses_a_stale_current_copy(self):
        (self.root / "download.json").write_text("{}\n")
        self.assertIn(
            "scale-app/download.json differs from scale-app/1.2.0/download.json",
            release.check(self.dist, VERSION, BASE),
        )

    def test_the_check_refuses_a_signature_other_than_the_sig_file(self):
        self.edit("latest.json", lambda b: b["platforms"]["windows-x86_64"].update(signature="other"))
        self.assertIn("latest.json signature differs from " + NAME + ".sig", release.check(self.dist, VERSION, BASE))

    def test_the_check_refuses_a_wrong_schema_or_extra_field(self):
        self.edit("download.json", lambda b: b.update(schema=2, notes=""))
        problems = release.check(self.dist, VERSION, BASE)
        self.assertTrue(any("schema is 2" in p for p in problems))
        self.assertTrue(any("has the fields" in p for p in problems))

    def test_write_refuses_bad_inputs(self):
        with self.assertRaises(release.ReleaseError):
            release.write(self.tmp / "x", VERSION, "http://downloads.example.com/scale-app", self.installer, "")
        with self.assertRaises(release.ReleaseError):
            release.write(self.tmp / "x", "1.2", BASE, self.installer, "")
        (self.installer.with_name(NAME + ".sig")).write_text("\n")
        with self.assertRaises(release.ReleaseError):
            release.write(self.tmp / "x", VERSION, BASE, self.installer, "")


if __name__ == "__main__":
    unittest.main()
