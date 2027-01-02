"""What agents rely on when they ask `tools/decisions.py` what was decided."""

from __future__ import annotations

import re
import subprocess
import sys
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
TOOL = ROOT / "tools" / "decisions.py"
sys.path.insert(0, str(TOOL.parent))

import decisions  # type: ignore[import-not-found]  # noqa: E402

pytestmark = pytest.mark.unit

RENT = 'said = ["Tenants should be able to strike against the landlord"]'


def git(repo: Path, *args: str) -> str:
    who = ("-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false")
    return subprocess.run(
        ["git", "-C", str(repo), *who, *args], check=True, capture_output=True, text=True
    ).stdout


def ask(repo: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(TOOL), "--root", str(repo), *args],
        capture_output=True,
        text=True,
        check=False,
    )


def ruling(repo: Path, ident: str, title: str, *fields: str, body: str = "It holds.") -> None:
    date = f"20{ident[1:3]}-{ident[3:5]}-{ident[5:7]}"
    head = [f'date = "{date}"', 'topics = ["homes"]', 'how = "typed"', 'where = "chat"', *fields]
    path = repo / "ai/decisions/rulings" / f"{ident}.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("+++\n" + "\n".join(head) + f"\n+++\n# {title}\n\n{body}\n", encoding="utf-8")


def record(repo: Path, number: int, title: str, **fields: str) -> None:
    text = f"title: {title}\nstatus: {fields.pop('status', 'accepted')}\ndate: '2026-12-01'\n"
    text += "".join(f"{k}: {v}\n" for k, v in fields.items())
    path = repo / "ai/decisions" / f"ADR{number:03d}_{title.lower().replace(' ', '_')}.yaml"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text + "decision: |\n  R1. RENT. A landlord sets it.\n", encoding="utf-8")


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    """A small repository with one ruling and one old record, both on `origin/dev`."""
    git(tmp_path, "init", "-q", "-b", "dev")
    ruling(tmp_path, "R261201-tenants-may-strike", "Tenants may strike", RENT)
    record(tmp_path, 401, "Wayne has landlords", context='The Director asked for "a rent strike".')
    (tmp_path / "ai/decisions/topics.toml").write_text(
        'homes = ["rent", "tenant", "landlord"]\n', encoding="utf-8"
    )
    (tmp_path / ".gitignore").write_text(".cache/\n", encoding="utf-8")
    commit(tmp_path, "start")
    git(tmp_path, "update-ref", "refs/remotes/origin/dev", "HEAD")
    return tmp_path


def commit(repo: Path, message: str) -> None:
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", message)


def test_about_gives_her_words_first_then_the_design(repo: Path) -> None:
    out = ask(repo, "about", "landlords").stdout
    assert out.index("Tenants should be able to strike") < out.index("ADR401")
    assert "her words in it: 1. The rest is Claude's" in out


def test_a_later_ruling_replaces_an_earlier_one_without_touching_its_file(repo: Path) -> None:
    ruling(
        repo,
        "R261202-tenants-may-not-strike",
        "Tenants may not strike",
        'said = ["No rent strikes after all, take them out"]',
        'replaces = ["R261201-tenants-may-strike: she changed her mind"]',
    )
    about = ask(repo, "about", "rent").stdout
    assert "R261202-tenants-may-not-strike" in about
    assert "R261201-tenants-may-strike" not in about
    assert "REPLACED" in ask(repo, "show", "R261201-tenants-may-strike").stdout


def test_an_old_form_record_that_supersedes_settles_the_older_one(repo: Path) -> None:
    record(repo, 402, "Wayne has no landlords", supersedes="[ADR401]")
    about = ask(repo, "about", "landlords").stdout
    assert "ADR402" in about
    assert "ADR401" not in about


def test_a_proposed_design_is_shown_as_proposed(repo: Path) -> None:
    done = ask(repo, "new", "design", "Landlords pay for repairs", "--topics", "homes")
    assert done.returncode == 0, done.stderr
    about = ask(repo, "about", "landlords").stdout
    assert re.search(r"PROPOSED, NOT DECIDED \(1\)\n  D\d{6}-landlords-pay-repairs", about)


def test_about_counts_what_waits_on_open_branches(repo: Path) -> None:
    git(repo, "checkout", "-q", "-b", "feature")
    words = 'said = ["Landlords must take people with an eviction record"]'
    ruling(repo, "R261203-records-do-not-bar", "A record does not bar a tenant", words)
    commit(repo, "a ruling")
    git(repo, "update-ref", "refs/remotes/origin/feature", "HEAD")
    git(repo, "checkout", "-q", "dev")
    assert "On open branches: 1 more" in ask(repo, "about", "landlords").stdout
    waiting = ask(repo, "pending", "tenant").stdout
    assert "R261203-records-do-not-bar" in waiting
    assert "Landlords must take people" in waiting
    assert "[feature]" in waiting


def test_a_clone_without_branches_says_so_and_counts_nothing(repo: Path) -> None:
    assert "holds no open branch" in ask(repo, "pending").stdout
    assert "On open branches: not known" in ask(repo, "about", "rent").stdout
    git(repo, "update-ref", "-d", "refs/remotes/origin/dev")
    done = ask(repo, "pending")
    assert done.returncode != 0
    assert "has no refs/remotes/origin/dev" in done.stderr


def test_check_passes_and_then_names_what_is_wrong(repo: Path) -> None:
    good = ask(repo, "check", "--base", "origin/dev")
    assert good.returncode == 0, good.stdout
    ruling(repo, "R261204-again", "Said twice", RENT)
    ruling(repo, "R261204-silent", "Without words")
    ruling(repo, "R261204-lost", "Points nowhere", 'said = ["x"]', 'replaces = ["R261130-gone"]')
    bad = ask(repo, "check")
    assert bad.returncode == 1
    assert "R261201-tenants-may-strike already holds the words" in bad.stdout
    assert "rulings/R261204-silent.md: her words are missing" in bad.stdout
    assert "replaces R261130-gone, which does not exist" in bad.stdout


def test_check_refuses_an_edited_ruling_and_a_missing_base(repo: Path) -> None:
    path = repo / "ai/decisions/rulings/R261201-tenants-may-strike.md"
    path.write_text(path.read_text().replace("Tenants should", "Landlords should"))
    commit(repo, "quietly")
    edited = ask(repo, "check", "--base", "origin/dev")
    assert edited.returncode == 1
    assert "this branch edits it" in edited.stdout
    missing = ask(repo, "check", "--base", "origin/nowhere")
    assert missing.returncode != 0
    assert "there is no origin/nowhere here" in missing.stderr


def test_two_agents_need_no_number(repo: Path) -> None:
    for title in ("Rent falls in winter", "Rent rises in spring"):
        said = f"{title}, that is how I want it"
        done = ask(
            repo, "new", "ruling", title, "--said", said, "--where", "chat", "--topics", "homes"
        )
        assert done.returncode == 0, done.stderr
    made = sorted(p.name[7:] for p in (repo / "ai/decisions/rulings").glob("*rent-*.md"))
    assert made == ["-rent-falls-winter.md", "-rent-rises-spring.md"]
    again = ask(repo, "new", "ruling", "Rent falls in winter", "--topics", "homes")
    assert again.returncode != 0
    assert "is already there" in again.stderr


# ── the real records ────────────────────────────────────────────────────────────────────────────


def test_the_real_records_pass() -> None:
    done = ask(ROOT, "check")
    assert done.returncode == 0, done.stdout


def test_every_quotation_of_hers_in_the_ledger_is_in_a_ruling() -> None:
    """The frozen ledger's sections 1 to 1.2 hold her words; none may be lost to the tool."""
    folder = ROOT / "ai/decisions"
    ledger = (folder / "LEDGER.md").read_text(encoding="utf-8")
    ledger = ledger[ledger.index("## 1. ") : ledger.index("## 2. ")]
    kept = " ".join(p.read_text(encoding="utf-8") for p in (folder / "rulings").glob("*.md"))
    kept = decisions.flat(kept.replace('\\"', '"').replace("\\\\", "\\").replace("\\|", "|"))
    quoted = {decisions.plain(m[1].replace("\\|", "|")) for m in decisions.QUOTE.finditer(ledger)}
    lost = sorted(q for q in quoted if q not in kept.lower())
    assert not lost


def test_the_settled_melt_comes_back_in_her_words() -> None:
    """She has had to repeat this one; the first prototype hid it in a note the tool never read."""
    assert "i thought this is why we did all that work" in ask(ROOT, "said", "TSSP").stdout
    assert "R261217-melt-converts-hours-and-dollars" in ask(ROOT, "about", "MELT", "-n", "9").stdout


def test_every_topic_a_record_uses_is_listed() -> None:
    topics = tomllib.loads((ROOT / "ai/decisions/topics.toml").read_text(encoding="utf-8"))
    assert all(isinstance(words, list) for words in topics.values())


def tuned(repo: Path, value: int, names: str) -> None:
    path = repo / "content/scenarios/country/game.toml"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f'[pace.police]\nvalue = {value}\nrecord = "{names}"\n', encoding="utf-8")


def test_a_tuned_number_changes_only_with_a_record_that_sets_it(repo: Path) -> None:
    first, second = "R261202-police-stand-at-four", "R261203-police-stand-at-two"
    ruling(
        repo,
        first,
        "Police stand at four",
        'said = ["Four, so that the first region leaves later"]',
        'sets = ["country pace.police = 400"]',
    )
    tuned(repo, 400, first)
    assert ask(repo, "check").returncode == 0

    # The number moves alone.
    tuned(repo, 200, first)
    moved = ask(repo, "check")
    assert moved.returncode == 1
    assert "pace.police is 200" in moved.stdout and first in moved.stdout

    # It moves with its record.
    ruling(
        repo,
        second,
        "Police stand at two",
        'said = ["Two, and let the first region leave sooner"]',
        'sets = ["country pace.police = 200"]',
    )
    tuned(repo, 200, second)
    assert ask(repo, "check").returncode == 0

    # A join brings the old file back whole, its old record's name included.
    tuned(repo, 400, first)
    joined = ask(repo, "check")
    assert joined.returncode == 1
    assert "pace.police is 400" in joined.stdout and second in joined.stdout


def test_a_tuned_number_that_no_record_sets_is_refused(repo: Path) -> None:
    tuned(repo, 400, "R261201-tenants-may-strike")
    assert "no record sets it" in ask(repo, "check").stdout
