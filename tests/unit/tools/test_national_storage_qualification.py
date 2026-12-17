"""Independent storage budget, acknowledgment and restart evidence controls."""

import hashlib
import json
from copy import deepcopy
from pathlib import Path

import pytest
from tools.devtools.national_storage_qualification import (
    PackageClaim,
    Policy,
    Snapshot,
    evaluate,
    package_claim_from_headers,
)


def policy():
    return Policy.model_validate_json(
        (
            Path(__file__).resolve().parents[3] / "contracts/national_storage_qualification_v6.json"
        ).read_bytes()
    )


def snapshot(tick=0, size=100, relation=100, opening=True):
    h = "ab" * 32
    return {
        "stage": f"tick-{tick}",
        "database": "game",
        "campaign": "campaign",
        "server": "17.11",
        "database_bytes": size,
        "relations_columns": [
            "schema",
            "relation",
            "base_heap_all_forks_bytes",
            "base_index_bytes",
            "toast_heap_and_index_bytes",
            "total_bytes",
            "estimated_rows",
        ],
        "relations": [["babylon_state", "history", relation, 0, 0, relation, 1]],
        "acknowledged_markers": {
            n: {"count": tick, "maximum_resolve_tick": tick}
            for n in ["tick_commit", "material_tick_v3", "economic_journal_v1"]
        },
        "wal_lsn_container_wide": f"0/{tick + 100:X}",
        "bytea_columns_count_canonical_octets_column_storage_compression": {
            "history.bytes": [tick, tick * 32, tick * 20, ["pglz"]],
            **{
                "material_tick_v3." + name: [
                    tick,
                    tick
                    * {
                        "identity_bytes": 32,
                        "register_storage_bytes": 200,
                        "receipt_storage_bytes": 2300,
                        "lookup_delta_bytes": 190,
                    }[name],
                    tick * 20,
                    ["pglz"],
                ]
                for name in (
                    "identity_bytes",
                    "register_storage_bytes",
                    "receipt_storage_bytes",
                    "lookup_delta_bytes",
                )
            },
        },
        "county_geoids": [f"{i:05}" for i in range(3144)] if opening else [],
        "marker_and_encoded_package_hashes": [[i, h, h, h, h] for i in range(1, tick + 1)],
        "lookup_delta_hashes": [[i, h] for i in range(1, tick + 1)],
        "index_diagnostics_not_additional_totals": [],
        "actual_rust_storage_package_claims": [
            {
                "storage_layout": "period_local_lookup_v3",
                "state_storage_version": 4,
                "receipt_storage_version": 3,
                "tick": i,
                "register_storage_bytes": 200,
                "receipt_storage_bytes": 2300,
                "lookup_delta_bytes": 190,
                "total_storage_package_bytes": 2690,
                "canonical_register_bytes": 10000,
                "canonical_register_sha256": h,
                "canonical_receipt_bytes": 10000,
                "canonical_receipt_sha256": h,
                "receipt_period": i,
                "opening_register_sha256": h,
                "opening_lookup_entries": 100,
                "previous_lookup_chain_sha256": h,
                "lookup_chain_sha256": h,
                "state_lookup_entries": 101,
                "complete_lookup_entries": 102,
                "period_lookup_entries": 2,
                "lookup_packed_bytes": 70,
                "lookup_descriptor_bytes": 20,
                "lookup_descriptor_sha256": h,
                "state_period_lookup_entries": 1,
                "receipt_period_lookup_entries": 1,
                "claim_qualification": "Header claims authenticated by actual Rust cold-open; Python does not replace codec/canonical validation.",
            }
            for i in range(1, tick + 1)
        ],
    }


def run(ticks, reopens=None):
    return evaluate(
        policy(),
        Snapshot.model_validate(snapshot(opening=False)),
        Snapshot.model_validate(snapshot()),
        tuple(Snapshot.model_validate(s) for s in ticks),
        tuple(Snapshot.model_validate(s) for s in (ticks if reopens is None else reopens)),
    )


def test_short_run_is_incomplete_and_annualizes_exactly():
    r = run([snapshot(1, 101, 101)])
    assert r["status"] == "incomplete"
    assert r["annualized_growth_bytes"] == {"numerator": 13, "denominator": 1}
    assert r["twelve_tick_comparison_bytes"] == {"numerator": 12, "denominator": 1}


def test_positive_relation_growth_cannot_be_hidden_by_database_shrink():
    r = run([snapshot(1, 90, 40_000_101)])
    assert r["ticks"][0]["database_delta_bytes"] == -10
    assert r["ticks"][0]["charged_growth_bytes"] == 40_000_001
    assert r["status"] == "failed"


def test_positive_unattributed_growth_cannot_hide_behind_known_relation_shrink():
    item = snapshot(1, 40_000_051, 0)
    item["relations"].append(["babylon_meta", "new_history", 40_000_000, 0, 0, 40_000_000, 1])
    result = run([item])
    period = result["ticks"][0]
    assert period["charged_growth_bytes"] == 40_000_051
    assert period["unattributed_database_growth_bytes"] == 51
    assert not period["budget_passed"]
    assert result["status"] == "failed"


def test_recovery_allocation_cannot_hide_behind_committed_relation_shrink():
    committed = snapshot(1, 110, 110)
    reopened = snapshot(1, 110, 100)
    reopened["relations"].append(["babylon_meta", "recovery_history", 10, 0, 0, 10, 1])
    result = run([committed], [reopened])
    period = result["ticks"][0]
    assert period["charged_growth_bytes"] == 20
    assert period["restart_growth"]["database_delta_bytes"] == 0
    assert period["restart_growth"]["charged_growth_bytes"] == 10


@pytest.mark.parametrize("version", [1, 2, 3, 4, 5, 7])
def test_unsupported_storage_policy_versions_refuse(version):
    data = policy().model_dump()
    data["version"] = version
    with pytest.raises(ValueError):
        Policy.model_validate(data)


def test_storage_charge_method_cannot_change_with_an_unversioned_override():
    data = policy().model_dump()
    data["storage_charge_method"] = "maximum_net_or_parent_growth"
    with pytest.raises(ValueError):
        Policy.model_validate(data)


@pytest.mark.parametrize("growth,passed", [(40_000_000, True), (40_000_001, False)])
def test_canonical_development_budget_boundary(growth, passed):
    result = run([snapshot(1, 100 + growth, 100 + growth)])
    assert policy().maximum_tick_growth_bytes == 40_000_000
    assert result["ticks"][0]["budget_passed"] is passed
    assert result["status"] == ("incomplete" if passed else "failed")


def test_toast_is_in_parent_total_and_not_counted_twice():
    s = snapshot(1, 110, 110)
    s["relations"][0][2:6] = [80, 10, 20, 110]
    assert run([s])["ticks"][0]["charged_growth_bytes"] == 10


@pytest.mark.parametrize("mutation", ["gap", "marker", "roster", "hash", "bytea", "identity"])
def test_refuses_untrusted_or_changed_restart_evidence(mutation):
    a = snapshot(1, 101, 101)
    b = deepcopy(a)
    if mutation == "gap":
        a = snapshot(2, 101, 101)
        b = deepcopy(a)
    elif mutation == "marker":
        a["acknowledged_markers"]["tick_commit"]["count"] = 0
    elif mutation == "roster":
        b["county_geoids"][0] = "99999"
    elif mutation == "hash":
        b["marker_and_encoded_package_hashes"][0][1] = "cd" * 32
    elif mutation == "bytea":
        b["bytea_columns_count_canonical_octets_column_storage_compression"]["history.bytes"][
            1
        ] += 1
    else:
        b["database"] = "other"
    with pytest.raises(ValueError):
        run([a], [b])


def test_fifty_two_committed_reopened_ticks_qualify_and_duplicate_refuses():
    ticks = [snapshot(i, 100 + i, 100 + i) for i in range(1, 53)]
    assert run(ticks)["status"] == "qualified"
    with pytest.raises(ValueError):
        run([ticks[0], ticks[0]])


def test_missing_restart_is_incomplete_and_models_are_frozen():
    assert run([snapshot(1)], [])["status"] == "incomplete"
    with pytest.raises(ValueError):
        policy().county_count = 1


def test_fractional_annualization_does_not_round_or_use_twelve_ticks():
    r = run([snapshot(1, 101, 101), snapshot(2, 103, 103)])
    assert r["annualized_growth_bytes"] == {"numerator": 39, "denominator": 2}
    assert r["twelve_tick_comparison_bytes"] == {"numerator": 18, "denominator": 1}


def test_actual_rolling_year_growth_is_separate_from_short_run_projection():
    ticks = [snapshot(i, 100 + i * (i + 1) // 2, 100 + i * (i + 1) // 2) for i in range(1, 15)]
    assert run(ticks[:12])["rolling_model_year_growth"] == []
    result = run(ticks)
    assert result["rolling_model_year_growth"] == [
        {"first_tick": 1, "last_tick": 13, "charged_growth_bytes": 91},
        {"first_tick": 2, "last_tick": 14, "charged_growth_bytes": 104},
    ]
    assert result["annualized_growth_bytes"] == {"numerator": 195, "denominator": 2}


def test_cli_measurement_reports_failure_and_qualification_returns_nonzero(
    tmp_path, monkeypatch, capsys
):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    data = {
        "policy": policy().model_dump(),
        "baseline": snapshot(opening=False),
        "opening": snapshot(),
        "tick": snapshot(1, 40_000_101, 40_000_101),
        "reopen": snapshot(1, 40_000_101, 40_000_101),
    }
    for name, value in data.items():
        (tmp_path / name).write_text(json.dumps(value))
    args = [
        "measure",
        "--policy",
        str(tmp_path / "policy"),
        "--baseline",
        str(tmp_path / "baseline"),
        "--opening",
        str(tmp_path / "opening"),
        "--ticks",
        str(tmp_path / "tick"),
        "--reopens",
        str(tmp_path / "reopen"),
    ]
    monkeypatch.setattr(sys, "argv", args)
    assert main() == 0
    assert json.loads(capsys.readouterr().out)["status"] == "failed"
    monkeypatch.setattr(sys, "argv", [*args, "--qualify"])
    assert main() == 1


def test_missing_physical_bytes_and_policy_extra_refuse():
    p = policy().model_dump()
    p["unreviewed_budget"] = 1
    with pytest.raises(ValueError):
        Policy.model_validate(p)
    s = snapshot()
    s["relations"][0][5] = -1
    with pytest.raises(ValueError):
        Snapshot.model_validate(s)


def test_restart_storage_growth_is_charged_to_its_committed_tick():
    a = snapshot(1, 101, 101)
    b = snapshot(1, 40_000_101, 40_000_101)
    result = run([a], [b])
    assert result["ticks"][0]["charged_growth_bytes"] == 40_000_001
    assert result["status"] == "failed"


@pytest.mark.parametrize("value", [True, 1.0, "1"])
def test_policy_version_does_not_coerce_json_scalar_types(value):
    data = policy().model_dump()
    data["version"] = value
    with pytest.raises(ValueError):
        Policy.model_validate(data)


def test_unmarked_material_byte_rows_refuse():
    data = snapshot()
    data["bytea_columns_count_canonical_octets_column_storage_compression"][
        "material_tick_v3.register_storage_bytes"
    ][0] = 1
    with pytest.raises(ValueError, match="acknowledged markers"):
        Snapshot.model_validate(data)


def test_new_tick_cannot_rewrite_prior_reopened_authoritative_history():
    first = snapshot(1, 101, 101)
    second = snapshot(2, 102, 102)
    second["marker_and_encoded_package_hashes"][0][1] = "cd" * 32
    with pytest.raises(ValueError, match="previous authoritative tick hashes changed"):
        run([first, second], [first, deepcopy(second)])


def test_missing_lookup_digest_is_an_explicit_qualification_gap():
    ticks = [snapshot(i, 100 + i, 100 + i) for i in range(1, 53)]
    for item in ticks:
        del item["lookup_delta_hashes"]
    result = run(ticks)
    assert result["status"] == "incomplete"
    assert not result["lookup_delta_hashes_verified"]
    assert result["authentication_gaps"] == [
        "lookup_delta_bytes SHA-256 absent from recorder evidence"
    ]


def test_new_tick_cannot_drop_recorded_lookup_history():
    first = snapshot(1, 101, 101)
    second = snapshot(2, 102, 102)
    del second["lookup_delta_hashes"]
    with pytest.raises(ValueError, match="previous encoded package or lookup history changed"):
        run([first, second])


@pytest.mark.parametrize(
    "field,value",
    [
        ("tick", True),
        ("state_storage_version", 3),
        ("state_storage_version", 4.0),
        ("state_storage_version", "4"),
        ("state_storage_version", None),
        ("receipt_storage_version", 2),
        ("receipt_storage_version", 3.0),
        ("receipt_storage_version", "3"),
        ("receipt_storage_version", None),
        ("canonical_register_bytes", 1.5),
        ("complete_lookup_entries", 2**32),
        ("lookup_packed_bytes", 71),
        ("receipt_period", 2),
        ("total_storage_package_bytes", 1),
        ("register_storage_bytes", 1),
        ("canonical_receipt_sha256", "AA" * 32),
    ],
)
def test_package_claims_refuse_coercion_bounds_and_inconsistent_headers(field, value):
    item = snapshot(1)
    item["actual_rust_storage_package_claims"][0][field] = value
    with pytest.raises(ValueError):
        Snapshot.model_validate(item)


@pytest.mark.parametrize("evidence", ["encoded", "canonical", "lookup"])
def test_restart_authenticates_every_storage_and_canonical_history(evidence):
    original = snapshot(1)
    changed = deepcopy(original)
    if evidence == "encoded":
        changed["marker_and_encoded_package_hashes"][0][3] = "cd" * 32
    elif evidence == "canonical":
        changed["actual_rust_storage_package_claims"][0]["canonical_register_sha256"] = "cd" * 32
    else:
        changed["lookup_delta_hashes"][0][1] = "cd" * 32
    with pytest.raises(ValueError, match="restart changed"):
        run([original], [changed])


def test_encoded_history_cannot_change_while_canonical_hashes_remain_equal():
    first, second = snapshot(1), snapshot(2)
    second["marker_and_encoded_package_hashes"][0][3] = "cd" * 32
    with pytest.raises(ValueError, match="previous encoded package"):
        run([first, second])


def test_claim_lengths_must_equal_wire_column_totals():
    item = snapshot(1)
    item["bytea_columns_count_canonical_octets_column_storage_compression"][
        "material_tick_v3.lookup_delta_bytes"
    ][1] += 1
    with pytest.raises(ValueError, match="wire package lengths"):
        Snapshot.model_validate(item)


def test_old_raw_snapshot_and_unreviewed_claim_fields_refuse():
    item = snapshot(1)
    item["authoritative_hashes"] = item["marker_and_encoded_package_hashes"]
    with pytest.raises(ValueError):
        Snapshot.model_validate(item)
    del item["authoritative_hashes"]
    item["actual_rust_storage_package_claims"][0]["unreviewed"] = 1
    with pytest.raises(ValueError):
        Snapshot.model_validate(item)


def test_index_diagnostics_are_validated_but_never_added_to_parent_growth():
    item = snapshot(1, 110, 110)
    item["relations"][0][2:6] = [80, 10, 20, 110]
    item["index_diagnostics_not_additional_totals"] = [
        ["babylon_state", "history", "history_idx", 10]
    ]
    assert run([item])["ticks"][0]["charged_growth_bytes"] == 10
    item["index_diagnostics_not_additional_totals"][0][3] = 11
    with pytest.raises(ValueError, match="index diagnostics exceed"):
        Snapshot.model_validate(item)


def current_headers():
    opening, canonical, previous, packed_hash = [bytes([i]) * 32 for i in range(1, 5)]
    tick = (1).to_bytes(8, "big")
    chain = hashlib.sha256(
        b"BabylonPeriodLookupChainV1\0" + opening + tick + previous + packed_hash
    ).digest()
    state = (
        b"babylon.state-storage.v4\0"
        + opening
        + canonical
        + chain
        + (10000).to_bytes(8, "big")
        + (101).to_bytes(4, "big")
        + bytes(32)
        + (70).to_bytes(2, "big")
    )
    receipt = (
        b"BabylonReceiptStorageV3\0"
        + (10000).to_bytes(8, "big")
        + canonical
        + tick
        + (102).to_bytes(8, "big")
        + bytes(32)
    )
    lookup = (
        b"BabylonPeriodLookupV3\0"
        + (3).to_bytes(2, "big")
        + opening
        + tick
        + previous
        + (70).to_bytes(8, "big")
        + packed_hash
        + (20).to_bytes(8, "big")
        + bytes([5]) * 32
        + (7).to_bytes(8, "big")
    )
    return state, receipt, lookup


def test_collector_current_headers_bind_opening_period_chain_and_local_prefix():
    state, receipt, lookup = current_headers()
    claim = package_claim_from_headers(1, state, receipt, lookup, 200, 2300, len(lookup) + 7)
    assert claim.storage_layout == "period_local_lookup_v3"
    assert claim.state_storage_version == 4
    assert claim.receipt_storage_version == 3
    assert claim.lookup_descriptor_bytes == 20
    assert claim.lookup_descriptor_sha256 == "05" * 32
    assert claim.opening_lookup_entries == 100
    assert claim.state_period_lookup_entries == claim.receipt_period_lookup_entries == 1
    assert claim.canonical_register_bytes == claim.canonical_receipt_bytes == 10000


@pytest.mark.parametrize("fault", ["old", "truncated", "opening", "tick", "chain", "length"])
def test_collector_refuses_unsupported_or_inconsistent_header_claims(fault):
    state, receipt, lookup = current_headers()
    if fault == "old":
        state = state.replace(b"state-storage.v4", b"state-storage.v3")
    elif fault == "truncated":
        state = state[:-1]
    elif fault == "opening":
        offset = len(b"BabylonPeriodLookupV3\0") + 2
        lookup = lookup[:offset] + bytes([lookup[offset] ^ 1]) + lookup[offset + 1 :]
    elif fault == "tick":
        offset = len(b"BabylonPeriodLookupV3\0") + 34
        lookup = lookup[:offset] + (2).to_bytes(8, "big") + lookup[offset + 8 :]
    elif fault == "chain":
        offset = len(b"babylon.state-storage.v4\0") + 64
        state = state[:offset] + bytes([state[offset] ^ 1]) + state[offset + 1 :]
    else:
        lookup = lookup[:-8] + (8).to_bytes(8, "big")
    with pytest.raises(ValueError):
        package_claim_from_headers(1, state, receipt, lookup, 200, 2300, len(lookup) + 7)


@pytest.mark.parametrize(
    "field,value",
    [
        ("opening_register_sha256", "cd" * 32),
        ("previous_lookup_chain_sha256", "cd" * 32),
    ],
)
def test_independent_period_tables_preserve_opening_and_chain_authority(field, value):
    item = snapshot(2)
    item["actual_rust_storage_package_claims"][1][field] = value
    with pytest.raises(ValueError):
        Snapshot.model_validate(item)


def test_period_lookup_size_can_shrink_without_losing_the_opening_seed():
    item = snapshot(2)
    later = item["actual_rust_storage_package_claims"][1]
    later.update(
        state_lookup_entries=100,
        complete_lookup_entries=101,
        period_lookup_entries=1,
        lookup_packed_bytes=37,
        state_period_lookup_entries=0,
        receipt_period_lookup_entries=1,
    )
    Snapshot.model_validate(item)


@pytest.mark.parametrize(
    "fault",
    [
        "v2",
        "version",
        "descriptor_short",
        "descriptor_long",
        "count",
        "stored_size",
        "stored_bound",
    ],
)
def test_collector_v3_refuses_old_wrapper_and_malformed_descriptor_claims(fault):
    state, receipt, lookup = current_headers()
    size = len(lookup) + 7
    domain = len(b"BabylonPeriodLookupV3\0")
    if fault == "v2":
        lookup = lookup.replace(b"BabylonPeriodLookupV3", b"BabylonPeriodLookupV2")
    elif fault == "version":
        lookup = lookup[:domain] + (2).to_bytes(2, "big") + lookup[domain + 2 :]
    elif fault in ("descriptor_short", "descriptor_long"):
        length = 13 if fault == "descriptor_short" else 71
        offset = domain + 114
        lookup = lookup[:offset] + length.to_bytes(8, "big") + lookup[offset + 8 :]
    elif fault == "count":
        offset = domain + 74
        lookup = lookup[:offset] + (136).to_bytes(8, "big") + lookup[offset + 8 :]
    elif fault == "stored_size":
        size += 1
    else:
        size = 1_000_000_000 + 1_000_000_000 // 256 + 1025
    with pytest.raises(ValueError):
        package_claim_from_headers(1, state, receipt, lookup, 200, 2300, size)


@pytest.mark.parametrize(
    "version,field,maximum",
    [
        (3, "canonical_receipt_bytes", 1_006_175_097),
        (3, "receipt_storage_bytes", 1_006_177_392),
        (4, "canonical_receipt_bytes", 1_028_326_274),
        (4, "receipt_storage_bytes", 1_028_328_628),
        (5, "canonical_receipt_bytes", 1_028_326_274),
        (5, "receipt_storage_bytes", 1_028_328_628),
        # Format 23 gives up 250 canonical bytes so that its 46 family frames stay inside the stored bound.
        (6, "canonical_receipt_bytes", 1_028_326_024),
        (6, "receipt_storage_bytes", 1_028_328_628),
    ],
)
def test_current_receipt_cap_boundary(version, field, maximum):
    item = snapshot(1)
    claim = item["actual_rust_storage_package_claims"][0]
    claim["receipt_storage_version"] = version
    claim["receipt_storage_bytes"] = 2531 if version < 6 else 2826
    claim[field] = maximum
    claim["total_storage_package_bytes"] = claim["receipt_storage_bytes"] + 200 + 190
    PackageClaim.model_validate(claim)
    claim[field] += 1
    if field == "receipt_storage_bytes":
        claim["total_storage_package_bytes"] += 1
    with pytest.raises(ValueError, match="length exceeds"):
        PackageClaim.model_validate(claim)


def test_committed_storage_requires_projections_to_have_reached_the_same_period():
    item = snapshot(2)
    item["acknowledged_markers"]["economic_journal_v1"] = {"count": 1, "maximum_resolve_tick": 1}
    with pytest.raises(ValueError, match="economic journal coverage"):
        Snapshot.model_validate(item)


@pytest.mark.parametrize(("version", "families"), [(4, 39), (5, 41), (6, 46)])
def test_collector_extended_receipt_requires_complete_family_framing(version, families):
    state, receipt, lookup = current_headers()
    receipt = receipt.replace(
        b"BabylonReceiptStorageV3", f"BabylonReceiptStorageV{version}".encode()
    )
    minimum = len(b"BabylonReceiptStorageV4\0") + 88 + families * 59
    claim = package_claim_from_headers(1, state, receipt, lookup, 200, minimum, len(lookup) + 7)
    assert claim.receipt_storage_version == version
    with pytest.raises(ValueError, match="shorter"):
        package_claim_from_headers(1, state, receipt, lookup, 200, minimum - 1, len(lookup) + 7)


def test_collector_current_receipt_requires_complete_37_family_framing():
    state, receipt, lookup = current_headers()
    # Current receipts have 37 mandatory 59-byte storage family frames, including empty rows.
    minimum = len(b"BabylonReceiptStorageV3\0") + 88 + 37 * 59
    claim = package_claim_from_headers(1, state, receipt, lookup, 200, minimum, len(lookup) + 7)
    assert claim.receipt_storage_bytes == minimum
    with pytest.raises(ValueError, match="shorter than current header framing"):
        package_claim_from_headers(1, state, receipt, lookup, 200, minimum - 1, len(lookup) + 7)


def footprint_run(opening_size, growths, *, restart=True):
    total = opening_size
    ticks = []
    for tick, delta in enumerate(growths, 1):
        total += delta
        ticks.append(Snapshot.model_validate(snapshot(tick, total, total)))
    return evaluate(
        policy(),
        Snapshot.model_validate(snapshot(opening=False)),
        Snapshot.model_validate(snapshot(size=opening_size, relation=opening_size)),
        tuple(ticks),
        tuple(ticks) if restart else (),
    )


def test_large_opening_fails_long_save_without_failing_development_budget():
    result = footprint_run(10_000_000_001, [1])
    assert result["budget_passed"] is True
    assert result["status"] == "incomplete"
    footprint = result["save_footprint"]
    assert footprint["status"] == "failed"
    assert footprint["accumulated_charged_footprint_bytes"] == 10_000_000_002


@pytest.mark.parametrize("extra,passed", [(0, True), (1, False)])
def test_total_save_exact_ceiling_requires_real_horizon_and_restarts(extra, passed):
    result = footprint_run(10_000_000_000 - 325 + extra, [1] * 325)
    footprint = result["save_footprint"]
    assert footprint["budget_passed"] is passed
    assert footprint["status"] == ("qualified" if passed else "failed")
    assert footprint["accumulated_charged_footprint_bytes"] == 10_000_000_000 + extra
    assert result["budget_passed"] is True
    assert result["status"] == "qualified"


def test_short_save_or_missing_restart_cannot_be_qualified_by_projection():
    short = footprint_run(100, [1] * 52)
    assert short["status"] == "qualified"
    assert short["save_footprint"]["status"] == "incomplete"
    assert short["save_footprint"]["projections"][1]["projected_duration_ceiling_passed"] is True
    assert footprint_run(100, [1] * 325, restart=False)["save_footprint"]["status"] == "incomplete"


def test_increasing_average_updates_exact_projection_without_claiming_future_observation():
    first = footprint_run(100, [1])["save_footprint"]
    second_result = footprint_run(100, [1, 2])
    second = second_result["save_footprint"]
    assert first["projections"][1]["projected_total_bytes"] == {"numerator": 425, "denominator": 1}
    assert second["projections"][1]["projected_total_bytes"] == {
        "numerator": 1175,
        "denominator": 2,
    }
    assert [row["ticks"] for row in second["projections"]] == [130, 325, 650]
    assert second["accumulated_charged_footprint_bytes"] == 103
    assert second["observed_ticks"] == 2
    assert second["status"] == "incomplete"
    assert second_result["ticks"][0]["charged_growth_bytes"] == 1
    assert second_result["ticks"][1]["charged_growth_bytes"] == 2


def test_save_charge_keeps_growth_when_database_later_shrinks():
    result = run([snapshot(1, 110, 110), snapshot(2, 100, 110)])
    footprint = result["save_footprint"]
    assert footprint["observed_allocated_database_peak_bytes"] == 110
    assert footprint["cumulative_charged_tick_bytes"] == 10
    assert footprint["accumulated_charged_footprint_bytes"] == 110
    assert result["ticks"][1]["database_delta_bytes"] == -10


@pytest.mark.parametrize(
    "field,value",
    [
        ("maximum_total_save_bytes", 0),
        ("provisional_duration_years", 25.0),
        ("save_qualification_ticks", "325"),
    ],
)
def test_total_save_policy_is_exact_and_provisional(field, value):
    data = policy().model_dump()
    data[field] = value
    with pytest.raises(ValueError):
        Policy.model_validate(data)


@pytest.mark.parametrize("opening_size,ordinary_exit", [(100, 0), (10_000_000_001, 0)])
def test_cli_total_save_failure_and_short_horizon_have_separate_gates(
    tmp_path, monkeypatch, capsys, opening_size, ordinary_exit
):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    data = {
        "policy": policy().model_dump(),
        "baseline": snapshot(opening=False),
        "opening": snapshot(size=opening_size, relation=opening_size),
    }
    tick_paths = []
    for tick in range(1, 53):
        name = f"tick-{tick}"
        data[name] = snapshot(tick, opening_size + tick, opening_size + tick)
        tick_paths.append(str(tmp_path / name))
    for name, value in data.items():
        (tmp_path / name).write_text(json.dumps(value))
    args = [
        "measure",
        "--policy",
        str(tmp_path / "policy"),
        "--baseline",
        str(tmp_path / "baseline"),
        "--opening",
        str(tmp_path / "opening"),
        "--ticks",
        *tick_paths,
        "--reopens",
        *tick_paths,
    ]
    monkeypatch.setattr(sys, "argv", [*args, "--qualify"])
    assert main() == ordinary_exit
    capsys.readouterr()
    monkeypatch.setattr(sys, "argv", [*args, "--qualify-save"])
    assert main() == 1
    result = json.loads(capsys.readouterr().out)
    assert result["save_footprint"]["status"] == (
        "failed" if opening_size > 10_000_000_000 else "incomplete"
    )


def test_projection_twenty_gb_concern_does_not_fail_observed_short_save():
    result = footprint_run(9_999_999_900, [23_000_000])
    # Use a small opening for projection-only concern; this first case is an observed deficit.
    assert result["status"] == "incomplete"
    assert result["save_footprint"]["status"] == "failed"
    result = footprint_run(100, [23_000_000])
    comparison = result["save_footprint"]["projections"][2]
    assert comparison["projected_duration_ceiling_passed"] is None
    assert comparison["projected_twenty_gb_boundary_reached"] is False
    # A high opening can produce a future >20GB projection while current bytes still fit.
    result = footprint_run(5_100_000_000, [23_000_000])
    comparison = result["save_footprint"]["projections"][2]
    assert comparison["projected_twenty_gb_boundary_reached"] is True
    assert result["status"] == "incomplete"


@pytest.mark.parametrize(
    "growth,target_met", [(23_000_000, True), (23_000_001, False), (40_000_000, False)]
)
def test_optimization_target_does_not_fail_development(growth, target_met):
    result = run([snapshot(1, 100 + growth, 100 + growth)])
    assert policy().optimization_tick_growth_bytes == 23_000_000
    assert result["ticks"][0]["optimization_target_met"] is target_met
    assert result["optimization_target_met"] is target_met
    assert result["budget_passed"] is True
    assert result["status"] == "incomplete"


def configured(**changes):
    return Policy.model_validate({**policy().model_dump(), **changes})


def timings(count=2, advance=90_000_000_000, cold=100_000_000_000):
    from tools.devtools.national_storage_qualification import NativeTimings

    return NativeTimings.model_validate(
        {
            "version": 2,
            "source": "authoritative_native_instants_v2",
            "clock": "monotonic",
            "campaign": "00000000-0000-0000-0000-000000000001",
            "advances": [{"tick": n, "elapsed_ns": advance} for n in range(1, count + 1)],
            "cold_reopens": [{"tick": n, "elapsed_ns": cold} for n in range(1, count + 1)],
            "archive_catchups": [],
            "production_reads": [],
            "run": {
                "periods": count,
                "elapsed_ns": (advance + cold) * count,
                "compilation_included": False,
            },
        }
    )


def timing_result(p=None, t=None):
    from tools.devtools.national_storage_qualification import evaluate_timings

    t = t or timings()
    snapshots = tuple(
        Snapshot.model_validate({**snapshot(n), "campaign": t.campaign})
        for n in range(1, t.run.periods + 1)
    )
    return evaluate_timings(p or policy(), t, snapshots, snapshots)


@pytest.mark.parametrize("value", [0, -1, True, 1.0, "40", 2**63])
def test_configurable_limits_are_strict_positive_integers(value):
    for field in (
        "maximum_tick_growth_bytes",
        "maximum_advance_p95_seconds",
        "maximum_focused_control_seconds",
    ):
        with pytest.raises(ValueError):
            configured(**{field: value})


def test_configurable_policy_preserves_hard_geography_and_horizon():
    assert (
        configured(
            maximum_tick_growth_bytes=50_000_000, maximum_total_save_bytes=20_000_000_000
        ).maximum_total_save_bytes
        == 20_000_000_000
    )
    assert (
        configured(
            provisional_duration_years=26, save_qualification_ticks=338
        ).save_qualification_ticks
        == 338
    )
    for changes in (
        {"p95_minimum_samples": 1},
        {"county_count": 1},
        {"qualification_ticks": 2},
        {"model_year_ticks": 12},
        {"save_qualification_ticks": 326},
        {"optimization_tick_growth_bytes": 40_000_001},
    ):
        with pytest.raises(ValueError):
            configured(**changes)


def test_save_projection_includes_the_configured_duration():
    p = configured(provisional_duration_years=26, save_qualification_ticks=338)
    opening = Snapshot.model_validate(snapshot())
    tick = Snapshot.model_validate(snapshot(1, 101, 101))
    result = evaluate(p, opening, opening, (tick,), (tick,))
    projections = result["save_footprint"]["projections"]
    assert [row["years"] for row in projections] == [10, 25, 26, 50]
    configured_row = next(row for row in projections if row["years"] == 26)
    assert configured_row["ticks"] == 338
    assert configured_row["projected_total_bytes"] == {"numerator": 438, "denominator": 1}
    assert configured_row["projected_duration_ceiling_passed"] is True
    assert result["save_footprint"]["status"] == "incomplete"


def test_single_timing_sample_cannot_claim_p95_or_ui():
    result = timing_result(t=timings(1))
    assert result["empirical_p95_ns"] is None
    assert result["status"] == "incomplete"
    assert result["individual_advance_compliance"] is True
    assert result["ui_responsiveness"].startswith("unqualified")


def test_nearest_rank_and_cold_exact_thresholds():
    assert (
        timing_result(configured(p95_minimum_samples=2), timings(2, 120_000_000_000))["p95_status"]
        == "qualified"
    )
    assert (
        timing_result(configured(p95_minimum_samples=2), timings(2, 120_000_000_001))["status"]
        == "failed"
    )
    assert timing_result(t=timings(2, cold=180_000_000_000))["cold_open_status"] == "failed"
    assert timing_result(t=timings(2, cold=179_999_999_999))["cold_open_status"] == "qualified"


def test_exact_empirical_p95_is_not_maximum_or_interpolated():
    from tools.devtools.national_storage_qualification import NativeTimings

    data = timings(20).model_dump()
    for index, row in enumerate(data["advances"]):
        row["elapsed_ns"] = index + 1
    result = timing_result(configured(p95_minimum_samples=2), NativeTimings.model_validate(data))
    assert result["empirical_p95_ns"] == 19


def test_missing_reopen_and_advisory_duration_cannot_fabricate_proof():
    from tools.devtools.national_storage_qualification import NativeTimings, evaluate_timings

    data = timings(2).model_dump()
    data["cold_reopens"] = ()
    t = NativeTimings.model_validate(data)
    rows = tuple(Snapshot.model_validate({**snapshot(n), "campaign": t.campaign}) for n in (1, 2))
    assert (
        evaluate_timings(configured(p95_minimum_samples=2), t, rows, ())["status"] == "incomplete"
    )
    t = timings(52)
    result = timing_result(configured(preferred_qualification_seconds=1), t)
    assert result["status"] == "qualified"
    assert result["full_qualification_duration_preference_met"] is False


@pytest.mark.parametrize(
    "mutation", ["campaign", "tick", "negative", "bool", "compile", "too_short"]
)
def test_native_timing_provenance_and_shape_refuse(mutation):
    from tools.devtools.national_storage_qualification import NativeTimings

    data = timings().model_dump()
    if mutation == "campaign":
        data["campaign"] = "not-a-uuid"
    if mutation == "tick":
        data["advances"][0]["tick"] = 2
    if mutation == "negative":
        data["advances"][0]["elapsed_ns"] = -1
    if mutation == "bool":
        data["advances"][0]["elapsed_ns"] = True
    if mutation == "compile":
        data["run"]["compilation_included"] = True
    if mutation == "too_short":
        data["run"]["elapsed_ns"] = 0
    with pytest.raises(ValueError):
        NativeTimings.model_validate(data)


@pytest.mark.parametrize("time,passed", [("59.999999999", True), ("60", False)])
def test_focused_control_exact_duration(tmp_path, time, passed):
    from tools.devtools.national_storage_qualification import evaluate_focused

    path = tmp_path / "controls.xml"
    path.write_text(
        f'<testsuite><testcase classname="suite" name="control" time="{time}"/></testsuite>'
    )
    result = evaluate_focused(policy(), path)
    assert result["status"] == ("qualified" if passed else "failed")
    assert result["junit_sha256"] == hashlib.sha256(path.read_bytes()).hexdigest()


@pytest.mark.parametrize(
    "body",
    [
        '<testcase classname="s" name="n"/>',
        '<testcase classname="s" name="n" time="NaN"/>',
        '<testcase classname="s" name="n" time="-1"/>',
        '<testcase classname="s" name="n" time="0.0000000001"/>',
        '<testcase classname="s" name="n" time="1"><skipped/></testcase>',
        '<testcase classname="s" name="n" time="1"/><testcase classname="s" name="n" time="1"/>',
    ],
)
def test_focused_malformed_or_nonexecuted_evidence_refuses(tmp_path, body):
    from tools.devtools.national_storage_qualification import evaluate_focused

    path = tmp_path / "controls.xml"
    path.write_text(f"<testsuite>{body}</testsuite>")
    with pytest.raises(ValueError):
        evaluate_focused(policy(), path)


def test_actual_failed_control_cannot_qualify(tmp_path):
    from tools.devtools.national_storage_qualification import evaluate_focused

    path = tmp_path / "controls.xml"
    path.write_text(
        '<testsuite><testcase classname="s" name="n" time="1"><failure/></testcase></testsuite>'
    )
    assert evaluate_focused(policy(), path)["status"] == "failed"


def test_smoke_boundary_and_configurable_limits():
    from tools.devtools.national_storage_qualification import NativeTimings

    data = timings().model_dump()
    data["run"]["elapsed_ns"] = 900_000_000_000
    assert timing_result(t=NativeTimings.model_validate(data))["smoke_status"] == "qualified"
    data["run"]["elapsed_ns"] += 1
    assert timing_result(t=NativeTimings.model_validate(data))["status"] == "failed"
    assert (
        timing_result(
            configured(maximum_routine_smoke_seconds=901), NativeTimings.model_validate(data)
        )["smoke_status"]
        == "qualified"
    )


def test_timing_campaign_and_reopen_evidence_must_match():
    from tools.devtools.national_storage_qualification import evaluate_timings

    t = timings()
    wrong = tuple(Snapshot.model_validate(snapshot(n)) for n in (1, 2))
    with pytest.raises(ValueError):
        evaluate_timings(policy(), t, wrong, wrong)
    right = tuple(Snapshot.model_validate({**snapshot(n), "campaign": t.campaign}) for n in (1, 2))
    with pytest.raises(ValueError):
        evaluate_timings(policy(), t, right, right[:1])


def test_policy_validation_and_focused_cli_need_no_database_inputs(tmp_path, monkeypatch, capsys):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    selected = tmp_path / "policy.json"
    selected.write_text(json.dumps(policy().model_dump()))
    monkeypatch.setattr(sys, "argv", ["measure", "--validate-policy", "--policy", str(selected)])
    assert main() == 0
    assert json.loads(capsys.readouterr().out)["policy"]["maximum_tick_growth_bytes"] == 40_000_000
    junit = tmp_path / "controls.xml"
    junit.write_text('<testsuite><testcase classname="s" name="n" time="1"/></testsuite>')
    monkeypatch.setattr(
        sys,
        "argv",
        ["measure", "--policy", str(selected), "--focused-junit", str(junit), "--qualify-focused"],
    )
    assert main() == 0
    assert json.loads(capsys.readouterr().out)["status"] == "qualified"


def test_junit_document_type_refuses_without_entity_expansion(tmp_path):
    from tools.devtools.national_storage_qualification import evaluate_focused

    p = tmp_path / "controls.xml"
    p.write_text(
        '<!DOCTYPE testsuite [<!ENTITY secret "fake">]><testsuite><testcase classname="s" name="n" time="1"/></testsuite>'
    )
    with pytest.raises(ValueError):
        evaluate_focused(policy(), p)


@pytest.mark.parametrize(
    "body", ['{"budget":1,"budget":2}', '{"nested":{"tick":1,"tick":2}}', '{"time":NaN}']
)
def test_authoritative_json_rejects_duplicate_or_nonfinite_keys(tmp_path, body):
    from tools.devtools.national_storage_qualification import strict_json

    path = tmp_path / "evidence.json"
    path.write_text(body)
    with pytest.raises(ValueError):
        strict_json(path)


@pytest.mark.parametrize(
    "value", ["1e-999999999", "1e999999999", "9223372036.854775808", "0.0000000001"]
)
def test_junit_exponents_refuse_without_unbounded_denominator(value):
    from tools.devtools.national_storage_qualification import exact_testcase_nanoseconds

    with pytest.raises(ValueError):
        exact_testcase_nanoseconds(value)


@pytest.mark.parametrize(
    "value,expected",
    [
        ("1.0000000000000000000000000000000000000000", 1_000_000_000),
        ("0e-999999999", 0),
        ("0.0000000010000000000000", 1),
        ("9223372036.8547758070000", 2**63 - 1),
    ],
)
def test_junit_trailing_zero_exact_values_remain_valid(value, expected):
    from tools.devtools.national_storage_qualification import exact_testcase_nanoseconds

    assert exact_testcase_nanoseconds(value) == expected


@pytest.mark.parametrize("failure", ["failure", "error"])
def test_junit_failure_cannot_hide_behind_skipped(tmp_path, failure):
    from tools.devtools.national_storage_qualification import evaluate_focused

    path = tmp_path / "controls.xml"
    path.write_text(
        f'<testsuite><testcase classname="s" name="n" time="1"><skipped/><{failure}/></testcase><testcase classname="s" name="other" time="1"/></testsuite>'
    )
    with pytest.raises(ValueError):
        evaluate_focused(policy(), path)


def test_cli_no_reopen_evidence_reports_incomplete(tmp_path, monkeypatch, capsys):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    data = {
        "policy": policy().model_dump(),
        "baseline": snapshot(opening=False),
        "opening": snapshot(),
        "tick": snapshot(1, 101, 101),
    }
    for name, value in data.items():
        (tmp_path / name).write_text(json.dumps(value))
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "measure",
            "--policy",
            str(tmp_path / "policy"),
            "--baseline",
            str(tmp_path / "baseline"),
            "--opening",
            str(tmp_path / "opening"),
            "--ticks",
            str(tmp_path / "tick"),
            "--qualify",
        ],
    )
    assert main() == 1
    report = json.loads(capsys.readouterr().out)
    assert report["status"] == "incomplete"
    assert report["restart_verified_ticks"] == 0


@pytest.mark.parametrize("target", ["policy", "tick", "timing"])
def test_cli_authoritative_inputs_refuse_duplicate_json(tmp_path, monkeypatch, capsys, target):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    t = timings(1)
    data = {
        "policy": policy().model_dump(),
        "baseline": {**snapshot(opening=False), "campaign": t.campaign},
        "opening": {**snapshot(), "campaign": t.campaign},
        "tick": {**snapshot(1, 101, 101), "campaign": t.campaign},
        "timing": t.model_dump(),
    }
    for name, value in data.items():
        text = json.dumps(value)
        if name == target:
            key = (
                "maximum_tick_growth_bytes"
                if target == "policy"
                else ("campaign" if target == "tick" else "version")
            )
            text = text[:-1] + f', "{key}": {json.dumps(value[key])}' + "}"
        (tmp_path / name).write_text(text)
    monkeypatch.setattr(
        sys,
        "argv",
        [
            "measure",
            "--policy",
            str(tmp_path / "policy"),
            "--baseline",
            str(tmp_path / "baseline"),
            "--opening",
            str(tmp_path / "opening"),
            "--ticks",
            str(tmp_path / "tick"),
            "--reopens",
            str(tmp_path / "tick"),
            "--timings",
            str(tmp_path / "timing"),
        ],
    )
    with pytest.raises(SystemExit) as refused:
        main()
    assert refused.value.code == 2
    assert "duplicate JSON key" in capsys.readouterr().err


def smoke_evidence(count=2, growth=1, missing_recovery=False, lookup_gap=False, timing=None):
    from tools.devtools.national_storage_qualification import NativeTimings

    t = timing or timings(count)
    if missing_recovery:
        data = t.model_dump()
        data["cold_reopens"] = ()
        t = NativeTimings.model_validate(data)
    baseline = {**snapshot(opening=False), "campaign": t.campaign}
    opening = {**snapshot(), "campaign": t.campaign}
    ticks = []
    for n in range(1, count + 1):
        row = {**snapshot(n, 100 + n * growth, 100 + n * growth), "campaign": t.campaign}
        if lookup_gap:
            row.pop("lookup_delta_hashes")
        ticks.append(row)
    reopens = [] if missing_recovery else ticks
    storage = evaluate(
        policy(),
        Snapshot.model_validate(baseline),
        Snapshot.model_validate(opening),
        tuple(Snapshot.model_validate(row) for row in ticks),
        tuple(Snapshot.model_validate(row) for row in reopens),
    )
    return storage, t, baseline, opening, ticks, reopens


def smoke_result(p=None, **kwargs):
    from tools.devtools.national_storage_qualification import evaluate_smoke, evaluate_timings

    p = p or policy()
    storage, timing, _, _, ticks, reopens = smoke_evidence(**kwargs)
    report = evaluate_timings(
        p,
        timing,
        tuple(Snapshot.model_validate(row) for row in ticks),
        tuple(Snapshot.model_validate(row) for row in reopens),
    )
    return evaluate_smoke(p, storage, report)


def test_two_period_smoke_qualifies_without_full_storage_or_p95_claim():
    result = smoke_result()
    assert result["status"] == "qualified"
    assert result["full_storage_status"] == "incomplete"
    assert result["full_timing_status"] == "incomplete"


@pytest.mark.parametrize("count", [1, 3])
def test_smoke_requires_exact_configured_period_count(count):
    assert smoke_result(count=count)["status"] == "incomplete"
    assert smoke_result(configured(routine_smoke_periods=3), count=3)["status"] == "qualified"


@pytest.mark.parametrize("defect", ["recovery", "lookup", "timing"])
def test_missing_smoke_evidence_never_qualifies(defect):
    from tools.devtools.national_storage_qualification import evaluate_smoke

    if defect == "timing":
        storage, *_ = smoke_evidence()
        result = evaluate_smoke(policy(), storage, {"status": "incomplete"})
    else:
        result = smoke_result(missing_recovery=defect == "recovery", lookup_gap=defect == "lookup")
    assert result["status"] == "incomplete"


@pytest.mark.parametrize("growth,passed", [(40_000_000, True), (40_000_001, False)])
def test_smoke_development_budget_boundary(growth, passed):
    assert smoke_result(growth=growth)["status"] == ("qualified" if passed else "failed")


@pytest.mark.parametrize("advance,passed", [(120_000_000_000, True), (120_000_000_001, False)])
def test_smoke_observed_advance_limit_is_enforced_without_p95_claim(advance, passed):
    result = smoke_result(timing=timings(2, advance=advance))
    assert result["status"] == ("qualified" if passed else "failed")
    assert result["full_timing_status"] == "incomplete"


def test_smoke_cold_and_whole_duration_are_hard_limits():
    from tools.devtools.national_storage_qualification import NativeTimings

    assert smoke_result(timing=timings(2, cold=180_000_000_000))["status"] == "failed"
    data = timings().model_dump()
    data["run"]["elapsed_ns"] = 900_000_000_001
    assert smoke_result(timing=NativeTimings.model_validate(data))["status"] == "failed"


@pytest.mark.parametrize(
    "defect,exit_code", [(None, 0), ("recovery", 1), ("timing", 1), ("budget", 1)]
)
def test_cli_smoke_gate_separates_short_run_acceptance(
    tmp_path, monkeypatch, capsys, defect, exit_code
):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    _storage, timing, baseline, opening, ticks, reopens = smoke_evidence(
        missing_recovery=defect == "recovery", growth=40_000_001 if defect == "budget" else 1
    )
    values = {
        "policy": policy().model_dump(),
        "baseline": baseline,
        "opening": opening,
        "timing": timing.model_dump(),
    }
    values.update({f"tick-{n}": row for n, row in enumerate(ticks, 1)})
    for name, value in values.items():
        (tmp_path / name).write_text(json.dumps(value))
    args = [
        "measure",
        "--policy",
        str(tmp_path / "policy"),
        "--baseline",
        str(tmp_path / "baseline"),
        "--opening",
        str(tmp_path / "opening"),
        "--ticks",
        *[str(tmp_path / f"tick-{n}") for n in range(1, 3)],
        "--qualify-smoke",
    ]
    if reopens:
        args.extend(["--reopens", *[str(tmp_path / f"tick-{n}") for n in range(1, 3)]])
    if defect != "timing":
        args.extend(["--timings", str(tmp_path / "timing")])
    monkeypatch.setattr(sys, "argv", args)
    assert main() == exit_code
    result = json.loads(capsys.readouterr().out)
    assert result["development_smoke"]["status"] == (
        "qualified" if defect is None else ("failed" if defect == "budget" else "incomplete")
    )
    if defect is None:
        assert result["status"] == "incomplete"
        assert result["timings"]["p95_status"] == "incomplete"


@pytest.mark.parametrize(
    "extra",
    [
        ["--qualify"],
        ["--qualify-smoke"],
        ["--qualify-timing"],
        ["--qualify-save"],
        ["--qualify-focused"],
        ["--baseline", "unused"],
        ["--opening", "unused"],
        ["--ticks", "unused"],
        ["--reopens"],
        ["--timings", "unused"],
        ["--focused-junit", "unused"],
    ],
)
def test_validation_only_refuses_ignored_acceptance_or_evidence(
    tmp_path, monkeypatch, capsys, extra
):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    selected = tmp_path / "policy.json"
    selected.write_text(json.dumps(policy().model_dump()))
    monkeypatch.setattr(
        sys, "argv", ["measure", "--policy", str(selected), "--validate-policy", *extra]
    )
    with pytest.raises(SystemExit) as refused:
        main()
    assert refused.value.code == 2
    assert (
        "validation-only mode cannot accept qualification flags or evidence"
        in capsys.readouterr().err
    )


def test_routine_smoke_must_fit_current_admitted_producer_horizon():
    assert configured(routine_smoke_periods=325).routine_smoke_periods == 325
    with pytest.raises(ValueError, match="routine smoke must fit the admitted save horizon"):
        configured(routine_smoke_periods=326)


def test_p95_sample_count_accepts_complete_admitted_horizon():
    assert configured(p95_minimum_samples=325).p95_minimum_samples == 325


def test_p95_sample_count_refuses_unreachable_horizon():
    with pytest.raises(ValueError, match="p95 samples must fit the admitted save horizon"):
        configured(p95_minimum_samples=326)


@pytest.mark.parametrize(
    "field", ["maximum_archive_catchup_seconds", "maximum_production_read_seconds"]
)
def test_playable_phase_limits_are_positive_and_default_180(field):
    assert getattr(policy(), field) == 180
    for value in (0, -1, True, 1.0, "180"):
        with pytest.raises(ValueError):
            configured(**{field: value})


def test_native_timing_rejects_old_shape():
    from tools.devtools.national_storage_qualification import NativeTimings

    data = timings().model_dump()
    data["version"] = 1
    data["source"] = "authoritative_native_instants_v1"
    with pytest.raises(ValueError):
        NativeTimings.model_validate(data)


def playable_evidence(count=2):
    import json

    from tools.devtools.national_storage_qualification import NativeTimings

    storage, native, baseline, opening, ticks, reopens = smoke_evidence(count=count)
    data = native.model_dump()
    for phase in ("archive_catchups", "production_reads"):
        data[phase] = [{"tick": n, "elapsed_ns": 1} for n in range(1, count + 1)]
    data["run"]["elapsed_ns"] += 2 * count
    native = NativeTimings.model_validate(data)
    h = "ab" * 32
    commands = [[n] * 32 for n in (1, 2)]
    report = {
        "version": 6,
        "capture_mode": "playable-aid",
        "policy_sha256": h,
        "campaign": native.campaign,
        "foundation_sha256": h,
        "requested_periods": count,
        "county_geoids": opening["county_geoids"],
        "aid_periods": [
            {"period": n, "commitment": {"commitment_id": commands[n - 1]}} for n in (1, 2)
        ],
        "boundaries": [
            {
                "tick": n,
                "campaign": native.campaign,
                "foundation_sha256": h,
                **dict.fromkeys(
                    (
                        "tick_content_hash",
                        "envelope_digest",
                        "register_storage_sha256",
                        "receipt_storage_sha256",
                        "lookup_storage_sha256",
                        "canonical_receipt_sha256",
                        "nominal_world_hash",
                    ),
                    h,
                ),
                "archive": {
                    "processed_tick": n,
                    "durable_tick": n,
                    "expected_tick": n,
                    "pending_count": 0,
                    "dossier_sha256": h,
                },
                "production": {
                    "tick": n,
                    "nominal_world_hash": h,
                    "snapshot_sha256": h,
                    "material_register_bytes": 10000,
                    "production_evidence_body_bytes": 100,
                    "county_roster_sha256": hashlib.sha256(
                        json.dumps(opening["county_geoids"], separators=(",", ":")).encode("ascii")
                    ).hexdigest(),
                },
                "trade": {
                    "period": n,
                    "tick_content_hash": h,
                    "canonical_receipt_sha256": h,
                    "imports": {"settled_deliveries": 0, "settled_cash_micros": "0"},
                    "exports": {"settled_deliveries": 0, "settled_cash_micros": "0"},
                    "positive_foreign_production_receipts": 0,
                    "productive_foreign_sites": 0,
                    "unresolved_trade_orders": 2,
                },
            }
            for n in range(1, count + 1)
        ],
        "continuations": [
            {
                "period": n,
                "tail": {"resolve_tick": n, "tick_content_hash": h, "world_hash": h},
                "organizer_snapshot_sha256": h,
                "latest_marker": [n, h, h],
                "nominal_world_hash": h,
            }
            for n in range(1, count + 1)
        ],
        "canonical_protocol_recovery": "passed",
        "positive_aid_consequences": "passed",
        "remote_consumed": True,
        "local_consumed": True,
        "native_window_evidence": "not_run",
        "independent_trade_accounting": {
            "version": 1,
            "status": "incomplete",
            "periods": count,
            "basis": "committed_recurring_procurement_delivery_realization_and_exact_settlement",
            "imports": {"settled_deliveries": 0, "settled_cash_micros": "0"},
            "exports": {"settled_deliveries": 0, "settled_cash_micros": "0"},
            "positive_foreign_production_receipts": 0,
            "productive_foreign_sites": 0,
            "unresolved_trade_orders": 2,
        },
        "independent_finite_aid_practice": {
            "status": "passed",
            "completed_original_commands": commands,
            "terminal_original_commands": commands,
            "basis": "actual_qualifying_support_independent_partner_response_and_authenticated_finite_debits",
        },
        "independent_account_posting_audit": {
            "cash_and_in_kind_postings": "passed",
            "time_partition_and_residual_bound": "passed",
            "exact_final_contribution_debit_ledger": "passed",
            "accepted_original_commands": 2,
            "periods": [
                {
                    "period": n,
                    "tick_content_hash": h,
                    "canonical_receipt_sha256": h,
                    "version": 3,
                    "partner_reports": [],
                    "selected_aid": [
                        {
                            "original_commitment": commands[n - 1],
                            "quantity": 1,
                            "outcome": "Granted",
                        }
                    ]
                    if n <= 2
                    else [],
                    "independent_practices": [
                        {
                            "original_commitment": commands[n - 1],
                            "material_commitment_id": commands[n - 1],
                            "practice_receipt_id": commands[n - 1],
                            "first_response_receipt_id": commands[n - 1],
                            "first_response_receipt_sha256": [91] * 32,
                            "absent_contribution_use_ids": [],
                            "contribution_postings": [
                                {
                                    "use_id": commands[n - 1],
                                    "actor_id": 10,
                                    "contributor_id": 1,
                                    "hours": 1,
                                }
                            ],
                            "mandate": commands[n - 1],
                            "dispatch_period": n,
                            "qualifying_received_support": True,
                            "food_consumed": True,
                            "food_consumed_quantity": 1,
                            "food_consumption_period": n,
                            "cash_received_micros": "0",
                            "cash_received_period": None,
                            "first_response_period": n,
                            "partner_actor": 10,
                            "recipient_debited_hours": 1,
                            "finite_practice_completed": True,
                            "period": n,
                            "partner_response": "participated",
                            "outcome": "aid_practice_completed",
                        }
                    ]
                    if n <= 2
                    else [],
                }
                for n in range(1, count + 1)
            ],
        },
    }
    for boundary in report["boundaries"]:
        n = boundary["tick"]
        boundary["economic"] = {
            "period": n,
            "tick_content_hash": h,
            "canonical_receipt_sha256": h,
            "households": [
                {
                    "good_id": "cd" * 32,
                    "unit_id": "ef" * 32,
                    "purchased": 1,
                    "consumed": 1,
                    "unmet": 0,
                    "purchased_consumption_lower_bound": 1,
                }
            ],
            "funded_wages_paid_micros": "1",
            "settled_procurement_orders": 1,
            "ownership_paid_micros": "1",
            "price_reasons": {"unserved_demand": 1},
            "responsive_quotes": 1,
            "price_examples": [],
            "completed_equipment_paths": int(n == 2),
            "pending_procurement": 0,
            "pending_wages": 0,
            "pending_equipment": 0,
        }
    report["independent_economic_accounting"] = {
        "version": 1,
        "periods": count,
        "purchase_consumption_periods": count,
        "funded_wage_periods": count,
        "procurement_settlement_periods": count,
        "responsive_price_periods": count,
        "ownership_payment_periods": count,
        "equipment_paths": int(count >= 2),
        "renewal_status": "observed" if count > 1 else "incomplete",
        "equipment_status": "observed" if count >= 2 else "not_observed",
        "pending_procurement": 0,
        "pending_wages": 0,
        "pending_equipment": 0,
    }
    seed = max(1, count - policy().economic_renewal_window_ticks)
    quantity = count - seed
    report["independent_production_renewal"] = {
        "version": 1,
        "seed_period": seed,
        "seed_register_sha256": h,
        "through_period": count,
        "through_tick_content_hash": h,
        "canonical_receipt_sha256": h,
        "selection": {
            "retailer": "02" * 32,
            "producers": ["01" * 32],
            "households": ["03" * 32],
            "good_id": "cd" * 32,
            "unit_id": "ef" * 32,
            "direct_producer_retailer": False,
            "output_basis": [
                {"site_id": "01" * 32, "process_id": "06" * 32, "quantity_per_batch": 1}
            ],
        },
        "status": "observed" if quantity else "incomplete",
        "produced": quantity,
        "producer_paid_deliveries": quantity,
        "proven_producer_supply": quantity,
        "paid_retail_handoffs": quantity,
        "proven_retail_handoffs": quantity,
        "consumed": quantity,
        "proven_consumed": quantity,
        "supplier_unproven_allowance": 0,
        "retailer_unproven_allowance": 0,
        "household_unproven_allowance": 0,
        "pending_orders": 0,
    }
    return report, storage, native, baseline, opening, ticks, reopens


def playable_result(report=None, timing=None, count=2, selected_policy=None):
    from tools.devtools.national_storage_qualification import (
        PlayableReport,
        evaluate_playable,
        evaluate_smoke,
        evaluate_timings,
    )

    raw, storage, native, _baseline, opening, ticks, reopens = playable_evidence(count=count)
    selected_policy = selected_policy or policy()
    native = timing or native
    parsed_ticks = tuple(Snapshot.model_validate(t) for t in ticks)
    timing_report = evaluate_timings(
        selected_policy, native, parsed_ticks, tuple(Snapshot.model_validate(t) for t in reopens)
    )
    smoke = evaluate_smoke(selected_policy, storage, timing_report)
    return evaluate_playable(
        selected_policy,
        "ab" * 32,
        PlayableReport.model_validate(report or raw),
        native,
        Snapshot.model_validate(opening),
        parsed_ticks,
        storage,
        timing_report,
        smoke,
    )


def test_actual_material_playable_admission_keeps_window_and_fun_unqualified():
    result = playable_result()
    assert result["status"] == "qualified"
    assert result["native_window_status"] == "unqualified"
    assert "fun remain unqualified" in result["scope"]


def operational_aid_evidence(count=2):
    """Designed protocol evidence for remote dispatch1, pause2, arrival2.

    These evaluator controls do not establish actual engine execution. The
    finite engine scheduler has its own material replay controls.
    """
    report = playable_evidence(count=count)[0]
    command = report["aid_periods"][0]["commitment"]["commitment_id"]
    report["aid_periods"] = report["aid_periods"][:1]
    report["local_consumed"] = False
    report["positive_aid_consequences"] = "incomplete"
    audit = report["independent_account_posting_audit"]
    audit["accepted_original_commands"] = 1
    audit["periods"][0]["selected_aid"][0]["outcome"] = "Dispatched"
    audit["periods"][0]["independent_practices"] = []
    for row in (
        audit["periods"][1]["selected_aid"][0],
        audit["periods"][1]["independent_practices"][0],
    ):
        row["original_commitment"] = command
    audit["periods"][1]["independent_practices"][0].update(mandate=command, dispatch_period=1)
    report["independent_finite_aid_practice"].update(
        status="incomplete",
        completed_original_commands=[command],
        terminal_original_commands=[command],
    )
    return report


def test_operational_smoke_does_not_require_two_practices_in_one_time_commitment():
    result = playable_result(operational_aid_evidence())
    assert result["operational_smoke_status"] == "qualified"
    assert result["status"] == "incomplete"
    assert result["positive_aid_practice_status"] == "incomplete"
    assert result["native_window_status"] == "unqualified"
    assert policy().routine_smoke_periods == 2
    assert policy().maximum_routine_smoke_seconds == 900


@pytest.mark.parametrize("defect", ["debit", "consumption", "delivery", "audit", "terminal"])
def test_operational_smoke_still_requires_actual_independent_aid_proof(defect):
    report = operational_aid_evidence()
    audit = report["independent_account_posting_audit"]
    if defect == "debit":
        audit["periods"][1]["independent_practices"][0]["recipient_debited_hours"] = 0
    elif defect == "consumption":
        audit["periods"][1]["independent_practices"][0].update(
            qualifying_received_support=False,
            food_consumed=False,
            food_consumed_quantity=0,
            food_consumption_period=None,
        )
    elif defect == "delivery":
        audit["periods"][1]["selected_aid"] = []
    elif defect == "audit":
        audit["time_partition_and_residual_bound"] = "incomplete"
    else:
        report["independent_finite_aid_practice"]["terminal_original_commands"] = []
    assert playable_result(report)["operational_smoke_status"] == "incomplete"


def test_playable_evidence_refuses_omitted_trade_accounting():
    report = playable_evidence()[0]
    report.pop("independent_trade_accounting", None)
    for boundary in report["boundaries"]:
        boundary.pop("trade", None)
    with pytest.raises(ValueError, match="trade"):
        playable_result(report)


def settled_trade(report):
    for index, direction in enumerate(("imports", "exports")):
        fact = report["boundaries"][index]["trade"]
        movement = {"settled_deliveries": 1, "settled_cash_micros": str(7 + index)}
        fact[direction] = movement.copy()
        fact["positive_foreign_production_receipts"] = 1
        fact["productive_foreign_sites"] = 1
        report["independent_trade_accounting"][direction] = movement.copy()
    report["independent_trade_accounting"].update(
        status="passed", positive_foreign_production_receipts=2, productive_foreign_sites=1
    )
    return report


def test_smoke_preserves_pending_trade_without_claiming_economic_acceptance():
    result = playable_result()
    assert result["status"] == "qualified"
    assert result["trade_accounting_status"] == "incomplete"
    assert result["trade_required_for_run"] is False


def test_full_national_admission_requires_settled_trade_and_foreign_production():
    result = playable_result(count=52)
    assert result["status"] == "incomplete"
    assert result["trade_accounting_status"] == "incomplete"
    assert result["trade_required_for_run"] is True
    report = settled_trade(playable_evidence(count=52)[0])
    result = playable_result(report, count=52)
    assert result["status"] == "qualified"
    assert result["trade_accounting_status"] == "qualified"
    assert result["native_window_status"] == "unqualified"


@pytest.mark.parametrize("missing", ["imports", "exports", "foreign-production"])
def test_severed_trade_direction_or_production_removes_full_acceptance(missing):
    report = settled_trade(playable_evidence(count=52)[0])
    for boundary in report["boundaries"]:
        if missing == "foreign-production":
            boundary["trade"].update(
                positive_foreign_production_receipts=0, productive_foreign_sites=0
            )
        else:
            boundary["trade"][missing] = {"settled_deliveries": 0, "settled_cash_micros": "0"}
    summary = report["independent_trade_accounting"]
    summary["status"] = "incomplete"
    if missing == "foreign-production":
        summary.update(positive_foreign_production_receipts=0, productive_foreign_sites=0)
    else:
        summary[missing] = {"settled_deliveries": 0, "settled_cash_micros": "0"}
    assert playable_result(report, count=52)["status"] == "incomplete"


def test_smoke_override_cannot_bypass_full_run_trade_requirement():
    selected = configured(routine_smoke_periods=52, maximum_routine_smoke_seconds=11_000)
    result = playable_result(count=52, selected_policy=selected)
    assert result["status"] == "incomplete"
    assert result["trade_required_for_run"] is True


@pytest.mark.parametrize(
    "mutation",
    [
        lambda r: r.update(version=2),
        lambda r: r["boundaries"][0]["trade"].update(period=2),
        lambda r: r["boundaries"][0]["trade"].update(tick_content_hash="cd" * 32),
        lambda r: r["boundaries"][0]["trade"].update(canonical_receipt_sha256="cd" * 32),
        lambda r: r["independent_trade_accounting"].update(periods=1),
        lambda r: r["independent_trade_accounting"]["imports"].update(settled_cash_micros="9"),
        lambda r: r["independent_trade_accounting"]["imports"].update(settled_deliveries=2),
        lambda r: r["independent_trade_accounting"].update(positive_foreign_production_receipts=3),
        lambda r: r["independent_trade_accounting"].update(unresolved_trade_orders=0),
        lambda r: r["independent_trade_accounting"].update(status="incomplete"),
        lambda r: r["independent_trade_accounting"].update(version=True),
    ],
    ids=[
        "old-playable-version",
        "period",
        "tick-hash",
        "receipt-hash",
        "summary-periods",
        "summary-cash",
        "summary-deliveries",
        "summary-production",
        "summary-pending",
        "summary-status",
        "boolean-version",
    ],
)
def test_trade_proofs_refuse_wrong_identity_or_unexplained_totals(mutation):
    report = settled_trade(playable_evidence()[0])
    mutation(report)
    with pytest.raises(ValueError):
        playable_result(report)


@pytest.mark.parametrize("invalid", ["7.0", "-1", "07", 7, True, str(2**127)])
def test_trade_cash_refuses_inexact_or_unsupported_values(invalid):
    report = settled_trade(playable_evidence()[0])
    report["boundaries"][0]["trade"]["imports"]["settled_cash_micros"] = invalid
    with pytest.raises(ValueError):
        playable_result(report)


def test_trade_cash_preserves_integers_beyond_float_precision():
    report = settled_trade(playable_evidence()[0])
    exact = str(2**53 + 1)
    report["boundaries"][0]["trade"]["imports"]["settled_cash_micros"] = exact
    report["independent_trade_accounting"]["imports"]["settled_cash_micros"] = exact
    assert playable_result(report)["trade_accounting_status"] == "qualified"


@pytest.mark.parametrize(
    "mutation",
    [
        lambda r: r.update(version=1),
        lambda r: r.update(policy_sha256="cd" * 32),
        lambda r: r.update(campaign="00000000-0000-0000-0000-000000000002"),
        lambda r: r["boundaries"][0].update(foundation_sha256="cd" * 32),
        lambda r: r["boundaries"][0].update(tick_content_hash="cd" * 32),
        lambda r: r["boundaries"][0].update(register_storage_sha256="cd" * 32),
        lambda r: r["boundaries"][0].update(lookup_storage_sha256="cd" * 32),
        lambda r: r["boundaries"][0].update(canonical_receipt_sha256="cd" * 32),
        lambda r: r["boundaries"][0]["archive"].update(expected_tick=2),
        lambda r: r["boundaries"][0]["archive"].update(dossier_sha256=""),
        lambda r: r["boundaries"][0]["production"].update(snapshot_sha256=""),
        lambda r: r.update(county_geoids=["00000"]),
        lambda r: r["boundaries"][0]["production"].update(nominal_world_hash="cd" * 32),
        lambda r: r["continuations"][0].update(nominal_world_hash="cd" * 32),
        lambda r: r["continuations"][0]["tail"].update(world_hash="cd" * 32),
        lambda r: r["boundaries"].pop(),
        lambda r: r["independent_account_posting_audit"]["periods"].pop(),
        lambda r: r["independent_account_posting_audit"]["periods"][0].update(
            tick_content_hash="cd" * 32
        ),
        lambda r: r.update(native_window_evidence="passed"),
    ],
    ids=[
        "old-version",
        "policy",
        "campaign",
        "foundation",
        "tick-hash",
        "encoded-register",
        "lookup",
        "canonical-receipt",
        "archive-period",
        "missing-dossier",
        "missing-snapshot",
        "truncated-roster",
        "production-world",
        "recovery-world",
        "recovery-tail-world",
        "truncated-boundaries",
        "truncated-audit",
        "audit-hash",
        "invented-window",
    ],
)
def test_playable_refuses_malformed_stale_or_disconnected_evidence(mutation):
    raw = playable_evidence()[0]
    mutation(raw)
    with pytest.raises(ValueError):
        playable_result(raw)


@pytest.mark.parametrize(
    "mutation",
    [
        lambda r: r["boundaries"][0]["archive"].update(processed_tick=0),
        lambda r: r["boundaries"][0]["archive"].update(durable_tick=0),
        lambda r: r["boundaries"][0]["archive"].update(pending_count=1),
        lambda r: r.update(remote_consumed=False),
        lambda r: r["independent_account_posting_audit"].update(
            cash_and_in_kind_postings="incomplete"
        ),
        lambda r: r["independent_account_posting_audit"]["periods"][0].update(selected_aid=[]),
        lambda r: r["independent_account_posting_audit"]["periods"][0]["independent_practices"][
            0
        ].update(
            qualifying_received_support=False,
            food_consumed=False,
            food_consumed_quantity=0,
            food_consumption_period=None,
        ),
        lambda r: r["independent_account_posting_audit"]["periods"][0]["independent_practices"][
            0
        ].update(recipient_debited_hours=0),
        lambda r: r["independent_finite_aid_practice"].update(completed_original_commands=[]),
    ],
    ids=[
        "processed",
        "durable",
        "pending",
        "remote",
        "audit-status",
        "delivery",
        "consumption",
        "debit",
        "practice",
    ],
)
def test_queued_delayed_or_unproven_aid_remains_incomplete(mutation):
    raw = playable_evidence()[0]
    mutation(raw)
    assert playable_result(raw)["status"] == "incomplete"


@pytest.mark.parametrize("phase", ["archive_catchups", "production_reads"])
def test_playable_phase_timing_requires_exact_period_set_and_limit(phase):
    from tools.devtools.national_storage_qualification import NativeTimings

    raw = playable_evidence()[2].model_dump()
    raw[phase][0]["elapsed_ns"] = 180_000_000_000
    raw["run"]["elapsed_ns"] += 180_000_000_000
    assert playable_result(timing=NativeTimings.model_validate(raw))["status"] == "qualified"
    raw[phase][0]["elapsed_ns"] += 1
    assert playable_result(timing=NativeTimings.model_validate(raw))["status"] == "failed"
    raw[phase] = raw[phase][:-1]
    with pytest.raises(ValueError):
        playable_result(timing=NativeTimings.model_validate(raw))


def test_atomic_partial_playable_progress_cannot_claim_requested_completion():
    raw = playable_evidence()[0]
    raw["requested_periods"] = 52
    # An interrupted run has not reached the configured terminal-window seed.
    raw["independent_production_renewal"] = None
    assert playable_result(raw)["status"] == "incomplete"


@pytest.mark.parametrize("defect", [None, "policy", "archive", "timing", "missing"])
def test_cli_unified_playable_admission(tmp_path, monkeypatch, capsys, defect):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    report, _storage, native, baseline, opening, ticks, reopens = playable_evidence()
    chosen = tmp_path / "policy.json"
    chosen.write_text(json.dumps(policy().model_dump()))
    report["policy_sha256"] = hashlib.sha256(chosen.read_bytes()).hexdigest()
    if defect == "policy":
        report["policy_sha256"] = "cd" * 32
    if defect == "archive":
        report["boundaries"][0]["archive"]["pending_count"] = 1
    data = native.model_dump(mode="json")
    if defect == "timing":
        data["production_reads"] = []
    evidence = {"baseline": baseline, "opening": opening, "native": data, "playable": report}
    evidence.update({f"tick-{n}": row for n, row in enumerate(ticks, 1)})
    evidence.update({f"reopen-{n}": row for n, row in enumerate(reopens, 1)})
    for name, raw in evidence.items():
        (tmp_path / name).write_text(json.dumps(raw))
    args = [
        "measure",
        "--policy",
        str(chosen),
        "--baseline",
        str(tmp_path / "baseline"),
        "--opening",
        str(tmp_path / "opening"),
        "--ticks",
        str(tmp_path / "tick-1"),
        str(tmp_path / "tick-2"),
        "--reopens",
        str(tmp_path / "reopen-1"),
        str(tmp_path / "reopen-2"),
        "--timings",
        str(tmp_path / "native"),
        "--qualify-playable",
    ]
    if defect != "missing":
        args.extend(["--playable-report", str(tmp_path / "playable")])
    monkeypatch.setattr(sys, "argv", args)
    if defect in ("policy", "timing", "missing"):
        with pytest.raises(SystemExit) as refused:
            main()
        assert refused.value.code == 2
    else:
        assert main() == int(defect == "archive")
        output = json.loads(capsys.readouterr().out)
        assert output["policy_sha256"] == report["policy_sha256"]
        assert output["material_playable"]["status"] == (
            "qualified" if defect is None else "incomplete"
        )
        assert output["material_playable"]["native_window_status"] == "unqualified"


def test_production_roster_digest_matches_shared_actual_roster():
    raw = playable_evidence()[0]
    assert len(raw["county_geoids"]) == 3144
    assert all("county_geoids" not in b["production"] for b in raw["boundaries"])
    assert playable_result(raw)["status"] == "qualified"
    raw["boundaries"][1]["production"]["county_roster_sha256"] = "cd" * 32
    with pytest.raises(ValueError, match="county roster digest"):
        playable_result(raw)


def test_shared_roster_is_checked_against_each_actual_storage_snapshot():
    from tools.devtools.national_storage_qualification import (
        PlayableReport,
        evaluate_playable,
        evaluate_smoke,
        evaluate_timings,
    )

    raw, storage, native, _baseline, opening, ticks, reopens = playable_evidence()
    parsed = tuple(Snapshot.model_validate(t) for t in ticks)
    timing = evaluate_timings(
        policy(), native, parsed, tuple(Snapshot.model_validate(t) for t in reopens)
    )
    changed = deepcopy(ticks)
    changed[1]["county_geoids"] = sorted(["99999", *changed[1]["county_geoids"][1:]])
    with pytest.raises(ValueError, match="actual storage period roster"):
        evaluate_playable(
            policy(),
            "ab" * 32,
            PlayableReport.model_validate(raw),
            native,
            Snapshot.model_validate(opening),
            tuple(Snapshot.model_validate(t) for t in changed),
            storage,
            timing,
            evaluate_smoke(policy(), storage, timing),
        )


@pytest.mark.parametrize("version", [1, 2, 7])
def test_collector_current_receipt_storage_domain_refuses_obsolete_versions(version):
    state, receipt, lookup = current_headers()
    receipt = (
        f"BabylonReceiptStorageV{version}\0".encode() + receipt[len(b"BabylonReceiptStorageV3\0") :]
    )
    with pytest.raises(ValueError, match="unsupported or truncated"):
        package_claim_from_headers(1, state, receipt, lookup, 200, 2300, len(lookup) + 7)


def test_package_claim_requires_an_explicit_current_receipt_storage_version():
    item = snapshot(1)["actual_rust_storage_package_claims"][0]
    del item["receipt_storage_version"]
    with pytest.raises(ValueError, match="receipt_storage_version"):
        PackageClaim.model_validate(item)


def test_collector_current_state_storage_domain_refuses_v3():
    state, receipt, lookup = current_headers()
    state = state.replace(b"state-storage.v4", b"state-storage.v3")
    with pytest.raises(ValueError):
        package_claim_from_headers(1, state, receipt, lookup, 200, 2300, len(lookup) + 7)


def test_playable_admission_refuses_omitted_economic_accounting():
    raw = playable_evidence()[0]
    raw.pop("independent_economic_accounting", None)
    with pytest.raises(ValueError):
        playable_result(raw)


@pytest.mark.parametrize(
    "field", ["maximum_material_register_bytes", "maximum_production_evidence_body_bytes"]
)
def test_separate_byte_budgets_are_exact_configurable_and_runtime_bounded(field):
    assert getattr(policy(), field) == 1_000_000_000
    assert getattr(configured(**{field: 20_000}), field) == 20_000
    for invalid in (0, -1, True, 1.0, "1000", 1_000_000_001):
        with pytest.raises(ValueError):
            configured(**{field: invalid})


@pytest.mark.parametrize(
    "budget, passing, failing",
    [
        ("maximum_material_register_bytes", 10000, 9999),
        ("maximum_production_evidence_body_bytes", 100, 99),
    ],
)
def test_complete_reader_byte_budgets_use_captured_limits(budget, passing, failing):
    assert playable_result(selected_policy=configured(**{budget: passing}))["status"] == "qualified"
    result = playable_result(selected_policy=configured(**{budget: failing}))
    assert result["status"] == "failed"
    assert result["separate_byte_budgets_status"] == "failed"


@pytest.mark.parametrize("field", ["tick_content_hash", "canonical_receipt_sha256", "period"])
def test_economic_facts_must_belong_to_their_authenticated_boundary(field):
    raw = playable_evidence()[0]
    raw["boundaries"][0]["economic"][field] = 2 if field == "period" else "12" * 32
    with pytest.raises(ValueError, match="economic evidence"):
        playable_result(raw)


def test_economic_counts_cannot_be_claimed_without_actual_period_facts():
    raw = playable_evidence()[0]
    raw["independent_economic_accounting"]["funded_wage_periods"] += 1
    with pytest.raises(ValueError, match="economic summary"):
        playable_result(raw)


@pytest.mark.parametrize(
    "path", ["purchase", "wage", "procurement", "price", "ownership", "equipment"]
)
def test_severed_economic_path_removes_full_national_acceptance(path):
    raw = settled_trade(playable_evidence(count=52)[0])
    summary = raw["independent_economic_accounting"]
    for boundary in raw["boundaries"]:
        fact = boundary["economic"]
        if path == "purchase":
            fact["households"][0]["purchased_consumption_lower_bound"] = 0
            fact["households"][0]["purchased"] = 0
        elif path == "wage":
            fact["funded_wages_paid_micros"] = "0"
        elif path == "procurement":
            fact["settled_procurement_orders"] = 0
        elif path == "price":
            fact["responsive_quotes"] = 0
        elif path == "ownership":
            fact["ownership_paid_micros"] = "0"
        else:
            fact["completed_equipment_paths"] = 0
    count_field = {
        "purchase": "purchase_consumption_periods",
        "wage": "funded_wage_periods",
        "procurement": "procurement_settlement_periods",
        "price": "responsive_price_periods",
        "ownership": "ownership_payment_periods",
        "equipment": "equipment_paths",
    }[path]
    summary[count_field] = 0
    if path in ("purchase", "wage", "procurement"):
        summary["renewal_status"] = "incomplete"
    if path == "equipment":
        summary["equipment_status"] = "not_observed"
    if path == "purchase":
        witness = raw["independent_production_renewal"]
        witness.update(
            paid_retail_handoffs=0,
            proven_retail_handoffs=0,
            household_unproven_allowance=witness["consumed"],
            proven_consumed=0,
            status="incomplete",
        )
    result = playable_result(raw, count=52)
    assert result["status"] == "incomplete"
    assert result["economic_accounting_status"] == "incomplete"
    assert result["economic_required_for_run"] is True


@pytest.mark.parametrize("version", [1, 2, 3, 4, 5, 7])
def test_old_playable_report_cannot_claim_new_economic_admission(version):
    raw = playable_evidence()[0]
    raw["version"] = version
    with pytest.raises(ValueError):
        playable_result(raw)


def test_storage_admission_also_enforces_selected_register_byte_budget():
    tick = snapshot(1, 101, 101)
    opening = Snapshot.model_validate(snapshot())
    parsed = Snapshot.model_validate(tick)
    for ceiling, expected in ((10000, "incomplete"), (9999, "failed")):
        result = evaluate(
            configured(maximum_material_register_bytes=ceiling),
            opening,
            opening,
            (parsed,),
            (parsed,),
        )
        assert result["status"] == expected
        assert result["ticks"][0]["material_register_budget_passed"] is (ceiling == 10000)


@pytest.mark.parametrize("pattern", ["early_only", "late_smaller", "late_lagged"])
def test_terminal_economic_renewal_requires_actual_late_periods(pattern):
    raw = settled_trade(playable_evidence(count=52)[0])
    legs = ("purchase_consumption_periods", "funded_wage_periods", "procurement_settlement_periods")
    periods = {
        "early_only": ({1, 2}, {1, 2}, {1, 2}),
        "late_smaller": ({50, 52}, {50, 52}, {50, 52}),
        "late_lagged": ({40, 43}, {44, 47}, {49, 52}),
    }[pattern]
    for boundary in raw["boundaries"]:
        fact = boundary["economic"]
        fact["households"][0]["purchased_consumption_lower_bound"] = int(
            boundary["tick"] in periods[0]
        )
        fact["households"][0]["purchased"] = int(boundary["tick"] in periods[0])
        fact["households"][0]["consumed"] = int(boundary["tick"] in periods[0])
        fact["funded_wages_paid_micros"] = str(int(boundary["tick"] in periods[1]))
        fact["settled_procurement_orders"] = int(boundary["tick"] in periods[2])
    raw["independent_economic_accounting"].update(dict.fromkeys(legs, 2))
    witness = raw["independent_production_renewal"]
    quantity = 0 if pattern == "early_only" else 2
    witness.update(
        paid_retail_handoffs=quantity,
        proven_retail_handoffs=quantity,
        consumed=quantity,
        proven_consumed=quantity,
        status="incomplete" if quantity == 0 else "observed",
    )
    result = playable_result(raw, count=52)
    assert result["status"] == ("incomplete" if pattern == "early_only" else "qualified")
    assert result["economic_renewal_status"] == (
        "incomplete" if pattern == "early_only" else "observed"
    )
    window = result["economic_renewal_window"]
    assert (window["start_tick"], window["end_tick"], window["selected_ticks"]) == (40, 52, 13)
    window_legs = (
        "paid_purchase_periods",
        "consumption_periods",
        "funded_wage_periods",
        "procurement_settlement_periods",
    )
    assert all(window[key] == (0 if pattern == "early_only" else 2) for key in window_legs)
    assert window["evidence_class"] == "Derived"
    assert window["status"] == result["economic_renewal_status"]


@pytest.mark.parametrize("value", [None, True, 1, 0, -1, 53, 13.0, "13"])
def test_economic_renewal_window_policy_refuses_invalid_or_missing(value):
    data = policy().model_dump()
    if value is None:
        data.pop("economic_renewal_window_ticks")
    else:
        data["economic_renewal_window_ticks"] = value
    with pytest.raises(ValueError):
        Policy.model_validate(data)


def test_full_national_admission_requires_production_renewal_witness():
    raw = settled_trade(playable_evidence(count=52)[0])
    raw.pop("independent_production_renewal", None)
    with pytest.raises(ValueError):
        playable_result(raw, count=52)


def test_stock_buffers_do_not_erase_paid_terminal_renewal():
    raw = settled_trade(playable_evidence(count=52)[0])
    for boundary in raw["boundaries"]:
        boundary["economic"]["households"][0]["purchased_consumption_lower_bound"] = 0
    raw["independent_economic_accounting"]["purchase_consumption_periods"] = 0
    raw["independent_economic_accounting"]["renewal_status"] = "incomplete"
    witness = raw["independent_production_renewal"]
    witness["household_unproven_allowance"] = 1
    witness["proven_consumed"] -= 1
    result = playable_result(raw, count=52)
    assert result["status"] == "qualified"
    assert result["economic_production_renewal_status"] == "observed"


def test_opening_supplier_stock_cannot_pass_production_renewal():
    raw = settled_trade(playable_evidence(count=52)[0])
    witness = raw["independent_production_renewal"]
    quantity = witness["consumed"]
    witness.update(
        supplier_unproven_allowance=quantity,
        proven_producer_supply=0,
        retailer_unproven_allowance=quantity,
        proven_retail_handoffs=0,
        household_unproven_allowance=quantity,
        proven_consumed=0,
        status="incomplete",
    )
    result = playable_result(raw, count=52)
    assert result["status"] == "incomplete"
    assert result["economic_production_renewal_status"] == "incomplete"


@pytest.mark.parametrize(
    "field,value",
    [
        ("seed_period", 38),
        ("through_period", 51),
        ("seed_register_sha256", "12" * 32),
        ("through_tick_content_hash", "12" * 32),
        ("canonical_receipt_sha256", "12" * 32),
        ("version", True),
        ("version", 1.0),
        ("version", 2),
        ("proven_consumed", 14),
        ("pending_orders", 4097),
    ],
)
def test_production_renewal_refuses_mismatched_identity_and_bounds(field, value):
    raw = settled_trade(playable_evidence(count=52)[0])
    raw["independent_production_renewal"][field] = value
    with pytest.raises(ValueError):
        playable_result(raw, count=52)


def test_production_renewal_refuses_unobserved_native_good():
    raw = settled_trade(playable_evidence(count=52)[0])
    raw["independent_production_renewal"]["selection"]["good_id"] = "12" * 32
    with pytest.raises(ValueError, match="household native quantities"):
        playable_result(raw, count=52)


def test_production_renewal_uses_the_captured_window_override():
    raw = settled_trade(playable_evidence(count=52)[0])
    witness = raw["independent_production_renewal"]
    witness["seed_period"] = 45
    for field in (
        "produced",
        "producer_paid_deliveries",
        "proven_producer_supply",
        "paid_retail_handoffs",
        "proven_retail_handoffs",
        "consumed",
        "proven_consumed",
    ):
        witness[field] = 7
    result = playable_result(
        raw, count=52, selected_policy=configured(economic_renewal_window_ticks=7)
    )
    assert result["status"] == "qualified"
    assert result["economic_renewal_window"]["start_tick"] == 46


def combined_memory_evidence(periods=52):
    """Designed wire-format controls; these values are not observed game memory."""
    from tools.devtools.national_storage_qualification import CombinedMemoryEvidence

    h = "ab" * 32
    roles = ("native-client", "engine-runtime", "game-postgresql", "economic-projections")
    sizes = (2_000_000_000, 6_000_000_000, 900_000_000, 100_000_000)
    samples = []
    for age in range(periods + 1):
        samples.append(
            {
                "sequence": age + 1,
                "foundation_sha256": h if age else None,
                "campaign_age_ticks": age,
                "tick_content_hash": h if age else None,
                "monotonic_ns": age * 1_000_000_000,
                "capture_duration_ns": 1_000_000,
                "simultaneous_capture": "owned_game_group_stopped",
                "roster_complete": "all_game_processes_in_owned_scope",
                "native_client_mode": "windowed",
                "processes": [
                    {
                        "pid": index + 1,
                        "start_time_ticks": 10,
                        "role": role,
                        "executable_sha256": h,
                        "rss_bytes": size // 1024 * 1024,
                        "pss_bytes": size // 1024 * 1024,
                        "swap_bytes": 0,
                        "private_hugetlb_bytes": 0,
                        "shared_hugetlb_bytes": 0,
                    }
                    for index, (role, size) in enumerate(zip(roles, sizes, strict=True))
                ],
            }
        )
    return CombinedMemoryEvidence.model_validate(
        {
            "version": 2,
            "source": "linux_proc_smaps_rollup_v1",
            "evidence_class": "Observed",
            "policy_sha256": h,
            "campaign": "00000000-0000-0000-0000-000000000001",
            "foundation_sha256": h,
            "boot_id": "00000000-0000-0000-0000-000000000002",
            "ownership_record_sha256": h,
            "source_manifest_sha256": h,
            "executable_manifest_sha256": h,
            "capture_implementation_sha256": h,
            "tooling_report_sha256": h,
            "periods": periods,
            "interval_start_monotonic_ns": 0,
            "interval_end_monotonic_ns": periods * 1_000_000_000 + 1_000_000,
            "samples": samples,
        }
    )


def combined_memory_result(raw=None, periods=52):
    from tools.devtools.national_storage_qualification import (
        CombinedMemoryEvidence,
        evaluate_combined_memory,
    )

    evidence = (
        combined_memory_evidence(periods)
        if raw is None
        else CombinedMemoryEvidence.model_validate(raw)
    )
    return evaluate_combined_memory(
        policy(),
        "ab" * 32,
        evidence,
        "00000000-0000-0000-0000-000000000001",
        "ab" * 32,
        ("ab" * 32,) * periods,
    )


def test_memory_without_campaign_creation_cannot_qualify():
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        sample["foundation_sha256"] = raw["foundation_sha256"]
    result = combined_memory_result(raw)
    assert result["status"] == "incomplete"
    assert result["campaign_creation_coverage"] == "incomplete"


def test_previous_memory_evidence_version_is_explicitly_refused():
    from tools.devtools.national_storage_qualification import CombinedMemoryEvidence

    raw = combined_memory_evidence().model_dump(mode="json")
    raw["version"] = 1
    with pytest.raises(ValueError):
        CombinedMemoryEvidence.model_validate(raw)


@pytest.mark.parametrize("fault", ["missing_foundation", "changed_foundation", "rollback"])
def test_memory_foundation_cannot_be_omitted_changed_or_rolled_back(fault):
    raw = combined_memory_evidence().model_dump(mode="json")
    if fault == "missing_foundation":
        del raw["samples"][0]["foundation_sha256"]
    elif fault == "changed_foundation":
        raw["samples"][1]["foundation_sha256"] = "cd" * 32
    else:
        raw["samples"][2]["foundation_sha256"] = None
        raw["samples"][2]["campaign_age_ticks"] = 0
        raw["samples"][2]["tick_content_hash"] = None
    with pytest.raises(ValueError):
        combined_memory_result(raw)


def test_absent_marker_without_the_actual_window_cannot_prove_creation_coverage():
    raw = combined_memory_evidence().model_dump(mode="json")
    raw["samples"][0]["native_client_mode"] = "headless"
    result = combined_memory_result(raw)
    assert result["status"] == result["campaign_creation_coverage"] == "incomplete"


def test_combined_memory_52_and_325_require_separate_actual_age_coverage():
    result = combined_memory_result()
    assert result["actual_52_period_status"] == "qualified"
    assert result["actual_325_period_status"] == "incomplete"
    assert result["exact_shared_page_union_measured"] is False
    assert result["continuous_high_water_mark_proven"] is False
    assert combined_memory_result(periods=325)["actual_325_period_status"] == "qualified"


def test_combined_memory_long_unsampled_phases_cannot_claim_peak_compliance():
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        sample["monotonic_ns"] = sample["campaign_age_ticks"] * 11_000_000_000
    raw["interval_end_monotonic_ns"] = 52 * 11_000_000_000 + 1_000_000
    result = combined_memory_result(raw)
    assert result["maximum_unsampled_gap_ns"] > 10_000_000_000
    assert result["status"] == "incomplete"


def test_combined_memory_native_peak_alone_cannot_hide_client_or_postgres():
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        sample["processes"][1]["rss_bytes"] = 8_000_000_000 // 1024 * 1024
        sample["processes"][1]["pss_bytes"] = sample["processes"][1]["rss_bytes"]
    result = combined_memory_result(raw)
    assert result["observed_sample_peak_rss_upper_bound_bytes"] > 10_000_000_000
    assert result["status"] == "incomplete"


def test_combined_memory_shared_rss_excess_is_inconclusive_not_exact_failure():
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        for process in sample["processes"]:
            process["rss_bytes"] = 4_000_000_000 // 1024 * 1024
            process["pss_bytes"] = 2_000_000_000 // 1024 * 1024
    result = combined_memory_result(raw)
    assert result["status"] == "incomplete"
    assert result["observed_sample_peak_pss_diagnostic_bytes"] < 10_000_000_000
    assert result["observed_sample_peak_rss_upper_bound_bytes"] > 10_000_000_000


def test_combined_memory_test_native_composite_is_charged_in_full():
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        sample["processes"].append(
            {
                "pid": 5,
                "start_time_ticks": 10,
                "role": "native-test-composite",
                "executable_sha256": "ab" * 32,
                "rss_bytes": 2_000_000_000 // 1024 * 1024,
                "pss_bytes": 2_000_000_000 // 1024 * 1024,
                "swap_bytes": 0,
                "private_hugetlb_bytes": 0,
                "shared_hugetlb_bytes": 0,
            }
        )
    assert combined_memory_result(raw)["status"] == "incomplete"


@pytest.mark.parametrize(
    "fault", ["client", "postgres", "publisher", "sequential", "roster", "ages", "headless"]
)
def test_combined_memory_missing_component_or_simultaneous_age_proof_is_incomplete(fault):
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        if fault in {"client", "postgres", "publisher"}:
            missing = {
                "client": "native-client",
                "postgres": "game-postgresql",
                "publisher": "economic-projections",
            }[fault]
            sample["processes"] = [
                process for process in sample["processes"] if process["role"] != missing
            ]
        elif fault == "sequential":
            sample["simultaneous_capture"] = "sequential_unstopped"
        elif fault == "roster":
            sample["roster_complete"] = "incomplete"
        elif fault == "headless":
            sample["native_client_mode"] = "headless"
    if fault == "ages":
        raw["samples"] = [raw["samples"][0], raw["samples"][-1]]
        raw["samples"][-1]["sequence"] = 2
    assert combined_memory_result(raw)["actual_52_period_status"] == "incomplete"


@pytest.mark.parametrize("field", ["policy_sha256", "campaign", "foundation_sha256", "marker"])
def test_combined_memory_identity_or_marker_tampering_refuses(field):
    raw = combined_memory_evidence().model_dump(mode="json")
    if field == "marker":
        raw["samples"][-1]["tick_content_hash"] = "cd" * 32
    elif field == "campaign":
        raw[field] = "00000000-0000-0000-0000-000000000003"
    else:
        raw[field] = "cd" * 32
    with pytest.raises(ValueError, match="differs"):
        combined_memory_result(raw)


@pytest.mark.parametrize("version", [0, 1, 5, True, 2.0, "2"])
def test_combined_memory_unsupported_evidence_versions_refuse(version):
    from tools.devtools.national_storage_qualification import CombinedMemoryEvidence

    raw = combined_memory_evidence().model_dump(mode="json")
    raw["version"] = version
    with pytest.raises(ValueError):
        CombinedMemoryEvidence.model_validate(raw)


def test_combined_memory_private_capture_artifact_tampering_or_absence_refuses(tmp_path):
    from tools.devtools.national_storage_qualification import (
        CombinedMemoryEvidence,
        authenticate_combined_memory_capture,
    )

    raw = combined_memory_evidence().model_dump(mode="json")
    artifacts = {
        "ownership": "ownership_record_sha256",
        "combined-memory-source.sha256": "source_manifest_sha256",
        "combined-memory-executables.json": "executable_manifest_sha256",
        "combined-memory-sampler-source.py": "capture_implementation_sha256",
        "combined-memory-tooling.json": "tooling_report_sha256",
    }
    for name, field in artifacts.items():
        import json

        data = (
            json.dumps(
                {
                    "version": 1,
                    "roles": {
                        role: ["ab" * 32]
                        for role in (
                            "native-client",
                            "engine-runtime",
                            "game-postgresql",
                            "economic-projections",
                        )
                    },
                }
            ).encode()
            if name == "combined-memory-executables.json"
            else json.dumps(
                {
                    "version": 1,
                    "compilation_peak_rss_upper_bound_bytes": None,
                    "external_test_tooling_peak_rss_upper_bound_bytes": None,
                    "scope": "separate_tooling_not_running_game_compliance",
                }
            ).encode()
            if name == "combined-memory-tooling.json"
            else b"synthetic capture preimage"
        )
        (tmp_path / name).write_bytes(data)
        raw[field] = hashlib.sha256(data).hexdigest()
    evidence = CombinedMemoryEvidence.model_validate(raw)
    authenticate_combined_memory_capture(evidence, tmp_path)
    (tmp_path / "ownership").write_bytes(b"different private ownership")
    with pytest.raises(ValueError, match="differs"):
        authenticate_combined_memory_capture(evidence, tmp_path)
    (tmp_path / "ownership").unlink()
    with pytest.raises(ValueError, match="missing"):
        authenticate_combined_memory_capture(evidence, tmp_path)


def test_combined_memory_missing_evidence_flag_refuses_before_storage_work(monkeypatch, capsys):
    import sys

    from tools.devtools.national_storage_qualification import main

    path = Path(__file__).resolve().parents[3] / "contracts/national_storage_qualification_v6.json"
    monkeypatch.setattr(sys, "argv", ["qualification", "--policy", str(path), "--qualify-memory"])
    with pytest.raises(SystemExit) as error:
        main()
    assert error.value.code == 2
    assert (
        "combined memory qualification requires authenticated current capture"
        in capsys.readouterr().err
    )


@pytest.mark.parametrize("value", [0, -1, True, 10_000_000_000.0, "10000000000"])
def test_combined_memory_policy_budget_is_required_positive_strict_integer(value):
    raw = policy().model_dump()
    raw["maximum_combined_running_game_memory_bytes"] = value
    with pytest.raises(ValueError):
        Policy.model_validate(raw)


def test_combined_memory_policy_new_fields_cannot_be_missing():
    for field in (
        "maximum_combined_running_game_memory_bytes",
        "maximum_combined_memory_sample_gap_seconds",
        "combined_memory_charge_method",
    ):
        raw = policy().model_dump()
        del raw[field]
        with pytest.raises(ValueError):
            Policy.model_validate(raw)


def test_combined_memory_old_runtime_peak_is_not_current_evidence():
    from tools.devtools.national_storage_qualification import CombinedMemoryEvidence

    with pytest.raises(ValueError):
        CombinedMemoryEvidence.model_validate(
            {"version": 1, "native_peak_rss_bytes": 8_000_000_000}
        )


def test_combined_memory_postgres_hugetlb_cannot_be_silently_excluded():
    raw = combined_memory_evidence().model_dump(mode="json")
    for sample in raw["samples"]:
        sample["processes"][2]["shared_hugetlb_bytes"] = 2_000_000_000 // 1024 * 1024
    result = combined_memory_result(raw)
    assert result["observed_sample_peak_rss_upper_bound_bytes"] > 10_000_000_000
    assert result["status"] == "incomplete"


def test_cli_full_playable_memory_missing_cannot_claim_full_admission(
    tmp_path, monkeypatch, capsys
):
    import json
    import sys

    from tools.devtools.national_storage_qualification import main

    report, _storage, native, baseline, opening, ticks, reopens = playable_evidence(count=52)
    report = settled_trade(report)
    assert playable_result(report, count=52)["status"] == "qualified"
    chosen = tmp_path / "policy.json"
    chosen.write_text(json.dumps(policy().model_dump()))
    report["policy_sha256"] = hashlib.sha256(chosen.read_bytes()).hexdigest()
    records = {
        "baseline": baseline,
        "opening": opening,
        "native": native.model_dump(mode="json"),
        "playable": report,
    }
    records.update({f"tick-{n}": row for n, row in enumerate(ticks, 1)})
    records.update({f"reopen-{n}": row for n, row in enumerate(reopens, 1)})
    for name, raw in records.items():
        (tmp_path / name).write_text(json.dumps(raw))
    arguments = [
        "measure",
        "--policy",
        str(chosen),
        "--baseline",
        str(tmp_path / "baseline"),
        "--opening",
        str(tmp_path / "opening"),
        "--ticks",
        *(str(tmp_path / f"tick-{n}") for n in range(1, 53)),
        "--reopens",
        *(str(tmp_path / f"reopen-{n}") for n in range(1, 53)),
        "--timings",
        str(tmp_path / "native"),
        "--playable-report",
        str(tmp_path / "playable"),
        "--qualify-playable",
    ]
    monkeypatch.setattr(sys, "argv", arguments)
    assert main() == 1
    output = json.loads(capsys.readouterr().out)
    assert output["combined_running_game_memory"]["actual_52_period_status"] == "incomplete"
    assert output["material_playable"]["status"] == "incomplete"


def native_join_evidence(directory, *, named_smoke=False):
    """Designed evidence-join control, not an observed native campaign."""
    import json
    from uuid import UUID

    from tools.devtools.national_storage_qualification import CombinedMemoryEvidence, NativeTimings

    report, _storage, native, _baseline, opening, ticks, _reopens = playable_evidence()
    if named_smoke:
        report = operational_aid_evidence()
    h = "ab" * 32
    campaign = report["campaign"]
    timing = native.model_dump(mode="json")
    for phase in ("advances", "cold_reopens", "archive_catchups", "production_reads"):
        for row in timing[phase]:
            row["elapsed_ns"] = 3 if phase == "cold_reopens" else 1
    timing["run"]["elapsed_ns"] = 2_010_000_000
    native = NativeTimings.model_validate(timing)
    records = {}
    actions = []
    generation = 1
    epoch = 7
    choice = "remote_aid"

    def state(tick, **extra):
        return {
            "advance_request_id": None,
            "period_proof": None,
            "campaign_id": campaign,
            "scope_epoch": epoch,
            "play_interlock": None,
            "installed_organizer": {
                "period": tick,
                "actor_id": 1,
                "authority_id": [1] * 16,
                "content_digest": [1] * 32,
                "resource_digest": [2] * 32,
                "standing": {"authorized": True, "partner_actor_id": 10, "paused_reason": None},
                "available_hours": 2,
                "contact_hours": 0,
                "hold_reviewable": True,
                "pause_reviewable": True,
                "resume_reviewable": False,
                "pending_freight": [],
                "aid_response_history": [],
            },
            "durable_tick": tick,
            "viewed_tick": tick,
            "generation": generation,
            "phase": "Ready",
            "foundation_sha256": h,
            "tick_content_hash": h if tick else None,
            "archive_verified_tick": tick,
            "advance_pending": False,
            "lifecycle_pending": False,
            "organizer_pending": False,
            "organizer_status_due": False,
            "organizer_period": tick,
            "choice": choice,
            "focused_amount": None,
            "amount_text": None,
            "allocation_error": None,
            "collection_allocation": "none",
            "aid_allocation": {"aid": {"food_quantity": 1, "cash_micros": "0"}},
            "reviewed_command": None,
            "preview": None,
            "commitment": None,
            "quit_requested": False,
            "splash_visible": False,
            "menu_open": False,
            "opening_stage": "Game",
            "primary_view": "Organizer",
            "inspector": "Closed",
            "playing": False,
            "periods_per_second": 1.0,
            "perspective": "PlayerKnowledge",
            # P0 has no committed world. Later controls use the same material
            # identity as their boundary and checkpoint, not a second hash stub.
            "world_hash": (
                records[f"material-{tick}.json"]["facts"]["nominal_world_hash"] if tick else None
            ),
            # This Designed aid-only trace has no selected subject, site,
            # county or workplace report. No such IDs or dates are fabricated.
            "selected_subject": None,
            "menu_page": "InGame",
            "selected_report_id": None,
            "selected_report_observed_period": None,
            "selected_report_acquired_period": None,
            "larger_interface": False,
            "road_layer": "EconomyNetwork",
            "network_sector": "All",
            "selected_county": None,
            "selected_site": None,
            "production_details_open": False,
            "production_reading": "Flow",
            **extra,
        }

    def action(name, event, current):
        n = len(actions) + 1
        actions.append(
            {
                "sequence": n,
                "action": name,
                "event": event,
                "reason": None,
                "started_monotonic_ns": n * 10,
                "completed_monotonic_ns": n * 10 + 5,
                "state": current,
            }
        )

    def material(tick, **extra):
        economic = deepcopy(report["independent_economic_accounting"])
        for key in (
            "periods",
            "purchase_consumption_periods",
            "funded_wage_periods",
            "procurement_settlement_periods",
            "responsive_price_periods",
            "ownership_payment_periods",
        ):
            economic[key] = tick
        economic["equipment_paths"] = sum(
            b["economic"]["completed_equipment_paths"] for b in report["boundaries"][:tick]
        )
        economic["renewal_status"] = "observed" if tick > 1 else "incomplete"
        economic["equipment_status"] = "observed" if economic["equipment_paths"] else "not_observed"
        for key in ("pending_procurement", "pending_wages", "pending_equipment"):
            economic[key] = report["boundaries"][tick - 1]["economic"][key] if tick else 0
        aid_summary = {
            key: value
            for key, value in report["independent_account_posting_audit"].items()
            if key != "periods"
        }
        aid_summary["accepted_original_commands"] = min(tick, len(report["aid_periods"]))
        if not tick:
            for key in (
                "cash_and_in_kind_postings",
                "time_partition_and_residual_bound",
                "exact_final_contribution_debit_ledger",
            ):
                aid_summary[key] = "incomplete"
        trade_summary = deepcopy(report["independent_trade_accounting"])
        trade_summary["periods"] = tick
        return {
            "version": 5,
            "scope": "authenticated_native_material_and_aid_facts_only",
            "runtime_epoch": epoch,
            "observation_generation": generation,
            "production_read_elapsed_ns": 1,
            "presentation_read_elapsed_ns": 1,
            "audit_elapsed_ns": 1,
            "tick": tick,
            "tick_content_hash": h if tick else None,
            "opening": None,
            "facts": None,
            "aid": None,
            "aid_practices": report["independent_finite_aid_practice"],
            "economic_summary": economic,
            "aid_summary": aid_summary,
            "trade_summary": trade_summary,
            **extra,
        }

    records["material-0.json"] = material(
        0,
        opening={
            "partner_reports": [],
            "campaign": campaign,
            "foundation_sha256": h,
            "graph_foundation_sha256": "cd" * 32,
            "policy_sha256": h,
            "material_register_sha256": h,
            "material_register_bytes": 10000,
            "county_geoids": report["county_geoids"],
            "county_roster_sha256": hashlib.sha256(
                json.dumps(report["county_geoids"], separators=(",", ":")).encode("ascii")
            ).hexdigest(),
        },
    )
    action("status", "observed", state(0))
    aid_names = []
    recovery_names = []
    for n, boundary in enumerate(report["boundaries"], 1):
        choice = "remote_aid" if n == 1 else ("pause_standing" if named_smoke else "local_aid")
        command = {
            "campaign_id": list(UUID(campaign).bytes),
            "actor_id": 1,
            "authority_id": [1] * 16,
            "expected_period": n - 1,
            "content_digest": [1] * 32,
            "resource_digest": [2] * 32,
            "nonce": [n] * 16,
            "choice": choice,
            "allocation": {"aid": {"food_quantity": 1, "cash_micros": "0"}},
        }
        if choice == "pause_standing":
            command["allocation"] = "none"
        commitment = {"command": command, "commitment_id": [n] * 32, "resolves_period": n}
        preview = {
            "choice": choice,
            "allocation": command["allocation"],
            "current_period": n - 1,
            "resolves_period": n,
            "available_hours": 2,
            "required_hours": 2,
            "refusal": None,
            "replaces_standing_work": True,
            "observations": [],
        }
        action(
            "review",
            "preview_admitted",
            state(n - 1, choice=choice, reviewed_command=command, preview=preview),
        )
        action("confirm", "acceptance_admitted", state(n - 1, choice=choice, commitment=commitment))
        if choice != "pause_standing":
            report["aid_periods"][n - 1].update(commitment=commitment, preview=preview)
            name = "aid-" + bytes([n] * 32).hex() + ".json"
            aid_names.append(name)
            records[name] = {
                "version": 1,
                "scope": "actual_native_aid_acceptance_witness_only",
                "foundation_sha256": h,
                "policy_sha256": h,
                "tick_content_hash": h if n > 1 else None,
                "commitment": commitment,
                "review": {
                    "scope": {"epoch": epoch, "campaign_id": campaign},
                    "observation_generation": generation,
                    "request_id": n,
                    "command": command,
                    "admission": preview,
                    "before": {"view": {"period": n - 1}},
                },
            }
        generation += 1
        aid = report["independent_account_posting_audit"]["periods"][n - 1]
        facts = {
            "version": 1,
            "campaign": campaign,
            "foundation_sha256": h,
            "policy_sha256": h,
            "tick": n,
            "tick_content_hash": h,
            "envelope_digest": h,
            "canonical_receipt_sha256": h,
            "nominal_world_hash": h,
            "material_register_sha256": h,
            "material_register_bytes": 10000,
            "production_evidence_sha256": h,
            "production_evidence_body_bytes": 100,
            "county_roster_sha256": boundary["production"]["county_roster_sha256"],
            "economic": boundary["economic"],
            "trade": boundary["trade"],
            "production_renewal": report["independent_production_renewal"] if n == 2 else None,
        }
        records[f"material-{n}.json"] = material(n, facts=facts, aid=aid)
        records[f"archive-{n}.json"] = {
            "version": 1,
            "scope": "authenticated_archive_dossiers_and_retained_foundation_headers_only",
            "campaign": campaign,
            "foundation_sha256": h,
            "graph_foundation_sha256": "cd" * 32,
            "policy_sha256": h,
            "tick": n,
            "tick_content_hash": h,
            "archive": {
                **boundary["archive"],
                "pending_scope": "requested_prefix",
                "observation_mode": "live_latest",
                "captured_tail_tick": n,
                "captured_tail_tick_content_hash": h,
            },
            "archive_read_elapsed_ns": 1,
        }
        records[f"advance-{n}.json"] = {
            "version": 1,
            "scope": "native_enqueue_commit_archive_timing_v1",
            "clock": "monotonic",
            "advance_measurement": "client_enqueue_to_accepted_commit",
            "archive_measurement": "accepted_commit_to_accepted_archive_completion",
            "request_id": n,
            "runtime_scope": {"epoch": epoch, "campaign_id": campaign},
            "foundation_sha256": h,
            "policy_sha256": h,
            "expected_tail": {
                "resolve_tick": n - 1,
                "tick_content_hash": h if n > 1 else None,
                "world_hash": h if n > 1 else None,
            },
            "committed_tail": {"resolve_tick": n, "tick_content_hash": h, "world_hash": h},
            "advance_elapsed_ns": 1,
            "archive_elapsed_ns": 1,
            "material_record_sha256": hashlib.sha256(
                json.dumps(records[f"material-{n}.json"]).encode()
            ).hexdigest(),
        }
        early = state(n, archive_verified_tick=n - 1, advance_request_id=n)
        action("step", "committed_and_installed", early)
        action("status", "observed", deepcopy(early))
        action(
            "await_period_proof",
            "period_proof_published",
            state(
                n,
                advance_request_id=n,
                period_proof={
                    "campaign_id": campaign,
                    "scope_epoch": epoch,
                    "foundation_sha256": h,
                    "policy_sha256": h,
                    "generation": generation,
                    "tick": n,
                    "tick_content_hash": h,
                    "world_hash": h,
                    "envelope_digest": h,
                    "request_id": n,
                    "archive_verified_tick": n,
                    "material_record_sha256": records[f"advance-{n}.json"][
                        "material_record_sha256"
                    ],
                },
            ),
        )
        old_epoch = epoch
        epoch += 1
        generation += 1
        recovery_name = f"recovery-{n}-{epoch}.json"
        recovery_names.append(recovery_name)
        records[recovery_name] = {
            "version": 2,
            "scope": "authenticated_native_checkpoint_reopen_v2",
            "request_id": n,
            "previous_scope": {"epoch": old_epoch, "campaign_id": campaign},
            "restored_scope": {"epoch": epoch, "campaign_id": campaign},
            "policy_sha256": h,
            "original_organizer_sha256": h,
            "cold_reopen_measurement": "client_enqueue_to_installed_authenticated_read",
            "runtime_ready_elapsed_ns": 1,
            "cold_reopen_elapsed_ns": 3,
            "source": {
                key: facts[key]
                for key in (
                    "campaign",
                    "foundation_sha256",
                    "tick",
                    "tick_content_hash",
                    "nominal_world_hash",
                    "envelope_digest",
                    "material_register_sha256",
                    "material_register_bytes",
                    "production_evidence_sha256",
                    "production_evidence_body_bytes",
                )
            },
            "authenticated_read": material(n),
        }
        records[recovery_name]["source"]["duration"] = {"kind": "continuous"}
        action("reopen", "reopened_and_installed", state(n))
    action("quit", "quit_requested", state(2, quit_requested=True))
    records["native-controls.json"] = {
        "version": 5,
        "status": "completed",
        "campaign": campaign,
        "initial_tick": 0,
        "foundation_sha256": h,
        "scope": "native_ui_actions_only_not_accounting_or_memory_qualification",
        "actions": actions,
    }

    def artifact(name):
        raw = json.dumps(records[name]).encode()
        path = directory / name
        path.write_bytes(raw)
        path.chmod(0o600)
        return {"name": name, "sha256": hashlib.sha256(raw).hexdigest()}

    (directory / "inputs.sha256").write_bytes(b"Designed input manifest")
    (directory / "inputs.sha256").chmod(0o600)
    manifest = {
        "version": 6,
        "scope": "native_material_timing_recovery_join_v6",
        "measurement_mode": "memory_capture",
        "started_monotonic_ns": 0,
        "completed_monotonic_ns": native.run.elapsed_ns,
        "inputs_sha256": hashlib.sha256(b"Designed input manifest").hexdigest(),
        "status": "completed",
        "policy_sha256": h,
        "campaign": campaign,
        "foundation_sha256": h,
        "graph_foundation_sha256": "cd" * 32,
        "requested_periods": 2,
        "ownership_record_sha256": h,
        "source_manifest_sha256": h,
        "executable_manifest_sha256": h,
        "controls": artifact("native-controls.json"),
        "opening": artifact("material-0.json"),
        "boundaries": [artifact(f"material-{n}.json") for n in (1, 2)],
        "advances": [artifact(f"advance-{n}.json") for n in (1, 2)],
        "archives": [artifact(f"archive-{n}.json") for n in (1, 2)],
        "recoveries": [artifact(name) for name in recovery_names],
        "aid_originals": [artifact(name) for name in aid_names],
    }
    memory = combined_memory_evidence(periods=2).model_dump(mode="json")
    memory["campaign"] = campaign
    memory = CombinedMemoryEvidence.model_validate(memory)
    return (
        manifest,
        report,
        native,
        memory,
        Snapshot.model_validate(opening),
        tuple(Snapshot.model_validate(row) for row in ticks),
        deepcopy(records),
    )


def native_join_result(directory, manifest, report, native, memory, opening, ticks):
    from tools.devtools.national_native_evidence import NativeRunEvidence, evaluate_native
    from tools.devtools.national_storage_qualification import PlayableReport

    return evaluate_native(
        policy(),
        "ab" * 32,
        NativeRunEvidence.model_validate(manifest),
        directory,
        PlayableReport.model_validate(report),
        native,
        opening,
        ticks,
        playable_result(report, timing=native),
        memory,
    )


def test_native_trace_requires_period_proof_before_reopen(tmp_path):
    from tools.devtools.national_native_evidence import _trace
    from tools.devtools.national_windowed_qualification import ControlsEvidence

    *_values, records = native_join_evidence(tmp_path)
    controls = records["native-controls.json"]
    controls["actions"] = [
        row for row in controls["actions"] if row["action"] != "await_period_proof"
    ]
    with pytest.raises(ValueError, match="proof"):
        _trace(ControlsEvidence.model_validate(controls))


def rewrite_native_artifact(directory, manifest, name, record):
    raw = json.dumps(record).encode()
    (directory / name).write_bytes(raw)
    for entry in [
        manifest["controls"],
        manifest["opening"],
        *manifest["boundaries"],
        *manifest["advances"],
        *manifest["archives"],
        *manifest["recoveries"],
    ]:
        if entry["name"] == name:
            entry["sha256"] = hashlib.sha256(raw).hexdigest()
            return
    raise AssertionError("fixture artifact is not admitted")


def test_retained_period_proof_world_must_join_authenticated_material(tmp_path):
    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    controls = records["native-controls.json"]
    epoch = next(
        row["state"]["scope_epoch"] for row in controls["actions"] if row["action"] == "step"
    )
    changed = 0
    for row in controls["actions"]:
        if row["action"] in ("step", "status", "await_period_proof") and (
            row["state"]["durable_tick"],
            row["state"]["scope_epoch"],
        ) == (1, epoch):
            changed += 1
            row["state"]["world_hash"] = "fe" * 32
            if row["state"]["period_proof"]:
                row["state"]["period_proof"]["world_hash"] = "fe" * 32
    assert changed == 3, "mutate the actual Step/ready/fence triple"
    rewrite_native_artifact(tmp_path, manifest, "native-controls.json", controls)
    with pytest.raises(ValueError, match="timing custody|world"):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


@pytest.mark.parametrize(
    ("consumer", "defect"),
    [
        ("smoke", "duplicate_ready"),
        ("walk", "duplicate_ready"),
        ("smoke", "after_fence_tie"),
        ("walk", "after_fence_tie"),
        ("smoke", "transient"),
        ("walk", "transient"),
        ("walk", "navigation"),
    ],
)
def test_period_proof_has_one_ordered_ready_endpoint_and_protected_close(
    tmp_path, consumer, defect
):
    from tools.devtools.national_native_evidence import _trace, _walk_trace
    from tools.devtools.national_windowed_qualification import ControlsEvidence

    from tests.unit.tools.test_national_windowed_qualification import bounded_play_controls

    if consumer == "smoke":
        *_, records = native_join_evidence(tmp_path)
        raw = records["native-controls.json"]
        cause_index = next(i for i, a in enumerate(raw["actions"]) if a["action"] == "step")
        ready_index = cause_index + 1
        verify = _trace
    else:
        raw = bounded_play_controls().model_dump(mode="json")
        ready_index = 4
        verify = _walk_trace
    actions = raw["actions"]
    ready = deepcopy(actions[ready_index])
    fence_index = ready_index + 1
    if defect == "duplicate_ready":
        duplicate = deepcopy(ready)
        duplicate.update(
            started_monotonic_ns=ready["completed_monotonic_ns"] + 1,
            completed_monotonic_ns=ready["completed_monotonic_ns"] + 2,
        )
        actions.insert(fence_index, duplicate)
    elif defect == "transient":
        transient = deepcopy(ready)
        transient["state"]["organizer_pending"] = True
        transient.update(
            started_monotonic_ns=ready["started_monotonic_ns"] - 2,
            completed_monotonic_ns=ready["started_monotonic_ns"] - 1,
        )
        actions.insert(ready_index, transient)
    elif defect == "after_fence_tie":
        actions.pop(ready_index)
        fence = actions[ready_index]
        tie = fence["started_monotonic_ns"]
        fence["completed_monotonic_ns"] = tie
        ready.update(started_monotonic_ns=tie, completed_monotonic_ns=tie)
        if consumer == "walk":
            actions[3]["state"] = deepcopy(ready["state"])
        actions.insert(ready_index + 1, ready)
    else:
        actions[3]["state"] = deepcopy(ready["state"])
        previous = deepcopy(ready)
        previous.update(
            action="previous_period",
            event="applied",
            started_monotonic_ns=46,
            completed_monotonic_ns=47,
        )
        previous["state"].update(viewed_tick=8, generation=3)
        live = deepcopy(ready)
        live.update(
            action="return_live",
            event="applied",
            started_monotonic_ns=48,
            completed_monotonic_ns=49,
        )
        live["state"]["generation"] = 4
        for row in actions[ready_index:]:
            row["state"]["generation"] = 4
            if row["state"]["period_proof"]:
                row["state"]["period_proof"]["generation"] = 4
        actions[ready_index:ready_index] = [previous, live]
    for sequence, row in enumerate(actions, 1):
        row["sequence"] = sequence
    controls = ControlsEvidence.model_validate(raw)
    if defect == "transient":
        closes, _ = verify(controls)
        assert closes[0].actionable.sequence == ready_index + 2
    else:
        with pytest.raises(ValueError, match="proof|Play|ready"):
            verify(controls)


@pytest.mark.parametrize(
    ("consumer", "defect"),
    [("smoke", "published"), ("walk", "published"), ("smoke", "wrong_request")],
)
def test_first_strict_ready_cannot_be_filtered_before_endpoint_count(tmp_path, consumer, defect):
    from tools.devtools.national_native_evidence import _trace, _walk_trace
    from tools.devtools.national_windowed_qualification import ControlsEvidence

    from tests.unit.tools.test_national_windowed_qualification import bounded_play_controls

    if consumer == "smoke":
        *_, records = native_join_evidence(tmp_path)
        raw = records["native-controls.json"]
        verify = _trace
        cause_action = "step"
    else:
        raw = bounded_play_controls().model_dump(mode="json")
        verify = _walk_trace
        cause_action = "pause"
    actions = raw["actions"]
    fence_index = next(i for i, row in enumerate(actions) if row["action"] == "await_period_proof")
    ready_index = fence_index - 1
    clean = actions[ready_index]
    assert clean["action"] == "status" and clean["state"]["period_proof"] is None
    fence = actions[fence_index]
    assert fence["state"]["period_proof"] is not None
    early = deepcopy(clean)
    early.update(
        started_monotonic_ns=clean["started_monotonic_ns"] - 2,
        completed_monotonic_ns=clean["started_monotonic_ns"] - 1,
    )
    if defect == "published":
        early["state"]["period_proof"] = deepcopy(fence["state"]["period_proof"])
        early["state"]["archive_verified_tick"] = fence["state"]["archive_verified_tick"]
        clean["state"]["archive_verified_tick"] = fence["state"]["archive_verified_tick"]
    else:
        early["state"]["advance_request_id"] += 100
    actions.insert(ready_index, early)
    for sequence, row in enumerate(actions, 1):
        row["sequence"] = sequence
    controls = ControlsEvidence.model_validate(raw)
    cause = next(row for row in controls.actions if row.action == cause_action)
    proof = next(row for row in controls.actions if row.action == "await_period_proof")
    strict = [
        row
        for row in controls.actions
        if cause.sequence < row.sequence < proof.sequence
        and row.action == "status"
        and row.event == "observed"
        and row.reason is None
        and row.state.period_actionable
    ]
    assert len(strict) == 2, "both actual accepted strict rows must enter endpoint selection"
    assert strict[1].state.period_proof is None
    if defect == "published":
        assert strict[0].state.period_proof == proof.state.period_proof
        assert strict[0].state.archive_verified_tick == proof.state.archive_verified_tick
    else:
        assert strict[0].state.advance_request_id != strict[1].state.advance_request_id
    with pytest.raises(ValueError, match="proof|ready"):
        verify(controls)


def test_native_late_period_proof_extends_original_clock_without_extending_early_ready(tmp_path):
    from tools.devtools.national_storage_qualification import NativeTimings

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    record = records["advance-1.json"]
    record["archive_elapsed_ns"] = 10
    rewrite_native_artifact(tmp_path, manifest, "advance-1.json", record)
    timing = native.model_dump(mode="json")
    timing["archive_catchups"][0]["elapsed_ns"] = 10
    actions = records["native-controls.json"]["actions"]
    step = next(a for a in actions if a["action"] == "step")
    fence = next(a for a in actions if a["action"] == "await_period_proof")
    total = record["advance_elapsed_ns"] + record["archive_elapsed_ns"]
    assert total > step["completed_monotonic_ns"] - step["started_monotonic_ns"]
    assert total <= fence["completed_monotonic_ns"] - step["started_monotonic_ns"]
    assert (
        native_join_result(
            tmp_path, manifest, report, NativeTimings.model_validate(timing), memory, opening, ticks
        )["status"]
        == "qualified"
    )


@pytest.mark.parametrize(
    "fault",
    [
        "reordered",
        "duplicate",
        "stale_generation",
        "wrong_request",
        "unaccepted_status",
        "material_digest",
        "archive_outside",
        "memory_fence",
    ],
)
def test_native_period_proof_join_refuses_broken_cause_ready_fence(tmp_path, fault):
    from tools.devtools.national_storage_qualification import NativeTimings

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    controls = records["native-controls.json"]
    actions = controls["actions"]
    fence = next(a for a in actions if a["action"] == "await_period_proof")
    index = actions.index(fence)
    if fault == "reordered":
        actions[index - 1], actions[index] = actions[index], actions[index - 1]
    elif fault == "duplicate":
        actions.insert(index, deepcopy(fence))
    elif fault == "stale_generation":
        fence["state"]["generation"] += 1
        fence["state"]["period_proof"]["generation"] += 1
    elif fault == "wrong_request":
        for row in actions[index - 2 : index + 1]:
            row["state"]["advance_request_id"] += 100
        fence["state"]["period_proof"]["request_id"] += 100
    elif fault == "unaccepted_status":
        actions[index - 1].update(event="refused", reason="control_stale_or_unavailable")
    elif fault == "material_digest":
        fence["state"]["period_proof"]["material_record_sha256"] = "fe" * 32
    elif fault == "archive_outside":
        records["advance-1.json"]["archive_elapsed_ns"] = 100_000
        rewrite_native_artifact(tmp_path, manifest, "advance-1.json", records["advance-1.json"])
        timing = native.model_dump(mode="json")
        timing["archive_catchups"][0]["elapsed_ns"] = 100_000
        native = NativeTimings.model_validate(timing)
    elif fault == "memory_fence":
        # Still within the original run wall, beyond the retained sampler.
        shift = memory.interval_end_monotonic_ns - fence["started_monotonic_ns"] + 1
        for row in actions[index:]:
            row["started_monotonic_ns"] += shift
            row["completed_monotonic_ns"] += shift
    if fault in ("reordered", "duplicate"):
        for sequence, row in enumerate(actions, 1):
            row.update(
                sequence=sequence,
                started_monotonic_ns=sequence * 10,
                completed_monotonic_ns=sequence * 10 + 5,
            )
    rewrite_native_artifact(tmp_path, manifest, "native-controls.json", controls)
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


def test_native_previous_evidence_format_cannot_be_relabelled(tmp_path):
    from tools.devtools.national_native_evidence import NativeRunEvidence

    manifest, *_rest = native_join_evidence(tmp_path)
    manifest["version"] = 3
    manifest["scope"] = "native_material_timing_recovery_join_v3"
    with pytest.raises(ValueError):
        NativeRunEvidence.model_validate(manifest)


def test_native_runner_assembles_the_actual_consuming_report_without_state_reconstruction(
    tmp_path, monkeypatch
):
    """Designed records exercise the real report writer and evaluator, not play."""
    import json
    import time

    from tools.devtools import national_native_runner as runner
    from tools.devtools.national_native_evidence import (
        AdvanceRecord,
        MaterialRecord,
        RecoveryRecord,
    )
    from tools.devtools.national_storage_qualification import (
        CombinedMemoryEvidence,
        PlayableBoundary,
    )

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    run = object.__new__(runner.NativeRun)
    run.directory = tmp_path
    run.mode = "memory_capture"
    run.policy_hash = manifest["policy_sha256"]
    run.campaign = manifest["campaign"]
    run._foundation = manifest["foundation_sha256"]
    run.periods = 2
    run.started = 0
    monkeypatch.setattr(time, "monotonic_ns", lambda: native.run.elapsed_ns)
    run.opening = MaterialRecord.model_validate(records["material-0.json"])
    run.material = [MaterialRecord.model_validate(records[f"material-{i}.json"]) for i in (1, 2)]
    run.boundaries = [PlayableBoundary.model_validate(row) for row in report["boundaries"]]
    run.advances = [AdvanceRecord.model_validate(records[f"advance-{i}.json"]) for i in (1, 2)]
    run.mixed_recovery = None
    run.recoveries = [
        (row["name"], RecoveryRecord.model_validate(records[row["name"]]))
        for row in manifest["recoveries"]
    ]
    run.snapshots = list(ticks)
    raw_memory = memory.model_dump(mode="json")
    for key, name in (
        ("ownership_record_sha256", "ownership"),
        ("source_manifest_sha256", "combined-memory-source.sha256"),
        ("executable_manifest_sha256", "combined-memory-executables.json"),
    ):
        (tmp_path / name).write_bytes(b"Designed custody control")
        raw_memory[key] = hashlib.sha256((tmp_path / name).read_bytes()).hexdigest()

    (tmp_path / "source-before.sha256").write_bytes(
        (tmp_path / "combined-memory-source.sha256").read_bytes()
    )
    (tmp_path / "normal-binaries.json").write_bytes(b"Designed executable roster")

    def refuse_reconstruction(*_args, **_kwargs):
        raise AssertionError("report assembly must consume immutable native facts")

    monkeypatch.setattr(runner.psycopg, "connect", refuse_reconstruction)
    run.reports()
    assembled_manifest = json.loads((tmp_path / "native-window-evidence.json").read_bytes())
    assembled_report = json.loads((tmp_path / "national-playable-qualification.json").read_bytes())
    assert (
        assembled_report["independent_economic_accounting"]
        == report["independent_economic_accounting"]
    )
    assert (
        assembled_report["independent_account_posting_audit"]
        == report["independent_account_posting_audit"]
    )
    assert assembled_report["native_window_evidence"] == "not_run"
    result = native_join_result(
        tmp_path,
        assembled_manifest,
        assembled_report,
        native,
        CombinedMemoryEvidence.model_validate(raw_memory),
        opening,
        ticks,
    )
    assert result["status"] == "qualified"


def test_native_material_join_keeps_enjoyment_separate_and_requires_combined_capture(tmp_path):
    manifest, report, native, memory, opening, ticks, _records = native_join_evidence(tmp_path)
    result = native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)
    assert result["status"] == "qualified"
    assert result["actual_periods"] == 2
    assert result["enjoyment_status"] == "unqualified"
    assert (
        native_join_result(tmp_path, manifest, report, native, None, opening, ticks)["status"]
        == "incomplete"
    )


@pytest.mark.parametrize(
    "fault",
    [
        "missing-graph",
        "changed-graph",
        "crossed-foundations",
        "changed-campaign",
        "changed-policy",
        "later-epoch",
        "positive-tick",
        "old-material-version",
        "old-manifest-version",
        "missing-manifest-graph",
    ],
)
def test_native_opening_requires_its_distinct_authenticated_foundations(tmp_path, fault):
    import json

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    original = records["material-0.json"]
    if fault == "missing-graph":
        original["opening"].pop("graph_foundation_sha256")
    elif fault == "changed-graph":
        original["opening"]["graph_foundation_sha256"] = "ef" * 32
    elif fault == "crossed-foundations":
        original["opening"]["graph_foundation_sha256"] = manifest["foundation_sha256"]
        original["opening"]["foundation_sha256"] = manifest["graph_foundation_sha256"]
    elif fault == "changed-campaign":
        original["opening"]["campaign"] = "11111111-1111-1111-1111-111111111111"
    elif fault == "changed-policy":
        original["opening"]["policy_sha256"] = "ef" * 32
    elif fault == "later-epoch":
        original["runtime_epoch"] += 1
    elif fault == "positive-tick":
        original["tick"] = 1
    elif fault == "old-material-version":
        original["version"] = 2
    elif fault == "old-manifest-version":
        manifest["version"] = 2
        manifest["scope"] = "native_material_timing_recovery_join_v2"
    else:
        manifest.pop("graph_foundation_sha256")
    raw = json.dumps(original).encode()
    (tmp_path / "material-0.json").write_bytes(raw)
    manifest["opening"]["sha256"] = hashlib.sha256(raw).hexdigest()
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


def test_native_opening_ignores_stale_readiness_without_admitting_its_epoch(tmp_path):
    import json
    from copy import deepcopy

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    controls = records["native-controls.json"]
    stale = deepcopy(controls["actions"][0])
    stale.update(event="refused", reason="control_stale_or_unavailable")
    stale["state"]["scope_epoch"] = 999
    for action in controls["actions"]:
        action["sequence"] += 1
        action["started_monotonic_ns"] += 10
        action["completed_monotonic_ns"] += 10
    controls["actions"].insert(0, stale)
    raw = json.dumps(controls).encode()
    (tmp_path / "native-controls.json").write_bytes(raw)
    manifest["controls"]["sha256"] = hashlib.sha256(raw).hexdigest()
    assert (
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)["status"]
        == "qualified"
    )
    records["material-0.json"]["runtime_epoch"] = 999
    raw = json.dumps(records["material-0.json"]).encode()
    (tmp_path / "material-0.json").write_bytes(raw)
    manifest["opening"]["sha256"] = hashlib.sha256(raw).hexdigest()
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


def test_native_join_requires_original_advance_timing_custody(tmp_path):
    manifest, report, native, memory, opening, ticks, _records = native_join_evidence(tmp_path)
    manifest.pop("advances", None)
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


def test_native_join_refuses_substituted_commit_or_archive_timings(tmp_path):
    from tools.devtools.national_storage_qualification import NativeTimings

    manifest, report, native, memory, opening, ticks, _records = native_join_evidence(tmp_path)
    timing = native.model_dump(mode="json")
    timing["advances"][0]["elapsed_ns"] = 2
    timing["archive_catchups"][0]["elapsed_ns"] = 2
    with pytest.raises(ValueError):
        native_join_result(
            tmp_path, manifest, report, NativeTimings.model_validate(timing), memory, opening, ticks
        )


def test_native_reopen_limit_cannot_stop_before_the_authenticated_client_read(tmp_path):
    import json

    from tools.devtools.national_storage_qualification import NativeTimings

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    name = manifest["recoveries"][0]["name"]
    record = records[name]
    record["cold_reopen_elapsed_ns"] = 0
    raw = json.dumps(record).encode()
    (tmp_path / name).write_bytes(raw)
    manifest["recoveries"][0]["sha256"] = hashlib.sha256(raw).hexdigest()
    timing = native.model_dump(mode="json")
    timing["cold_reopens"][0]["elapsed_ns"] = 0
    with pytest.raises(ValueError):
        native_join_result(
            tmp_path, manifest, report, NativeTimings.model_validate(timing), memory, opening, ticks
        )


@pytest.mark.parametrize(
    "fault",
    [
        "missing-original",
        "missing-recovery",
        "missing-advance",
        "changed-file",
        "unadmitted-epoch",
        "mismatched-source",
        "old-version",
    ],
)
def test_native_join_refuses_incomplete_or_changed_custody(tmp_path, fault):
    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    if fault == "missing-original":
        manifest["aid_originals"].pop()
    elif fault == "missing-recovery":
        manifest["recoveries"].pop()
    elif fault == "missing-advance":
        manifest["advances"].pop()
    elif fault == "changed-file":
        (tmp_path / "material-1.json").write_text("{}")
    elif fault == "mismatched-source":
        manifest["source_manifest_sha256"] = "cd" * 32
    elif fault == "old-version":
        manifest["version"] = 0
    else:
        import json

        records["native-controls.json"]["actions"][1]["state"]["scope_epoch"] += 1
        raw = json.dumps(records["native-controls.json"]).encode()
        (tmp_path / "native-controls.json").write_bytes(raw)
        manifest["controls"]["sha256"] = hashlib.sha256(raw).hexdigest()
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


def test_native_cli_requires_real_material_and_memory_evidence(monkeypatch, capsys):
    import sys

    from tools.devtools.national_storage_qualification import main

    monkeypatch.setattr(sys, "argv", ["measure", "--qualify-native"])
    with pytest.raises(SystemExit) as error:
        main()
    assert error.value.code == 2
    assert "unrecognized arguments: --qualify-native" in capsys.readouterr().err


@pytest.mark.parametrize(
    "name,mutate",
    [
        ("advance-1.json", lambda row: row.update(advance_elapsed_ns=2)),
        ("advance-1.json", lambda row: row.update(archive_elapsed_ns=2)),
        ("advance-1.json", lambda row: row["runtime_scope"].update(epoch=8)),
        ("advance-1.json", lambda row: row["expected_tail"].update(tick_content_hash="cd" * 32)),
        ("advance-1.json", lambda row: row["committed_tail"].update(world_hash="cd" * 32)),
        ("advance-1.json", lambda row: row["committed_tail"].update(resolve_tick=2)),
        ("advance-1.json", lambda row: row.update(material_record_sha256="cd" * 32)),
        ("advance-1.json", lambda row: row.update(advance_measurement="engine_only")),
        ("advance-1.json", lambda row: row.update(version=True)),
        ("advance-1.json", lambda row: row.update(archive_elapsed_ns=None)),
        ("archive-1.json", lambda row: row["archive"].update(dossier_sha256="cd" * 32)),
        ("archive-1.json", lambda row: row["archive"].update(captured_tail_tick=2)),
        ("archive-1.json", lambda row: row.update(graph_foundation_sha256="ef" * 32)),
        ("material-1.json", lambda row: row["facts"].update(nominal_world_hash="cd" * 32)),
        ("material-1.json", lambda row: row["facts"].update(canonical_receipt_sha256="cd" * 32)),
        ("material-1.json", lambda row: row["aid"]["selected_aid"][0].update(quantity=99)),
        ("material-2.json", lambda row: row["facts"].update(production_renewal=None)),
        ("material-1.json", lambda row: row.update(version=True)),
        ("material-1.json", lambda row: row["facts"].update(county_roster_sha256="cd" * 32)),
        ("material-1.json", lambda row: row["economic_summary"].update(funded_wage_periods=0)),
        ("material-2.json", lambda row: row["aid_summary"].update(accepted_original_commands=0)),
        ("material-2.json", lambda row: row["trade_summary"].update(periods=1)),
        ("recovery-1-8.json", lambda row: row["source"].update(material_register_sha256="cd" * 32)),
        (
            "recovery-1-8.json",
            lambda row: row["authenticated_read"]["aid_summary"].update(
                accepted_original_commands=0
            ),
        ),
        ("recovery-1-8.json", lambda row: row.update(original_organizer_sha256="cd" * 32)),
        ("recovery-1-8.json", lambda row: row["authenticated_read"].update(facts={})),
        ("recovery-1-8.json", lambda row: row["restored_scope"].update(epoch=9)),
        ("native-controls.json", lambda row: row["actions"][1].update(sequence=1)),
        ("aid-" + "01" * 32 + ".json", lambda row: row["review"]["before"].update(view={})),
        (
            "aid-" + "01" * 32 + ".json",
            lambda row: row["review"]["admission"].update(required_hours=0),
        ),
    ],
    ids=[
        "advance-time",
        "archive-time",
        "advance-epoch",
        "advance-source-hash",
        "advance-world-hash",
        "advance-commit-tail",
        "advance-material-file",
        "advance-mislabel",
        "advance-version",
        "advance-incomplete-archive",
        "archive-dossier",
        "archive-tail",
        "archive-foundation",
        "world",
        "receipt",
        "aid-posting",
        "renewal",
        "record-version",
        "boundary-roster",
        "economic-prefix-summary",
        "aid-terminal-summary",
        "trade-terminal-summary",
        "recovery-register",
        "recovery-summary",
        "recovery-organizer",
        "recovery-refold",
        "recovery-epoch",
        "control-sequence",
        "original-source-view",
        "original-preview",
    ],
)
def test_native_join_authenticates_components_beyond_file_hashes(tmp_path, name, mutate):
    import json

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    mutate(records[name])
    raw = json.dumps(records[name]).encode()
    (tmp_path / name).write_bytes(raw)
    for artifact in (
        manifest["controls"],
        manifest["opening"],
        *manifest["boundaries"],
        *manifest["advances"],
        *manifest["archives"],
        *manifest["recoveries"],
        *manifest["aid_originals"],
    ):
        if artifact["name"] == name:
            artifact["sha256"] = hashlib.sha256(raw).hexdigest()
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


@pytest.mark.parametrize("fault", ["missing", "duplicate", "substituted", "digest"])
def test_native_opening_authenticates_its_exact_county_roster(tmp_path, fault):
    import json

    manifest, report, native, memory, opening, ticks, records = native_join_evidence(tmp_path)
    original = records["material-0.json"]
    roster = original["opening"]["county_geoids"]
    if fault == "missing":
        roster.pop()
    elif fault == "duplicate":
        roster[-1] = roster[-2]
    elif fault == "substituted":
        roster[-1] = "99999"
    else:
        original["opening"]["county_roster_sha256"] = "ef" * 32
    if fault != "digest":
        # Re-sign the file and roster: the admission must still compare the
        # exact set with independently captured PostgreSQL and boundary facts.
        original["opening"]["county_roster_sha256"] = hashlib.sha256(
            json.dumps(roster, separators=(",", ":")).encode("ascii")
        ).hexdigest()
    raw = json.dumps(original).encode()
    (tmp_path / "material-0.json").write_bytes(raw)
    manifest["opening"]["sha256"] = hashlib.sha256(raw).hexdigest()
    with pytest.raises(ValueError):
        native_join_result(tmp_path, manifest, report, native, memory, opening, ticks)


def test_cash_qualifies_practice_without_certifying_consumed_food():
    report = operational_aid_evidence()
    facts = report["independent_account_posting_audit"]["periods"]
    response = facts[1]["independent_practices"].pop()
    response.update(
        dispatch_period=1,
        period=1,
        first_response_period=1,
        food_consumed=False,
        food_consumed_quantity=0,
        food_consumption_period=None,
        cash_received_micros="3",
        cash_received_period=1,
    )
    facts[0]["independent_practices"] = [response]
    facts[0]["selected_aid"][0].update(
        outcome="CashGranted",
        quantity=0,
        cash_micros="3",
        dispatch_period=1,
        mandate=response["mandate"],
    )
    facts[1]["selected_aid"] = []
    report["remote_consumed"] = False
    result = playable_result(report)
    assert result["operational_smoke_status"] == "qualified"
    assert result["positive_aid_practice_status"] == "incomplete"
    facts[0]["selected_aid"][0]["cash_micros"] = "4"
    assert playable_result(report)["operational_smoke_status"] == "incomplete"
    facts[0]["selected_aid"] = []
    assert playable_result(report)["operational_smoke_status"] == "incomplete"


@pytest.mark.parametrize(
    "mutation",
    [
        lambda row: row.pop("food_consumed"),
        lambda row: row.update(consumed_support=True),
        lambda row: row.update(food_consumption_period=1),
        lambda row: row.update(food_consumed=False),
        lambda row: row.update(cash_received_micros="3", cash_received_period=None),
        lambda row: row.update(first_response_period=3),
    ],
    ids=[
        "missing-food-fact",
        "obsolete-alias",
        "wrong-food-date",
        "changed-food-flag",
        "missing-cash-date",
        "future-response",
    ],
)
def test_support_audit_requires_strict_actual_food_and_cash_dates(mutation):
    report = operational_aid_evidence()
    mutation(report["independent_account_posting_audit"]["periods"][1]["independent_practices"][0])
    with pytest.raises(ValueError):
        playable_result(report)


def test_current_aid_boundary_requires_v3_and_explicit_food_facts():
    from tools.devtools.national_native_evidence import AidBoundary

    period = playable_evidence()[0]["independent_account_posting_audit"]["periods"][0]
    current = AidBoundary.model_validate(period)
    assert current.independent_practices[0].food_consumed_quantity == 1
    for version in (1, 2, True, "3"):
        with pytest.raises(ValueError):
            AidBoundary.model_validate({**period, "version": version})
    for field in ("food_consumed", "cash_received_period", "first_response_period"):
        missing = current.model_dump(mode="json")
        missing["independent_practices"][0].pop(field)
        with pytest.raises(ValueError):
            AidBoundary.model_validate(missing)


def retained_cash_evidence(consumed_quantity=1, count=2):
    report = operational_aid_evidence(count=count)
    facts = report["independent_account_posting_audit"]["periods"]
    arrival = facts[1]["independent_practices"][0]
    first = deepcopy(arrival)
    first.update(
        period=1,
        first_response_period=1,
        food_consumed=False,
        food_consumed_quantity=0,
        food_consumption_period=None,
        cash_received_micros="3",
        cash_received_period=1,
    )
    facts[0]["independent_practices"] = [first]
    facts[0]["selected_aid"].append(
        {
            "original_commitment": first["original_commitment"],
            "mandate": first["mandate"],
            "dispatch_period": 1,
            "outcome": "CashGranted",
            "quantity": 0,
            "cash_micros": "3",
        }
    )
    arrival.update(
        first_response_period=1,
        qualifying_received_support=consumed_quantity > 0,
        food_consumed=consumed_quantity > 0,
        food_consumed_quantity=consumed_quantity,
        food_consumption_period=2 if consumed_quantity else None,
        finite_practice_completed=False,
        outcome="aid_response_retained",
        partner_actor=None,
        partner_response="not_requested",
        recipient_debited_hours=0,
    )
    report["remote_consumed"] = consumed_quantity > 0
    if count > 2:
        facts[-1]["independent_practices"] = facts[1]["independent_practices"]
        facts[-1]["selected_aid"] = facts[1]["selected_aid"]
        facts[1]["independent_practices"] = []
        facts[1]["selected_aid"] = []
        arrival.update(period=count, food_consumption_period=count if consumed_quantity else None)
    return report


@pytest.mark.parametrize("consumed_quantity", [0, 1])
def test_retained_cash_response_uses_original_period_posting_not_arrival_period(consumed_quantity):
    report = retained_cash_evidence(consumed_quantity)
    facts = report["independent_account_posting_audit"]["periods"]
    first = facts[0]["independent_practices"][0]
    arrival = facts[1]["independent_practices"][0]
    assert playable_result(report)["operational_smoke_status"] == "qualified"
    assert first["food_consumed"] is False and first["food_consumption_period"] is None
    assert arrival["cash_received_micros"] == "0" and arrival["cash_received_period"] is None
    facts[0]["selected_aid"].pop()
    assert playable_result(report)["operational_smoke_status"] == "incomplete"


def cash_only_producer_practice():
    """Map the committed Rust close with the same fields as qualification_audit/aid/practice.rs."""
    import json

    fixture = json.loads(
        (
            Path(__file__).resolve().parents[3]
            / "rust/crates/babylon-persistence/tests/fixtures/cash_only_no_food_v20.json"
        ).read_bytes()
    )
    resolution = fixture["resolutions"][0]
    support, practice = resolution["support"], resolution["practice"]
    assert support["status"] == "not_requested"
    assert support["cash_status"] == "granted"
    assert practice["time_use"] == []
    return fixture, {
        "original_commitment": support["original_commitment_id"],
        "material_commitment_id": support["material_commitment_id"],
        "practice_receipt_id": practice["receipt_id"],
        "first_response_receipt_id": practice["receipt_id"],
        # Designed digest for this shape test. The live join hashes the SQL receipt bytes.
        "first_response_receipt_sha256": [91] * 32,
        "absent_contribution_use_ids": [],
        "contribution_postings": [],
        "mandate": support["mandate_id"],
        "dispatch_period": support["dispatch_period"],
        "period": practice["period"],
        "qualifying_received_support": int(
            support["material_postings"]["payer_cash_granted_micros"]
        )
        > 0,
        "food_consumed": False,
        "food_consumed_quantity": 0,
        "food_consumption_period": None,
        "cash_received_micros": support["material_postings"]["payer_cash_granted_micros"],
        "cash_received_period": support["period"],
        "first_response_period": resolution["pending"]["response"]["period"],
        "partner_actor": practice["partner_actor_id"],
        "partner_response": practice["partner_response"],
        "outcome": practice["outcome"],
        "recipient_debited_hours": 0,
        "finite_practice_completed": practice["outcome"] == "aid_practice_completed",
    }


def test_actual_cash_producer_inability_is_valid_incomplete_evidence():
    from tools.devtools.national_native_evidence import AidBoundary

    fixture, practice = cash_only_producer_practice()
    report = operational_aid_evidence()
    command = practice["original_commitment"]
    report["aid_periods"][0]["commitment"] = fixture["accepted"]
    audit = report["independent_account_posting_audit"]
    first, later = audit["periods"]
    first["independent_practices"] = [practice]
    first["selected_aid"] = [
        {
            "original_commitment": command,
            "mandate": practice["mandate"],
            "dispatch_period": practice["dispatch_period"],
            "outcome": "CashGranted",
            "quantity": 0,
            "cash_micros": practice["cash_received_micros"],
        }
    ]
    later.update(selected_aid=[], independent_practices=[])
    report["remote_consumed"] = False
    report["independent_finite_aid_practice"].update(
        completed_original_commands=[], terminal_original_commands=[command]
    )
    parsed = AidBoundary.model_validate(first).independent_practices[0]
    assert parsed.partner_response == "unable_to_participate"
    assert parsed.outcome == "insufficient_time"
    assert parsed.qualifying_received_support and parsed.cash_received_micros == "3"
    assert not parsed.food_consumed and parsed.food_consumption_period is None
    assert not parsed.finite_practice_completed and parsed.recipient_debited_hours == 0
    assert playable_result(report)["operational_smoke_status"] == "incomplete"


@pytest.mark.parametrize("changed_date,count", [(None, 2), (2, 2), (2, 4)])
def test_retained_response_cannot_erase_or_retime_first_attempt(changed_date, count):
    report = retained_cash_evidence(count=count)
    horizon_policy = configured(routine_smoke_periods=count)
    assert (
        playable_result(report, count=count, selected_policy=horizon_policy)[
            "operational_smoke_status"
        ]
        == "qualified"
    )
    arrival = report["independent_account_posting_audit"]["periods"][-1]["independent_practices"][0]
    arrival["first_response_period"] = changed_date
    with pytest.raises(ValueError):
        playable_result(report, count=count, selected_policy=horizon_policy)


def test_retained_response_requires_a_witnessed_first_attempt():
    report = retained_cash_evidence()
    # Keep the old positive summary and cash posting: neither replaces the missing response.
    report["independent_account_posting_audit"]["periods"][0]["independent_practices"] = []
    assert playable_result(report)["operational_smoke_status"] == "incomplete"


@pytest.mark.parametrize(
    "response,outcome",
    [
        ("participated", "aid_practice_completed"),
        ("refused", "aid_practice_uncompleted"),
        ("no_response", "aid_practice_uncompleted"),
        ("unable_to_participate", "insufficient_time"),
    ],
)
def test_first_response_outcomes_survive_retention_and_cannot_be_retried(response, outcome):
    from tools.devtools.national_storage_qualification import AidPracticeEvidence

    report = retained_cash_evidence()
    facts = report["independent_account_posting_audit"]["periods"]
    first, retained = facts[0]["independent_practices"][0], facts[1]["independent_practices"][0]
    completed = outcome == "aid_practice_completed"
    first.update(
        partner_response=response,
        outcome=outcome,
        finite_practice_completed=completed,
        recipient_debited_hours=int(completed),
    )
    report["independent_finite_aid_practice"]["completed_original_commands"] = (
        [first["original_commitment"]] if completed else []
    )
    # Frozen current evidence survives JSON round-trip without changing the first date/outcome.
    parsed = AidPracticeEvidence.model_validate(first)
    assert AidPracticeEvidence.model_validate_json(parsed.model_dump_json()) == parsed
    retained_parsed = AidPracticeEvidence.model_validate(retained)
    assert (
        AidPracticeEvidence.model_validate_json(retained_parsed.model_dump_json())
        == retained_parsed
    )
    assert retained_parsed.partner_response == "not_requested"
    assert retained_parsed.recipient_debited_hours == 0
    assert not retained_parsed.finite_practice_completed
    assert playable_result(report)["operational_smoke_status"] == (
        "qualified" if completed else "incomplete"
    )
    assert retained["first_response_period"] == parsed.period == 1
    retained.update(
        first_response_period=2,
        outcome="aid_practice_completed",
        finite_practice_completed=True,
        partner_actor=first["partner_actor"],
        partner_response="participated",
        recipient_debited_hours=1,
    )
    with pytest.raises(ValueError):
        playable_result(report)


@pytest.mark.parametrize("response", ["unknown", "", None, True])
def test_partner_response_vocabulary_stays_closed(response):
    from tools.devtools.national_storage_qualification import AidPracticeEvidence

    _, row = cash_only_producer_practice()
    row["partner_response"] = response
    with pytest.raises(ValueError):
        AidPracticeEvidence.model_validate(row)


def test_pending_support_has_no_first_response_date():
    from tools.devtools.national_storage_qualification import AidPracticeEvidence

    _, row = cash_only_producer_practice()
    row.update(
        outcome="aid_awaiting_support",
        partner_response="not_requested",
        partner_actor=None,
        first_response_period=None,
        first_response_receipt_id=None,
        first_response_receipt_sha256=None,
        qualifying_received_support=False,
        cash_received_micros="0",
        cash_received_period=None,
    )
    assert AidPracticeEvidence.model_validate(row).first_response_period is None
    row["first_response_period"] = 1
    with pytest.raises(ValueError):
        AidPracticeEvidence.model_validate(row)


@pytest.mark.parametrize("date", [None, 1])
def test_fresh_response_requires_its_actual_containing_period(date):
    from tools.devtools.national_storage_qualification import AidPracticeEvidence

    row = operational_aid_evidence()["independent_account_posting_audit"]["periods"][1][
        "independent_practices"
    ][0]
    assert row["period"] == row["first_response_period"] == 2
    row["first_response_period"] = date
    with pytest.raises(ValueError):
        AidPracticeEvidence.model_validate(row)


@pytest.mark.parametrize(
    "fault", ["posted_amount", "original_preview_bool", "posted_preview_bool", "matching"]
)
def test_original_reconciliation_matches_strictly_typed_each_copy(
    tmp_path: Path, fault: str
) -> None:
    import json

    from tools.devtools.national_native_evidence import NativeRunEvidence, _originals
    from tools.devtools.national_storage_qualification import PlayableReport
    from tools.devtools.national_windowed_qualification import ControlsEvidence

    manifest, report, *_unused, records = native_join_evidence(tmp_path)
    controls = ControlsEvidence.model_validate(records["native-controls.json"])
    entry = manifest["aid_originals"][0]
    row = report["aid_periods"][0]
    row["preview"] = deepcopy(row["preview"])
    row["commitment"] = deepcopy(row["commitment"])
    if fault == "posted_amount":
        row["commitment"]["command"]["allocation"]["aid"]["food_quantity"] = 2
    elif fault == "posted_preview_bool":
        row["preview"]["allocation"]["aid"]["food_quantity"] = True
    elif fault == "original_preview_bool":
        original = json.loads((tmp_path / entry["name"]).read_bytes())
        original["review"]["admission"]["allocation"]["aid"]["food_quantity"] = True
        data = json.dumps(original).encode()
        (tmp_path / entry["name"]).write_bytes(data)
        entry["sha256"] = hashlib.sha256(data).hexdigest()
    if fault == "matching":
        assert (
            _originals(
                NativeRunEvidence.model_validate(manifest),
                tmp_path,
                controls,
                PlayableReport.model_validate(report),
            )
            == 2
        )
    else:
        with pytest.raises(ValueError):
            _originals(
                NativeRunEvidence.model_validate(manifest),
                tmp_path,
                controls,
                PlayableReport.model_validate(report),
            )


@pytest.mark.parametrize(
    ("dispositions", "installed", "valid"),
    [
        ([(4, "Granted", 2)], {3}, True),
        ([(4, "Granted", 2)], {5}, False),
        ([(4, "Granted", 2)], {3, 5}, False),
        ([(4, "Granted", 1), (6, "Lost", 1)], {3, 4, 5}, True),
        ([(4, "Granted", 1)], set(range(3, 11)), True),
    ],
)
def test_mixed_freight_reopen_must_match_the_actual_outstanding_quantity(
    dispositions, installed, valid
):
    from types import SimpleNamespace

    from tools.devtools import national_native_evidence as e
    from tools.devtools.national_windowed_qualification import PendingFreight

    original, mandate, material, receipt = [(x,) * 32 for x in range(1, 5)]
    freight = PendingFreight(
        original_commitment_id=original,
        material_commitment_id=material,
        mandate_id=mandate,
        dispatch_period=3,
        first_response_receipt_id=receipt,
    )
    stages = {
        p: SimpleNamespace(
            state=SimpleNamespace(
                installed_organizer=SimpleNamespace(
                    pending_freight=[freight] if p in installed else []
                )
            )
        )
        for p in range(1, 11)
    }
    legs = [
        {"period": p, "outcome": outcome, "quantity": q}
        for p, outcome, q in [(3, "Dispatched", 2), (3, "CashGranted", 0), *dispositions]
    ]
    args = stages, legs, original, mandate, 3, material, {"receipt_id": receipt, "period": 3}
    if valid:
        assert e.verify_freight_reopens(*args, remote=True) == sorted(installed)
    else:
        with pytest.raises(ValueError, match="outstanding"):
            e.verify_freight_reopens(*args, remote=True)


@pytest.mark.parametrize("review_tick", [4, 5, 6])
def test_walk_evaluator_rejects_cash_review_until_the_last_parcel_settles(review_tick):
    from types import SimpleNamespace

    from tools.devtools import national_native_evidence as e
    from tools.devtools.national_windowed_qualification import AidAllocation, AidAmounts

    original = (7,) * 32

    def basket(food, cash):
        return AidAllocation(aid=AidAmounts(food_quantity=food, cash_micros=str(cash)))

    mixed = SimpleNamespace(
        commitment_id=original,
        resolves_period=3,
        command=SimpleNamespace(allocation=basket(2, 280000000)),
    )
    stages = {
        period: SimpleNamespace(
            state=SimpleNamespace(
                durable_tick=period,
                installed_organizer=SimpleNamespace(
                    period=period,
                    pending_freight=(
                        [SimpleNamespace(original_commitment_id=original)] if period < 6 else []
                    ),
                ),
            )
        )
        for period in (4, 5, 6)
    }
    rows = [
        SimpleNamespace(
            period=p,
            selected_aid=[
                {
                    "original_commitment": list(original),
                    "outcome": outcome,
                    "quantity": q,
                }
            ],
        )
        for p, outcome, q in [(3, "Dispatched", 2), (4, "Lost", 1), (6, "Granted", 1)]
    ]
    state = SimpleNamespace(
        durable_tick=review_tick, choice="local_aid", aid_allocation=basket(0, 1000000000)
    )
    trace = SimpleNamespace(actions=[SimpleNamespace(action="review", state=state)])
    if review_tick == 6:
        e.verify_mixed_follow_up(trace, stages, rows, mixed)
    else:
        with pytest.raises(ValueError, match="follow-up preceded"):
            e.verify_mixed_follow_up(trace, stages, rows, mixed)


@pytest.mark.parametrize("fault", ["none", "slow", "slow_read", "epoch", "marker"])
def test_extra_mixed_recovery_has_its_own_typed_marker_epoch_and_budget(tmp_path, fault):
    from tools.devtools import national_native_evidence as e
    from tools.devtools.national_windowed_qualification import ActionObservation, ControlState

    _manifest, _report, _native, _memory, _opening, _ticks, records = native_join_evidence(tmp_path)
    original = e.MaterialRecord.model_validate(records["material-2.json"])
    ordinary = next(
        a
        for a in records["native-controls.json"]["actions"]
        if a["action"] == "reopen" and a["state"]["durable_tick"] == 2
    )
    mixed = deepcopy(
        next(
            a["state"]["commitment"]
            for a in records["native-controls.json"]["actions"]
            if a["action"] == "confirm"
            and a["state"]["commitment"]["command"]["choice"] == "remote_aid"
        )
    )
    mixed["command"]["expected_period"] = 2
    mixed["command"]["allocation"] = {"aid": {"food_quantity": 2, "cash_micros": "280000000"}}
    mixed["resolves_period"] = 3
    ordinary["state"]["commitment"] = mixed
    prior = ControlState.model_validate(ordinary["state"])
    new = deepcopy(ordinary)
    new["state"]["scope_epoch"] += 1
    new["state"]["generation"] += 1
    new["completed_monotonic_ns"] += 190_000_000_000
    action = ActionObservation.model_validate(new)
    packet = deepcopy(records[f"recovery-2-{prior.scope_epoch}.json"])
    packet["previous_scope"]["epoch"] = prior.scope_epoch
    packet["restored_scope"]["epoch"] = action.state.scope_epoch
    packet["authenticated_read"]["runtime_epoch"] = action.state.scope_epoch
    packet["authenticated_read"]["observation_generation"] = action.state.generation
    if fault == "slow":
        packet["cold_reopen_elapsed_ns"] = 181_000_000_000
    if fault == "slow_read":
        packet["authenticated_read"]["production_read_elapsed_ns"] = 181_000_000_000
        packet["cold_reopen_elapsed_ns"] = 182_000_000_000
    if fault == "epoch":
        packet["previous_scope"]["epoch"] -= 1
    if fault == "marker":
        packet["source"]["tick_content_hash"] = "ef" * 32
    receipt = e.RecoveryRecord.model_validate(packet)
    if fault == "none":
        e.verify_mixed_recovery(prior, action, original, receipt, policy(), "ab" * 32)
    else:
        with pytest.raises(ValueError, match="mixed.*recovery"):
            e.verify_mixed_recovery(prior, action, original, receipt, policy(), "ab" * 32)


def test_normal_native_member_measures_ordinary_play_without_a_sampler(tmp_path):
    manifest, report, timing, _memory, opening, ticks, _ = native_join_evidence(tmp_path)
    manifest["measurement_mode"] = "normal_play"
    result = native_join_result(tmp_path, manifest, report, timing, None, opening, ticks)
    assert result["status"] == "qualified"
    assert result["combined_memory_status"] == "not_measured"


def test_retained_ordinary_snapshot_requires_the_same_stage_campaign_and_frame_hashes():
    from tools.devtools.wayne_qualification_storage import (
        StorageRefusal,
        validate_ordinary_publication,
    )

    campaign = "81b979ee-a9c1-48fd-8835-06cbfe594675"
    rows = ["ab" * 32, "cd" * 32, "ef" * 32]
    source = snapshot(tick=3)
    source.update(stage="ordinary-p3-published", campaign=campaign)
    for tick, digest in enumerate(rows, 1):
        source["marker_and_encoded_package_hashes"][tick - 1][1] = digest
    expected = tuple(enumerate(rows, 1))
    validate_ordinary_publication(Snapshot.model_validate(source), "game", campaign, expected)
    for field, value in (
        ("stage", "opening-created"),
        ("campaign", "another-campaign"),
        ("database", "unrelated"),
    ):
        with pytest.raises(StorageRefusal, match="published snapshot"):
            validate_ordinary_publication(
                Snapshot.model_validate({**source, field: value}), "game", campaign, expected
            )
    wrong_history = ((1, rows[0]), (2, rows[0]), (3, rows[2]))
    for comparison in (wrong_history, expected[:2]):
        with pytest.raises(StorageRefusal, match="published snapshot"):
            validate_ordinary_publication(
                Snapshot.model_validate(source), "game", campaign, comparison
            )


@pytest.mark.parametrize("version", [4, 5, 6])
def test_current_economic_coverage_requires_observer_schema_and_content_bindings(version):
    import sqlite3
    from contextlib import closing

    from tools.devtools.national_storage_qualification import ECONOMIC_COVERAGE_SQL

    # Run the collector's relational join against the actual observer view definition.
    # SQLite uses a single namespace and qmark parameters for this in-memory fixture.
    root = Path(__file__).resolve().parents[3]
    view_sql = (root / "rust/crates/babylon-persistence/migrations/current_views.sql").read_text()
    view = "CREATE VIEW public.v_observer_money_journal_period_v1 AS"
    body = view + view_sql.split(view, 1)[1].split(";", 1)[0]

    def local(statement):
        return (
            statement.replace("babylon_state.", "")
            .replace("babylon_meta.", "")
            .replace("public.", "")
            .replace("%s::uuid", "?")
            .replace("%s::bytea", "?")
        )

    with closing(sqlite3.connect(":memory:")) as db:
        db.executescript("""
          CREATE TABLE money_journal_period_v1(campaign_id,resolve_tick,schema_sha256,
             source_identity_bytes,tick_content_hash,envelope_digest,foundation_sha256,content_sha256,receipt_sha256);
          CREATE TABLE tick_commit(campaign_id,resolve_tick,tick_content_hash,envelope_digest);
          CREATE TABLE material_tick_v3(campaign_id,resolve_tick,identity_bytes,receipt_storage_bytes);
          CREATE TABLE material_campaign_foundation_v3(campaign_id,foundation_sha256,content_sha256);
          CREATE TABLE current_schema(singleton,schema_sha256);
          CREATE TABLE labor_period_v1(campaign_id,resolve_tick,result_world_hash);
          CREATE TABLE company_accounting_period_v1(campaign_id,resolve_tick,result_world_hash);
          INSERT INTO current_schema VALUES(1,'schema');
          INSERT INTO material_campaign_foundation_v3 VALUES('campaign','foundation','content');
          INSERT INTO tick_commit VALUES('campaign',1,'tick','envelope');
          INSERT INTO labor_period_v1 VALUES('campaign',1,'world');
          INSERT INTO company_accounting_period_v1 VALUES('campaign',1,'world');
        """)
        db.execute(local(body))
        kind = f"BabylonReceiptStorageV{version}\0".encode()
        digest = b"b" * 32
        db.execute(
            "INSERT INTO material_tick_v3 VALUES('campaign',1,'id',?)", (kind + bytes(8) + digest,)
        )
        db.execute(
            "INSERT INTO money_journal_period_v1 VALUES('campaign',1,'schema','id','tick','envelope','foundation','content',?)",
            (digest,),
        )

        def coverage():
            return db.execute(
                local(ECONOMIC_COVERAGE_SQL),
                (
                    "campaign",
                    b"BabylonReceiptStorageV4\0",
                    b"BabylonReceiptStorageV5\0",
                    b"BabylonReceiptStorageV6\0",
                ),
            ).fetchone()

        assert coverage() == (1, 1)
        for field, valid in (("content_sha256", "content"), ("schema_sha256", "schema")):
            db.execute(f"UPDATE money_journal_period_v1 SET {field}='different'")
            assert coverage() == (0, 0)
            db.execute(f"UPDATE money_journal_period_v1 SET {field}=?", (valid,))
        # A period of format 23 has company books only when its catalog pays companies out; when it has
        # them, they must be of the same world.
        db.execute("UPDATE company_accounting_period_v1 SET result_world_hash='another'")
        assert coverage() == (0, 0)
        db.execute("DELETE FROM company_accounting_period_v1")
        assert coverage() == ((1, 1) if version == 6 else (0, 0))


def test_live_archive_index_page_is_charged_once_to_the_same_relation_and_diagnostic():
    from tools.devtools.national_storage_qualification import captured_relation_sizes

    item = snapshot(tick=1)
    prefix = ("babylon_meta", "archive_atom_v1")
    # The archive primary key gained one page between two reads during a real close.
    item["relations"] = [[*prefix, 475136, 229376, 8192, 712704, -1.0]]
    indexes = [(*prefix, "archive_atom_v1_pkey", 237568)]
    item["index_diagnostics_not_additional_totals"] = indexes
    with pytest.raises(ValueError, match="index diagnostics exceed"):
        Snapshot.model_validate(item)

    heaps = [(*prefix, 475136, 8192, -1.0), ("public", "unindexed", 8192, 0, 1.0)]
    item["relations"] = captured_relation_sizes(heaps, indexes)
    parsed = Snapshot.model_validate(item)
    assert parsed.relations == (
        (*prefix, 475136, 237568, 8192, 720896, -1.0),
        ("public", "unindexed", 8192, 0, 0, 8192, 1.0),
    )
    assert parsed.index_diagnostics_not_additional_totals == tuple(indexes)
