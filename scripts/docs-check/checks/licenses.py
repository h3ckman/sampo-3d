#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""The licenses check (D-73, forge docs/guides/licenses.md): a repo's third-party.json against what the repo holds.

  licenses.py [check] [ROOT] [--staged]
  licenses.py notices --write [ROOT]
  licenses.py crates (--verify | --write) [ROOT] [--lock PATH] [--in PRODUCT] [--metadata FILE]

check (the default) fails (exit 1) when:
  1. the list is wrong: it doesn't parse, its version isn't one the kit knows, a field is missing or unknown,
     two rows share an id, or a license expression doesn't parse or names an id outside the kit's table
     (license_table.py); the schema, forge spec/third-party.schema.json, holds the same rules;
  2. something has no row: a folder directly under any third_party/, a [[package]] with a source in any
     Cargo.lock, a pin in any Package.resolved (or an `includes` entry for it), a binaryTarget with a url in
     any Package.swift;
  3. a row points at nothing: its path, licenseFile or lock isn't there, or its crate or Swift package isn't in
     its lock at that version;
  4. a row's licenseFile holds a license its expression doesn't name, or no license the table knows;
  5. a block between <!-- third-party:begin <product> --> and <!-- third-party:end --> in a NOTICE.md (or a
     product's notice) isn't what the list renders for that product, or a product's notice has no block;
  6. an include's version differs from the version in its pin file.
It reads the files git tracks (with --staged, as staged). Without third-party.json, until kit 2.0.0, the same
findings are warnings with a count (exit 3), never a skip. Exit 0 prints one line saying what was checked.

notices --write renders every block from the list. crates --write regenerates the crate rows from
`cargo metadata --locked` (keeping hand-written rows and each shipped crate's products); crates --verify fails
when a crate row's license differs from the one cargo reports, or a locked crate has no row. Both need cargo
(or a recorded --metadata) and fail without it. Python 3 standard library only.
"""
from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import license_table as table  # noqa: E402

LIST = "third-party.json"
KNOWN_VERSIONS = (1,)
KINDS = ("crate", "swift-package", "binary", "code", "font", "model", "data", "tool")
USES = ("shipped", "downloaded", "build", "test", "ci")
STRICT_FROM = "kit 2.0.0"
UNKNOWN_TEXT = "unknown license text: add it to the kit's table, in a kit PR checked against D-23"


# Expressions: SPDX license expressions (AND, OR, WITH, parentheses), with every id in the kit's table.

class ExpressionError(ValueError):
    pass


def _tokens(expression: str) -> list[str]:
    return re.findall(r"\(|\)|[^\s()]+", expression)


def _parse(expression: str) -> object:
    """The expression's tree: ("id", x), ("with", x, exception), ("and" | "or", [parts])."""
    tokens = _tokens(expression)
    if not tokens:
        raise ExpressionError("an empty license expression")
    position = 0

    def peek() -> str | None:
        return tokens[position] if position < len(tokens) else None

    def take() -> str:
        nonlocal position
        if position >= len(tokens):
            raise ExpressionError(f"{expression!r} ends too early")
        position += 1
        return tokens[position - 1]

    def atom() -> object:
        token = take()
        if token == "(":
            inner = either()
            if take() != ")":
                raise ExpressionError(f"{expression!r} has a ( without its )")
            return inner
        if token in ("AND", "OR", "WITH", ")"):
            raise ExpressionError(f"{expression!r} has {token} where a license id belongs")
        if token not in table.LICENSES:
            known = " (an exception, which goes after WITH)" if token in table.EXCEPTIONS else ""
            raise ExpressionError(f"{token} isn't in the kit's table{known} (tools/docs/checks/license_table.py; "
                                  "a new id is a kit PR checked against D-23)")
        if peek() == "WITH":
            take()
            exception = take()
            if exception not in table.EXCEPTIONS:
                raise ExpressionError(f"{exception} after WITH isn't an exception in the kit's table")
            return ("with", token, exception)
        return ("id", token)

    def joined(word: str, part) -> object:
        parts = [part()]
        while peek() == word:
            take()
            parts.append(part())
        return parts[0] if len(parts) == 1 else (word.lower(), parts)

    def both() -> object:
        return joined("AND", atom)

    def either() -> object:
        return joined("OR", both)

    tree = either()
    if position != len(tokens):
        raise ExpressionError(f"{expression!r} has {tokens[position]!r} where AND, OR or the end belongs")
    return tree


def _ids(tree: object) -> set[str]:
    if tree[0] == "id":
        return {tree[1]}
    if tree[0] == "with":
        return {tree[1], tree[2]}
    return set().union(*(_ids(part) for part in tree[1]))


def parse_expression(expression: str) -> set[str]:
    """The license and exception ids an SPDX expression names; raises ExpressionError."""
    return _ids(_parse(expression))


def _canonical(tree: object) -> str:
    if tree[0] == "id":
        return tree[1]
    if tree[0] == "with":
        return f"{tree[1]} WITH {tree[2]}"
    return "(" + f" {tree[0].upper()} ".join(sorted(_canonical(part) for part in tree[1])) + ")"


def _cargo_style(expression: str) -> str:
    """Cargo's old `MIT/Apache-2.0` form, as an SPDX expression."""
    return " OR ".join(part.strip() for part in expression.split("/")) if "/" in expression else expression


def same_expression(a: str, b: str) -> bool:
    """Do two expressions say the same, in any order (cargo's `/` read as OR)?"""
    return _canonical(_parse(_cargo_style(a))) == _canonical(_parse(_cargo_style(b)))


# The matcher: which license texts a file holds, by the kit's table.

def _normal(text: str) -> str:
    return " " + " ".join(re.findall(r"[a-z0-9]+", text.lower())) + " "


def recognize(text: str) -> set[str]:
    """The text ids (license_table.TEXTS) whose phrases a license file holds, plus those its
    SPDX-License-Identifier lines name. An id-line the table can't read is returned as itself, so it never
    matches a row."""
    normal = _normal(text)
    found = set()
    for text_id, rule in table.TEXTS.items():
        if any(f" {_normal(p).strip()} " in normal for p in rule.none):
            continue
        if any(all(f" {_normal(p).strip()} " in normal for p in signature) for signature in rule.signatures):
            found.add(text_id)
    for line in re.findall(r"SPDX-License-Identifier:\s*(.+)", text):
        expression = line.strip().rstrip("*/").strip()
        try:
            ids = parse_expression(expression)
        except ExpressionError:
            found.add(f"SPDX-License-Identifier: {expression}")
            continue
        found |= {(table.LICENSES.get(i) or table.EXCEPTIONS[i]).text for i in ids}
    return found


def texts_named(expression: str) -> set[str]:
    """The text ids an expression's licenses and exceptions have."""
    return {(table.LICENSES.get(i) or table.EXCEPTIONS[i]).text for i in parse_expression(expression)}


# Rule 1: the list itself. The shapes mirror spec/third-party.schema.json (tools/spec/check.py compares the two
# on every fixture); the rest is what a schema can't see.

PATH_RE = re.compile(r"^(?!.*\.\.)[^/\s]\S*$")
URL_RE = re.compile(r"^https://\S+$")
REPO_RE = re.compile(r"^[A-Za-z0-9-]+/[A-Za-z0-9._-]+$")
PRODUCT_RE = re.compile(r"^[A-Za-z][A-Za-z0-9-]*$")
CRATE_ID_RE = re.compile(r"^crate:[A-Za-z0-9_-]+@\S+$")
KEBAB_RE = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")

TOP_FIELDS = {"version", "repo", "products", "components", "includes"}
PRODUCT_FIELDS = {"description", "notice"}
ROW_FIELDS = {"id", "name", "version", "license", "kind", "use", "in", "path", "licenseFile", "lock", "source", "notes"}
ROW_REQUIRED = ("id", "name", "version", "license", "kind", "use", "source")
INCLUDE_FIELDS = {"name", "version", "pin", "list", "notice"}


def _text(value: object) -> bool:
    return isinstance(value, str) and value != ""


def _fields(where: str, item: dict, allowed: set[str], required: tuple[str, ...]) -> list[str]:
    errors = [f"{where}: unknown field {name!r}" for name in item if name not in allowed]
    errors += [f"{where}: no {name!r}" for name in required if name not in item]
    return errors


def _row_errors(where: str, row: dict, products: set[str]) -> list[str]:
    errors = _fields(where, row, ROW_FIELDS, ROW_REQUIRED)
    for name in ("name", "version", "license", "notes"):
        if name in row and not _text(row[name]):
            errors.append(f"{where}: {name!r} must be a non-empty string")
    for name in ("path", "licenseFile", "lock"):
        if name in row and not (isinstance(row[name], str) and PATH_RE.match(row[name])):
            errors.append(f"{where}: {name!r} must be a path in the repo, relative to its root, without '..'")
    if "source" in row and not (isinstance(row["source"], str) and URL_RE.match(row["source"])):
        errors.append(f"{where}: 'source' must be an https:// URL")
    kind, use = row.get("kind"), row.get("use")
    if "kind" in row and kind not in KINDS:
        errors.append(f"{where}: kind {kind!r} isn't one of {', '.join(KINDS)}")
    if "use" in row and use not in USES:
        errors.append(f"{where}: use {use!r} isn't one of {', '.join(USES)}")
    if use in ("shipped", "downloaded") and "in" not in row:
        errors.append(f"{where}: no 'in': a {use} row names the products that carry it")
    if "in" in row:
        carried = row["in"]
        if not (isinstance(carried, list) and carried and all(isinstance(p, str) for p in carried)
                and len(set(carried)) == len(carried)):
            errors.append(f"{where}: 'in' must be a non-empty list of product ids, each once")
        else:
            errors += [f"{where}: 'in' names {p!r}, which isn't in products" for p in carried if p not in products]
    if kind in ("code", "font", "data") and "path" not in row:
        errors.append(f"{where}: no 'path': a {kind} row says where it sits")
    if kind in ("crate", "swift-package") and "lock" not in row:
        errors.append(f"{where}: no 'lock': a {kind} row names the lockfile that pins it")
    row_id = row.get("id")
    if "id" in row:
        if not isinstance(row_id, str):
            errors.append(f"{where}: 'id' must be a string")
        elif kind == "crate":
            if not CRATE_ID_RE.match(row_id):
                errors.append(f"{where}: a crate's id is crate:<name>@<version>")
            elif _text(row.get("name")) and _text(row.get("version")) and row_id != f"crate:{row['name']}@{row['version']}":
                errors.append(f"{where}: a crate's id must be crate:{row['name']}@{row['version']}, from its name and version")
        elif kind in KINDS and not KEBAB_RE.match(row_id):
            errors.append(f"{where}: id {row_id!r} must be kebab-case")
    if _text(row.get("license")):
        try:
            parse_expression(row["license"])
        except ExpressionError as error:
            errors.append(f"{where}: license: {error}")
    return errors


def validate_list(data: object) -> list[str]:
    """Rule 1's findings for a parsed third-party.json, one message each; [] when it's right."""
    if not isinstance(data, dict):
        return ["the list must be a JSON object"]
    errors = _fields("the list", data, TOP_FIELDS, ("version", "repo", "products", "components"))
    version = data.get("version")
    # JSON Schema reads 1.0 as 1 (core 2020-12, 4.2.1 and 4.2.2), so the check does too; a bool isn't a number.
    if "version" in data and not (type(version) in (int, float) and version in KNOWN_VERSIONS):
        errors.append(f"version {version!r} isn't one the kit knows ({', '.join(map(str, KNOWN_VERSIONS))})")
    if "repo" in data and not (isinstance(data["repo"], str) and REPO_RE.match(data["repo"])):
        errors.append("'repo' must be owner/name")
    products = data.get("products", {})
    if not isinstance(products, dict):
        errors.append("'products' must be an object of product ids")
        products = {}
    for product, entry in products.items():
        where = f"product {product}"
        if not PRODUCT_RE.match(product):
            errors.append(f"{where}: a product id starts with a letter and holds letters, digits and hyphens")
        if not isinstance(entry, dict):
            errors.append(f"{where}: must be an object")
            continue
        errors += _fields(where, entry, PRODUCT_FIELDS, ("description",))
        if "description" in entry and not _text(entry["description"]):
            errors.append(f"{where}: 'description' must be a non-empty string")
        if "notice" in entry and not (isinstance(entry["notice"], str) and PATH_RE.match(entry["notice"])):
            errors.append(f"{where}: 'notice' must be a path in the repo")
    components = data.get("components", [])
    if not isinstance(components, list):
        errors.append("'components' must be a list of rows")
        components = []
    seen: set[str] = set()
    for index, row in enumerate(components):
        if not isinstance(row, dict):
            errors.append(f"row {index}: must be an object")
            continue
        label = row.get("id") if isinstance(row.get("id"), str) else f"row {index}"
        errors += _row_errors(label, row, set(products))
        if isinstance(row.get("id"), str):
            if row["id"] in seen:
                errors.append(f"{label}: the id is listed twice")
            seen.add(row["id"])
    includes = data.get("includes", [])
    if not isinstance(includes, list):
        errors.append("'includes' must be a list")
        includes = []
    for index, include in enumerate(includes):
        if not isinstance(include, dict):
            errors.append(f"include {index}: must be an object")
            continue
        where = f"include {include.get('name', index)}"
        errors += _fields(where, include, INCLUDE_FIELDS, ("name", "version", "pin"))
        for name in ("name", "version"):
            if name in include and not _text(include[name]):
                errors.append(f"{where}: {name!r} must be a non-empty string")
        if "pin" in include and not (isinstance(include["pin"], str) and PATH_RE.match(include["pin"])):
            errors.append(f"{where}: 'pin' must be a path in the repo")
        for name in ("list", "notice"):
            if name in include and not (isinstance(include[name], str) and URL_RE.match(include[name])):
                errors.append(f"{where}: {name!r} must be an https:// URL")
        if ("list" in include) == ("notice" in include):
            errors.append(f"{where}: needs exactly one of list and notice")
    return errors


# Reading the repo: the files git tracks, from the working tree or, with --staged, as staged.

class Repo:
    def __init__(self, root: Path, staged: bool = False) -> None:
        self.root = root
        self.staged = staged
        out = subprocess.run(["git", "-C", str(root), "-c", "core.quotePath=false", "ls-files", "-z"],
                             capture_output=True, text=True)
        if out.returncode != 0:
            raise SystemExit(f"licenses: git ls-files failed in {root}: {out.stderr.strip()}")
        tracked = [f for f in out.stdout.split("\0") if f]
        self.files = set(tracked) if staged else {f for f in tracked if (root / f).is_file()}

    def has(self, path: str) -> bool:
        """A tracked file, or a folder holding one."""
        return path in self.files or any(f.startswith(path.rstrip("/") + "/") for f in self.files)

    def read(self, path: str) -> str:
        if self.staged:
            out = subprocess.run(["git", "-C", str(self.root), "show", f":{path}"], capture_output=True)
            if out.returncode != 0:
                raise SystemExit(f"licenses: can't read {path} as staged: {out.stderr.decode().strip()}")
            data = out.stdout
        else:
            data = (self.root / path).read_bytes()
        return data.decode("utf-8-sig", errors="replace")

    def named(self, name: str) -> list[str]:
        return sorted(f for f in self.files if f == name or f.endswith("/" + name))


def lock_crates(text: str) -> list[tuple[str, str, bool]]:
    """(name, version, has a source) for each [[package]] in a Cargo.lock."""
    crates = []
    for block in re.split(r"^\[\[package\]\]\s*$", text, flags=re.M)[1:]:
        fields = dict(re.findall(r'^(name|version|source) = "([^"]*)"', block, flags=re.M))
        if "name" in fields and "version" in fields:
            crates.append((fields["name"], fields["version"], "source" in fields))
    return crates


def resolved_pins(text: str, where: str) -> dict[str, dict]:
    """A Package.resolved's pins by identity (lowercase): its location, version and revision."""
    data = json.loads(text)
    pins = data.get("pins") if "pins" in data else data.get("object", {}).get("pins")
    if not isinstance(pins, list):
        raise ValueError(f"{where}: no pins")
    found = {}
    for pin in pins:
        identity = pin.get("identity") or pin.get("package")
        state = pin.get("state", {})
        found[identity.lower()] = {"location": pin.get("location") or pin.get("repositoryURL"),
                                   "version": state.get("version"), "revision": state.get("revision")}
    return found


BINARY_TARGET_RE = re.compile(r"\.binaryTarget\s*\((.*?)\)", re.S)
URL_ARG_RE = re.compile(r'url:\s*"([^"]+)"')
BEGIN_RE = re.compile(r"^<!-- third-party:begin (\S+) -->$", re.M)
END = "<!-- third-party:end -->"


@dataclass
class Result:
    has_list: bool
    errors: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    missing: Counter = field(default_factory=Counter)
    rows: int = 0


MISSING_WORDS = (("crate", "crate", "crates"), ("swift", "Swift package", "Swift packages"),
                 ("binary", "binary target", "binary targets"), ("folder", "folder", "folders"))


def summary(result: Result) -> str:
    """The count line for a repo without a list."""
    parts = []
    for key, one, many in MISSING_WORDS:
        n = result.missing.get(key, 0)
        if n:
            parts.append(f"{n} {one if n == 1 else many}")
    other = len(result.warnings) - sum(result.missing.values())
    if other:
        parts.append(f"{other} other {'finding' if other == 1 else 'findings'}")
    return f"would fail: {', '.join(parts)}; required from {STRICT_FROM}"


def _cell(text: str) -> str:
    return text.replace("|", "\\|").replace("\n", " ")


def render_block(data: dict, product: str) -> str:
    """The block a notice holds for a product: its shipped and downloaded rows, in the list's order."""
    lines = [f"<!-- third-party:begin {product} -->",
             f"Generated from `{LIST}` by `licenses.py notices --write`: change the list, not this table.",
             "",
             "| Component | Version | License | Use |",
             "|---|---|---|---|"]
    for row in data.get("components", []):
        if product in row.get("in", []):
            lines.append(f"| [{_cell(row['name'])}]({row['source']}) | {_cell(row['version'])} | "
                         f"{_cell(row['license'])} | {row['use']} |")
    lines.append(END)
    return "\n".join(lines) + "\n"


def _blocks(text: str) -> tuple[list[tuple[str, int, int]], list[str]]:
    """Each block's product and span (begin marker to the end marker's line, inclusive), and problems."""
    blocks, problems = [], []
    for match in BEGIN_RE.finditer(text):
        end = text.find(END, match.end())
        if end < 0:
            problems.append(f"the block for {match.group(1)} has no {END}")
            continue
        stop = end + len(END)
        if text[stop:stop + 1] == "\n":
            stop += 1
        blocks.append((match.group(1), match.start(), stop))
    return blocks, problems


def _notice_files(repo: Repo, data: dict) -> list[str]:
    files = set(repo.named("NOTICE.md"))
    files |= {p["notice"] for p in data.get("products", {}).values() if "notice" in p and repo.has(p["notice"])}
    return sorted(files)


def check(root: Path, staged: bool = False) -> Result:
    """Rules 1 to 6 on a repo. Without a list, rule 2's findings (and any notice block's) are warnings."""
    repo = Repo(root, staged)
    has_list = LIST in repo.files
    result = Result(has_list=has_list)
    data: dict = {"version": 1, "products": {}, "components": [], "includes": []}
    if has_list:
        try:
            data = json.loads(repo.read(LIST))
        except json.JSONDecodeError as error:
            result.errors.append(f"{LIST}: error: doesn't parse: {error}")
            return result
        listed = validate_list(data)
        if listed:
            result.errors += [f"{LIST}: error: {message}" for message in listed]
            return result
        result.rows = len(data["components"])

    def finding(where: str, message: str, missing: str | None = None) -> None:
        if missing:
            result.missing[missing] += 1
        if has_list:
            result.errors.append(f"{where}: error: {message}")
        else:
            result.warnings.append(f"{where}: {message}")

    rows = data["components"]
    by_id = {row["id"]: row for row in rows}
    includes = data.get("includes", [])

    # Rule 2: something has no row.
    folders = set()
    for path in repo.files:
        parts = path.split("/")
        for i, part in enumerate(parts[:-2]):
            if part == "third_party":
                folders.add("/".join(parts[:i + 2]))
    for folder in sorted(folders):
        if not any(r.get("path") == folder or r.get("path", "").startswith(folder + "/") for r in rows):
            finding(folder, "has no row in third-party.json (a row whose path is this folder or inside it)", "folder")
    locks: dict[str, list[tuple[str, str, bool]]] = {lock: lock_crates(repo.read(lock)) for lock in repo.named("Cargo.lock")}
    for lock, crates in locks.items():
        for name, version, sourced in crates:
            if sourced and f"crate:{name}@{version}" not in by_id:
                finding(lock, f"crate:{name}@{version} has no row (licenses.py crates --write)", "crate")
    pins: dict[str, dict[str, dict]] = {}
    for resolved in repo.named("Package.resolved"):
        try:
            pins[resolved] = resolved_pins(repo.read(resolved), resolved)
        except (ValueError, AttributeError) as error:
            finding(resolved, f"can't read its pins: {error}")
            continue
        included = {i["name"].lower() for i in includes}
        packages = {r["name"].lower() for r in rows if r["kind"] == "swift-package"}
        for identity in sorted(pins[resolved]):
            if identity not in included and identity not in packages:
                finding(resolved, f"the pin {identity} has no row (kind swift-package) or includes entry", "swift")
    sources = {r["source"] for r in rows}
    for manifest in repo.named("Package.swift"):
        for target in BINARY_TARGET_RE.findall(repo.read(manifest)):
            for url in URL_ARG_RE.findall(target):
                if url not in sources:
                    finding(manifest, f"the binary target at {url} has no row whose source is that URL", "binary")

    # Rule 3: a row points at nothing.
    for row in rows:
        for name in ("path", "licenseFile", "lock"):
            if name in row and not repo.has(row[name]):
                finding(LIST, f"{row['id']}: its {name} {row[name]} isn't there")
            elif name in ("licenseFile", "lock") and name in row and row[name] not in repo.files:
                finding(LIST, f"{row['id']}: its {name} {row[name]} is a folder; name the file")
        lock = row.get("lock")
        if lock and repo.has(lock) and row["kind"] == "crate":
            crates = locks.get(lock, lock_crates(repo.read(lock)) if lock in repo.files else [])
            if (row["name"], row["version"]) not in {(n, v) for n, v, _ in crates}:
                finding(LIST, f"{row['id']}: isn't in {lock} at that version")
        if lock and lock in pins and row["kind"] == "swift-package":
            pin = pins[lock].get(row["name"].lower())
            if pin is None or row["version"] not in (pin["version"], pin["revision"]):
                finding(LIST, f"{row['id']}: isn't in {lock} at {row['version']}")

    # Rule 4: a license text disagrees with its row.
    for row in rows:
        if "licenseFile" in row and repo.has(row["licenseFile"]) and row["licenseFile"] in repo.files:
            found = recognize(repo.read(row["licenseFile"]))
            if not found:
                finding(row["licenseFile"], f"{row['id']}: {UNKNOWN_TEXT}")
                continue
            extra = sorted(found - texts_named(row["license"]))
            if extra:
                finding(row["licenseFile"], f"{row['id']}: holds {', '.join(extra)}, which its license "
                                            f"{row['license']} doesn't name")

    # Rule 5: a generated block differs.
    products = data["products"]
    for notice in _notice_files(repo, data):
        text = repo.read(notice)
        blocks, problems = _blocks(text)
        for problem in problems:
            finding(notice, problem)
        for product, start, stop in blocks:
            if product not in products:
                finding(notice, f"a block for {product}, which isn't in third-party.json's products")
            elif text[start:stop] != render_block(data, product):
                finding(notice, f"the block for {product} isn't what the list renders (licenses.py notices --write)")
    for product, entry in products.items():
        notice = entry.get("notice")
        if notice and repo.has(notice) and notice in repo.files:
            if not any(p == product for p, _, _ in _blocks(repo.read(notice))[0]):
                finding(notice, f"no <!-- third-party:begin {product} --> block for {product}")
        elif notice:
            finding(LIST, f"product {product}: its notice {notice} isn't there")

    # Rule 6: an include is off its pin.
    for include in includes:
        pin_file = include["pin"]
        if pin_file not in pins:
            finding(LIST, f"include {include['name']}: its pin {pin_file} isn't a Package.resolved here")
            continue
        pin = pins[pin_file].get(include["name"].lower())
        if pin is None:
            finding(pin_file, f"include {include['name']}: not pinned here")
        elif pin["version"] != include["version"]:
            finding(pin_file, f"include {include['name']}: the list says {include['version']}, the pin {pin['version']}")
    return result


def notices_write(root: Path) -> int:
    repo = Repo(root)
    data = json.loads(repo.read(LIST))
    errors = validate_list(data)
    if errors:
        print("\n".join(f"{LIST}: error: {e}" for e in errors))
        return 1
    bad = 0
    for notice in _notice_files(repo, data):
        text = repo.read(notice)
        blocks, problems = _blocks(text)
        for problem in problems:
            print(f"{notice}: error: {problem}")
            bad = 1
        for product, start, stop in reversed(blocks):
            if product not in data["products"]:
                print(f"{notice}: error: a block for {product}, which isn't in third-party.json's products")
                bad = 1
                continue
            text = text[:start] + render_block(data, product) + text[stop:]
        (root / notice).write_text(text, encoding="utf-8")
    for product, entry in data["products"].items():
        notice = entry.get("notice")
        if notice and not (notice in repo.files and any(p == product for p, _, _ in _blocks(repo.read(notice))[0])):
            print(f"{notice}: error: add <!-- third-party:begin {product} --> and {END} where {product}'s table goes")
            bad = 1
    return bad


# The crate script: crate rows from `cargo metadata --locked`.

USE_ORDER = ("shipped", "build", "test")
EDGE = {None: 0, "normal": 0, "build": 1, "dev": 2}


def cargo_metadata(manifest_dir: Path) -> dict:
    if shutil.which("cargo") is None:
        raise SystemExit("licenses: error: cargo isn't installed, and the crate script needs it (it never skips)")
    out = subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1",
                          "--manifest-path", str(manifest_dir / "Cargo.toml")], capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"licenses: error: cargo metadata failed in {manifest_dir}: {out.stderr.strip()}")
    return json.loads(out.stdout)


def metadata_crates(metadata: dict) -> dict[str, dict]:
    """Third-party crates by row id: name, version, license, source URL and use (shipped through normal
    dependencies from a workspace member, build through a build dependency, test through a dev dependency)."""
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    best: dict[str, int] = {member: 0 for member in metadata["workspace_members"]}
    queue = list(best)
    while queue:
        current = queue.pop()
        for dep in nodes[current]["deps"]:
            for kind in dep["dep_kinds"]:
                level = max(best[current], EDGE[kind["kind"]])
                if level < best.get(dep["pkg"], 3):
                    best[dep["pkg"]] = level
                    queue.append(dep["pkg"])
    crates = {}
    for package_id, level in best.items():
        package = packages[package_id]
        source = package.get("source")
        if not source:
            continue
        if source.startswith("registry+"):
            url = f"https://crates.io/crates/{package['name']}/{package['version']}"
        elif source.startswith("git+"):
            url = source[len("git+"):].replace("?", "#", 1) if "#" not in source else source[len("git+"):]
        else:
            raise SystemExit(f"licenses: error: {package['name']} {package['version']}: a source the script doesn't "
                             f"know: {source}")
        crates[f"crate:{package['name']}@{package['version']}"] = {
            "name": package["name"], "version": package["version"], "license": package.get("license"),
            "source": url, "use": USE_ORDER[level]}
    return crates


def crates_command(root: Path, mode: str, lock: str | None, product: str | None, metadata_file: str | None) -> int:
    repo = Repo(root)
    locks = [lock] if lock else repo.named("Cargo.lock")
    if lock and lock not in repo.files:
        print(f"{lock}: error: not a tracked Cargo.lock")
        return 1
    if not locks:
        print("licenses: error: no tracked Cargo.lock here")
        return 1
    if metadata_file and len(locks) != 1:
        print("licenses: error: --metadata is one workspace's output; name its lock with --lock")
        return 1
    data = json.loads(repo.read(LIST))
    listed = validate_list(data)
    if listed:
        print("\n".join(f"{LIST}: error: {e}" for e in listed))
        return 1
    found: dict[str, tuple[str, dict]] = {}
    for each in locks:
        if metadata_file:
            metadata = json.loads(Path(metadata_file).read_text())
        else:
            metadata = cargo_metadata(root / Path(each).parent)
        for crate_id, crate in metadata_crates(metadata).items():
            if crate_id not in found or USE_ORDER.index(crate["use"]) < USE_ORDER.index(found[crate_id][1]["use"]):
                found[crate_id] = (each, crate)
    rows = {row["id"]: row for row in data["components"]}
    errors = []
    if mode == "verify":
        for crate_id, (each, crate) in sorted(found.items()):
            row = rows.get(crate_id)
            if row is None:
                errors.append(f"{each}: error: {crate_id} has no row (licenses.py crates --write)")
            elif not crate["license"]:
                errors.append(f"{each}: error: {crate_id}: cargo reports no license expression (the crate names "
                              "only a license file); compare its file with the row by hand")
            else:
                try:
                    cargo_expression = _parse(_cargo_style(crate["license"]))
                except ExpressionError as error:
                    errors.append(f"{each}: error: {crate_id}: cargo reports {crate['license']!r}: {error}")
                    continue
                if _canonical(_parse(_cargo_style(row["license"]))) != _canonical(cargo_expression):
                    errors.append(f"{LIST}: error: {crate_id}: the row says {row['license']}, cargo says {crate['license']}")
        print("\n".join(errors) if errors else f"{len(found)} crates match cargo's licenses")
        return 1 if errors else 0
    scoped = set(locks)
    kept = [row for row in data["components"] if not (row["kind"] == "crate" and row.get("lock") in scoped)]
    kept_ids = {row["id"] for row in kept}
    written = []
    for crate_id, (each, crate) in sorted(found.items(), key=lambda item: (item[1][1]["name"], item[0])):
        if crate_id in kept_ids:
            continue
        if not crate["license"]:
            errors.append(f"{each}: error: {crate_id}: cargo reports no license expression; write its row by hand")
            continue
        row = {"id": crate_id, "name": crate["name"], "version": crate["version"],
               "license": _cargo_style(crate["license"]), "kind": "crate", "use": crate["use"]}
        if crate["use"] == "shipped":
            carried = rows.get(crate_id, {}).get("in") or next(
                (r["in"] for r in data["components"] if r.get("name") == crate["name"] and r["kind"] == "crate" and "in" in r), None)
            carried = carried or ([product] if product else None)
            if not carried:
                errors.append(f"{each}: error: {crate_id} is shipped and no row says in which product: pass --in <product>")
                continue
            row["in"] = carried
        row.update(lock=each, source=crate["source"])
        if "notes" in rows.get(crate_id, {}):
            row["notes"] = rows[crate_id]["notes"]
        written.append(row)
    if errors:
        print("\n".join(errors))
        return 1
    data["components"] = kept + written
    (root / LIST).write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{LIST}: {len(written)} crate rows from {', '.join(locks)}")
    return 0


def _root(args: list[str]) -> Path:
    if len(args) > 1:
        raise SystemExit(f"licenses: one repo root at most, not {' '.join(args)}")
    root = Path(args[0] if args else ".").resolve()
    top = subprocess.run(["git", "-C", str(root), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if top.returncode != 0:
        raise SystemExit(f"licenses: {root} isn't inside a git repo")
    return Path(top.stdout.strip())


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    command = args.pop(0) if args and args[0] in ("check", "notices", "crates") else "check"
    options: dict[str, str | bool] = {}
    rest = []
    takes_value = {"--lock", "--in", "--metadata"}
    flags = {"check": {"--staged"}, "notices": {"--write"}, "crates": {"--verify", "--write"}}[command]
    while args:
        arg = args.pop(0)
        if arg in takes_value and command == "crates":
            if not args:
                raise SystemExit(f"licenses: {arg} needs a value")
            options[arg] = args.pop(0)
        elif arg in flags:
            options[arg] = True
        elif arg.startswith("-"):
            print(__doc__, file=sys.stderr)
            return 2
        else:
            rest.append(arg)
    root = _root(rest)
    if command == "notices":
        if not options.get("--write"):
            print("licenses: notices needs --write (the check itself compares the blocks)", file=sys.stderr)
            return 2
        return notices_write(root)
    if command == "crates":
        modes = [m for m in ("--verify", "--write") if options.get(m)]
        if len(modes) != 1:
            print("licenses: crates needs --verify or --write", file=sys.stderr)
            return 2
        return crates_command(root, modes[0][2:], options.get("--lock"), options.get("--in"), options.get("--metadata"))
    result = check(root, staged=bool(options.get("--staged")))
    if result.errors:
        print("\n".join(result.errors))
        return 1
    if result.warnings:
        print("\n".join(result.warnings))
        print(summary(result))
        return 3
    if result.has_list:
        print(f"{LIST}, {result.rows} {'row' if result.rows == 1 else 'rows'}")
    else:
        print(f"no {LIST}, and nothing third-party found")
    return 0


if __name__ == "__main__":
    sys.exit(main())
