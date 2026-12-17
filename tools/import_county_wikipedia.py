"""Import the lead of each county's English Wikipedia article for the in-game wiki.

The Director ruled on 2026-12-14 that county wiki text is adapted from Wikipedia as a
separately credited CC BY-SA 4.0 set. This tool maps every county on the game map
(``assets/map/county_palette.json``) to its article through Wikidata's FIPS property
(P882), reads the article leads twenty at a time through the MediaWiki action API, and writes
two JSON files with the text and, for each county, the article title, revision and link
that its credit names.

Run from the repository root, with network access:

    python3 -I tools/import_county_wikipedia.py

It writes ``counties-01-29.json`` and ``counties-30-72.json``, by state code, in
``rust/crates/babylon-client/wiki-content/counties-wikipedia/``.
"""

from __future__ import annotations

import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any, Final

ROOT: Final = Path(__file__).resolve().parent.parent
MAP: Final = ROOT / "assets/map/county_palette.json"
DIR: Final = ROOT / "rust/crates/babylon-client/wiki-content/counties-wikipedia"
# The set in two files by state code, the last code of the first file being 29 (Missouri): the
# repository refuses one file over 1 MiB.
FIRST_HALF_ENDS: Final = "29"
OUTS: Final = (DIR / "counties-01-29.json", DIR / "counties-30-72.json")
# The FIPS-to-article mapping, kept so a rerun need not query Wikidata, which rate-limits.
MAPPING: Final = DIR / "articles.json"
# What an interrupted run has read so far; a rerun goes on from it, and a whole run removes it.
PARTIAL: Final = DIR / "counties.partial.json"
# Keeps the reads under Wikipedia's limit for a client that does not sign in.
PAUSE_SECONDS: Final = 10
# The most characters of a lead a page carries, unless its first sentence alone is longer.
LONGEST: Final = 700
# A full stop that ends a sentence: after a small letter, a digit or a closing mark, and not
# after a shortened word.
SENTENCE_END: Final = re.compile(
    r"(?<=[a-z0-9)\"\u201d]\.)(?<!\bSt\.)(?<!\bMt\.)(?<!\bFt\.)(?<!\bJr\.)(?<!\bSr\.)(?<!\bDr\.)"
    r"(?<!\bCo\.)(?<!\bNo\.)(?<!\bGen\.)(?<!\bCol\.)(?<!\bGov\.)(?<!\bCapt\.)(?<!\bLt\.) (?=[A-Z\"\u201c])"
)
# The most intro extracts the API returns for one request.
BATCH: Final = 20
AGENT: Final = "BabylonGame-wiki-import/1.0"
SPARQL: Final = (
    "SELECT ?fips ?article WHERE { ?item wdt:P882 ?fips . "
    "?article schema:about ?item ; schema:isPartOf <https://en.wikipedia.org/> . "
    "FILTER(STRLEN(?fips)=5) }"
)
# Where Wikidata gives no article, or more than one, for a county on the map.
CHOSEN: Final = {
    "72049": "Culebra,_Puerto_Rico",
    "51099": "King_George_County,_Virginia",
}


def fetch_json(url: str) -> dict[str, object]:
    """Read one JSON document, waiting out a rate limit and retrying a failed read."""
    if not url.startswith("https://"):
        raise ValueError(f"not an https address: {url}")
    request = urllib.request.Request(  # noqa: S310  (https only, checked above)
        url, headers={"User-Agent": AGENT, "Accept": "application/json"}
    )
    attempts = 8
    for attempt in range(attempts):
        try:
            with urllib.request.urlopen(request, timeout=60) as response:  # noqa: S310
                answer: dict[str, object] = json.load(response)
                return answer
        except urllib.error.HTTPError as error:
            if error.code not in (429, 500, 502, 503, 504) or attempt == attempts - 1:
                raise RuntimeError(f"failed to read {url}: HTTP {error.code}") from error
            wait = error.headers.get("Retry-After")
            time.sleep(float(wait) if wait and wait.isdigit() else 2**attempt)
        except (urllib.error.URLError, TimeoutError) as error:
            if attempt == attempts - 1:
                raise RuntimeError(f"failed to read {url}") from error
            time.sleep(2**attempt)
    raise AssertionError("unreachable")


def articles() -> dict[str, str]:
    """Each map county's FIPS code and the title of its English Wikipedia article.

    Reads the kept mapping when it covers every county on the map; else asks Wikidata and
    keeps the answer.
    """
    wanted = [county["fips"] for county in json.loads(MAP.read_text())["counties"]]
    if MAPPING.exists():
        kept: dict[str, str] = json.loads(MAPPING.read_text())
        if all(fips in kept for fips in wanted):
            return {fips: kept[fips] for fips in wanted}
    query = urllib.parse.urlencode({"query": SPARQL, "format": "json"})
    rows = fetch_json(f"https://query.wikidata.org/sparql?{query}")["results"]["bindings"]  # type: ignore[index]
    found: dict[str, set[str]] = {}
    for row in rows:
        title = urllib.parse.unquote(row["article"]["value"].rsplit("/", 1)[1])
        found.setdefault(row["fips"]["value"], set()).add(title)
    chosen: dict[str, str] = {}
    for fips in wanted:
        if fips in CHOSEN:
            chosen[fips] = CHOSEN[fips]
            continue
        titles = found.get(fips, set())
        if len(titles) != 1:
            raise RuntimeError(f"county {fips} has {len(titles)} articles: {sorted(titles)}")
        chosen[fips] = titles.pop()
    MAPPING.write_text(json.dumps(chosen, ensure_ascii=False, indent=1, sort_keys=True) + "\n")
    return chosen


def shorten(lead: str) -> str:
    """The lead's first whole sentences, up to ``LONGEST`` characters, without the empty
    brackets a removed pronunciation leaves."""
    text = " ".join(lead.split())
    text = re.sub(r"\(\s*[,;]\s*", "(", text)
    text = re.sub(r"\s*\(\s*\)", "", text)
    sentences = SENTENCE_END.split(text)
    kept = sentences[0]
    for sentence in sentences[1:]:
        if len(kept) + 1 + len(sentence) > LONGEST:
            break
        kept = f"{kept} {sentence}"
    return kept


def leads(titles: list[str]) -> dict[str, dict[str, str]]:
    """The article leads of up to ``BATCH`` titles, keyed by the title asked for."""
    query = urllib.parse.urlencode(
        {
            "action": "query",
            "format": "json",
            "formatversion": "2",
            "redirects": "1",
            "prop": "extracts|info|revisions",
            "exintro": "1",
            "explaintext": "1",
            "exlimit": "max",
            "inprop": "url",
            "rvprop": "ids",
            "titles": "|".join(titles),
            "maxlag": "5",
        }
    )
    answer: Any = fetch_json(f"https://en.wikipedia.org/w/api.php?{query}")
    if "query" not in answer or "continue" in answer:
        raise RuntimeError(f"incomplete answer for {titles}: {answer.get('error', 'continued')}")
    body = answer["query"]
    renamed = {
        step["from"]: step["to"]
        for kind in ("normalized", "redirects")
        for step in body.get(kind, [])
    }
    pages = {page["title"]: page for page in body["pages"]}
    found: dict[str, dict[str, str]] = {}
    for title in titles:
        final = title
        while final in renamed:
            final = renamed[final]
        page = pages[final]
        text = shorten(page.get("extract", ""))
        if not text:
            raise RuntimeError(f"article {title} has no lead text")
        found[title] = {
            "title": page["title"],
            "revision": str(page["revisions"][0]["revid"]),
            "url": page["canonicalurl"],
            "text": text,
        }
    return found


def write(counties: dict[str, dict[str, str]]) -> None:
    """Write the set in its two files, each naming its source, licence and changes."""
    first = {fips: lead for fips, lead in counties.items() if fips[:2] <= FIRST_HALF_ENDS}
    second = {fips: lead for fips, lead in counties.items() if fips[:2] > FIRST_HALF_ENDS}
    for path, part in zip(OUTS, (first, second), strict=True):
        document = {
            "source": "English Wikipedia, article leads via the MediaWiki action API",
            "licence": "CC BY-SA 4.0",
            "changes": "The lead is shortened to its first sentences and the empty brackets of "
            "removed pronunciations are dropped; framed by the game's own text on each page.",
            "counties": part,
        }
        path.write_text(json.dumps(document, ensure_ascii=False, indent=1, sort_keys=True) + "\n")


def main() -> int:
    chosen = articles()
    titles = sorted(set(chosen.values()))
    articles_read: dict[str, dict[str, str]] = (
        json.loads(PARTIAL.read_text()) if PARTIAL.exists() else {}
    )
    unread = [title for title in titles if title not in articles_read]
    for start in range(0, len(unread), BATCH):
        articles_read.update(leads(unread[start : start + BATCH]))
        PARTIAL.write_text(json.dumps(articles_read, ensure_ascii=False))
        print(f"{len(articles_read)} of {len(titles)} articles", flush=True)
        time.sleep(PAUSE_SECONDS)
    counties = {fips: articles_read[title] for fips, title in chosen.items()}
    write(counties)
    PARTIAL.unlink()
    print(f"wrote {len(counties)} counties to {DIR.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
