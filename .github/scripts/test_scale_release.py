import json
import shutil
import tempfile
import unittest
from pathlib import Path

import scale_release as release

BASE = "https://github.com/LvDias/scvc-balanca-releases/releases"
VERSION = "1.2.0"
TAG = "scale-app-v1.2.0"
NAME = "scvc-balanca_1.2.0_x64-setup.exe"
# What NSIS produces from productName "SCVC Balança": a space and a non-ASCII letter.
NSIS_NAME = "SCVC Balança_1.2.0_x64-setup.exe"
PREFIX = f"{BASE}/download/{TAG}"


class ScaleReleaseTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        bundle = self.tmp / "bundle"
        bundle.mkdir()
        self.installer = bundle / NSIS_NAME
        self.installer.write_bytes(b"installer bytes")
        (bundle / (NSIS_NAME + ".sig")).write_text("dW50cnVzdGVkIGNvbW1lbnQ=\n")
        self.dist = self.tmp / "dist"
        self.folder = release.write(self.dist, VERSION, BASE, self.installer, "2026-10-31T12:00:00Z")

    def edit(self, target, change):
        path = self.folder / target
        body = json.loads(path.read_text())
        change(body)
        path.write_text(json.dumps(body, indent=2) + "\n")

    def check(self, base=BASE):
        return release.check(self.dist, VERSION, base)

    def test_writes_the_assets_of_one_github_release(self):
        sha256 = release.sha256_of(self.installer)
        self.assertEqual(self.folder, self.dist / TAG)
        download = json.loads((self.folder / "download.json").read_text())
        self.assertEqual(
            download,
            {"schema": 1, "version": VERSION, "file": NAME, "url": f"{PREFIX}/{NAME}", "sha256": sha256},
        )
        self.assertEqual((self.folder / "SHA256SUMS").read_text(), f"{sha256}  {NAME}\n")
        latest = json.loads((self.folder / "latest.json").read_text())
        self.assertEqual(
            latest["platforms"]["windows-x86_64"],
            {"signature": "dW50cnVzdGVkIGNvbW1lbnQ=", "url": download["url"]},
        )
        self.assertEqual(latest["version"], VERSION)
        self.assertEqual(
            sorted(p.name for p in self.folder.iterdir()),
            sorted([NAME, NAME + ".sig", "SHA256SUMS", "download.json", "latest.json"]),
        )

    def test_the_nsis_name_is_replaced_by_the_fixed_ascii_name(self):
        names = sorted(p.name for p in self.folder.iterdir())
        self.assertEqual(names, sorted([NAME, NAME + ".sig", "SHA256SUMS", "download.json", "latest.json"]))
        self.assertTrue(all(n.isascii() and " " not in n for n in names))
        self.assertEqual((self.folder / NAME).read_bytes(), self.installer.read_bytes())
        self.assertEqual((self.folder / (NAME + ".sig")).read_text(), self.installer.with_name(NSIS_NAME + ".sig").read_text())
        for target in ("download.json", "latest.json"):
            self.assertNotIn("Balan", (self.folder / target).read_text())
            self.assertNotIn("%20", (self.folder / target).read_text())

    def test_the_check_refuses_a_name_github_would_rewrite(self):
        for bad in ("SCVC Balança_1.2.0_x64-setup.exe", "scvc balanca_1.2.0_x64-setup.exe", "scvc-balança-setup.exe", "a/b-setup.exe"):
            with self.subTest(name=bad):
                self.edit("download.json", lambda b: b.update(file=bad))
                self.assertTrue(any("does not match" in p for p in self.check()))

    def test_a_consistent_release_passes_the_check(self):
        self.assertEqual(self.check(), [])
        self.assertEqual(release.main(["check", "--dist", str(self.dist), "--version", VERSION, "--base-url", BASE]), 0)

    def test_the_check_refuses_a_hash_that_differs_from_the_file(self):
        self.edit("download.json", lambda b: b.update(sha256="0" * 64))
        self.assertTrue(any("sha256 differs from the file" in p for p in self.check()))

    def test_the_check_refuses_a_sums_line_that_differs_from_the_file(self):
        (self.folder / NAME).write_bytes(b"another installer")
        problems = self.check()
        self.assertTrue(any("SHA256SUMS line" in p for p in problems))
        self.assertTrue(any("download.json sha256 differs" in p for p in problems))

    def test_the_check_refuses_a_version_other_than_the_tag(self):
        self.assertTrue(release.check(self.dist, "1.2.1", BASE))
        self.edit("download.json", lambda b: b.update(version="1.1.9"))
        self.assertTrue(any("differs from the tag" in p for p in self.check()))

    def test_the_check_refuses_a_url_outside_the_release(self):
        for url in (
            f"https://evil.example.com/LvDias/scvc-balanca-releases/releases/download/{TAG}/{NAME}",
            f"http://github.com/LvDias/scvc-balanca-releases/releases/download/{TAG}/{NAME}",
            f"https://github.com/Other/repo/releases/download/{TAG}/{NAME}",
            f"{BASE}/latest/download/{NAME}",
            f"{BASE}/download/{TAG}/../scale-app-v1.1.0/{NAME}",
            f"{BASE}/download/scale-app-v1.1.0/{NAME}",
            f"{PREFIX}/other-setup.exe",
        ):
            with self.subTest(url=url):
                self.edit("download.json", lambda b: b.update(url=url))
                self.assertTrue(any("url" in p for p in self.check()))

    def test_the_check_refuses_a_latest_json_url_other_than_download_json(self):
        self.edit("latest.json", lambda b: b["platforms"]["windows-x86_64"].update(url=f"{BASE}/latest/download/{NAME}"))
        self.assertTrue(any("latest.json url" in p for p in self.check()))

    def test_the_check_refuses_an_extra_or_missing_asset(self):
        (self.folder / "notes.txt").write_text("x")
        self.assertTrue(any("holds" in p for p in self.check()))
        (self.folder / "notes.txt").unlink()
        (self.folder / (NAME + ".sig")).unlink()
        self.assertTrue(self.check())

    def test_the_check_refuses_a_signature_other_than_the_sig_file(self):
        self.edit("latest.json", lambda b: b["platforms"]["windows-x86_64"].update(signature="other"))
        self.assertIn("latest.json signature differs from " + NAME + ".sig", self.check())

    def test_the_check_refuses_a_wrong_schema_or_extra_field(self):
        self.edit("download.json", lambda b: b.update(schema=2, notes=""))
        problems = self.check()
        self.assertTrue(any("schema is 2" in p for p in problems))
        self.assertTrue(any("has the fields" in p for p in problems))

    def test_the_updater_endpoint_is_latest_download(self):
        self.assertEqual(release.updater_endpoint(BASE), f"{BASE}/latest/download/latest.json")
        self.assertEqual(release.main(["endpoint", "--base-url", BASE]), 0)

    def test_the_base_url_must_be_the_github_releases_url_without_a_slash(self):
        for base in (
            BASE + "/",
            "http://github.com/LvDias/scvc-balanca-releases/releases",
            "https://downloads.example.com/scale-app",
            "https://github.com/LvDias/scvc-balanca-releases",
            "https://github.com/LvDias/scvc-balanca-releases/releases?x=1",
            "https://github.com/LvDias/scvc-balanca-releases/releases/latest",
            "https://github.com.evil.example/LvDias/scvc-balanca-releases/releases",
            "",
        ):
            with self.subTest(base=base):
                with self.assertRaises(release.ReleaseError):
                    release.base_url(base)
                with self.assertRaises(release.ReleaseError):
                    release.updater_endpoint(base)
                self.assertTrue(self.check(base))

    def test_the_version_is_published_only_here_until_the_address_names_another_repository(self):
        here = "Soul-Tech-Agency/scvc-system"
        ours = f"https://github.com/{here}/releases"
        for also_here in ("", "false", "true"):
            self.assertEqual(release.plan(ours, here.lower(), also_here), {"elsewhere": False, "here": True})
        self.assertEqual(release.plan(BASE, here, ""), {"elsewhere": True, "here": False})
        self.assertEqual(release.plan(BASE, here, "true"), {"elsewhere": True, "here": True})
        for base, also_here in ((BASE, "sim"), (BASE + "/", "")):
            with self.assertRaises(release.ReleaseError):
                release.plan(base, here, also_here)

    def test_the_transition_files_are_the_same_installer_with_the_other_address(self):
        ours = "https://github.com/Soul-Tech-Agency/scvc-system/releases"
        folder = release.write(self.tmp / "here", VERSION, ours, self.folder / NAME, "2026-10-31T12:00:00Z")
        self.assertEqual(release.check(self.tmp / "here", VERSION, ours), [])
        for same in (NAME, NAME + ".sig", "SHA256SUMS"):
            self.assertEqual((folder / same).read_bytes(), (self.folder / same).read_bytes())
        there, here = (json.loads((f / "latest.json").read_text())["platforms"]["windows-x86_64"] for f in (self.folder, folder))
        self.assertEqual(here["signature"], there["signature"])
        self.assertEqual((there["url"], here["url"]), (f"{PREFIX}/{NAME}", f"{ours}/download/{TAG}/{NAME}"))

    def test_write_refuses_bad_inputs(self):
        with self.assertRaises(release.ReleaseError):
            release.write(self.tmp / "x", VERSION, "http://github.com/LvDias/scvc-balanca-releases/releases", self.installer, "")
        with self.assertRaises(release.ReleaseError):
            release.write(self.tmp / "x", "1.2", BASE, self.installer, "")
        (self.installer.with_name(NSIS_NAME + ".sig")).write_text("\n")
        with self.assertRaises(release.ReleaseError):
            release.write(self.tmp / "x", VERSION, BASE, self.installer, "")


if __name__ == "__main__":
    unittest.main()
