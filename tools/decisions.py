#!/usr/bin/env python3
"""Ask Babylon what was decided, by whom, in which words, and what carries it.

The text files under ai/decisions/ are the source. This builds a SQLite copy of them in .cache/ whenever they or the
code changed, and answers from it. Never commit the copy. It needs Python 3.11 or later, git, and nothing else.

  about <words>      what holds today on a topic: Percy's rulings first, then the designs
  said <words>       Percy's own words on a topic, with the date and the question they answered
  show <id> [H6]     one record, or one clause of it, with what later records changed     (--full prints all of it)
  history <id>       what it replaced and what replaced it, and why
  uses <id>          the code, tests, wiring rows and commits that carry it
  open [words]       questions nobody answered, and readings of Claude's that Percy has not confirmed
  pending [words]    records on open branches that dev does not have yet                  (--fetch asks GitHub first)
  new ruling|design "<title>"   write a record, print its id and what it may replace. No number, nobody to ask
  check              what CI runs                                                  (--base origin/dev guards old ones)
  sql "<select>"     any other question
"""

from __future__ import annotations

import argparse
import csv
import datetime
import hashlib
import json
import os
import re
import sqlite3
import subprocess
import sys
import textwrap
import time
import tomllib
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

SCHEMA = "14"
NEW = r"[RD]\d{6}-[a-z0-9]+(?:-[a-z0-9]+)*"
CLAUSE = r"[A-Z]{1,2}\d{1,2}(?:\.\d{1,2})?[a-z]?"
CITE = re.compile(
    rf"(?<![A-Za-z0-9])(?:ADR(?P<sep>[-_ ]?)(?P<n>\d{{3}})(?!\d)(?:_[a-z0-9_]+)?|(?P<new>{NEW}))"
    rf"(?:[ ,(]{{1,2}}(?P<clause>{CLAUSE})\b)?"
)
# The Constitution's amendments are cited by letter; each was accepted by one record.
AMENDMENTS = {
    "U": 91,
    "V": 93,
    "W": 93,
    "X": 93,
    "AA": 108,
    "AD": 151,
    "AE": 172,
    "AF": 186,
    "AG": 189,
    "AH": 221,
    "AJ": 248,
    "AK": 257,
    "AM": 300,
    "AN": 329,
    "AO": 345,
}
AMENDMENT = re.compile(r"\bAmendment (A[A-Z]|[UVWX])\b")
QUOTE = re.compile(r'["\u201c]([^"\u201c\u201d]{2,1500}?)["\u201d]')
STOP = set(
    "a an the of to in on for and or is are be it its this that with by as at from than then which who whom what when where how why they their our we was were into one do does did has have can may".split()
)
PERCY = r"(?:Director|Owner|BD)"
RULED = re.compile(
    r"\b(?:Director|Owner|BD)\b[^.;]{0,90}\b(?:rul(?:ed|ings?)|approv\w+|ratif\w+|chose|picked|selected|authoriz\w+|direct(?:ed|ive)|delegat\w+|accepted|confirmed)\b"
    r"|\b(?:rul(?:ed|ing)|approv\w+|ratif\w+|directed|authorized|delegated) by the (?:Director|Owner|BD)|\b(?:owner|BD|Director)[- ](?:rul(?:ed|ing)|ratified|approved|directed|invoked|signed|ordered)",
    re.I,
)
FOUND = "found by reading, December 2026; no file said so"
WIDTH = 116
OWN_TEST = "tests/unit/tools/test_decisions.py"  # it makes up records of its own


def flat(text: object) -> str:
    return " ".join(str(text).split())


def cut(text: str, width: int) -> str:
    text = flat(text)
    return text if len(text) <= width else text[: width - 1].rsplit(" ", 1)[0].rstrip(" ,;:") + "…"


def plain(words: str) -> str:
    return flat(words).lower().strip(' ."')


def quotes(words: str) -> list[str]:
    return [plain(words), *(plain(q) for q in QUOTE.findall(words))]


def cites(text: str) -> list[tuple[str, str]]:
    """Every record a text names, as (id, clause). ADR-001 to ADR-006 with a dash were another, deleted series."""
    out = []
    for m in CITE.finditer(text):
        if m["new"]:
            out.append((m["new"], m["clause"] or ""))
        elif not (m["sep"] == "-" and int(m["n"]) <= 6):
            out.append((f"ADR{m['n']}", m["clause"] or ""))
    return out


def run(*command: object, ok: tuple[int, ...] = (0,)) -> str:
    """What a command prints. A command that fails stops the tool: a silent empty answer reads like "nothing was decided"."""
    done = subprocess.run(
        [str(c) for c in command], capture_output=True, text=True, errors="replace", check=False
    )
    if done.returncode not in ok:
        raise SystemExit(
            f"decisions: {' '.join(map(str, command[:6]))} … failed: {done.stderr.strip()[:300]}"
        )
    return done.stdout


# ── reading the files ───────────────────────────────────────────────────────────────────────────────────────────────
def front_matter(text: str) -> tuple[dict[str, Any], str, str]:
    """A new record: TOML between +++ lines, then Markdown whose first heading is the title."""
    if not text.startswith("+++\n") or "\n+++\n" not in text:
        raise ValueError("no +++ front matter")
    head, body = text[4:].split("\n+++\n", 1)
    title = re.match(r"\s*# (.+)\n", body)
    return (
        tomllib.loads(head + "\n"),
        title[1].strip() if title else "",
        (body[title.end() :] if title else body).strip("\n"),
    )


def yaml_value(raw: str) -> str | list[str]:
    """One YAML value as text, in the shapes the 382 old records use. `selftest.py` compares it with PyYAML."""
    lines = raw.split("\n")
    first, rest = lines[0].strip(), lines[1:]
    real = [row for row in rest if row.strip() and not row.lstrip().startswith("#")]
    if re.fullmatch(r"[|>][+-]?\d?[+-]?(?:\s+#.*)?", first):
        block = textwrap.dedent("\n".join(rest)).strip("\n")
        return block if first[0] == "|" else re.sub(r"(?<!\n)\n(?![\n ])", " ", block)
    if re.match(r"-(?: |$)", first) or (
        not first and real and re.match(r"-(?: |$)", real[0].lstrip())
    ):
        return yaml_list(first, rest, real)
    body = "\n".join([first, *rest]).strip()
    if quoted := re.match(r"'((?:[^']|'')*)'", body):
        return flat(quoted[1].replace("''", "'"))
    if quoted := re.match(r'"((?:[^"\\]|\\.)*)"', body, re.S):
        text = re.sub(r"\s*\n\s*", " ", re.sub(r"\\\n\s*", "", quoted[1]))
        plain = {"n": "\n", "t": "\t"}
        return re.sub(
            r"\\(?:u([0-9a-fA-F]{4})|x([0-9a-fA-F]{2})|(.))",
            lambda m: chr(int(m[1] or m[2], 16)) if m[1] or m[2] else plain.get(m[3], m[3]),
            text,
        )
    if row := re.match(r"\[(.*?)\]\s*(?:#.*)?$", body, re.S):
        return [flat(x).strip("'\"") for x in row[1].split(",") if x.strip()]
    if not first:
        return textwrap.dedent("\n".join(rest)).strip("\n")
    return flat("\n".join(re.sub(r"\s+#.*$", "", row) for row in body.split("\n")))


def yaml_list(first: str, rest: list[str], real: list[str]) -> list[str]:
    items: list[list[str]] = []
    pad = 0 if first else len(real[0]) - len(real[0].lstrip())
    source = (
        [first, *(row for row in rest if row.strip())]
        if first
        else [row for row in rest if row.strip()]
    )
    inside = False
    for line in source:
        if re.match(r"-(?: |$)", line[pad:]) and not line[:pad].strip():
            items.append([line[pad + 1 :].strip()])
            inside = True
        elif inside:
            items[-1].append(line)
    values = [yaml_value("\n".join(i)) for i in items]
    return [v if isinstance(v, str) else "; ".join(v) for v in values]


def old_record(text: str) -> dict[str, str | list[str]]:
    """The fields of an old YAML record, without a YAML library."""
    key = re.compile(r"^([A-Za-z_][\w .()/&'-]*?):(?=\s|$)(.*)$")
    lines = text.split("\n")
    tops = [
        (i, m)
        for i, ln in enumerate(lines)
        if (ln[:1].isalpha() or ln[:1] == "_") and (m := key.match(ln))
    ]
    start, end, pad = 0, len(lines), 0
    wrapped = [(i, m) for i, m in tops if m[1] != "meta"]
    if len(wrapped) == 1 and not wrapped[0][1][2].strip():
        index = wrapped[0][0]
        after = next(
            (row for row in lines[index + 1 :] if row.strip() and not row.lstrip().startswith("#")),
            "",
        )
        if after[:1] == " " and key.match(after.lstrip()):
            start, pad = index + 1, len(after) - len(after.lstrip())
            end = next((i for i, _ in tops if i > index), len(lines))
    fields: dict[str, list[str]] = {}
    current = None
    for line in lines[start:end]:
        if (
            len(line) > pad
            and not line[:pad].strip()
            and line[pad] not in " -#"
            and (m := key.match(line[pad:]))
        ):
            current = m[1]
            fields[current] = [m[2]]
        elif current is not None:
            fields[current].append(line)
    return {k: yaml_value("\n".join(v).rstrip("\n")) for k, v in fields.items()}


def many(value: str | list[str] | None) -> list[str]:
    return [] if not value else value if isinstance(value, list) else [value]


def prose(value: str | list[str] | None) -> str:
    return (
        ""
        if value is None
        else value
        if isinstance(value, str)
        else "\n".join(f"- {v}" for v in value)
    )


LABEL = rf"{CLAUSE}(?:(?: to |, | and |-){CLAUSE})*"
CLAUSES = re.compile(
    rf"(?m)^[ \t]*(?P<label>{LABEL})[.:] +(?P<text>.+(?:\n(?![ \t]*\n)(?![ \t]*{LABEL}[.:] ).+)*)"
)


def clauses(text: str) -> list[tuple[str, str]]:
    return [(m["label"], flat(m["text"])) for m in CLAUSES.finditer(text)]


def heading(clause: str) -> str:
    return re.split(r"(?<=[a-zA-Z)][.:]) ", clause, maxsplit=1)[0]


def covers(label: str, wanted: str) -> bool:
    """The clause "H3 to H5" covers H4."""
    if label.upper() == wanted.upper():
        return True
    want = re.match(r"([A-Z]+)(\d+)", wanted.upper())
    numbers = [
        int(n) for s, n in re.findall(r"([A-Z]+)(\d+)", label.upper()) if want and s == want[1]
    ]
    if len(numbers) == 2 and (" to " in label or "-" in label):
        return numbers[0] <= int(want[2]) <= numbers[1]
    return len(numbers) > 1 and int(want[2]) in numbers


def relation(kind: str, text: str) -> tuple[str, str, str, str] | None:
    hit = cites(text)
    words = flat(re.sub(r"^[^:]{0,60}:\s*", "", text)) if ":" in text[:80] else ""
    return (kind, *hit[0], words) if hit else None


def read_new(path: Path, folder: Path, text: str) -> dict[str, Any]:
    meta, title, body = front_matter(text)
    kind = {"rulings": "ruling", "designs": "design"}[path.parent.name]
    day, how, asked = str(meta.get("date", "")), meta.get("how", ""), meta.get("asked", "")
    relations = []
    for k in ("replaces", "changes", "approves", "answers", "ends"):
        for item in meta.get(k, []):
            if not (r := relation(k, item)):
                raise ValueError(f"{k} names no record: {item!r}")
            relations.append(r)
    decided = str(meta.get("decided_by", "Percy" if kind == "ruling" else ""))
    if kind == "design" and re.fullmatch(NEW, decided):
        relations.append(("carries out", decided, "", ""))
    opens = [("question", f"Q{n}", flat(q)) for n, q in enumerate(meta.get("open", []), 1)]
    opens += [
        ("reading", f"reading {n}", flat(q)) for n, q in enumerate(meta.get("readings", []), 1)
    ]
    return {
        "id": path.stem,
        "kind": kind,
        "date": day[:10],
        "title": title,
        "status": "in force",
        "why": "",
        "written": meta.get("status", ""),
        "decided": decided,
        "how": how,
        "asked": asked,
        "place": meta.get("where", ""),
        "issue": str(meta.get("issue", "")),
        "pinned": meta.get("commit", ""),
        "reviewed": False,
        "path": str(path.relative_to(folder)),
        "body": body,
        "moment": day,
        "sets": meta.get("sets", []),
        "topics": meta.get("topics", []),
        "said": [(day, w.strip("\n"), how, asked) for w in meta.get("said", [])],
        "relations": relations,
        "clauses": clauses(body),
        "open": [(*o, 0) for o in opens],
    }


def near_her(text: str) -> list[str]:
    """The passages of an old record that quote something close behind her name, each from its sentence's start to its end."""
    spans: list[list[int]] = []
    for q in QUOTE.finditer(text):
        name = list(re.finditer(rf"\b{PERCY}\b", text[max(0, q.start() - 260) : q.start()]))
        if name:
            at = max(0, q.start() - 260) + name[-1].start()
            start, end = text.rfind(". ", 0, at) + 1, text.find(". ", q.end())
            end = len(text) if end < 0 else end + 1
            if spans and start < spans[-1][1]:
                spans[-1][1] = max(end, spans[-1][1])
            else:
                spans.append([max(start, at - 200), end])
    return [text[a:b].strip() for a, b in spans]


def read_old(path: Path, folder: Path, text: str, row: dict[str, str]) -> dict[str, Any]:
    ident, f = path.name[:6], old_record(text)
    day = flat(prose(f.get("date")))[:10] or row.get("index_date", "")
    said, relations, opens = [], [], []
    for item in map(flat, many(f.get("authority"))):
        if re.match(rf"(?:The )?{PERCY}\b", item):
            # Kept whole. Which of its quoted words are hers and which are the question is the reader's to see.
            if QUOTE.search(item):
                when = re.search(r"20\d\d-\d\d-\d\d(?: \d\d:\d\dZ)?", item)
                said.append((when[0] if when else day, item, "", ""))
    known = {q for x in said for q in quotes(x[1])}
    for key, value in f.items():
        for text in (
            [t for v in many(value) for t in re.split(r"\n\s*\n", v)] if key != "authority" else []
        ):
            said += [
                (day, x, "", "")
                for x in near_her(flat(text))
                if not known.issuperset(plain(q) for q in QUOTE.findall(x))
            ]
        if key.startswith(("supersede", "partially_supersedes", "amends", "changes_to_")):
            for item in many(value):
                own = (
                    relation("changes", key.replace("_", " "))
                    if key.startswith("changes_to_")
                    else None
                )
                hit = own or relation("changes", item)
                if hit and hit[1] != ident:
                    whole = key == "supersedes" and not re.search(
                        r"\bonly\b|partial|in part|scope|except|\bnot\b", item, re.I
                    )
                    label = re.match(rf"({CLAUSE}):", item)
                    relations.append(
                        (
                            "replaces" if whole else "changes",
                            hit[1],
                            hit[2] or (label[1] if label else ""),
                            flat(item),
                        )
                    )
    lists = {
        "open_questions": "question",
        "director_questions": "question",
        "owner_review": "question",
        "lead_readings_for_the_director_to_check": "reading",
    }
    for key, kind in lists.items():
        for n, item in enumerate(map(flat, many(f.get(key))), 1):
            closed = re.search(
                r"\b(?:answered|ruled|closed|settled|confirmed|decided|withdrawn|done) (?:on|by|in|at)\b"
                r"|^\W*(?:answered|ruled|closed|settled|confirmed)\b",
                item[:260],
                re.I,
            )
            opens.append(
                (kind, f"Q{n}" if kind == "question" else f"reading {n}", item, int(bool(closed)))
            )
    decided = (
        f"her words in it: {len(said)}. The rest is Claude's"
        if said
        else "it says she ruled, but not in which words"
        if RULED.search(flat(text_of(f)))
        else "its file does not say"
    )
    status = row.get("status") or {"proposed": "proposed", "superseded": "replaced"}.get(
        flat(prose(f.get("status"))), "in force"
    )
    body = "\n\n".join(
        f"## {k}\n{prose(v)}"
        for k, v in f.items()
        if k not in ("title", "status", "date", "file", "id")
    )
    return {
        "id": ident,
        "kind": "design",
        "date": day,
        "title": flat(prose(f.get("title"))) or row.get("index_title", ""),
        "status": status,
        "why": row.get("why", ""),
        "written": flat(prose(f.get("status"))),
        "decided": decided,
        "how": "",
        "asked": "",
        "place": "",
        "issue": flat(prose(f.get("issue"))),
        "pinned": "",
        "reviewed": bool(row),
        "path": str(path.relative_to(folder)),
        "body": body,
        "topics": [t for t in row.get("topics", "").split(",") if t],
        "said": said,
        "relations": relations,
        "clauses": clauses(prose(f.get("decision"))),
        "open": opens,
    }


def text_of(fields: dict[str, Any]) -> str:
    return "\n".join(prose(v) for v in fields.values())


def topic_words(folder: Path) -> dict[str, list[str]]:
    """topics.toml: one row a topic, with the words people use for it."""
    return tomllib.loads((folder / "topics.toml").read_text(encoding="utf-8"))


def record_files(folder: Path) -> list[Path]:
    places = ("ADR[0-9]*_*.yaml", "old/ADR[0-9]*_*.yaml", "rulings/*.md", "designs/*.md")
    return sorted(p for g in places for p in folder.glob(g))


def read_all(folder: Path) -> tuple[list[dict[str, Any]], list[str]]:
    legacy, records, problems = {}, [], []
    if (folder / "legacy.tsv").exists():
        with (folder / "legacy.tsv").open(encoding="utf-8", newline="") as f:
            legacy = {r["id"]: r for r in csv.DictReader(f, delimiter="\t")}
    for path in record_files(folder):
        try:
            text = path.read_text(encoding="utf-8")
            old = path.suffix == ".yaml"
            records.append(
                read_old(path, folder, text, legacy.get(path.name[:6], {}))
                if old
                else read_new(path, folder, text)
            )
        except Exception as error:  # noqa: BLE001 - one unreadable file must not hide the others
            problems.append(f"{path.relative_to(folder)}: cannot be read: {error}")
    known = {r["id"]: r for r in records}
    for r in records:
        # What the review of December 2026 found by reading, where no file says which record took over.
        for later in {
            i
            for i, _ in cites(r["why"])
            if r["path"].endswith(".yaml") and i in known and i > r["id"]
        }:
            if r["status"] in ("replaced", "in force (part)") and all(
                t != r["id"] for _, t, _, _ in known[later]["relations"]
            ):
                known[later]["relations"].append(
                    ("replaces" if r["status"] == "replaced" else "changes", r["id"], "", FOUND)
                )
    settle(records)
    return records, problems


def settle(records: list[dict[str, Any]]) -> None:
    """Status is worked out from what later records say. Nobody goes back to an old file to write it down."""
    later = defaultdict(list)
    for r in records:
        for kind, target, clause, words in r["relations"]:
            later[target].append((kind, r, clause, words))
    for r in records:
        # An old record's status was read by hand against the other old ones; only what came after can change it.
        news = [x for x in later[r["id"]] if r["path"].endswith(".md") or not x[1]["reviewed"]]
        if (
            r["path"].startswith("designs/")
            and r["written"] == "proposed"
            and not any(k == "approves" and not c for k, _, c, _ in news)
        ):
            r["status"] = "proposed"
        whole = [x for x in news if x[0] in ("replaces", "ends") and not x[2]]
        part = [x for x in news if x[0] in ("replaces", "changes", "ends") and x not in whole]
        if whole:
            r["status"], r["why"] = (
                "replaced",
                f"{whole[-1][1]['id']}: {whole[-1][3] or whole[-1][1]['title']}",
            )
        elif part and r["status"] == "in force":
            r["status"] = "in force (part)"
            r["why"] = "; ".join(
                f"{x[1]['id']}{' on ' + x[2] if x[2] else ''}: {x[3]}" for x in part
            )
        answered = {(c or w).lower() for k, _, c, w in news if k in ("answers", "approves")}
        r["open"] = [
            (k, label, text, int(closed or any(a.startswith(label.lower()) for a in answered)))
            for k, label, text, closed in r["open"]
        ]


# ── what the code and git say ───────────────────────────────────────────────────────────────────────────────────────
def path_kind(p: str) -> str:
    base = p.rsplit("/", 1)[-1]
    if p == "rust/wiring.toml":
        return "wiring"
    if p in ("CONSTITUTION.md", "AGENTS.md", "CONTRIBUTORS.md", "NORTH_STAR.md") or p.startswith(
        "docs/agents/"
    ):
        return "law"
    if (
        p.startswith(
            ("rust/", "content/", "contracts/", "src/", "tools/", "tests/", ".github/", "docker/")
        )
        or "/" not in p
        and not p.endswith(".md")
    ):
        test = (
            p.startswith("tests/")
            or "/tests/" in p
            or base == "tests.rs"
            or base.endswith("_tests.rs")
            or base.startswith("test_")
        )
        return "test" if test else "code"
    return "docs" if p.startswith(("docs/", "design/")) else "history"


def scan_code(root: Path) -> list[tuple[Any, ...]]:
    """Every tracked line that names a record, and whether it is code, a test, a wiring row, law or prose."""
    pattern = r"ADR[-_ ]?[0-9]{3}|Amendment (A[A-Z]|[UVWX])|[RD][0-9]{6}-[a-z]|#\[cfg\(test\)\]"
    hits, last, kind = [], "", ""
    for line in run(
        "git", "-C", root, "grep", "-nzIE", pattern, "--", ".", ":!ai/decisions", ok=(0, 1)
    ).split("\n"):
        name, _, rest = line.partition("\0")
        number, _, text = rest.partition("\0")
        if not text:
            continue
        if name != last:
            last, kind = name, path_kind(name)
        if kind == "code" and name.endswith(".rs") and text.lstrip().startswith("#[cfg(test)]"):
            kind = "test"  # the rest of a Rust file, from its first test module on
        hits += [(i, c, kind, name, int(number)) for i, c in cites(text)]
        hits += [
            (f"ADR{AMENDMENTS[m[1]]:03d}", "", kind, name, int(number))
            for m in AMENDMENT.finditer(text)
            if m[1] in AMENDMENTS
        ]
    return hits


def scan_history(repo: Path, span: str) -> list[tuple[Any, ...]]:
    """The commits that name a record."""
    named = []
    for entry in run(
        "git",
        "-C",
        repo,
        "log",
        span,
        "--date=short",
        "--no-merges",
        "--format=%h%x1f%ad%x1f%s%x1f%b%x1e",
    ).split("\x1e"):
        part = entry.strip("\n").split("\x1f")
        if len(part) == 4:
            named += [
                (i, part[0], part[1], part[2])
                for i in sorted({i for i, _ in cites(part[2] + "\n" + part[3])})
            ]
    return named


# ── the database ────────────────────────────────────────────────────────────────────────────────────────────────────
DDL = """
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT) WITHOUT ROWID;
CREATE TABLE record (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN ('ruling', 'design')), date TEXT, title TEXT,
  status TEXT NOT NULL, why TEXT, written TEXT, decided_by TEXT, how TEXT, asked TEXT, place TEXT, issue TEXT,
  pinned TEXT, path TEXT NOT NULL, body TEXT NOT NULL);
CREATE TABLE topic (record TEXT, topic TEXT, PRIMARY KEY (record, topic)) WITHOUT ROWID;
CREATE TABLE said (record TEXT, n INTEGER, date TEXT, words TEXT, how TEXT, asked TEXT, replaced_by TEXT);
CREATE TABLE relation (source TEXT, kind TEXT, target TEXT, clause TEXT, words TEXT);
CREATE TABLE clause (record TEXT, label TEXT, text TEXT);
CREATE TABLE open_item (record TEXT, kind TEXT, label TEXT, text TEXT, closed INTEGER);
CREATE TABLE link (record TEXT, clause TEXT, kind TEXT, path TEXT, line INTEGER);
CREATE TABLE named (record TEXT, sha TEXT, date TEXT, subject TEXT);
CREATE VIRTUAL TABLE record_text USING fts5 (title, said, topics, clauses, body, content = '', tokenize = 'porter unicode61');
CREATE VIRTUAL TABLE clause_text USING fts5 (heading, text, content = '', tokenize = 'porter unicode61');
CREATE INDEX relation_target ON relation (target); CREATE INDEX relation_source ON relation (source);
CREATE INDEX link_record ON link (record, kind, path); CREATE INDEX said_record ON said (record);
CREATE INDEX clause_record ON clause (record); CREATE INDEX named_record ON named (record);
"""
COLUMNS = (
    "id kind date title status why written decided how asked place issue pinned path body".split()
)


def known_ancestor(repo: Path, old: str, new: str) -> bool:
    return (
        subprocess.run(
            ["git", "-C", str(repo), "merge-base", "--is-ancestor", old, new],
            capture_output=True,
            check=False,
        ).returncode
        == 0
    )


class Store:
    def __init__(self, root: Path, code: Path, repo: Path, ref: str, target: Path) -> None:
        self.folder, self.code, self.repo, self.ref, self.target = (
            root / "ai/decisions",
            code,
            repo,
            ref,
            target,
        )

    def mark(self) -> str:
        """Changes when a record, the topic list, this tool, the commit or the index changes."""
        h = hashlib.sha256(SCHEMA.encode())
        index = self.code / run("git", "-C", self.code, "rev-parse", "--git-path", "index").strip()
        for p in [
            *record_files(self.folder),
            self.folder / "legacy.tsv",
            self.folder / "topics.toml",
            Path(__file__),
            index,
        ]:
            if p.exists():
                h.update(f"{p}|{p.stat().st_mtime_ns}|{p.stat().st_size}\n".encode())
        return h.hexdigest() + run("git", "-C", self.repo, "rev-parse", self.ref).strip()

    def read_only(self) -> sqlite3.Connection:
        return sqlite3.connect(f"file:{self.target}?mode=ro", uri=True)

    def meta(self) -> dict[str, str]:
        try:
            return dict(self.read_only().execute("SELECT key, value FROM meta"))
        except sqlite3.Error:
            return {}

    def open(self, rebuild: bool = False) -> tuple[sqlite3.Connection, dict | None]:
        mark = self.mark()
        spent = self.build(mark) if rebuild or self.meta().get("mark") != mark else None
        db = self.read_only()
        db.row_factory = sqlite3.Row
        return db, spent

    def build(self, mark: str) -> dict[str, float]:
        """Into a new file that then takes the old one's place, so two agents in one checkout cannot trip each other."""
        spent, clock = {}, time.perf_counter()

        def lap(name: str) -> None:
            nonlocal clock
            spent[name], clock = round(time.perf_counter() - clock, 3), time.perf_counter()

        records, problems = read_all(self.folder)
        lap("read records")
        links = scan_code(self.code)
        lap("scan code")
        # History only grows, so after the first time only the new commits are read.
        head, was, kept, span = (
            run("git", "-C", self.repo, "rev-parse", self.ref).strip(),
            self.meta(),
            [],
            self.ref,
        )
        if (
            was.get("schema") == SCHEMA
            and was.get("head")
            and known_ancestor(self.repo, was["head"], head)
        ):
            old, span = self.read_only(), f"{was['head']}..{head}"
            kept = old.execute("SELECT * FROM named").fetchall()
        named = scan_history(self.repo, span) if head != was.get("head") or not kept else []
        lap("scan history")
        self.target.parent.mkdir(parents=True, exist_ok=True)
        temporary = self.target.with_suffix(f".{os.getpid()}.tmp")
        temporary.unlink(missing_ok=True)
        db = sqlite3.connect(temporary)
        db.executescript("PRAGMA synchronous = OFF;" + DDL)
        self.fill(db, records)
        db.executemany("INSERT INTO link VALUES (?,?,?,?,?)", links)
        db.executemany("INSERT INTO named VALUES (?,?,?,?)", [*kept, *named])
        db.executemany(
            "INSERT INTO meta VALUES (?,?)",
            [
                ("schema", SCHEMA),
                ("mark", mark),
                ("head", head),
                ("problems", json.dumps(problems)),
            ],
        )
        db.commit()
        db.close()
        os.replace(temporary, self.target)
        lap("write SQLite")
        return spent

    @staticmethod
    def fill(db: sqlite3.Connection, records: list[dict[str, Any]]) -> None:
        dropped = {
            (target, plain(w)): r["id"]
            for r in records
            for k, target, _, w in r["relations"]
            if k in ("replaces", "changes") and w
        }
        for n, r in enumerate(records, 1):
            db.execute(
                f"INSERT INTO record (rowid, id, kind, date, title, status, why, written, decided_by, how, asked, place, issue, pinned, path, body)"
                f" VALUES ({','.join('?' * 16)})",
                (n, *(r[k] for k in COLUMNS)),
            )
            db.executemany(
                "INSERT OR IGNORE INTO topic VALUES (?, ?)", [(r["id"], t) for t in r["topics"]]
            )
            db.executemany(
                "INSERT INTO said VALUES (?,?,?,?,?,?,?)",
                [
                    (
                        r["id"],
                        i,
                        d,
                        w,
                        h,
                        a,
                        next(
                            (dropped[r["id"], q] for q in quotes(w) if (r["id"], q) in dropped),
                            None,
                        ),
                    )
                    for i, (d, w, h, a) in enumerate(r["said"], 1)
                ],
            )
            db.executemany(
                "INSERT INTO relation VALUES (?,?,?,?,?)", [(r["id"], *x) for x in r["relations"]]
            )
            db.executemany(
                "INSERT INTO open_item VALUES (?,?,?,?,?)", [(r["id"], *x) for x in r["open"]]
            )
            for label, text in r["clauses"]:
                row = db.execute(
                    "INSERT INTO clause VALUES (?,?,?)", (r["id"], label, text)
                ).lastrowid
                db.execute(
                    "INSERT INTO clause_text (rowid, heading, text) VALUES (?, ?, ?)",
                    (row, heading(text), text),
                )
            db.execute(
                "INSERT INTO record_text (rowid, title, said, topics, clauses, body) VALUES (?,?,?,?,?,?)",
                (
                    n,
                    r["title"],
                    "\n".join(x[1] for x in r["said"]),
                    " ".join(r["topics"]),
                    "\n".join(cut(x[1], 120) for x in r["clauses"]),
                    r["body"],
                ),
            )


# ── answers ─────────────────────────────────────────────────────────────────────────────────────────────────────────
def say(text: str, first: str = "", rest: str | None = None) -> None:
    print(
        textwrap.fill(
            flat(text),
            WIDTH,
            initial_indent=first,
            subsequent_indent=first if rest is None else rest,
            break_on_hyphens=False,
            break_long_words=False,
        )
    )


class Ask:
    def __init__(self, db: sqlite3.Connection, words: dict[str, list[str]]) -> None:
        self.db, self.words = db, words

    def rows(self, sql: str, *args: object) -> list[sqlite3.Row]:
        return self.db.execute(sql, args).fetchall()

    def topics(self, query: str) -> list[str]:
        """The topics a question names by any of their words. In "rent strike" the word "strike" does not vote alone."""
        one = sqlite3.connect(":memory:")
        one.execute(
            "CREATE VIRTUAL TABLE question USING fts5 (words, tokenize = 'porter unicode61')"
        )
        one.execute("INSERT INTO question VALUES (?)", (query,))
        hits = [
            (t, w.lower())
            for t, words in self.words.items()
            for w in dict.fromkeys([t.replace("-", " "), *words])
            if one.execute("SELECT 1 FROM question WHERE question MATCH ?", (f'"{w}"',)).fetchone()
        ]
        return list(
            dict.fromkeys(
                t
                for t, w in hits
                if not any(f" {w} " in f" {longer} " and w != longer for _, longer in hits)
            )
        )

    def match(self, query: str, topics: list[str]) -> str:
        own = [w for w in re.findall(r"[\w']{3,}", query.lower()) if w not in STOP]
        phrases = {
            query.lower().replace('"', ""),
            *own,
            *(w.lower() for t in topics for w in self.words[t]),
        }
        return "(" + " OR ".join(f'"{p}"' for p in sorted(phrases) if p.strip()) + ")"

    def find(self, query: str, kind: str, every: bool = False) -> list[sqlite3.Row]:
        """Best first: words in the title and in what she said count most, then the topic, then the text."""
        topics = self.topics(query)
        marks = ",".join(f"'{t}'" for t in topics) or "''"
        own = "{title said clauses} : " + self.match(query, [])
        return self.rows(
            f"""
            SELECT r.*, bm25(record_text, 10, 8, 6, 4, 1) - 6 * (SELECT count(*) FROM topic WHERE record = r.id AND topic IN ({marks}))
                   - 6 * (r.rowid IN (SELECT rowid FROM record_text WHERE record_text MATCH ?)) AS score
            FROM record_text JOIN record r ON r.rowid = record_text.rowid
            WHERE record_text MATCH ? AND r.kind = ? {"" if every else "AND r.status LIKE 'in force%'"}
              AND (r.id IN (SELECT record FROM topic WHERE topic IN ({marks}))
                   OR r.rowid IN (SELECT rowid FROM record_text WHERE record_text MATCH ?))
            ORDER BY score, r.date DESC""",
            own,
            self.match(query, topics),
            kind,
            own,
        )

    def carried(self, ident: str) -> str:
        c = {
            r[0]: r[1]
            for r in self.rows(
                "SELECT kind, count(DISTINCT path) FROM link WHERE record = ? GROUP BY kind", ident
            )
        }
        names = (("code", "code file"), ("test", "test file"), ("wiring", "wiring row"))
        parts = [f"{c[k]} {word}{'s' * (c[k] > 1)}" for k, word in names if c.get(k)]
        return "named in " + ", ".join(parts) if parts else "no code or test names it"

    def later(self, ident: str) -> list[sqlite3.Row]:
        return self.rows(
            "SELECT * FROM relation WHERE target = ? AND kind IN ('changes', 'replaces', 'ends') ORDER BY source DESC",
            ident,
        )

    def flags(self, r: sqlite3.Row) -> str:
        sources: dict[str, list[str]] = {}
        for x in self.later(r["id"]):
            sources.setdefault(x["source"], []).extend([x["clause"]] * bool(x["clause"]))
        by = ", ".join(
            s + (f" ({', '.join(dict.fromkeys(c))})" if c else "") for s, c in sources.items()
        )
        note = {
            "in force": "",
            "in force (part)": "part of it holds",
            "in force (not built)": "not built yet",
        }.get(r["status"], r["status"].upper())
        return "; ".join(x for x in (note, f"changed by {by}" if by else "") if x)

    def one(self, ident: str) -> sqlite3.Row:
        m = re.fullmatch(r"(?:ADR[-_ ]?)?(\d{1,3})(?:_\w+)?", ident.strip(), re.I)
        key = f"ADR{int(m[1]):03d}" if m else ident.strip()
        rows = self.rows("SELECT * FROM record WHERE id = ?", key) or self.rows(
            "SELECT * FROM record WHERE id LIKE ?", f"%{key}%"
        )
        if len(rows) != 1:
            raise SystemExit(
                f"decisions: {len(rows) or 'no'} records match {ident!r}"
                + "".join(f"\n  {r['id']}  {cut(r['title'], 90)}" for r in rows[:8])
            )
        return rows[0]

    def about(self, query: str, limit: int, every: bool) -> None:
        topics = self.topics(query)
        print(
            f'"{query}" -> '
            + (
                f"topics {', '.join(topics)}"
                if topics
                else "no topic has this word; searched the text"
            )
        )
        rulings = sorted(self.find(query, "ruling", every), key=lambda r: r["date"], reverse=True)
        designs = self.find(query, "design", every)
        inside = sum(
            self.rows("SELECT count(*) FROM said WHERE record = ?", d["id"])[0][0] for d in designs
        )
        print(
            f"\nPERCY RULED ({min(limit, len(rulings))} of {len(rulings)}, newest first; {inside} more of her answers are kept inside designs: said {query})"
            if rulings
            else f"\nPERCY RULED: no record of its own; {inside} of her answers are kept inside designs: said {query}"
        )
        for r in rulings[:limit]:
            words = self.rows("SELECT words FROM said WHERE record = ? ORDER BY n LIMIT 1", r["id"])
            print(
                f"  {r['date']}  {cut(r['title'], 100)}"
                + (f"  [{self.flags(r)}]" if self.flags(r) else "")
            )
            print(
                f'              "{cut(words[0]["words"], 98)}"'
                if words
                else "              (her words were not kept)"
            )
            print(f"              {r['id']}")
        print(
            f"\n{'ALL DESIGNS' if every else 'DESIGNS IN FORCE'} ({min(limit, len(designs))} of {len(designs)}, best match first)"
        )
        for r in designs[:limit]:
            print(f"  {r['id']}  {r['date']}  {cut(r['title'], 96)}")
            clause = "SELECT c.* FROM clause_text JOIN clause c ON c.rowid = clause_text.rowid WHERE clause_text MATCH ? AND c.record = ? ORDER BY bm25(clause_text, 5, 1) LIMIT 2"
            best = self.rows(clause, self.match(query, topics), r["id"])
            for c in best:
                print(f"          {c['label']}. {cut(c['text'], 100)}")
            never = (
                "in force, never confirmed: its file says proposed"
                if r["written"] == "proposed" and r["status"].startswith("in force")
                else ""
            )
            who = (
                r["decided_by"] if r["path"].endswith(".yaml") else f"decided by: {r['decided_by']}"
            )
            print(
                f"          ({'; '.join(x for x in (self.flags(r), never, who, self.carried(r['id'])) if x)})"
            )
        rest = (
            []
            if every
            else [
                r
                for r in self.find(query, "design", True)
                if not r["status"].startswith("in force")
            ]
        )
        waiting = [r for r in rest if r["status"] == "proposed"]
        if waiting:
            print(f"\nPROPOSED, NOT DECIDED ({len(waiting)})")
        for r in waiting[:limit]:
            print(f"  {r['id']}  {r['date']}  {cut(r['title'], 96)}")
        print(
            f"\n{len(rest) - len(waiting)} more no longer hold (--all). Next: show <id> | said {query}"
        )

    def said(self, query: str, limit: int, full: bool) -> None:
        topics = self.topics(query)
        words = "|".join(
            sorted(
                (
                    re.escape(w.lower())
                    for w in {query, *(w for t in topics for w in self.words[t])}
                ),
                key=len,
                reverse=True,
            )
        )
        on_topic = {r["id"] for k in ("ruling", "design") for r in self.find(query, k, True)}
        shown: list[tuple[sqlite3.Row, set[str]]] = []
        first: dict[str, set[str]] = {}
        for r in self.rows(
            "SELECT s.*, r.status, r.kind FROM said s JOIN record r ON r.id = s.record ORDER BY substr(s.date, 1, 10) DESC, r.kind DESC, s.date DESC, s.record, s.n"
        ):
            if r["record"] in on_topic and (
                r["kind"] == "ruling" or re.search(rf"\b(?:{words})", r["words"].lower())
            ):
                long = [q for q in quotes(r["words"]) if len(q) > 14]
                if also := next((first[q] for q in long if q in first), None):
                    also.add(r["record"])
                else:
                    shown.append((r, also := {r["record"]}))
                first |= dict.fromkeys(long, also)
        print(f'Percy on "{query}": {min(limit, len(shown))} of {len(shown)}, newest first')
        kinds = {
            "typed": "she typed",
            "picked": "she picked an option Claude wrote",
            "approved": "she said yes to a text",
            "": "as the file tells it",
        }
        for r, also in shown[:limit]:
            state = (
                f"  REPLACED by {r['replaced_by']}"
                if r["replaced_by"]
                else ""
                if r["status"].startswith("in force")
                else f"  [{r['status']}]"
            )
            print(
                f"\n{r['date']}  {r['record']}  ({kinds[r['how']]}{'; also in ' + ', '.join(sorted(also - {r['record']})) if len(also) > 1 else ''}){state}"
            )
            text = r["words"] if full else cut(r["words"], 480)
            say(f'"{text}"' if r["how"] else text, "  ")
            if r["asked"]:
                say("answering: " + (r["asked"] if full else cut(r["asked"], 230)), "    ")
        silent = [
            r["id"]
            for r in self.find(query, "ruling")
            if not self.rows("SELECT 1 FROM said WHERE record = ?", r["id"])
        ]
        if silent:
            say(f"Ruled too, but her words were not kept: {', '.join(silent)}", "\n", "")

    def show(self, ident: str, clause: str | None, full: bool) -> None:
        r = self.one(ident)
        later = self.rows("SELECT * FROM relation WHERE target = ? ORDER BY source", r["id"])
        parts = self.rows("SELECT * FROM clause WHERE record = ?", r["id"])
        if clause:
            hits = [c for c in parts if covers(c["label"], clause)]
            for c in hits:
                say(f"{r['id']} {c['label']}. {c['text']}")
            for x in later:
                if x["clause"] and (
                    x["clause"].upper() == clause.upper()
                    or any(covers(c["label"], x["clause"]) for c in hits)
                ):
                    say(f"CHANGED by {x['source']} ({x['clause']}): {x['words']}", "  ! ", "    ")
            print(f"  ({r['status']}; {len(hits)} clause{'s' * (len(hits) != 1)} found)")
            return
        stale = r["written"] and (
            r["written"] != "accepted" or not r["status"].startswith("in force")
        )
        print(
            f"{r['id']}  {r['date']}  {r['kind']}  {r['status'].upper()}"
            + (f"   (its file still says: {r['written']})" if stale else "")
        )
        say(r["title"], "  ")
        for label, value in (
            ("why", r["why"]),
            ("decided by", r["decided_by"]),
            ("asked", r["asked"]),
            ("where", r["place"]),
            ("issue", r["issue"]),
            ("read it at", r["pinned"]),
            ("file", "ai/decisions/" + r["path"]),
        ):
            if value:
                say(f"{label}: {value}", "  ", "    ")
        for w in self.rows("SELECT * FROM said WHERE record = ? ORDER BY n", r["id"])[
            : 99 if full else 3
        ]:
            text = w["words"] if full else cut(w["words"], 260)
            say(f'{w["date"]} {w["how"]}: "{text}"' if w["how"] else text, "  > ")
        verbs = {
            "approves": "APPROVED",
            "replaces": "REPLACED",
            "changes": "CHANGED",
            "ends": "ENDED",
            "answers": "ANSWERED",
            "carries out": "CARRIED OUT",
        }
        for x in later[: 99 if full else 8]:
            say(
                f"{verbs[x['kind']]}{', ' + x['clause'] + ',' if x['clause'] else ''} by {x['source']}{': ' if x['words'] else ''}"
                f"{x['words'] if full else cut(x['words'], 170)}",
                "  ! ",
                "    ",
            )
        for x in self.rows("SELECT * FROM relation WHERE source = ? ORDER BY target", r["id"])[
            : 99 if full else 5
        ]:
            print(
                f"  it {x['kind']} {x['target']}{' ' + x['clause'] if x['clause'] else ''}{': ' + cut(x['words'], 90) if x['words'] else ''}"
            )
        if full:
            print("\n" + r["body"])
        elif parts:
            print(
                f"  clauses (show {r['id']} {re.match(CLAUSE, parts[0]['label'])[0]} prints one):"
            )
            for c in parts[:24]:
                print(f"    {c['label']:<4}  {cut(heading(c['text']), 100)}")
        else:
            say(cut(re.sub(r"(?m)^## \w+\n", "", r["body"]), 500), "  ")
        commits = self.rows("SELECT count(*) FROM named WHERE record = ?", r["id"])[0][0]
        print(
            f"  {self.carried(r['id'])}; {commits} commit{'s name' if commits != 1 else ' names'} it"
            + ("" if full else "   (--full prints the record)")
        )

    def history(self, ident: str) -> None:
        r = self.one(ident)

        def line(x: sqlite3.Row, mark: str = "  ") -> None:
            print(f"{mark}{x['id']}  {x['date']}  [{x['status']}]  {cut(x['title'], 90)}")

        seen, before, after, todo = {r["id"]}, [], [], [r["id"]]
        while todo:
            for x in self.rows(
                "SELECT * FROM relation WHERE source = ? AND kind IN ('replaces', 'changes', 'ends')",
                todo.pop(),
            ):
                if x["target"] not in seen and (
                    hit := self.rows("SELECT * FROM record WHERE id = ?", x["target"])
                ):
                    seen.add(x["target"])
                    before.append((hit[0], x))
                    todo += [x["target"]] * (x["kind"] == "replaces")
        for old, x in sorted(before, key=lambda p: p[0]["date"]):
            line(old)
            say(
                f"{x['source']} {x['kind']} it{' in ' + x['clause'] if x['clause'] else ''}: {cut(x['words'], 220)}",
                "        ",
            )
        line(r, "> ")
        if r["why"]:
            say(r["why"], "        ")
        todo = [r["id"]]
        while todo:
            for x in self.later(todo.pop()):
                if x["source"] not in seen:
                    seen.add(x["source"])
                    after.append(
                        (self.rows("SELECT * FROM record WHERE id = ?", x["source"])[0], x)
                    )
                    todo += [x["source"]] * (x["kind"] == "replaces" and not x["clause"])
        for later, x in sorted(after, key=lambda p: p[0]["date"]):
            line(later)
            say(
                f"{x['kind']} {x['target']}{' ' + x['clause'] if x['clause'] else ''}: {cut(x['words'], 260)}",
                "        ",
            )

    def uses(self, ident: str, full: bool) -> None:
        r = self.one(ident)
        print(f"{r['id']}  {cut(r['title'], 100)}")
        for kind, name in (
            ("code", "CODE"),
            ("test", "TESTS"),
            ("wiring", "WIRING ROWS"),
            ("law", "LAW AND AGENTS' RULES"),
            ("docs", "DOCS"),
        ):
            rows = self.rows(
                "SELECT path, count(*) n, min(line) line, group_concat(DISTINCT nullif(clause, '')) c FROM link"
                " WHERE record = ? AND kind = ? GROUP BY path ORDER BY n DESC, path",
                r["id"],
                kind,
            )
            if rows:
                print(f"{name}: {len(rows)} file{'s' * (len(rows) > 1)}")
            for x in rows[: 999 if full else 5]:
                print(
                    f"  {x['path']}:{x['line']}"
                    + (f"  {x['n']} places" if x["n"] > 1 else "")
                    + (f"  ({x['c'].replace(',', ', ')})" if x["c"] else "")
                )
        commits = self.rows("SELECT * FROM named WHERE record = ? ORDER BY date DESC", r["id"])
        print(f"COMMITS: {len(commits)}")
        for x in commits[: 999 if full else 4]:
            print(f"  {x['sha']}  {x['date']}  {cut(x['subject'], 92)}")
        if not self.rows(
            "SELECT 1 FROM link WHERE record = ? AND kind IN ('code', 'test', 'wiring', 'law')",
            r["id"],
        ):
            print(
                "No code, test, wiring row or law names it: not built, or nothing says where it is."
            )

    def open(self, query: str, limit: int) -> None:
        live = "SELECT id FROM record WHERE status LIKE 'in force%' OR status = 'proposed'"
        keep = (
            {r["id"] for k in ("design", "ruling") for r in self.find(query, k)}
            if query
            else {r["id"] for r in self.rows(live)}
        )
        items = "SELECT o.*, r.date FROM open_item o JOIN record r ON r.id = o.record WHERE closed = 0 ORDER BY r.date DESC, o.record, o.rowid"
        rows = [r for r in self.rows(items) if r["record"] in keep]
        for kind, name in (
            ("question", "QUESTIONS NOBODY HAS ANSWERED"),
            ("reading", "CLAUDE'S READINGS THAT PERCY HAS NOT CONFIRMED"),
        ):
            some = [r for r in rows if r["kind"] == kind]
            print(
                f"{name}: {len(some)} in {len({r['record'] for r in some})} records"
                + (f" ({limit} shown)" if len(some) > limit else "")
            )
            for r in some[:limit]:
                say(f"{r['record']} {r['label']}: {cut(r['text'], 215)}", "  ", "      ")
        waiting = [
            r
            for r in self.rows(
                "SELECT * FROM record WHERE status IN ('in force (not built)', 'proposed') ORDER BY date DESC"
            )
            if r["id"] in keep
        ]
        print(f"DECIDED OR PROPOSED, NOT BUILT: {len(waiting)}")
        for r in waiting[:limit]:
            print(f"  {r['id']}  [{r['status']}]  {cut(r['title'], 84)}")


class Branches:
    """Rulings and designs that exist only on somebody's branch. Agents cannot see each other's work any other way."""

    def __init__(
        self, ask: Ask, repo: Path, base: str, refs: list[str], days: int, cache: Path
    ) -> None:
        self.ask, self.repo, self.base, self.cache = ask, repo, base, cache
        listed = run(
            "git",
            "-C",
            repo,
            "for-each-ref",
            "--no-merged",
            base,
            "--sort=-committerdate",
            "--format=%(objectname) %(refname) %(committerdate:unix)",
            *refs,
        )
        rows = [line.split() for line in listed.split("\n") if line]
        self.recent = [
            (sha, ref) for sha, ref, when in rows if int(when) > time.time() - days * 86400
        ]
        self.titles = {r["id"]: r["title"] for r in ask.rows("SELECT id, title FROM record")}

    def read(self, ref: str) -> list[list[str]]:
        """What one branch adds under ai/decisions/, as [kind, id, title or text]."""
        entries, ledger = (
            [],
            set(
                run(
                    "git",
                    "-C",
                    self.repo,
                    "show",
                    f"{self.base}:ai/decisions/LEDGER.md",
                    ok=(0, 128),
                ).split("\n")
            ),
        )
        for part in run(
            "git",
            "-C",
            self.repo,
            "diff",
            "--no-renames",
            "--no-color",
            "--unified=0",
            f"{self.base}...{ref}",
            "--",
            "ai/decisions/",
            ok=(0, 128),
        ).split("\ndiff --git "):
            name = re.search(r"(?m)^\+\+\+ b/ai/decisions/(.+)$", part)
            if not name or "\n@@" not in part:
                continue
            path, text = (
                name[1],
                "\n".join(
                    row[1:] for row in part.split("\n@@", 1)[1].split("\n")[1:] if row[:1] == "+"
                ),
            )
            stem = path.rsplit("/", 1)[-1]
            if stem == "LEDGER.md":
                entries += [
                    ["RULING", "", row.strip("| ")]
                    for row in text.split("\n")
                    if re.match(r"\| 20\d\d-", row) and row not in ledger
                ]
            elif re.match(rf"ADR\d{{3}}_.*\.yaml$|{NEW}\.md$", stem):
                ident, fresh = stem.split("_")[0].removesuffix(".md"), "\nnew file mode" in part
                if fresh and stem.endswith(".md"):
                    try:
                        meta, title, _ = front_matter(text)
                    except ValueError:
                        meta, title = {}, "cannot be read"
                    entries.append(
                        [
                            "RULING" if path.startswith("rulings/") else "NEW",
                            ident,
                            " | ".join([title, *(f'"{flat(w)}"' for w in meta.get("said", []))]),
                        ]
                    )
                elif fresh:
                    entries.append(["NEW", ident, flat(prose(old_record(text).get("title")))])
                else:
                    entries.append(["EDITED", ident, ""])
        return entries

    def all(self) -> list[tuple[str, list[list[str]]]]:
        """Every branch's entries. A branch is read again only when it or the base moved."""
        head = run("git", "-C", self.repo, "rev-parse", self.base).strip()
        try:
            kept = json.loads(self.cache.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            kept = {}
        keys = {ref: f"{SCHEMA}:{head}:{sha}" for sha, ref in self.recent}
        with ThreadPoolExecutor(8) as pool:
            fresh = dict(
                zip(
                    todo := [r for r, k in keys.items() if k not in kept],
                    pool.map(self.read, todo),
                    strict=True,
                )
            )
        if fresh:
            self.cache.parent.mkdir(parents=True, exist_ok=True)
            temporary = self.cache.with_suffix(f".{os.getpid()}.tmp")
            temporary.write_text(
                json.dumps({k: fresh[r] if r in fresh else kept[k] for r, k in keys.items()}),
                encoding="utf-8",
            )
            os.replace(temporary, self.cache)
        return [(ref, fresh[ref] if ref in fresh else kept[k]) for ref, k in keys.items()]

    def find(self, query: str) -> dict[str, list[str]]:
        words = (
            [query, *(w for t in self.ask.topics(query) for w in self.ask.words[t])]
            if query
            else []
        )
        hit = re.compile("|".join(rf"\b{re.escape(w)}" for w in words), re.I)
        found: dict[str, list[str]] = {}
        for ref, entries in self.all():
            name = (
                "#" + ref.rsplit("/", 1)[-1]
                if "/pr/" in ref
                else ref.removeprefix("refs/remotes/origin/")
            )
            for kind, ident, text in entries:
                if kind == "NEW" and self.titles.get(ident) == text:
                    continue  # dev has it already; the branch is behind
                title = text or self.titles.get(ident, "")
                taken = " (dev gave this number to another record)" * (
                    kind == "NEW" and ident in self.titles
                )
                if hit.search(title):
                    found.setdefault(
                        "  ".join(
                            x
                            for x in (
                                kind,
                                ident + taken,
                                cut(title, 230 if kind == "RULING" else 130),
                            )
                            if x
                        ),
                        [],
                    ).append(name)
        return found

    def pending(self, query: str) -> None:
        if not self.recent:
            print(
                "This clone holds no open branch, so this says nothing about other people's work. Try: pending --fetch"
            )
            return
        found = self.find(query)
        for row, branches in sorted(found.items(), key=lambda x: x[0][:3] != "RUL"):
            say(f"{row}  [{', '.join(branches)}]", "  ", "      ")
        print(
            f"{len(found)} entries on {len({b for x in found.values() for b in x})} of {len(self.recent)} open branches; dev has none of them yet"
        )


# ── writing and checking ────────────────────────────────────────────────────────────────────────────────────────────
BLANK = "WRITE WHAT HOLDS NOW"


def toml(value: str | list[str]) -> str:
    if isinstance(value, list):
        return "[" + ", ".join(map(toml, value)) + "]"
    return (
        f"'''\n{value}'''"
        if "\n" in value and "'''" not in value
        else json.dumps(value, ensure_ascii=False)
    )


def new(folder: Path, ask: Ask, a: argparse.Namespace) -> None:
    now = a.when or datetime.datetime.now(datetime.UTC).strftime("%Y-%m-%dT%H:%MZ")
    slug = a.slug or "-".join(
        [w for w in re.findall(r"[a-z0-9]+", a.title.lower().replace("'", "")) if w not in STOP][:6]
    )
    ident = f"{a.kind[0].upper()}{now[2:10].replace('-', '')}-{slug}"
    said = [sys.stdin.read().strip("\n") if s == "-" else s for s in a.said]
    topics = a.topics.split(",") if a.topics else ask.topics(a.title)
    if unknown := [t for t in topics if t not in ask.words]:
        raise SystemExit(
            f"decisions: no topic {', '.join(unknown)}. The topics are: {', '.join(ask.words)}"
        )
    fields: list[tuple[str, str | list[str]]] = [("date", now), ("topics", topics)]
    if a.kind == "ruling":
        fields += [
            ("how", a.how or "typed"),
            ("said", said or ["PASTE HER EXACT WORDS"]),
            ("asked", a.asked),
            ("where", a.where),
        ]
        body = f"{BLANK}, in a sentence or two.\n\n## Claude's reading\n\nOnly what she did not say herself, and whether she was told.\n"
    else:
        fields += [
            ("status", "accepted" if a.decided_by else "proposed"),
            ("decided_by", a.decided_by),
            ("issue", a.issue),
            ("open", []),
            ("readings", []),
        ]
        body = f"{BLANK}, in one paragraph.\n\n## Why\n\n## Decision\n\nR1. ONE RULE A CLAUSE. Its words.\n\n## Not chosen\n"
    fields += [
        (k, v) for k in ("replaces", "changes", "approves", "answers") if (v := getattr(a, k))
    ]
    path = folder / f"{a.kind}s" / f"{ident}.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    text = (
        "+++\n"
        + "".join(f"{k} = {toml(v)}\n" for k, v in fields)
        + f"+++\n# {a.title}\n\n{a.body or body}"
    )
    try:
        with path.open("x", encoding="utf-8") as f:
            f.write(text.rstrip("\n") + "\n")
    except FileExistsError:
        raise SystemExit(
            f"decisions: {ident} is already there. If this is another decision, give it --slug"
        ) from None
    print(f"{ident}\n{path}")
    near = [*ask.find(a.title, "ruling")[:3], *ask.find(a.title, "design")[:3]]
    if near:
        print(
            "Read these before you go on. If this replaces or changes one, say so in the record:"
            + "".join(f"\n  {r['id']}  {cut(r['title'], 90)}" for r in near)
        )


def check_tuned(records: list[dict[str, Any]], scenarios: Path) -> list[str]:
    """A number tuned for play stands in a scenario's `[pace]` table and in the newest record that `sets` it.

    The two must agree. A join can bring back an old scenario file, but it can't take a record away, so a number that
    changes without its reason fails here."""
    problems: list[str] = []
    newest: dict[tuple[str, str], tuple[str, str, int]] = {}
    for r in sorted(records, key=lambda r: (r.get("moment", ""), r["id"])):
        for item in r.get("sets", []):
            if not (hit := re.fullmatch(r"(\S+) pace\.(\w+) = (\d+)", item)):
                problems.append(
                    f'{r["path"]}: sets {item!r}, which is not "<scenario> pace.<name> = <whole number>"'
                )
            elif r["status"] != "replaced":
                newest[hit[1], hit[2]] = (r["id"], r["path"], int(hit[3]))
    found = set()
    for path in sorted(scenarios.glob("*/*.toml")):
        text = path.read_text(encoding="utf-8")
        if "[pace." not in text:
            continue
        for name, row in tomllib.loads(text)["pace"].items():
            key, where = (path.parent.name, name), f"{path.parent.name}/{path.name}: pace.{name}"
            if key in found:
                problems.append(f"{where} stands in two files")
            found.add(key)
            if key not in newest:
                problems.append(f"{where} = {row['value']} and no record sets it")
                continue
            ident, _, value = newest[key]
            if row["value"] != value:
                problems.append(
                    f"{where} is {row['value']}, and {ident}, the newest record that sets it, says {value}."
                    " Put the number back, or write a record that sets the new one and says why"
                )
            if row["record"] != ident:
                problems.append(
                    f"{where} names {row['record']}, and the newest record that sets it is {ident}"
                )
    problems += [
        f"{record}: sets pace.{key[1]} of {key[0]}, which no scenario has"
        for key, (_, record, _) in newest.items()
        if key not in found
    ]
    return problems


def check(folder: Path, code: Path | None, base: str | None) -> int:
    """The copies are gone, so this checks the one text there is."""
    records, problems = read_all(folder)
    known, topics, notes = {r["id"]: r for r in records}, topic_words(folder), []
    spoken = [flat(w[1]).lower() for r in records for w in r["said"]]
    for ident, n in Counter(r["id"] for r in records).items():
        if n > 1:
            problems.append(
                f"{ident}: {n} files have this id: {', '.join(r['path'] for r in records if r['id'] == ident)}"
            )
    for r in records:
        problems += [
            f"{r['path']}: topic {t!r} is not in topics.toml"
            for t in r["topics"]
            if t not in topics
        ]
        for kind, target, clause, _ in r["relations"]:
            if target not in known:
                problems.append(f"{r['path']}: {kind} {target}, which does not exist")
                continue
            there = known[target]
            if (
                clause
                and there["clauses"]
                and not any(covers(label, clause) for label, _ in there["clauses"])
            ):
                strict = r["path"].endswith(".md") and target[0] != "A"
                (problems if strict else notes).append(
                    f"{r['id']} {kind} {target} {clause}, and {target} has no clause {clause}"
                )
            elif kind == "replaces" and any(
                k == "replaces" and t == r["id"] and not c for k, t, c, _ in there["relations"]
            ):
                problems.append(f"{r['path']}: it and {target} replace each other")
        if r["path"].endswith(".md"):
            problems += [f"{r['path']}: {p}" for p in check_new(r, known, spoken)]
    problems += check_tuned(records, (code or folder.parents[1]) / "content/scenarios")
    # Her words belong to one ruling. A short answer such as "option 1" may be given twice.
    holder: dict[str, str] = {}
    for r in (r for r in records if r["kind"] == "ruling"):
        for words in {plain(w[1]) for w in r["said"]}:
            if len(words) > 24 and holder.setdefault(words, r["id"]) != r["id"]:
                problems.append(
                    f'{r["path"]}: {holder[words]} already holds the words "{cut(words, 60)}"'
                )
    if base:
        if subprocess.run(
            ["git", "-C", str(folder), "rev-parse", "--verify", "--quiet", f"{base}^{{commit}}"],
            capture_output=True,
            check=False,
        ).returncode:
            raise SystemExit(
                f"decisions: there is no {base} here, so nothing can say whether an old record was edited. Fetch it first"
            )
        fixes = run(
            "git",
            "-C",
            folder,
            "log",
            f"{base}..HEAD",
            "--format=%(trailers:key=Decision-fix,valueonly)",
        )
        for line in run(
            "git",
            "-C",
            folder,
            "diff",
            "--name-status",
            "--no-renames",
            f"{base}...HEAD",
            "--",
            ".",
        ).split("\n"):
            state, _, path = line.partition("\t")
            stem = Path(path).name.split(".")[0].split("_")[0]
            if (
                state in ("M", "D")
                and re.search(r"/(?:rulings|designs)/|/ADR\d", path)
                and stem not in fixes
            ):
                problems.append(
                    f"{path}: dev already has this record and this branch {'edits' if state == 'M' else 'deletes'} it. Write a new one"
                    f" that changes it. For a slip of the pen, add the trailer `Decision-fix: {stem}` to the commit"
                )
    dead: Counter[tuple[str, str]] = Counter()
    for ident, _, kind, path, line in scan_code(code) if code else ():
        if path == OWN_TEST:
            continue
        if (
            ident not in known
            and not ident.startswith("ADR")
            and kind in ("code", "test", "wiring", "law")
        ):
            problems.append(f"{path}:{line}: names {ident}, which does not exist")
        elif (
            ident in known
            and kind in ("code", "test")
            and known[ident]["status"] in ("replaced", "retired")
        ):
            dead[path, ident] += 1
    if dead:
        most = ", ".join(f"{p} ({i})" for (p, i), _ in dead.most_common(3))
        notes.append(
            f"{len({p for p, _ in dead})} code and test files name {len({i for _, i in dead})} records that no longer hold, e.g. {most}"
        )
    print(
        "".join(f"FAIL  {p}\n" for p in problems) + "".join(f"note  {n}\n" for n in notes), end=""
    )
    kinds = Counter(r["kind"] for r in records)
    print(
        f"{'FAIL' if problems else 'ok'}: {kinds['ruling']} rulings, {kinds['design']} designs;"
        f" {len(problems)} problems, {len(notes)} notes"
    )
    return int(bool(problems))


def check_new(r: dict[str, Any], known: dict[str, dict[str, Any]], spoken: list[str]) -> list[str]:
    bad = []
    if not re.fullmatch(NEW, r["id"]):
        bad.append("its name is not an id (R or D, then the date as YYMMDD, then words)")
    elif r["id"][1:7] != r["date"][2:].replace("-", ""):
        bad.append(f"its name says {r['id'][1:7]} and its date says {r['date']}")
    if not r["title"] or not r["topics"]:
        bad.append("it needs a title and a topic")
    if BLANK in r["body"]:
        bad.append("its text was never written")
    if r["kind"] == "ruling":
        if r["how"] not in ("typed", "picked", "approved", "reported"):
            bad.append("how must be typed, picked, approved or reported")
        if r["how"] != "reported" and (
            not r["said"] or any("PASTE HER EXACT WORDS" in w[1] for w in r["said"])
        ):
            bad.append("her words are missing")
        if r["how"] in ("picked", "approved") and not r["asked"]:
            bad.append(f"{r['how']}, but it does not say what she was asked")
        if not r["place"]:
            bad.append("it does not say where she said it")
    if (
        r["kind"] == "design"
        and r["written"] == "accepted"
        and r["decided"] not in known
        and not re.match(r"claude: \S", r["decided"])
    ):
        bad.append(
            'accepted by nobody: decided_by must name a ruling, or say "claude: <why this was mine to decide>"'
        )
    for m in re.finditer(rf"({NEW})[^\n\"]{{0,40}}\"([^\"\n]{{12,}})\"", r["body"]):
        if m[1][0] == "R" and not any(flat(m[2]).lower().strip(" .…") in w for w in spoken):
            bad.append(f'quotes {m[1]} as "{cut(m[2], 50)}", and those words are not in it')
    return bad


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog="decisions", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    p.add_argument(
        "--root", type=Path, default=Path.cwd(), help="the checkout whose ai/decisions is read"
    )
    p.add_argument("--code", type=Path, help="the checkout whose code is scanned (default: --root)")
    p.add_argument("--git", type=Path, help="the checkout whose history is read (default: --root)")
    p.add_argument("--ref", default="HEAD")
    p.add_argument("--db", type=Path, help="default: <root>/.cache/decisions.sqlite")
    p.add_argument("--time", action="store_true")
    s = p.add_subparsers(dest="do", required=True, metavar="command")
    for name in ("about", "said", "open", "pending"):
        q = s.add_parser(name)
        q.add_argument("words", nargs="*" if name in ("open", "pending") else "+")
        q.add_argument("-n", type=int, default=5)
        q.add_argument("--all", action="store_true")
        q.add_argument("--full", action="store_true")
        if name in ("about", "pending"):
            q.add_argument("--fetch", action="store_true")
            q.add_argument("--refs", nargs="+", default=["refs/remotes/origin/"])
            q.add_argument("--base", default="refs/remotes/origin/dev")
            q.add_argument("--days", type=int, default=14)
    for name in ("show", "history", "uses"):
        q = s.add_parser(name)
        q.add_argument("id")
        q.add_argument("--full", action="store_true")
        if name == "show":
            q.add_argument("clause", nargs="?")
    q = s.add_parser("new")
    q.add_argument("kind", choices=("ruling", "design"))
    q.add_argument("title")
    for option in (
        "slug",
        "when",
        "topics",
        "how",
        "asked",
        "where",
        "decided-by",
        "issue",
        "body",
    ):
        q.add_argument(f"--{option}", default="")
    for option in ("said", "replaces", "changes", "approves", "answers"):
        q.add_argument(f"--{option}", action="append", default=[])
    s.add_parser("check").add_argument("--base")
    s.add_parser("sql").add_argument("select")
    s.add_parser("build")
    return p


def main() -> int:
    a = parser().parse_args()
    store = Store(
        a.root, a.code or a.root, a.git or a.root, a.ref, a.db or a.root / ".cache/decisions.sqlite"
    )
    if a.do == "check":
        return check(store.folder, store.code, a.base)
    db, spent = store.open(rebuild=a.do == "build")
    if spent and (a.time or a.do == "build"):
        print(json.dumps({"seconds": spent, "bytes": store.target.stat().st_size}), file=sys.stderr)
    started, ask, text = (
        time.perf_counter(),
        Ask(db, topic_words(store.folder)),
        " ".join(getattr(a, "words", [])),
    )
    limit = 10**6 if getattr(a, "all", False) else getattr(a, "n", 5)
    if a.do in ("about", "pending"):
        if a.fetch:
            run(
                "git",
                "-C",
                store.repo,
                "fetch",
                "--quiet",
                "--filter=blob:none",
                "origin",
                "+refs/heads/*:refs/remotes/origin/*",
            )
        dev = (
            subprocess.run(
                ["git", "-C", str(store.repo), "rev-parse", "--verify", "--quiet", a.base],
                capture_output=True,
                check=False,
            ).returncode
            == 0
        )
        if a.do == "pending" and not dev:
            raise SystemExit(f"decisions: this clone has no {a.base}. Try: pending --fetch")
        branches = (
            Branches(
                ask,
                store.repo,
                a.base,
                a.refs,
                a.days,
                store.target.with_name("decisions-branches.json"),
            )
            if dev
            else None
        )
    if a.do == "about":
        ask.about(text, a.n, a.all)
        if branches is None or not branches.recent:
            print("On open branches: not known, this clone holds none. Try: pending --fetch")
        else:
            print(
                f"On open branches: {len(branches.find(text))} more, which dev does not have yet (pending {text})"
            )
    elif a.do == "said":
        ask.said(text, limit, a.full)
    elif a.do == "show":
        ask.show(a.id, a.clause, a.full)
    elif a.do == "history":
        ask.history(a.id)
    elif a.do == "uses":
        ask.uses(a.id, a.full)
    elif a.do == "open":
        ask.open(text, limit)
    elif a.do == "new":
        new(store.folder, ask, a)
    elif a.do == "sql":
        for r in ask.rows(a.select):
            print("\t".join("" if v is None else str(v) for v in r))
    elif a.do == "pending":
        branches.pending(text)
    if a.time:
        print(f"[{(time.perf_counter() - started) * 1000:.0f} ms]", file=sys.stderr)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except BrokenPipeError:
        sys.exit(0)
