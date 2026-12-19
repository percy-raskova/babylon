"""Behavior contracts for the Wayne play-through record summary."""

from __future__ import annotations

import tools.wayne_playthrough_summary as summary

MEMBER = [0x4D, 0x17, 0xFB, 0x03] + [0] * 28


def _period(detentions: list[dict[str, object]]) -> dict[str, object]:
    return {"snapshot": {"view": {"meeting": {"detentions": detentions}}}}


def test_id_text_renders_a_byte_list_as_its_short_hex() -> None:
    assert summary.id_text(MEMBER) == "4d17fb03"


def test_id_text_keeps_a_text_id() -> None:
    assert summary.id_text("Member/7") == "Member/7"


def test_detentions_count_a_member_given_as_bytes() -> None:
    detention = {"member": MEMBER, "from_period": 28, "periods": 2, "answer": None}
    counts = summary.detention_counts([_period([detention]), _period([detention]), _period([])])
    assert counts == {("4d17fb03", 28, 2, "None"): 2}
