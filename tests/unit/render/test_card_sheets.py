"""The sheets and sounds of the cards are the files their record names."""

from __future__ import annotations

import hashlib
import tomllib
from pathlib import Path

from PIL import Image

_ROOT = Path(__file__).resolve().parents[3]
_RECORD = tomllib.loads((_ROOT / "design/bevy-assets/cards/cards.toml").read_text())
_ART = tomllib.loads((_ROOT / "design/bevy-assets/manifest.toml").read_text())


def test_every_sheet_is_recorded_as_it_ships() -> None:
    shipped = {
        path.relative_to(_ROOT).as_posix() for path in (_ROOT / "assets/cards").glob("*.png")
    }
    assert {sheet["runtime"] for sheet in _RECORD["sheet"]} == shipped
    for sheet in _RECORD["sheet"]:
        path = _ROOT / sheet["runtime"]
        assert hashlib.sha256(path.read_bytes()).hexdigest() == sheet["sha256"], path
        with Image.open(path) as image:
            assert image.size == (sheet["width"], sheet["height"]), path
        assert (_ROOT / sheet["source"]).is_file()


def test_every_sound_is_recorded_as_it_ships() -> None:
    shipped = {
        path.relative_to(_ROOT).as_posix() for path in (_ROOT / "assets/cards").glob("*.ogg")
    }
    assert {sound["runtime"] for sound in _RECORD["sound"]} == shipped
    for sound in _RECORD["sound"]:
        path = _ROOT / sound["runtime"]
        assert hashlib.sha256(path.read_bytes()).hexdigest() == sound["sha256"], path
        assert (_ROOT / sound["source"]).is_file()


def test_every_picture_is_cut_from_art_whose_origin_is_recorded() -> None:
    recorded = {asset["runtime"]: asset["license"] for asset in _ART["asset"]}
    places = [print_["place"] for print_ in _RECORD["print"]]
    assert places == list(range(len(places)))
    for print_ in _RECORD["print"]:
        assert recorded[print_["cut_from"]] == _RECORD["license"], print_["card"]


def test_the_picture_of_each_end_of_a_strike_is_cut_from_art_whose_origin_is_recorded() -> None:
    recorded = {asset["runtime"]: asset["license"] for asset in _ART["asset"]}
    assert [end["ended"] for end in _RECORD["strike"]] == ["won", "lost"]
    for end in _RECORD["strike"]:
        assert recorded[end["cut_from"]] == _RECORD["license"], end["ended"]


def test_the_picture_of_each_end_of_a_vote_is_cut_from_art_whose_origin_is_recorded() -> None:
    recorded = {asset["runtime"]: asset["license"] for asset in _ART["asset"]}
    ends = ["seats-won", "seats-lost", "bill-won", "bill-lost"]
    assert [end["ended"] for end in _RECORD["vote"]] == ends
    for end in _RECORD["vote"]:
        assert recorded[end["cut_from"]] == _RECORD["license"], end["ended"]
