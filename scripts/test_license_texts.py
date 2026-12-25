#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Tests of license-texts.py's rules, with no network and no cargo: python3 scripts/test_license_texts.py"""

import http.client
import importlib.util
import io
import json
import sys
import tempfile
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).resolve().with_name("license-texts.py")
spec = importlib.util.spec_from_file_location("license_texts", SCRIPT)
license_texts = importlib.util.module_from_spec(spec)
sys.modules["license_texts"] = license_texts
spec.loader.exec_module(license_texts)

MIT = """Copyright (c) 2026 {holder}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE."""
APACHE = (SCRIPT.parent.parent / "third_party/fonts/roboto-slab/LICENSE.txt").read_text(encoding="utf-8")
APACHE_HEADER = 'Licensed under the Apache License, Version 2.0 (the "License");'
MPL_HEADER = "This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0."
# The start of the University of Illinois/NCSA license, which the kit's table doesn't know.
NCSA = """University of Illinois/NCSA Open Source License
Copyright (c) 2026 Another Team. All rights reserved."""


class CrateFiles(unittest.TestCase):
    """Which of a crate's files its notice holds."""

    def titles(self, expression: str, files: dict[str, str]) -> list[str]:
        with tempfile.TemporaryDirectory() as folder:
            for name, text in {"Cargo.toml": '[package]\nname = "x"\n', **files}.items():
                (Path(folder) / name).write_text(text, encoding="utf-8")
            return [part.title for part in license_texts.crate_parts(Path(folder), expression)]

    def test_a_file_that_only_points_at_a_license_is_not_its_text(self):
        for expression, name, text in [
            ("MIT", "LICENSE-MIT", "../LICENSE-MIT"),
            ("MIT", "LICENSE", "SPDX-License-Identifier: MIT"),
            ("Apache-2.0", "LICENSE", APACHE_HEADER),
            ("Apache-2.0", "LICENSE", "Apache License, Version 2.0, January 2004"),
            ("MPL-2.0", "LICENSE", MPL_HEADER),
        ]:
            with self.subTest(text=text), self.assertRaisesRegex(license_texts.Missing, "ships no text"):
                self.titles(expression, {name: text})

    def test_a_whole_text_counts_though_its_wording_is_the_authors(self):
        reworded = MIT.replace("permission notice shall", "permission notice (including the next paragraph) shall")
        self.assertEqual(self.titles("MIT", {"LICENSE-MIT": reworded}), ["LICENSE-MIT"])

    def test_the_license_not_chosen_is_left_out(self):
        files = {"LICENSE-MIT": MIT.format(holder="A"), "LICENSE-APACHE": APACHE}
        self.assertEqual(self.titles("MIT OR Apache-2.0", files), ["LICENSE-MIT"])

    def test_a_license_file_for_other_code_is_shipped(self):
        for name, text in [("LICENSE-THIRD-PARTY", NCSA), ("LICENSE-THIRD-PARTY", MIT.format(holder="Another Team")),
                           ("THIRD-PARTY-LICENSES.txt", NCSA)]:
            with self.subTest(name=name, text=text[:30]):
                self.assertEqual(self.titles("MIT", {"LICENSE": MIT.format(holder="A"), name: text}), ["LICENSE", name])


    def test_another_projects_license_file_ships_beside_the_crates_own(self):
        # is-terminal 0.4.17 has LICENSE-MIT and LICENSE-MIT-atty. Whichever is longer, its own comes first.
        short, long = MIT.format(holder="A"), MIT.format(holder="A Much Longer List of Copyright Holders")
        for own in ["LICENSE-MIT", "LICENSE"]:
            for own_text, other_text in [(short, long), (long, short)]:
                with self.subTest(own=own, own_is_longer=own_text == long):
                    self.assertEqual(self.titles("MIT OR Apache-2.0", {own: own_text, "LICENSE-MIT-atty": other_text}),
                                     [own, "LICENSE-MIT-atty"])

    def test_another_projects_license_file_is_not_the_crates_own(self):
        with self.assertRaisesRegex(license_texts.Missing, "ships no text"):
            self.titles("MIT", {"LICENSE-MIT-atty": MIT.format(holder="A")})

    def test_a_license_goes_by_its_own_names(self):
        for name in ["LICENSE-APACHE", "LICENSE.APACHE", "LICENSE-APACHE.md", "license-apache-2.0", "LICENSE-Apache-2.0.txt"]:
            with self.subTest(name=name):
                files = {"LICENSE-MIT": MIT.format(holder="A"), name: APACHE}
                self.assertEqual(self.titles("MIT OR Apache-2.0", files), ["LICENSE-MIT"])


class FontFiles(unittest.TestCase):
    """A row that names its license file."""

    def gather(self, text: str) -> str:
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "OFL.txt").write_text(text, encoding="utf-8")
            row = {"id": "font-x", "name": "X", "version": "1", "license": "Apache-2.0", "kind": "font",
                   "use": "shipped", "licenseFile": "OFL.txt", "source": "https://example.com/x"}
            rows = Path(folder) / "third-party.json"
            rows.write_text(json.dumps({"components": [row]}), encoding="utf-8")
            metadata = {"packages": [], "workspace_members": [], "resolve": {"nodes": []}}
            with (mock.patch.object(license_texts, "LIST", rows), mock.patch.object(license_texts, "ROOT", Path(folder)),
                  mock.patch.object(license_texts, "run", return_value=json.dumps(metadata))):
                return license_texts.gather()

    def test_its_file_must_hold_the_whole_license(self):
        self.assertIn("font-x", self.gather(APACHE))
        with self.assertRaisesRegex(SystemExit, "font-x: OFL.txt.*Apache-2.0"):
            self.gather(APACHE_HEADER)


class SourceNotices(unittest.TestCase):
    """The notice in a source file's comments."""

    def test_only_the_comments_that_hold_a_notice_are_taken(self):
        for source in ["// origin: a.c */\n//-\n// Copyright (c) 2005 A\n//    All rights reserved.\n\nuse b;\n// A table.\n",
                       "/* origin: a.c */\n/*\n * Copyright (c) 2005 A\n *    All rights reserved.\n */\nuse b; /* 2^x */\n"]:
            with self.subTest(source=source):
                notice = license_texts.source_notice(source, "a.rs")
                self.assertIn("Copyright (c) 2005 A\n   All rights reserved.", notice)
                self.assertNotRegex(notice, r"use b|table|2\^x|/|\*$")

    def test_a_file_without_a_notice_is_an_error(self):
        with self.assertRaisesRegex(license_texts.Missing, "a.rs holds no copyright notice"):
            license_texts.source_notice("// A table.\n", "a.rs")


class Fetching(unittest.TestCase):
    """How a file is read from GitHub."""

    def setUp(self):
        self.paths = 0
        self.enterContext(mock.patch("time.sleep"))

    def fetch(self, *answers) -> tuple[str, int]:
        """A file's text when GitHub answers so, and how many requests it took."""
        self.paths += 1
        with mock.patch("urllib.request.urlopen", side_effect=answers) as urlopen:
            text, _ = license_texts.fetch("https://github.com/o/r", "c0ffee", f"LICENSE-{self.paths}")
            return text, urlopen.call_count

    @staticmethod
    def status(code: int) -> urllib.error.HTTPError:
        return urllib.error.HTTPError("https://raw.githubusercontent.com/o/r", code, "", http.client.HTTPMessage(), None)

    def failures(self):
        return [self.status(429), self.status(503), http.client.RemoteDisconnected("closed"),
                http.client.IncompleteRead(b"MI"), ConnectionResetError("reset"), TimeoutError("slow")]

    def test_a_passing_failure_is_tried_again(self):
        for failure in self.failures():
            with self.subTest(failure=repr(failure)):
                self.assertEqual(self.fetch(failure, io.BytesIO(b"MIT\n")), ("MIT", 2))

    def test_a_lasting_failure_names_the_file(self):
        for failure in self.failures():
            with self.subTest(failure=repr(failure)), self.assertRaisesRegex(license_texts.Missing, "c0ffee/LICENSE-"):
                self.fetch(*[failure] * 10)

    def test_a_missing_file_is_an_error_at_once(self):
        with self.assertRaisesRegex(license_texts.Missing, "HTTP 404"):
            self.fetch(self.status(404))

    def test_a_file_is_fetched_once(self):
        with mock.patch("urllib.request.urlopen", side_effect=lambda *_, **__: io.BytesIO(b"MIT")) as urlopen:
            for _ in range(3):
                license_texts.fetch("https://github.com/o/r", "c0ffee", "LICENSE")
            self.assertEqual(urlopen.call_count, 1)


class Uses(unittest.TestCase):
    """The rows' `use` against cargo's own answer."""

    def gather(self, kind: str | None, use: str) -> str:
        """The resource for one crate, `png`, that a workspace depends on this way and a row says is used that way."""
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "LICENSE").write_text(MIT.format(holder="A"), encoding="utf-8")
            package = {"name": "png", "version": "1.0.0", "license": "MIT", "id": "png",
                       "source": "registry+https://github.com/rust-lang/crates.io-index",
                       "manifest_path": f"{folder}/Cargo.toml"}
            metadata = {"packages": [{**package, "name": "ours", "id": "ours", "source": None}, package],
                        "workspace_members": ["ours"],
                        "resolve": {"nodes": [{"id": "ours", "deps": [{"pkg": "png", "dep_kinds": [{"kind": kind}]}]},
                                              {"id": "png", "deps": []}]}}
            row = {"id": "crate:png@1.0.0", "name": "png", "version": "1.0.0", "license": "MIT", "kind": "crate",
                   "use": use, "source": "https://crates.io/crates/png/1.0.0"}
            rows = Path(folder) / "third-party.json"
            rows.write_text(json.dumps({"components": [row]}), encoding="utf-8")
            with (mock.patch.object(license_texts, "LIST", rows),
                  mock.patch.object(license_texts, "run", return_value=json.dumps(metadata))):
                return license_texts.gather()

    def test_a_row_that_says_what_cargo_says_passes(self):
        self.assertIn("crate:png@1.0.0", self.gather(kind=None, use="shipped"))
        self.assertNotIn("crate:png@1.0.0", self.gather(kind="dev", use="test"))

    def test_a_crate_that_starts_shipping_is_named_with_both_uses(self):
        with self.assertRaisesRegex(SystemExit, "crate:png@1.0.0.*test.*shipped"):
            self.gather(kind=None, use="test")

    def test_a_crate_that_stops_shipping_is_named_too(self):
        with self.assertRaisesRegex(SystemExit, "crate:png@1.0.0.*shipped.*build"):
            self.gather(kind="build", use="shipped")


if __name__ == "__main__":
    unittest.main()
