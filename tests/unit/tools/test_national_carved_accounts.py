"""Taking a trade of one material out of the accounts moves no total and leaves no trade paying more."""

from __future__ import annotations

import csv
import gzip
import json
import sys
from fractions import Fraction
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

import make_national_trade_accounts as accounts  # noqa: E402
import national_carved_accounts as carved  # noqa: E402

pytestmark = pytest.mark.unit


def read(path: Path) -> dict[tuple[str, str, str], int]:
    with gzip.open(path, "rt", encoding="utf-8", newline="") as handle:
        rows = csv.reader(handle)
        next(rows)
        return {(b, r, c): int(v) for b, r, c, _, v in rows if b in carved.BLOCKS}


BEFORE = read(accounts.ARTIFACT_OUT)
AFTER = read(carved.ARTIFACT_OUT)
ENTRY = json.loads(carved.CARVING.read_bytes())["carved"]["copper"]


def test_no_trade_pays_more_or_less_for_what_it_uses() -> None:
    buyers = {c for b, _, c in BEFORE if b == "use"}
    makers = {"extraction", "manufacturing", "capital_goods", "consumer_goods"}
    for buyer in sorted(buyers - makers):
        old = sum(v for (b, _, c), v in BEFORE.items() if b == "use" and c == buyer)
        new = sum(v for (b, _, c), v in AFTER.items() if b == "use" and c == buyer)
        assert old == new, buyer


def test_every_other_products_sales_stay() -> None:
    carved_from = {"extraction", "manufacturing", "capital_goods", "consumer_goods"}
    for product in sorted({r for b, r, _ in BEFORE if b == "use"} - carved_from):
        old = sum(v for (b, r, _), v in BEFORE.items() if b == "use" and r == product)
        new = sum(v for (b, r, _), v in AFTER.items() if b == "use" and r == product)
        assert old == new, product


def test_imports_are_the_published_part_of_what_is_used() -> None:
    made = AFTER[("supply", "copper", "commodity_output")]
    abroad = AFTER[("supply", "copper", "imports")]
    assert abs(Fraction(abroad, made + abroad) - Fraction(45, 100)) < Fraction(1, 10**6)


def test_a_2017_dollar_grows_by_price_and_tonnage() -> None:
    assert carved.scale_to_2024(ENTRY) == Fraction("431.8") / Fraction("285.4")
    twice = {**ENTRY, "apparent_consumption_kilotons": {"2017": 1, "2024": 2}}
    assert carved.scale_to_2024(twice) == 2 * carved.scale_to_2024(ENTRY)


def test_chips_flows_grow_each_by_its_own_figure() -> None:
    chips = json.loads(carved.CARVING.read_bytes())["carved"]["chips"]
    sales, imports, exports = carved.quantities(chips)
    # 2017, USD millions: imports 30324 less 2007 the makers bought for themselves; exports 23058.
    assert imports == carved.half_up(Fraction(28_317_000 * 81654, 53780))
    assert exports == carved.half_up(Fraction(23_058_000 * 64953, 47766))
    # Output 50455 less 4176 of their own chips, of which 2007 came from abroad.
    assert sales == carved.half_up(Fraction(48_286_000 * 49420, 27668)) + imports - exports
    assert AFTER[("supply", "chips", "imports")] == imports


def test_the_committed_table_is_what_the_tool_writes(tmp_path: Path) -> None:
    out = tmp_path / "accounts.csv.gz"
    carved.build(artifact_out=out, metadata_out=tmp_path / "accounts.metadata.json")
    assert out.read_bytes() == carved.ARTIFACT_OUT.read_bytes()


def test_iron_ore_is_the_surveys_own_tonnes_and_price() -> None:
    ore = json.loads(carved.CARVING.read_bytes())["carved"]["iron_ore"]
    sales, imports, exports = carved.quantities(ore)
    assert (imports, exports) == (3_100 * 1001 // 10, 10_500 * 1001 // 10)
    assert sales == 44_200 * 1001 // 10 + imports - exports
    # Every ton used at home goes to steel.
    used = {c: v for (b, r, c), v in AFTER.items() if b == "use" and r == "iron_ore" and v}
    assert set(used) == {"steel", "exports"}


def test_steel_grows_by_tonnes_and_price() -> None:
    steel = json.loads(carved.CARVING.read_bytes())["carved"]["steel"]
    _, imports, exports = carved.quantities(steel)
    # 37,400 of mill products came in, 7,442 of them to the mills themselves.
    grown = Fraction(29_958_000) * Fraction(262, 346) * Fraction(2910, 1874)
    assert imports == carved.half_up(grown)
    assert exports == carved.half_up(Fraction(12_251_000 * 80 * 2910, 95 * 1874))


def test_only_households_and_buyers_abroad_take_cars() -> None:
    used = {c for (b, r, c), v in AFTER.items() if b == "use" and r == "cars" and v}
    assert used == {"households", "exports"}
    needs = {r for (b, r, c), v in AFTER.items() if b == "use" and c == "cars" and v}
    assert {"steel", "copper", "chips"} <= needs


def test_the_mills_scrap_comes_from_metal_shops() -> None:
    steel = json.loads(carved.CARVING.read_bytes())["carved"]["steel"]
    made = Fraction(
        AFTER[("supply", "steel", "commodity_output")], carved.outside_output(steel) * 1000
    )
    bought = sum(
        carved.half_up(m["inputs"]["manufacturing"] * 1000 * made)
        + carved.half_up(m["scrap"]["manufacturing"] * 1000 * made)
        for m in steel["makers"].values()
    )
    assert AFTER[("use", "manufacturing", "steel")] == bought


def test_lithium_goes_to_car_plants_and_cobalt_to_machine_makers() -> None:
    entries = json.loads(carved.CARVING.read_bytes())["carved"]
    # Tonnes of carbonate at 11.8 thousand dollars; 5.323 of them hold one of lithium.
    net = Fraction(3_020 - 1_690) * Fraction(5_323, 1_000)
    flows = entries["lithium"]["flows_2024_usd_thousands"]
    assert flows == {
        "output": 6_500 * 118 // 10,
        "imports": carved.half_up(net * Fraction(118, 10)),
        "exports": 0,
    }
    # The Survey withholds the works' output and says that more than half of what is used comes from abroad.
    assert Fraction(1, 2) < Fraction(flows["imports"], flows["imports"] + flows["output"])
    for metal, buyer in (("lithium", "cars"), ("cobalt", "capital_goods")):
        used = {c for (b, r, c), v in AFTER.items() if b == "use" and r == metal and v}
        assert used == {buyer}


def test_a_metal_sold_among_another_trades_goods_leaves_that_trades_row() -> None:
    # Lithium carbonate is counted with chemicals; the works' own purchases and people leave extraction.
    sold = ("supply", "manufacturing", "imports")
    rest = sum(
        AFTER[("supply", trade, "imports")] for trade in ("lithium", "cobalt", "copper", "steel")
    )
    assert BEFORE[sold] - AFTER[sold] == rest
    assert AFTER[("jobs", "lithium", "jobs")] == 33
