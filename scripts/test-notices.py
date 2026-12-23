"""Regression checks for offline release notice collection."""
from collections import defaultdict
import json
from pathlib import Path
import tempfile
import unittest

import notices


class NoticeTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.reviewed = json.loads(notices.read(notices.NOTICES / "reviewed.json"))
        repo = "https://github.com/SSheldon/rust-dispatch"
        self.package = dict(name="dispatch", version="0.2.0", license="MIT",
                            repository=repo, manifest_path=str(self.root / "Cargo.toml"))
        sha = self.reviewed[repo]["packages"]["dispatch v0.2.0"][1]
        self.vcs = self.root / ".cargo_vcs_info.json"
        self.vcs.write_text(json.dumps({"git": {"sha1": sha}}))

    def collect(self):
        texts = defaultdict(list)
        notices.collect(self.package, self.reviewed, texts)
        return texts

    def test_fallback_requires_matching_release(self):
        texts = self.collect()
        self.assertIn("Steven Sheldon", str(texts))
        self.assertIn("Permission is hereby granted", str(texts))
        for field, value in [("version", "0.2.1"), ("license", "ISC"), ("repository", "")]:
            with self.subTest(field=field):
                old = self.package[field]
                self.package[field] = value
                with self.assertRaisesRegex(ValueError, "Unreviewed license"):
                    self.collect()
                self.package[field] = old
        self.vcs.write_text('{"git":{"sha1":"different"}}')
        with self.assertRaisesRegex(ValueError, "Unreviewed revision"):
            self.collect()

    def test_notice_alone_is_insufficient(self):
        (self.root / "NOTICE").write_text("Credits")
        self.reviewed.clear()
        with self.assertRaisesRegex(ValueError, "Unreviewed license"):
            self.collect()
        (self.root / "LICENSE").write_text("")
        with self.assertRaisesRegex(ValueError, "Empty notice"):
            self.collect()

    def test_source_notices_and_font_files(self):
        (self.root / "LICENSE").write_text("Top level")
        (self.root / "src").mkdir()
        (self.root / "src/LICENSE").write_text("Nested")
        self.assertEqual(set(self.collect()), {"Top level", "Nested"})
        self.package["name"] = "epaint_default_fonts"
        with self.assertRaises(FileNotFoundError):
            self.collect()


if __name__ == "__main__":
    unittest.main()
