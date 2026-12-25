#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""The license texts Sampo3DLicenses ships, gathered for every shipped row of third-party.json.

  scripts/license-texts.py --write    write Sources/Sampo3DLicenses/Resources/notices.json
  scripts/license-texts.py --verify   gather them again and fail when that file is out of date (CI)

Where a text comes from:
- a crate: its own files at the locked version, from cargo's download. Where the license offers a
  choice, MIT if it's offered, else the shortest text offered; where it joins licenses with AND, each
  one's text. The crate's NOTICE, COPYRIGHT, COPYING and AUTHORS files come too, any license file for code
  it took from elsewhere, and the notices only its source files carry (SOURCE_NOTICES);
- a crate that ships no text: its repository's, at the commit the crate was published from
  (REPOSITORY_TEXTS says which files);
- a font: its row's licenseFile;
- Rust's standard library: the pinned toolchain's own notice, and the files of the crates it's built from.
It never falls back to a license's generic text: a text it can't find is an error, and so is a file that
only names a license or points at one (WHOLE). A row whose `use` isn't what cargo says is an error too.

The file it writes, version 1:
  texts    each distinct text once, by an id made from its SHA-256
  notices  one per row: its id, name, version, license and source, and its parts in reading order,
           each a title, the id of its text, and `from`: "package" (the crate or font itself),
           "toolchain", or the URL the text was read from
Needs cargo and the pinned Rust toolchain, and the network. Nothing fetched is run.
Exit status: 0 when written or current, 1 when out of date or a text can't be found, 2 on a usage error.
"""

import argparse
import functools
import hashlib
import html
import http.client
import json
import re
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts/docs-check/checks"))
import license_table as table  # noqa: E402
import licenses  # noqa: E402

LIST = ROOT / "third-party.json"
RESOURCE = ROOT / "Sources/Sampo3DLicenses/Resources/notices.json"
RUST = ROOT / "rust"
FORMAT_VERSION = 1
STANDARD_LIBRARY = "rust-std"

# The files that hold the license in the repositories of crates that ship none, by the crate's
# `repository`: a path, and a commit where it isn't the one the crate was published from.
#
# objc2's repository had only LICENSE.md, which names the licenses without their text, when these
# versions were published. Its author added the texts in ee9a7ad (2026-03-18) and points to them:
# https://github.com/madsmtm/objc2/issues/826
REPOSITORY_TEXTS: dict[str, list[tuple[str, str | None]]] = {
    "https://github.com/aclysma/profiling": [("LICENSE-MIT", None)],
    "https://github.com/cmpute/dashu": [("LICENSE-MIT", None)],
    "https://github.com/gfx-rs/rspirv": [("LICENSE", None)],
    "https://github.com/madsmtm/objc2": [("LICENSE.md", None),
                                         ("LICENSE-MIT.txt", "ee9a7ada2131f5944b8750428e265c15632f2a19")],
    "https://github.com/mozilla/uniffi-rs": [("LICENSE", None)],
}

# The source files whose notice is in no license file of their crate, by the crate's name: one file for each
# wording. Rust's standard library has its own copy of libm, and gives the same files from there.
SOURCE_NOTICES = {
    "libm": ("src/math/acos.rs", "src/math/atan.rs", "src/math/exp.rs", "src/math/k_tan.rs",  # Sun Microsystems
             "src/math/exp2.rs", "src/math/exp2f.rs",  # David Schultz
             "src/math/cbrt.rs"),  # CORE-MATH
    "manifold-rust": ("src/math.rs",),  # Sun Microsystems
}

# What a whole license text holds, by text id (license_table.TEXTS), written as licenses.recognize reads a file:
# its grant or its title, and words from its end. The kit's own phrases also match a header that only names the
# license, and miss a text whose author reworded a sentence.
MIT_END = "or the use or other dealings in the software"
BSD_END = "even if advised of the possibility of such damage"
ISC_END = "arising out of or in connection with the use or performance of this software"
WHOLE: dict[str, tuple[str, ...]] = {
    "MIT": (table.MIT_GRANT, "the above copyright notice and this permission notice", MIT_END),
    "MIT-0": (table.MIT_GRANT, MIT_END),
    "Apache-2.0": ("apache license version 2 0 january 2004", "terms and conditions for use reproduction and distribution",
                   "accepting any such warranty or additional liability"),
    "LLVM-exception": ("llvm exceptions to the apache 2 0 license", "as an exception if as a result of your compiling",
                       "you may retroactively and prospectively choose to deem waived"),
    "MPL-2.0": ("mozilla public license version 2 0", "1 definitions",
                "distributing source code form that is incompatible with secondary licenses"),
    "BSD-3-Clause": (table.BSD_GRANT, "neither the name of", BSD_END),
    "BSD-2-Clause": (table.BSD_GRANT, BSD_END),
    "BSL-1.0": ("boost software license version 1 0", "permission is hereby granted free of charge",
                "arising from out of or in connection with the software"),
    "Zlib": ("permission is granted to anyone to use this software for any purpose",
             "this notice may not be removed or altered from any source distribution"),
    "ISC": (table.ISC_GRANT, table.ISC_CONDITION, ISC_END),
    "0BSD": (table.ISC_GRANT, ISC_END),
    "Unlicense": ("this is free and unencumbered software released into the public domain", MIT_END),
    "CC0-1.0": ("cc0 1 0 universal", "affirmer offers the work as is"),
    "Unicode-3.0": ("unicode license v3", "permission is hereby granted free of charge",
                    "without prior written authorization of the copyright holder"),
    "OFL-1.1": ("sil open font license version 1 1", "permission is hereby granted free of charge",
                "or from other dealings in the font software"),
}

# What a file named for a license calls it, by text id, besides the id itself: LICENSE-APACHE. In lower case,
# letters and digits only. Any other ending names another project's license, as is-terminal's LICENSE-MIT-atty does.
FILE_NAMES: dict[str, set[str]] = {
    "Apache-2.0": {"apache", "apache2", "apache20withllvmexception"},
    "LLVM-exception": {"apache20withllvmexception"},
    "MPL-2.0": {"mpl", "mpl2"},
    "BSD-3-Clause": {"bsd", "bsd3"},
    "BSD-2-Clause": {"bsd", "bsd2"},
    "BSL-1.0": {"bsl", "boost"},
    "CC0-1.0": {"cc0"},
    "Unicode-3.0": {"unicode"},
    "OFL-1.1": {"ofl"},
}

# Parts of the standard library no Apple platform builds.
NOT_ON_APPLE = {"library/std/src/sys/sync/mutex/fuchsia.rs"}

LICENSE_NAME = re.compile(r"licen[cs]e|copying|authors|third.?party", re.I)
OWN_NOTICE_NAME = re.compile(r"notice|copyright|copying|authors", re.I)


class Missing(Exception):
    """A text that can't be found, with what was expected."""


@dataclass(frozen=True)
class Part:
    title: str
    text: str
    origin: str


def tidy(text: str) -> str:
    """Line ends as \\n, no trailing spaces or blank lines around it, so equal texts are equal strings."""
    lines = [line.rstrip() for line in text.replace("\r\n", "\n").replace("\r", "\n").split("\n")]
    return "\n".join(lines).strip("\n")


def run(*command: str) -> str:
    """A cargo or rustc command, from rust/ so rustup picks the pinned toolchain."""
    result = subprocess.run(command, cwd=RUST, capture_output=True, text=True)
    if result.returncode != 0:
        raise Missing(f"{' '.join(command)} failed: {result.stderr.strip()}")
    return result.stdout


@functools.cache
def fetch(repository: str, commit: str, path: str) -> tuple[str, str]:
    """A file of a GitHub repository at a commit: its text, and the URL a person can open."""
    name = repository.removeprefix("https://github.com/")
    raw = f"https://raw.githubusercontent.com/{name}/{commit}/{path}"
    for attempt in range(3):
        if attempt:
            time.sleep(2 ** attempt)
        try:
            with urllib.request.urlopen(raw, timeout=30) as response:
                return tidy(response.read().decode("utf-8")), f"{repository}/blob/{commit}/{path}"
        except urllib.error.HTTPError as error:
            if error.code < 500 and error.code != 429:
                raise Missing(f"{raw}: HTTP {error.code}") from error
            problem: Exception = error
        except (OSError, http.client.HTTPException) as error:  # no connection, a slow one, or one that dropped
            problem = error
    raise Missing(f"{raw}: {problem!r}, three times")


# Which texts an expression asks for. A need is the set of text ids (license_table.TEXTS) one file must hold.

def choices(tree) -> list[list[frozenset[str]]]:
    """Every way to satisfy an expression, each a list of needs."""
    if tree[0] == "id":
        return [[frozenset({table.LICENSES[tree[1]].text})]]
    if tree[0] == "with":
        return [[frozenset({table.LICENSES[tree[1]].text, table.EXCEPTIONS[tree[2]].text})]]
    if tree[0] == "or":
        return [way for part in tree[1] for way in choices(part)]
    ways: list[list[frozenset[str]]] = [[]]
    for part in tree[1]:
        ways = [way + [need for need in more if need not in way] for way in ways for more in choices(part)]
    return ways


def whole(text: str) -> set[str]:
    """The text ids (license_table.TEXTS) of the licenses a file holds whole."""
    normal = licenses._normal(text)
    return {i for i, phrases in WHOLE.items()
            if all(phrase in normal for phrase in phrases) and not any(p in normal for p in table.TEXTS[i].none)}


def covers(parts: list[Part], ways: list[list[frozenset[str]]]) -> bool:
    """Do these files hold every license one of the ways needs?"""
    held = set().union(*(whole(part.text) for part in parts))
    return any(all(need <= held for need in way) for way in ways)


def names(path: Path, text_id: str) -> bool:
    """Is the file named for the license, as LICENSE-MIT and license-apache-2.0 are?"""
    match = re.fullmatch(r"licen[cs]e[-_.](.+?)(\.txt|\.md)?", path.name, re.I)
    if not match:
        return False
    name, own = (re.sub(r"[^a-z0-9]", "", each.lower()) for each in (match[1], text_id))
    return name == own or name in FILE_NAMES.get(text_id, ())


def names_no_license(path: Path) -> bool:
    """Is the file a crate's own license file without saying which license, as LICENSE is? r-efi keeps its in AUTHORS."""
    return bool(re.fullmatch(r"((un)?licen[cs]e|copying|authors)(\.txt|\.md)?", path.name, re.I))


def file_for(files: dict[Path, str], need: frozenset[str]) -> Path | None:
    """The crate's own file that holds a license whole: one named for it, else the one that holds the least besides it."""
    named = {f: any(names(f, i) for i in need) for f in files}
    found = [f for f, text in files.items() if (named[f] or names_no_license(f)) and need <= whole(text)]
    return min(found, default=None, key=lambda f: (not named[f], len(whole(files[f])), len(files[f]), f.name))


def only_a_choice(path: Path, text: str, offered: set[str]) -> bool:
    """Is this file nothing but a license the crate offers, which isn't the one we use it under?"""
    held = whole(text)
    return bool(held) and held <= offered and (names_no_license(path) or any(names(path, i) for i in held))


def source_notice(source: str, where: str) -> str:
    """The comments of a Rust file that hold a copyright notice, without their comment marks."""
    comments = re.findall(r"(?:^[ \t]*//.*\n)+|/\*(?s:.*?)\*/", source, re.M)
    notices = [tidy(re.sub(r"^[ \t]*(//+|/\*+|\*+/|\*(?!/))? ?|[ \t]*\*+/[ \t]*$", "", comment, flags=re.M))
               for comment in comments if "copyright" in comment.lower()]
    if not notices:
        raise Missing(f"{where} holds no copyright notice; update SOURCE_NOTICES")
    return "\n\n".join(notices)


def crate_parts(folder: Path, expression: str) -> list[Part]:
    """A crate's license texts and its own notices."""
    files = {f: tidy(f.read_text(encoding="utf-8")) for f in sorted(folder.iterdir())
             if f.is_file() and (LICENSE_NAME.search(f.name) or OWN_NOTICE_NAME.match(f.name))}
    ways = choices(licenses._parse(licenses._cargo_style(expression)))
    # MIT where it's offered: a way that uses it, or a license beside it that every way needs.
    ways = [way for way in ways if frozenset({"MIT"}) in way] or ways
    found = [[file_for(files, need) for need in way] for way in ways]
    complete = [way for way in found if None not in way]
    if complete:
        chosen = list(dict.fromkeys(min(complete, key=lambda way: sum(len(files[f]) for f in way))))
        parts = [Part(f.name, files[f], "package") for f in chosen]
    else:
        chosen = []
        parts = repository_parts(folder, ways)
    # Its own notices, and every license file but those of the licenses it offers and we don't use.
    offered = licenses.texts_named(licenses._cargo_style(expression))
    return parts + [Part(f.name, text, "package") for f, text in files.items() if f not in chosen
                    and (OWN_NOTICE_NAME.match(f.name) or not only_a_choice(f, text, offered))]


def repository_parts(folder: Path, ways: list[list[frozenset[str]]]) -> list[Part]:
    """The license texts of a crate that ships none, from its repository."""
    repository = tomllib.loads((folder / "Cargo.toml").read_text())["package"].get("repository", "")
    repository = repository.rstrip("/").removesuffix(".git")
    if repository not in REPOSITORY_TEXTS:
        raise Missing(f"it ships no text for its license; add its repository ({repository or 'none given'}) and the "
                      "file that holds the license to REPOSITORY_TEXTS")
    published = folder / ".cargo_vcs_info.json"
    if not published.exists():
        raise Missing("it ships no license text and doesn't say which commit it was published from")
    commit = json.loads(published.read_text())["git"]["sha1"]
    parts = []
    for path, later in REPOSITORY_TEXTS[repository]:
        text, url = fetch(repository, later or commit, path)
        parts.append(Part(f"{path}, from {url}", text, url))
    if not covers(parts, ways):
        raise Missing(f"the files REPOSITORY_TEXTS names in {repository} don't hold its license whole")
    return parts


# Rust's standard library.

def in_tree_notice(page: str) -> tuple[str, set[str]]:
    """The toolchain's list of who holds the copyright in the standard library's own files, as text, and the
    license expressions in it."""
    start = page.index('id="in-tree-files"')
    end = page.index('id="out-of-tree-dependencies"', start)
    entries: list[tuple[str, list[str]]] = []
    folders: list[str] = []
    for tag, field, value in re.findall(
            r"(<div|</div>)|<b>(File/Directory|License|Copyright):</b>(.*?)</p>", page[start:end], re.S):
        value = html.unescape(re.sub(r"<[^>]+>", "", value)).strip()
        if tag == "<div":
            folders.append("")
        elif tag:
            folders.pop()
        elif field == "File/Directory":
            folders[-1] = value
            parent = "/".join(f for f in folders[:-1] if f not in ("", "."))
            path = "/".join(p for p in (parent, value) if p)
            entries.append(({"": "Other files", ".": "Every file not listed below"}.get(path, path), []))
        else:
            entries[-1][1].append(f"{field}: {value}")
    paths = {path for path, _ in entries}
    if not NOT_ON_APPLE <= paths:
        raise Missing(f"the toolchain's notice doesn't list {sorted(NOT_ON_APPLE - paths)}; update NOT_ON_APPLE")
    kept = [(path, lines) for path, lines in entries if path not in NOT_ON_APPLE]
    expressions = {line.removeprefix("License: ") for _, lines in kept for line in lines if line.startswith("License: ")}
    if not expressions:
        raise Missing("the toolchain's notice lists no licenses in its in-tree section; its layout changed")
    return "\n\n".join("\n".join([path, *(f"  {line}" for line in lines)]) for path, lines in kept), expressions


def standard_library_crates(lock: str) -> dict[str, str]:
    """The crates the prebuilt standard library is made of, by name, with their versions: the libraries the
    toolchain ships, looked up in the lock file they were built with."""
    packages: dict[str, list[dict]] = {}
    for package in tomllib.loads(lock)["package"]:
        packages.setdefault(package["name"].replace("-", "_"), []).append(package)
    crates = {}
    built = sorted(Path(run("rustc", "--print", "target-libdir").strip()).glob("*.rlib"))
    if not built:
        raise Missing("the toolchain has no prebuilt standard library")
    for library in built:
        name = library.stem.removeprefix("lib").rsplit("-", 1)[0]
        found = packages.get(name, [])
        if len(found) != 1:
            raise Missing(f"{library.name} is {len(found)} packages in Rust's library/Cargo.lock, not one")
        if "source" in found[0]:
            crates[found[0]["name"]] = found[0]["version"]
    return crates


def standard_library_parts(row: dict) -> list[Part]:
    toolchain = tomllib.loads((RUST / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    if row["version"] != toolchain:
        raise Missing(f"its row says {row['version']}, and rust/rust-toolchain.toml pins {toolchain}")
    facts = dict(line.split(": ", 1) for line in run("rustc", "-vV").splitlines() if ": " in line)
    if facts["release"] != toolchain:
        raise Missing(f"rustc is {facts['release']}, and rust/rust-toolchain.toml pins {toolchain}")
    commit, rust = facts["commit-hash"], "https://github.com/rust-lang/rust"
    docs = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust"
    notice, expressions = in_tree_notice((docs / "COPYRIGHT-library.html").read_text(encoding="utf-8"))
    parts = [Part(f"Copyright in the Rust {toolchain} standard library", notice, "toolchain")]
    for path in ("LICENSE-MIT", "library/compiler-builtins/LICENSE.txt", "library/compiler-builtins/libm/LICENSE.txt"):
        text, url = fetch(rust, commit, path)
        parts.append(Part(path, text, url))
    for path in SOURCE_NOTICES["libm"]:
        path = f"library/compiler-builtins/libm/{path}"
        source, url = fetch(rust, commit, path)
        parts.append(Part(path, source_notice(source, url), url))
    parts.append(Part("Unicode-3.0", tidy((docs / "licenses/Unicode-3.0.txt").read_text(encoding="utf-8")), "toolchain"))
    for expression in sorted(expressions):
        if not covers(parts[1:], choices(licenses._parse(expression))):
            raise Missing(f"no text here covers {expression}, which the toolchain's notice names")
    lock, _ = fetch(rust, commit, "library/Cargo.lock")
    crates = standard_library_crates(lock)
    with tempfile.TemporaryDirectory() as folder:
        # A package that depends on exactly these crates, so cargo downloads and checks them.
        manifest = Path(folder) / "Cargo.toml"
        (Path(folder) / "lib.rs").touch()
        manifest.write_text('[package]\nname = "standard-library-crates"\nversion = "0.0.0"\nedition = "2024"\n'
                            '[lib]\npath = "lib.rs"\n[workspace]\n[dependencies]\n'
                            + "".join(f'{name} = {{ version = "={version}", default-features = false }}\n'
                                      for name, version in sorted(crates.items())))
        packages = json.loads(run("cargo", "metadata", "--format-version", "1", "--manifest-path", str(manifest)))
    for package in sorted(packages["packages"], key=lambda p: p["name"]):
        if crates.get(package["name"]) == package["version"] and package["source"]:
            name = f"{package['name']} {package['version']}"
            for part in crate_parts(Path(package["manifest_path"]).parent, package["license"]):
                parts.append(Part(f"{name}: {part.title}", part.text, part.origin))
            del crates[package["name"]]
    if crates:
        raise Missing(f"cargo didn't give {crates}, which the standard library is built from")
    return parts


def wrong_uses(rows: list[dict], metadata: dict) -> list[str]:
    """The crate rows whose `use` isn't what cargo says, so a crate that starts shipping can't go without its text."""
    crates = licenses.metadata_crates(metadata)
    said = {row["id"]: row["use"] for row in rows if row["kind"] == "crate"}
    return [f"{i}: its row says {said.get(i, 'nothing')}, and cargo says {crates[i]['use'] if i in crates else 'nothing'}; "
            "save cargo metadata --locked --all-features --format-version 1, and run licenses.py crates --write with --metadata"
            for i in sorted(said.keys() | crates.keys()) if i not in crates or said.get(i) != crates[i]["use"]]


def gather() -> str:
    """The resource, as it should be."""
    # With every feature on, as the rows were written: without, cargo leaves out six crates that have a row
    # (h3ckman/forge#411).
    metadata = json.loads(run("cargo", "metadata", "--locked", "--all-features", "--format-version", "1"))
    folders = {f"crate:{p['name']}@{p['version']}": Path(p["manifest_path"]).parent
               for p in metadata["packages"] if p["source"]}
    texts: dict[str, str] = {}
    rows = json.loads(LIST.read_text(encoding="utf-8"))["components"]
    notices, problems = [], wrong_uses(rows, metadata)
    for row in rows:
        if row["use"] != "shipped":
            continue
        try:
            if row["id"] == STANDARD_LIBRARY:
                parts = standard_library_parts(row)
            elif row["kind"] == "crate":
                if row["id"] not in folders:
                    continue  # wrong_uses named it
                parts = crate_parts(folders[row["id"]], row["license"])
                for path in SOURCE_NOTICES.get(row["name"], ()):
                    source = folders[row["id"]] / path
                    if not source.exists():
                        raise Missing(f"it has no {path}; update SOURCE_NOTICES")
                    parts.append(Part(path, source_notice(tidy(source.read_text(encoding="utf-8")), path), "package"))
            elif "licenseFile" in row:
                path = ROOT / row["licenseFile"]
                parts = [Part(path.name, tidy(path.read_text(encoding="utf-8")), "package")]
                if not covers(parts, choices(licenses._parse(row["license"]))):
                    raise Missing(f"{path.name} doesn't hold {row['license']} whole")
            else:
                raise Missing(f"a shipped {row['kind']} with no licenseFile")
            empty = [part.title for part in parts if not part.text]
            if empty:
                raise Missing(f"{', '.join(empty)} is empty")
        except Missing as problem:
            problems.append(f"{row['id']}: {problem}")
            continue
        entries = []
        for part in parts:
            key = hashlib.sha256(part.text.encode()).hexdigest()[:16]
            if texts.setdefault(key, part.text) != part.text:
                raise SystemExit(f"license-texts: two texts share the id {key}; use more of the SHA-256")
            entries.append({"title": part.title, "text": key, "from": part.origin})
        notices.append({**{field: row[field] for field in ("id", "name", "version", "license", "source")},
                        "parts": entries})
    if problems:
        raise SystemExit("\n".join(f"license-texts: error: {problem}" for problem in problems))
    resource = {"version": FORMAT_VERSION, "texts": dict(sorted(texts.items())), "notices": notices}
    return json.dumps(resource, indent=1, ensure_ascii=False) + "\n"


def differences(old: str, new: str) -> list[str]:
    """What changed between two resources, by row."""
    try:
        before, after = ({n["id"]: [(p["title"], p["from"], data["texts"][p["text"]]) for p in n["parts"]]
                          + [{k: v for k, v in n.items() if k != "parts"}] for n in data["notices"]}
                         for data in (json.loads(old), json.loads(new)))
    except (ValueError, KeyError, TypeError) as error:
        return [f"the file can't be read: {error!r}"]
    return ([f"{i}: no notice in the file" for i in after if i not in before]
            + [f"{i}: a notice with no shipped row" for i in before if i not in after]
            + [f"{i}: its notice changed" for i in after if i in before and before[i] != after[i]]
            or ["only the layout differs"])


def main() -> int:
    parser = argparse.ArgumentParser(description="The license texts Sampo3DLicenses ships.")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true", help="write the resource")
    mode.add_argument("--verify", action="store_true", help="fail when the resource is out of date")
    write = parser.parse_args().write
    new = gather()
    name = RESOURCE.relative_to(ROOT)
    if write:
        RESOURCE.parent.mkdir(parents=True, exist_ok=True)
        RESOURCE.write_text(new, encoding="utf-8")
    else:
        old = RESOURCE.read_text(encoding="utf-8") if RESOURCE.exists() else ""
        if old != new:
            print("\n".join(f"{name}: error: {line}" for line in differences(old, new)))
            print("Out of date: run scripts/license-texts.py --write and commit the result.")
            return 1
    data = json.loads(new)
    print(f"{name}: {len(data['notices'])} notices, {len(data['texts'])} distinct texts, {len(new.encode()):,} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
