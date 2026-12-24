"""ADR343's six criteria read from small play-through records and stoppage prints."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from tools import adr343_check as check

FIXTURES = Path("tests/fixtures/adr343")
PERIPHERY = {"india", "china"}
MONEY = "1000000"


def _abroad(breaks: int | None, close: int) -> dict[str, Any]:
    """The page of the world abroad as ``close`` left it: one region away since ``breaks``."""
    away = breaks is not None and breaks <= close
    loss = {"since": breaks, "open_grams": 9} if away else None
    return {"period": close, "regions": [{"loss": None}, {"loss": loss}]}


def _record(
    tmp_path: Path,
    counties: list[float],
    *,
    session: str = "adjusted/national-tick",
    policy: str = "hold",
    money: list[str] | None = None,
    periphery: list[float] | None = None,
    world: bool = True,
    receipts_match: bool = True,
    back: int = 5_000_000,
    out: int = 1_000_000,
    refused: int | None = None,
    breaks: int | None = None,
) -> Path:
    """A record whose opening is ``counties[0]`` and whose closes are the rest."""
    abroad = periphery or [100.0] * len(counties)
    opening: dict[str, Any] = {
        "kind": "opening",
        "session": session,
        "policy": policy,
        "money": MONEY,
        "people": {"counties": counties[0], "abroad": abroad[0]},
        "people_by_economy": {
            "counties": counties[0],
            "india": abroad[0] / 2,
            "china": abroad[0] / 2,
        },
    }
    lines = [json.dumps(opening)]
    for period, at_work in enumerate(counties[1:]):
        record: dict[str, Any] = {
            "kind": "period",
            "period": period,
            "committed": {"error": "refused"} if period == refused else {"tick": period + 1},
            "money_close": (money or [])[period] if money else MONEY,
            "people_close": {"counties": at_work},
            "people_by_economy_close": {
                "counties": at_work,
                "india": abroad[period + 1] / 2,
                "china": abroad[period + 1] / 2,
                "canada": 999.0,
            },
            "world_close": {
                "receipts_match": receipts_match,
                "hours": {"counties": "100", "india": "300", "canada": "50"},
                "wages_micros": {"counties": "1000", "india": "1000", "canada": "1000"},
                "owner_payouts_across": [
                    ["india", "counties", str(back)],
                    ["counties", "china", str(out)],
                    ["canada", "counties", "7"],
                ],
            }
            if world
            else None,
            "abroad": _abroad(breaks, period),
        }
        lines.append(json.dumps(record))
    lines.append(json.dumps({"kind": "final", "abroad": _abroad(breaks, len(counties) - 1)}))
    path = tmp_path / f"{session.replace('/', '_')}.jsonl"
    path.write_text("\n".join(lines) + "\n")
    return path


def _steady(periods: int = 52) -> list[float]:
    """A gentle dip that recovers: -2% over closes 1-3, back up by close 7, then flat."""
    series = [100.0, 99.0, 98.5, 98.0, 98.5, 99.0, 99.5, 99.8]
    return series + [99.8] * (periods + 1 - len(series))


def _evaluate(paths: list[Path], **kw: Any) -> dict[str, Any]:
    return check.evaluate(
        [check.load_record(p) for p in paths],
        periods=kw.pop("periods", 52),
        sessions_needed=kw.pop("sessions_needed", 1),
        periphery=PERIPHERY,
        **kw,
    )


def _row(report: dict[str, Any], number: int) -> dict[str, Any]:
    return next(r for r in report["criteria"] if r["criterion"] == number)


def test_a_steady_hold_run_passes_criteria_one_two_three_and_six(tmp_path: Path) -> None:
    report = _evaluate([_record(tmp_path, _steady())])
    assert [_row(report, n)["status"] for n in (1, 2, 3, 6)] == [check.PASS] * 4
    assert _row(report, 4)["status"] == check.NOT_MEASURED
    assert _row(report, 5)["status"] == check.NOT_MEASURED
    assert report["overall"] == check.PASS
    six = _row(report, 6)["detail"]["adjusted/national-tick"]
    assert six["hours_a_dollar_ratio"] == pytest.approx(3.0)
    assert six["payouts_periphery_to_counties_micros"] == 52 * 5_000_000


def test_money_that_changes_at_a_close_fails_criterion_one(tmp_path: Path) -> None:
    money = [MONEY] * 52
    money[9] = "999999"
    report = _evaluate([_record(tmp_path, _steady(), money=money)])
    assert _row(report, 1)["status"] == check.FAIL
    assert "first change at close 10" in _row(report, 1)["measured"]
    assert report["overall"] == check.FAIL


def test_a_turn_that_loses_seven_percent_fails_criterion_two(tmp_path: Path) -> None:
    series = _steady()
    series[3] = series[2] * 0.93
    report = _evaluate([_record(tmp_path, series)])
    assert _row(report, 2)["status"] == check.FAIL


def test_the_year_limit_reads_thirteen_closes_apart(tmp_path: Path) -> None:
    # Five 3.2% turns: no turn breaks 6%, but closes 0 to 13 lose 15.2%.
    series = [100.0, 96.8, 93.7, 90.7, 87.8, 85.0] + [84.8] * 47
    reading = check.pacing(series)
    assert reading["worst_turn"] > check.WORST_TURN
    assert reading["worst_year"] < check.WORST_YEAR
    assert _row(_evaluate([_record(tmp_path, series)]), 2)["status"] == check.FAIL


def _cliff(at: int) -> list[float]:
    """Steady until close ``at``, then a tenth of the jobs lost at each of four closes."""
    series = _steady()
    for close in range(at, len(series)):
        series[close] = 99.8 * 0.9 ** min(close - at + 1, 4)
    return series


def test_the_limits_hold_until_a_region_breaks_away(tmp_path: Path) -> None:
    row = _row(_evaluate([_record(tmp_path, _cliff(45), breaks=45)]), 2)
    assert row["status"] == check.PASS
    assert "broke away in close 45" in row["measured"]
    detail = row["detail"]["adjusted/national-tick"]
    assert detail["worst_turn"] > check.WORST_TURN
    assert detail["after_break"]["worst_turn"] == pytest.approx(-0.1)
    assert detail["after_break"]["worst_year"] < check.WORST_YEAR


def test_a_fall_before_the_break_still_fails(tmp_path: Path) -> None:
    row = _row(_evaluate([_record(tmp_path, _cliff(44), breaks=45)]), 2)
    assert row["status"] == check.FAIL
    assert _row(_evaluate([_record(tmp_path, _cliff(45))]), 2)["status"] == check.FAIL


def test_a_break_in_the_last_close_is_read_from_the_final_line(tmp_path: Path) -> None:
    record = check.load_record(_record(tmp_path, _steady(), breaks=52))
    assert record.first_break == 52


def test_an_early_break_leaves_no_year_to_judge(tmp_path: Path) -> None:
    row = _row(_evaluate([_record(tmp_path, _cliff(10), breaks=10)]), 2)
    assert row["status"] == check.PASS
    assert "worst 13 none yet" in row["measured"]


def test_a_one_way_slide_fails_criterion_three(tmp_path: Path) -> None:
    series = [100.0 - 0.5 * i for i in range(53)]
    row = _row(_evaluate([_record(tmp_path, series)]), 3)
    assert row["status"] == check.FAIL
    assert "regained" in row["measured"]


def test_a_fall_that_regains_too_little_fails_criterion_three(tmp_path: Path) -> None:
    series = [100.0, 96.0, 92.0, 92.5] + [92.5] * 49  # 8 down, 0.5 back: 6%
    assert _row(_evaluate([_record(tmp_path, series)]), 3)["status"] == check.FAIL


def test_a_run_where_someone_acts_cannot_answer_the_hold_criteria(tmp_path: Path) -> None:
    report = _evaluate([_record(tmp_path, _steady(), policy="organize-at")])
    assert [_row(report, n)["status"] for n in (2, 3, 6)] == [check.ERROR] * 3
    assert _row(report, 1)["status"] == check.PASS
    assert report["overall"] == check.ERROR


def test_a_short_run_is_an_error_not_a_pass(tmp_path: Path) -> None:
    report = _evaluate([_record(tmp_path, _steady(30))])
    assert _row(report, 1)["status"] == check.FAIL
    assert _row(report, 2)["status"] == check.ERROR
    assert "30 of 52 periods" in _row(report, 2)["measured"]


def test_a_refused_period_fails_criterion_one(tmp_path: Path) -> None:
    report = _evaluate([_record(tmp_path, _steady(), refused=20)])
    assert _row(report, 1)["status"] == check.FAIL
    assert _row(report, 2)["status"] == check.ERROR


def test_three_session_names_are_required(tmp_path: Path) -> None:
    paths = [_record(tmp_path, _steady(), session=f"adjusted/{n}") for n in ("a", "b")]
    report = _evaluate(paths, sessions_needed=3)
    assert _row(report, 2)["status"] == check.ERROR
    assert "2 of 3 session names" in _row(report, 2)["measured"]
    paths.append(_record(tmp_path, _steady(), session="adjusted/c"))
    assert _evaluate(paths, sessions_needed=3)["overall"] == check.PASS


def test_one_failing_session_fails_the_criterion(tmp_path: Path) -> None:
    good = _record(tmp_path, _steady(), session="adjusted/a")
    series = _steady()
    series[2] = series[1] * 0.9
    bad = _record(tmp_path, series, session="adjusted/b")
    row = _row(_evaluate([good, bad]), 2)
    assert row["status"] == check.FAIL
    assert row["detail"]["adjusted/a"]["status"] == check.PASS


def test_two_records_under_one_name_are_refused(tmp_path: Path) -> None:
    path = _record(tmp_path, _steady())
    with pytest.raises(ValueError, match="two records under one session name"):
        _evaluate([path, path])


def test_criterion_six_without_receipts_is_not_measured(tmp_path: Path) -> None:
    row = _row(_evaluate([_record(tmp_path, _steady(), world=False)]), 6)
    assert row["status"] == check.NOT_MEASURED
    assert "BABYLON_PLAYTHROUGH_WORLD=on" in row["measured"]


def test_receipts_that_differ_from_the_committed_ones_are_an_error(tmp_path: Path) -> None:
    row = _row(_evaluate([_record(tmp_path, _steady(), receipts_match=False)]), 6)
    assert row["status"] == check.ERROR


def test_profit_that_flows_out_more_than_back_fails_criterion_six(tmp_path: Path) -> None:
    row = _row(_evaluate([_record(tmp_path, _steady(), back=1, out=5)]), 6)
    assert row["status"] == check.FAIL


def test_a_periphery_that_collapses_fails_criterion_six(tmp_path: Path) -> None:
    abroad = [100.0] * 20 + [40.0] * 33
    row = _row(_evaluate([_record(tmp_path, _steady(), periphery=abroad)]), 6)
    assert row["status"] == check.FAIL
    assert "low 40%" in row["measured"]


def test_the_periphery_is_read_from_the_wages_abroad(tmp_path: Path) -> None:
    defines = tmp_path / "defines.toml"
    defines.write_text(
        "[counterpart.canada]\nwage_fraction_bps = 8333\n"
        "[counterpart.remaining_europe]\nwage_fraction_bps = 5000\n"
        "[counterpart.china]\nwage_fraction_bps = 4166\n"
        "[counterpart.india]\nwage_fraction_bps = 2083\n"
    )
    assert check.periphery_regions(defines) == {"china", "india"}


def test_the_game_s_wages_name_the_periphery() -> None:
    assert check.periphery_regions(check.DEFAULT_DEFINES) == {
        "russia",
        "mexico",
        "china",
        "west_asia_north_africa",
        "latin_america_caribbean",
        "remaining_asia_pacific",
        "india",
        "sub_saharan_africa",
    }


def _swinging_pair() -> tuple[check.StrikeRun, check.StrikeRun]:
    """The fixture's pair, where the goods its buyers get swing by 5% and its suppliers' output by 10%."""
    on = check.load_strike(FIXTURES / "strike_on.txt")
    off = check.load_strike(FIXTURES / "strike_off.txt")
    for run in (on, off):
        for period, row in run.periods.items():
            goods, output = (100_000, 10_000) if period % 2 else (105_000, 11_000)
            row["groups"]["buyers"]["bought_its_goods"] = goods
            row["groups"]["suppliers"]["made"] = output
    return on, off


def _at_strike(run: check.StrikeRun, group: str, figure: str, share: float) -> None:
    """Leave `share` of a group's figure at the second struck close."""
    figures = run.periods[7]["groups"][group]
    figures[figure] = round(figures[figure] * share)


def test_a_stoppage_that_moves_and_fades_passes_criterion_four() -> None:
    on, off = _swinging_pair()
    assert on.chosen == off.chosen == "ade115d9"
    assert on.periods[6]["struck"] is True
    assert on.periods[6]["groups"]["buyers"]["made"] == 400
    _at_strike(on, "buyers", "bought_its_goods", 0.7)
    _at_strike(on, "suppliers", "made", 0.6)
    row = check.criterion_4(on, off)
    assert row.status == check.PASS, row.measured
    assert row.detail["struck"] == [6, 7, 8]
    assert row.detail["swing"]["buyers"] == pytest.approx(0.05)
    assert "its buyers' output falls" in row.measured


@pytest.mark.parametrize(("goods", "output"), [(0.92, 0.6), (0.7, 0.92), (1.3, 0.6)])
def test_a_move_no_larger_than_the_normal_swing_fails_criterion_four(
    goods: float, output: float
) -> None:
    on, off = _swinging_pair()
    _at_strike(on, "buyers", "bought_its_goods", goods)
    _at_strike(on, "suppliers", "made", output)
    row = check.criterion_4(on, off)
    assert row.status == check.FAIL, row.measured


@pytest.mark.parametrize(
    ("group", "figure", "factors", "status"),
    [
        ("suppliers", "made", (1.2, 0.8, 1.0, 1.0), check.PASS),
        ("suppliers", "made", (1.2, 1.2, 1.1, 1.0), check.FAIL),
        ("buyers", "bought_its_goods", (1.04, 0.96, 1.0, 1.0), check.PASS),
        ("buyers", "bought_its_goods", (1.1, 0.9, 1.0, 1.0), check.FAIL),
    ],
)
def test_the_effect_fades_when_both_are_back_inside_their_normal_swing(
    group: str, figure: str, factors: tuple[float, ...], status: str
) -> None:
    on, off = _swinging_pair()
    _at_strike(on, "buyers", "bought_its_goods", 0.7)
    _at_strike(on, "suppliers", "made", 0.6)
    for period, factor in zip(sorted(on.periods)[-check.FADE_WINDOW :], factors, strict=True):
        before = off.periods[period]["groups"][group][figure]
        on.periods[period]["groups"][group][figure] = round(before * factor)
    row = check.criterion_4(on, off)
    assert row.status == status, row.measured


def test_stoppage_runs_that_chose_different_workplaces_are_an_error(tmp_path: Path) -> None:
    other = (FIXTURES / "strike_off.txt").read_text().replace("chosen ade115d9", "chosen 00000000")
    path = tmp_path / "off.log"
    path.write_text(other)
    row = check.criterion_4(check.load_strike(FIXTURES / "strike_on.txt"), check.load_strike(path))
    assert row.status == check.ERROR


def test_main_writes_the_table_and_the_json(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    run = _record(tmp_path, _steady())
    out_json = tmp_path / "report.json"
    out_md = tmp_path / "report.md"
    status = check.main(
        [
            "--run",
            str(run),
            "--min-sessions",
            "1",
            "--strike-on",
            str(FIXTURES / "strike_on.txt"),
            "--strike-off",
            str(FIXTURES / "strike_off.txt"),
            "--json-out",
            str(out_json),
            "--markdown-out",
            str(out_md),
        ]
    )
    assert status == 0
    report = json.loads(out_json.read_text())
    assert [r["status"] for r in report["criteria"]] == [
        check.PASS,
        check.PASS,
        check.PASS,
        check.PASS,
        check.NOT_MEASURED,
        check.PASS,
    ]
    table = out_md.read_text()
    assert "| 4 | It answers |" in table
    assert table in capsys.readouterr().out


def test_main_exits_one_when_a_criterion_fails(tmp_path: Path) -> None:
    series = [100.0 - 0.5 * i for i in range(53)]
    assert check.main(["--run", str(_record(tmp_path, series)), "--min-sessions", "1"]) == 1
