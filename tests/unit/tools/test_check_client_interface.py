"""The client interface gate counts old patterns and holds them at their ceilings."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest

TOOLS_DIR = Path(__file__).resolve().parents[3] / "tools"
sys.path.insert(0, str(TOOLS_DIR))

import check_client_interface as gate  # type: ignore[import-not-found]  # noqa: E402

SRC = "rust/crates/babylon-client/src"
KIT = "rust/crates/babylon-interface/src"
CEILINGS = "rust/crates/babylon-client/interface_gate.toml"

POSITIVES: dict[str, list[str]] = {
    "colour_literals": [
        "let c = Color::srgb(0.1, 0.2, 0.3);",
        "let c = Color::hsv(1.0, 1.0, 1.0);",
        "let c = Srgba::WHITE;",
        "let c = Srgba { red: 1.0, green: 0.0, blue: 0.0, alpha: 1.0 };",
        "let c = palettes::css::GOLD;",
    ],
    "rounded_corners": [
        "BorderRadius::all(Val::Px(4.0))",
        "BorderRadius { top_left: Val::Px(4.0), ..default() }",
    ],
    "mode_flags": [
        "    pub menu_open: bool,",
        "    hidden: bool,",
        "    collapsed: bool,",
        "fn show(\n    open: bool,\n) {}",
    ],
    "deprecated_interaction": ["Query<&Interaction>", "Query<&DeprecatedInteraction>"],
    "state_types_outside_navigation": ["#[derive(States, Clone)]"],
    "state_writes_outside_navigation": [
        "fn f(n: ResMut<NextState<Mode>>) {}",
        "commands.set_state(Mode::A);",
        "NextState::Pending(Mode::A)",
    ],
    "modal_guard_tokens": ["if menu_open {}"],
    "hand_built_nodes": ["Node { width: Val::Auto }"],
}
NEAR_MISSES: dict[str, list[str]] = {
    "colour_literals": ["let c = Color::NONE; let d = palette::GOLD;"],
    "rounded_corners": ["BorderRadius::ZERO"],
    "mode_flags": ["    pub count: usize,", "    enabled: bool,"],
    "deprecated_interaction": ["let interactive = 1;"],
    "state_types_outside_navigation": ["use bevy::state::ComputedStates;"],
    "state_writes_outside_navigation": ["let next_state = 1;"],
    "modal_guard_tokens": ["if menu_opened {}"],
    "hand_built_nodes": ["NodeBundle::default()"],
}
CASES = [(name, text) for name, texts in POSITIVES.items() for text in texts]
MISSES = [(name, text) for name, texts in NEAR_MISSES.items() for text in texts]


def _config_text(
    *,
    overrides: dict[str, tuple[int, bool]] | None = None,
    skip: str | None = None,
    extra: str = "",
) -> str:
    lines: list[str] = []
    for name in gate.MEASURE_PATTERNS:
        if name == skip:
            continue
        ceiling, enforced = (overrides or {}).get(name, (0, True))
        exempt = (
            ' exempt = ["palette.rs", "navigation/"]'
            if name in {"colour_literals", "state_types_outside_navigation"}
            else ""
        )
        lines.append(
            f'[measure.{name}]\nrule = "UI-01"\nceiling = {ceiling}\nenforced = {str(enforced).lower()}\n{exempt.strip()}'
        )
    return "\n".join(lines) + "\n" + extra


def _config(**kwargs: object) -> gate.GateConfig:
    config, errors = gate.parse_config(_config_text(**kwargs))  # type: ignore[arg-type]
    assert config is not None, errors
    return config


def _measure(name: str, exempt: tuple[str, ...] = ()) -> gate.MeasureConfig:
    return gate.MeasureConfig(name, "UI-01", 0, True, exempt)


def _count(name: str, files: dict[str, str], tmp_path: Path, exempt: tuple[str, ...] = ()) -> int:
    for relative, text in files.items():
        target = tmp_path / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
    return len(gate.find_matches(_measure(name, exempt), gate.read_sources(tmp_path)))


@pytest.mark.parametrize(("name", "text"), CASES)
def test_measure_counts_positive_sample(name: str, text: str, tmp_path: Path) -> None:
    assert _count(name, {"a.rs": text + "\n"}, tmp_path) == 1


@pytest.mark.parametrize(("name", "text"), MISSES)
def test_measure_ignores_near_miss(name: str, text: str, tmp_path: Path) -> None:
    assert _count(name, {"a.rs": text + "\n"}, tmp_path) == 0


def test_only_production_text_counts(tmp_path: Path) -> None:
    files = {
        "a.rs": "// Interaction in a comment\nfn f() {}\n#[cfg(test)]\nmod tests {\n    fn t(i: Interaction) {}\n}\n",
        "a_tests.rs": "fn t(i: Interaction) {}\n",
        "test_support.rs": "fn t(i: Interaction) {}\n",
        "b_fixture.rs": "fn t(i: Interaction) {}\n",
    }
    assert _count("deprecated_interaction", files, tmp_path) == 0
    assert _count("deprecated_interaction", {"c.rs": "fn f(i: Interaction) {}\n"}, tmp_path) == 1


def test_exempt_paths_add_nothing(tmp_path: Path) -> None:
    colour = "let c = Color::WHITE;\n"
    states = "#[derive(States)]\nenum Mode {}\n"
    exempt = ("palette.rs", "navigation/")
    assert _count("colour_literals", {"palette.rs": colour}, tmp_path, exempt) == 0
    assert _count("colour_literals", {"map.rs": colour}, tmp_path, exempt) == 1
    assert (
        _count("state_types_outside_navigation", {"navigation/state.rs": states}, tmp_path, exempt)
        == 0
    )
    assert _count("state_types_outside_navigation", {"map.rs": states}, tmp_path, exempt) == 1


def test_enforced_count_must_equal_ceiling() -> None:
    config = _config(overrides={"hand_built_nodes": (5, True)})
    counts = dict.fromkeys(gate.MEASURE_PATTERNS, 0)
    below = gate.check_counts(config, {**counts, "hand_built_nodes": 4})
    assert len(below) == 1 and "set `ceiling = 4`" in below[0]
    above = gate.check_counts(config, {**counts, "hand_built_nodes": 6})
    assert (
        len(above) == 1 and "hand_built_nodes" in above[0] and "6" in above[0] and "5" in above[0]
    )
    assert "--list hand_built_nodes" in above[0] and "UI-01" in above[0]
    assert gate.check_counts(config, {**counts, "hand_built_nodes": 5}) == ()


def test_reported_measure_never_fails() -> None:
    config = _config(overrides={"modal_guard_tokens": (5, False)})
    counts = dict.fromkeys(gate.MEASURE_PATTERNS, 0)
    for count in (0, 5, 500):
        assert gate.check_counts(config, {**counts, "modal_guard_tokens": count}) == ()


def test_unknown_missing_and_malformed_configuration_fail() -> None:
    _, unknown = gate.parse_config(
        _config_text(extra='[measure.invented]\nrule = "UI-01"\nceiling = 0\nenforced = true\n')
    )
    assert any("unknown measure `invented`" in message for message in unknown)
    _, missing = gate.parse_config(_config_text(skip="rounded_corners"))
    assert any("missing measure `rounded_corners`" in message for message in missing)
    bad_row = '[[allowance]]\nmeasure = "colour_literals"\namount = 0\nissue = "123"\nreason = ""\n'
    _, malformed = gate.parse_config(_config_text(extra=bad_row))
    assert any("allowance row 1" in message for message in malformed)


def test_rise_without_allowance_fails_and_covering_allowance_passes() -> None:
    base = _config(overrides={"colour_literals": (5, True)})
    rise = _config(overrides={"colour_literals": (7, True)})
    assert any(
        "colour_literals" in m and "rose from 5 to 7" in m for m in gate.check_rise(rise, base)
    )
    row = '[[allowance]]\nmeasure = "colour_literals"\namount = 2\nissue = "PER-9"\nreason = "A new map overlay."\n'
    covered = _config(overrides={"colour_literals": (7, True)}, extra=row)
    assert gate.check_rise(covered, base) == ()
    short = row.replace("amount = 2", "amount = 1")
    assert gate.check_rise(_config(overrides={"colour_literals": (7, True)}, extra=short), base)


def test_allowance_already_in_base_does_not_cover() -> None:
    row = '[[allowance]]\nmeasure = "colour_literals"\namount = 2\nissue = "PER-9"\nreason = "A new map overlay."\n'
    base = _config(overrides={"colour_literals": (5, True)}, extra=row)
    current = _config(overrides={"colour_literals": (7, True)}, extra=row)
    assert gate.check_rise(current, base)


def test_enforced_to_reported_fails_and_lowering_passes() -> None:
    base = _config(overrides={"hand_built_nodes": (5, True)})
    assert gate.check_rise(_config(overrides={"hand_built_nodes": (5, False)}), base)
    assert gate.check_rise(_config(overrides={"hand_built_nodes": (3, True)}), base) == ()


def test_measure_absent_from_base_has_no_rise_check() -> None:
    base = _config()
    base_without = gate.GateConfig(
        tuple(m for m in base.measures if m.name != "hand_built_nodes"), ()
    )
    assert gate.check_rise(_config(overrides={"hand_built_nodes": (50, True)}), base_without) == ()


def _git(path: Path, *arguments: str) -> None:
    subprocess.run(["git", *arguments], cwd=path, check=True, capture_output=True)


def _repo(path: Path) -> None:
    _git(path, "init", "-b", "main")
    _git(path, "config", "user.email", "test@example.invalid")
    _git(path, "config", "user.name", "Test User")
    (path / CEILINGS).parent.mkdir(parents=True)
    (path / CEILINGS).write_text(_config_text(overrides={"hand_built_nodes": (1, True)}))
    (path / SRC).mkdir(parents=True)
    (path / SRC / "a.rs").write_text("fn f() { let n = Node { width: 1 }; }\n")
    (path / KIT).mkdir(parents=True)
    (path / KIT / "lib.rs").write_text("fn kit() {}\n")
    _git(path, "add", ".")
    _git(path, "commit", "-m", "initial")


def test_base_config_loads_from_the_merge_base(tmp_path: Path) -> None:
    _repo(tmp_path)
    base, skipped = gate.load_base_config(tmp_path, "main")
    assert skipped is None and base is not None
    assert {m.name: m.ceiling for m in base.measures}["hand_built_nodes"] == 1


def test_missing_base_ref_skips_the_rise_check(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    assert gate.main(["--root", str(tmp_path), "--base", "no/such-ref"]) == 0
    assert "rise check skipped" in capsys.readouterr().out


def test_list_prints_path_and_line_of_each_match(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    (tmp_path / SRC / "b.rs").write_text("fn g() {}\nfn h() { Node { width: 2 }; }\n")
    assert gate.main(["--root", str(tmp_path), "--list", "hand_built_nodes"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines == [
        f"{SRC}/a.rs:1: fn f() {{ let n = Node {{ width: 1 }}; }}",
        f"{SRC}/b.rs:2: fn h() {{ Node {{ width: 2 }}; }}",
    ]


def test_code_after_a_closed_test_module_counts(tmp_path: Path) -> None:
    text = (
        "#[cfg(test)]\nmod tests {\n    fn t(i: Interaction) {}\n}\n"
        "fn f(i: Interaction) {}\n"
        "#[cfg(test)]\nmod more_tests {\n    fn t(i: Interaction) {}\n}\n"
    )
    assert _count("deprecated_interaction", {"a.rs": text}, tmp_path) == 1


def test_list_names_the_line_of_a_flag_field_after_a_blank_line(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    (tmp_path / SRC / "b.rs").write_text("struct A {\n\n    pub menu_open: bool,\n}\n")
    assert gate.main(["--root", str(tmp_path), "--list", "mode_flags"]) == 0
    assert capsys.readouterr().out.splitlines() == [f"{SRC}/b.rs:3: pub menu_open: bool,"]


def test_test_module_removal_follows_cfg_test_not_the_name(tmp_path: Path) -> None:
    hit = "fn t(i: Interaction) {}\n"
    cases = {
        "named.rs": f"#[cfg(test)]\nmod fixtures {{\n    {hit}}}\n",
        "attr.rs": f"#[cfg(test)]\n#[allow(dead_code)]\nmod fixtures {{\n    {hit}}}\n",
        "protest.rs": f"mod protest {{\n    {hit}}}\n",
        "latest.rs": f"mod latest {{\n    {hit}}}\n",
    }
    sources = {s.relative_path: s.text for s in _read(cases, tmp_path)}
    count = {name: text.count("Interaction") for name, text in sources.items()}
    assert count == {"named.rs": 0, "attr.rs": 0, "protest.rs": 1, "latest.rs": 1}


def test_one_line_test_module_does_not_swallow_following_code(tmp_path: Path) -> None:
    text = "#[cfg(test)]\nmod tests {}\nfn f(i: Interaction) {}\n"
    assert _count("deprecated_interaction", {"a.rs": text}, tmp_path) == 1


def test_embedded_url_does_not_start_a_comment(tmp_path: Path) -> None:
    text = 'let u = "embedded://x"; let c = Color::WHITE;\n'
    assert _count("colour_literals", {"a.rs": text}, tmp_path) == 1


def _read(files: dict[str, str], tmp_path: Path) -> tuple[gate.SourceFile, ...]:
    for relative, text in files.items():
        (tmp_path / relative).write_text(text)
    return gate.read_sources(tmp_path)


def test_root_key_and_unknown_keys_fail() -> None:
    _, root = gate.parse_config(f'root = "{SRC}"\n' + _config_text())
    assert any("root" in message for message in root)
    _, nested = gate.parse_config(
        _config_text().replace("ceiling = 0", "ceiling = 0\nextra = 1", 1)
    )
    assert any("extra" in message for message in nested)


def test_allowance_needs_exactly_one_of_amount_or_exempt() -> None:
    common = 'measure = "colour_literals"\nissue = "PER-9"\nreason = "Why."\n'
    for body in (f'{common}amount = 1\nexempt = "theme/"\n', common):
        _, errors = gate.parse_config(_config_text(extra=f"[[allowance]]\n{body}"))
        assert any("allowance row 1" in message for message in errors)
    for body in (f"{common}amount = 1\n", f'{common}exempt = "theme/"\n'):
        config, errors = gate.parse_config(_config_text(extra=f"[[allowance]]\n{body}"))
        assert config is not None, errors


def test_new_exempt_entry_needs_an_exempt_allowance() -> None:
    base = _config()
    exempt = _config().measures
    widened = gate.GateConfig(
        tuple(
            gate.MeasureConfig(m.name, m.rule, m.ceiling, m.enforced, (*m.exempt, "theme/"))
            if m.name == "colour_literals"
            else m
            for m in exempt
        ),
        (),
    )
    errors = gate.check_rise(widened, base)
    assert any("colour_literals" in m and "theme/" in m for m in errors)
    row = gate.Allowance("colour_literals", None, "theme/", "PER-9", "A theme module.")
    assert gate.check_rise(gate.GateConfig(widened.measures, (row,)), base) == ()
    assert gate.check_rise(
        gate.GateConfig(widened.measures, (row,)), gate.GateConfig(base.measures, (row,))
    )


def test_missing_source_root_is_its_own_error(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _git(tmp_path, "init", "-b", "main")
    (tmp_path / CEILINGS).parent.mkdir(parents=True)
    (tmp_path / CEILINGS).write_text(_config_text(overrides={"hand_built_nodes": (1, True)}))
    assert gate.main(["--root", str(tmp_path)]) == 1
    err = capsys.readouterr().err.splitlines()
    assert len(err) == 1 and err[0].startswith("source root not found or empty: ")
    assert "below ceiling" not in err[0]


def test_raised_ceiling_without_allowance_exits_one_through_main(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    ceilings = tmp_path / CEILINGS
    ceilings.write_text(ceilings.read_text().replace("ceiling = 1", "ceiling = 2"))
    assert gate.main(["--root", str(tmp_path), "--base", "main"]) == 1
    assert "hand_built_nodes: ceiling rose from 1 to 2" in capsys.readouterr().err


def _kit_run(
    tmp_path: Path, files: dict[str, str], capsys: pytest.CaptureFixture[str], *extra: str
) -> tuple[int, str, str]:
    _repo(tmp_path)
    for relative, text in files.items():
        target = tmp_path / KIT / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
    capsys.readouterr()
    code = gate.main(["--root", str(tmp_path), "--base", "no/such-ref", *extra])
    out = capsys.readouterr()
    return code, out.out, out.err


def test_kit_colour_literal_outside_theme_fails(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, _, err = _kit_run(
        tmp_path, {"kit/plate.rs": "fn f() { Color::srgb(0.1, 0.2, 0.3); }\n"}, capsys
    )
    assert code == 1
    assert "colour_literals" in err and "babylon-interface" in err
    assert "(UI-05)" in err
    assert "--list colour_literals --kit" in err


def test_kit_colour_literal_inside_theme_passes(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, out, _ = _kit_run(
        tmp_path, {"theme/generated.rs": "fn f() { Color::srgb(0.1, 0.2, 0.3); }\n"}, capsys
    )
    assert code == 0
    assert "kit colour_literals: 0" in out


def test_kit_rounded_corner_fails(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    code, _, err = _kit_run(
        tmp_path, {"kit/plate.rs": "fn f() { BorderRadius::all(Val::Px(4.0)); }\n"}, capsys
    )
    assert code == 1 and "rounded_corners" in err and "babylon-interface" in err
    assert "(UI-05)" in err


def test_kit_deprecated_interaction_fails(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, _, err = _kit_run(
        tmp_path, {"kit/plate.rs": "fn f(i: DeprecatedInteraction) {}\n"}, capsys
    )
    assert code == 1 and "deprecated_interaction" in err and "babylon-interface" in err
    assert "(UI-06)" in err


def test_clean_kit_prints_three_lines_after_client_lines(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, out, _ = _kit_run(tmp_path, {"lib.rs": "fn f() {}\n"}, capsys)
    lines = out.splitlines()
    assert code == 0
    assert lines[8:11] == [
        "kit colour_literals: 0 (must be 0)",
        "kit rounded_corners: 0 (must be 0)",
        "kit deprecated_interaction: 0 (must be 0)",
    ]
    assert lines[11].startswith("rise check skipped")


def test_missing_kit_root_fails_and_names_the_path(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    (tmp_path / KIT / "lib.rs").unlink()
    (tmp_path / KIT).rmdir()
    assert gate.main(["--root", str(tmp_path), "--base", "no/such-ref"]) == 1
    err = capsys.readouterr().err
    assert str(tmp_path / KIT) in err and "kit source root" in err


def test_empty_kit_root_fails_and_names_the_path(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    (tmp_path / KIT / "lib.rs").unlink()
    assert gate.main(["--root", str(tmp_path), "--base", "no/such-ref"]) == 1
    assert str(tmp_path / KIT) in capsys.readouterr().err


def test_kit_flag_without_list_is_a_usage_error(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    _repo(tmp_path)
    with pytest.raises(SystemExit) as raised:
        gate.main(["--root", str(tmp_path), "--kit"])
    assert raised.value.code == 2
    assert "--kit" in capsys.readouterr().err


def test_kit_theme_exemption_covers_colour_literals_only(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, _, err = _kit_run(
        tmp_path,
        {
            "theme/shape.rs": "fn f() { BorderRadius::all(Val::Px(4.0)); }\n"
            "fn g(i: DeprecatedInteraction) {}\n"
        },
        capsys,
    )
    assert code == 1
    assert "rounded_corners: count 1" in err
    assert "deprecated_interaction: count 1" in err


def test_list_kit_names_the_matching_line(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, out, _ = _kit_run(
        tmp_path,
        {"kit/plate.rs": "fn g() {}\nfn f() { Color::srgb(0.1, 0.2, 0.3); }\n"},
        capsys,
        "--list",
        "colour_literals",
        "--kit",
    )
    assert code == 0
    assert out.splitlines() == [f"{KIT}/kit/plate.rs:2: fn f() {{ Color::srgb(0.1, 0.2, 0.3); }}"]
