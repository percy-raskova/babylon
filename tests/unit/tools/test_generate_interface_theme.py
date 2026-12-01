"""The interface theme generator turns design tokens into Rust constants."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

TOOLS_DIR = Path(__file__).resolve().parents[3] / "tools"
sys.path.insert(0, str(TOOLS_DIR))

import generate_interface_theme as gen  # type: ignore[import-not-found]  # noqa: E402

SHADOW_COLOR: dict[str, object] = {"name": "shadow", "value": "#000000", "usage": "Shadow."}


def token_document(colors: list[dict[str, object]] | None = None) -> dict[str, object]:
    """A small but complete token file; a custom colour list gains the shadow colour."""
    default_colors: list[dict[str, object]] = [
        {"name": "field", "value": {"play": "#1a0000", "observer": "#11151b"}, "usage": "Ground."},
        {"name": "plate-glass", "value": "rgba(26, 0, 0, 0.93)", "usage": "Glass."},
        {"name": "well", "value": "{field}", "usage": "Well."},
        {"name": "chrome-1", "value": "#e8e8e8", "usage": "Chrome."},
        SHADOW_COLOR,
    ]
    return {
        "color": {
            "themes": [{"id": "play"}, {"id": "observer"}],
            "tokens": default_colors if colors is None else [*colors, SHADOW_COLOR],
        },
        "spacing": {"tokens": [{"name": "space-2", "value": "2px", "usage": "Gap."}]},
        "size": {"tokens": [{"name": "size-hud", "value": "48px", "usage": "Bar."}]},
        "cut": {
            "tokens": [
                {"name": "cut-sm", "value": "6px", "usage": "Small."},
                {"name": "cut-md", "value": "10px", "usage": "Medium."},
                {"name": "cut-lg", "value": "16px", "usage": "Large."},
            ]
        },
        "stroke": {
            "tokens": [
                {"name": "stroke-hair", "value": "1px", "usage": "Hair."},
                {"name": "stroke-frame", "value": "2px", "usage": "Frame."},
                {"name": "stroke-heavy", "value": "4px", "usage": "Heavy."},
            ]
        },
        "radius": {"tokens": [{"name": "radius-0", "value": "0px", "usage": "None."}]},
        "shadow": {
            "tokens": [
                {"name": "shadow-key", "value": "4px 4px 0 #000000", "usage": "Key."},
                {"name": "shadow-card", "value": "6px 6px 0 #000000", "usage": "Card."},
                {"name": "shadow-plate", "value": "8px 8px 0 #000000", "usage": "Plate."},
            ]
        },
        "type": {
            "groups": [
                {
                    "name": "Display",
                    "family": "display",
                    "styles": [
                        {
                            "name": "nameplate",
                            "fontSize": "15px",
                            "lineHeight": "18px",
                            "fontWeight": 600,
                            "letterSpacing": "0.14em",
                            "usage": "Labels.",
                        }
                    ],
                },
                {
                    "name": "Text",
                    "family": "body",
                    "styles": [
                        {
                            "name": "body",
                            "fontSize": "15px",
                            "lineHeight": "22px",
                            "fontWeight": 400,
                            "usage": "Prose.",
                        }
                    ],
                },
            ]
        },
    }


def write_tokens(tmp_path: Path, document: dict[str, object]) -> Path:
    path = tmp_path / "tokens.json"
    path.write_text(json.dumps(document), encoding="utf-8")
    return path


def render(document: dict[str, object]) -> str:
    text: str = gen.render_theme(gen.parse_tokens(document))
    return text


def test_hex_value_becomes_opaque_bytes() -> None:
    assert "Self::Chrome1 => ([232, 232, 232, 255], [232, 232, 232, 255])," in render(
        token_document()
    )


def test_per_theme_value_keeps_both_themes() -> None:
    assert "Self::Field | Self::Well => ([26, 0, 0, 255], [17, 21, 27, 255])," in render(
        token_document()
    )


def test_rgba_alpha_rounds_to_nearest_byte() -> None:
    assert "Self::PlateGlass => ([26, 0, 0, 237], [26, 0, 0, 237])," in render(token_document())


def test_alias_to_a_missing_token_names_both_tokens() -> None:
    document = token_document([{"name": "well", "value": "{nowhere}", "usage": "x"}])
    with pytest.raises(gen.TokenError, match=r"well.*nowhere"):
        render(document)


def test_alias_cycle_is_an_error_that_names_the_token() -> None:
    document = token_document(
        [
            {"name": "a", "value": "{b}", "usage": "x"},
            {"name": "b", "value": "{a}", "usage": "x"},
        ]
    )
    with pytest.raises(gen.TokenError, match="cycle"):
        render(document)


@pytest.mark.parametrize("value", ["red", "#fff", "rgb(1, 2, 3)", "rgba(1, 2, 3, 1.5)", 7])
def test_unknown_colour_form_names_the_token(value: object) -> None:
    document = token_document([{"name": "odd-one", "value": value, "usage": "x"}])
    with pytest.raises(gen.TokenError, match="odd-one"):
        render(document)


def test_unknown_length_form_names_the_token() -> None:
    document = token_document()
    document["spacing"] = {"tokens": [{"name": "space-9", "value": "2rem", "usage": "x"}]}
    with pytest.raises(gen.TokenError, match="space-9"):
        render(document)


def test_letter_spacing_is_em_times_size_in_pixels() -> None:
    assert "letter_spacing: 2.1," in render(token_document())


def test_output_names_its_source_and_forbids_editing() -> None:
    text = render(token_document())
    assert text.startswith("//")
    assert "tokens.json" in text.splitlines()[0] + text.splitlines()[1]
    assert "Do not edit" in text


def test_constants_and_variants_use_the_expected_spelling() -> None:
    text = render(token_document())
    assert "pub const SPACE_2: f32 = 2.0;" in text
    assert "pub const SIZE_HUD: f32 = 48.0;" in text
    assert "pub const SHADOW_PLATE: f32 = 8.0;" in text
    assert "    Chrome1," in text


def test_output_is_deterministic(tmp_path: Path) -> None:
    path = write_tokens(tmp_path, token_document())
    first = gen.render_theme(gen.load_tokens(path))
    second = gen.render_theme(gen.load_tokens(path))
    assert first == second


def test_check_passes_on_equal_output(tmp_path: Path) -> None:
    tokens = write_tokens(tmp_path, token_document())
    out = tmp_path / "generated.rs"
    assert gen.main(["--tokens", str(tokens), "--output", str(out)]) == 0
    assert gen.main(["--tokens", str(tokens), "--output", str(out), "--check"]) == 0


def test_check_fails_on_stale_output_and_writes_nothing(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    tokens = write_tokens(tmp_path, token_document())
    out = tmp_path / "generated.rs"
    out.write_text("// stale\n", encoding="utf-8")
    assert gen.main(["--tokens", str(tokens), "--output", str(out), "--check"]) == 1
    assert out.read_text(encoding="utf-8") == "// stale\n"
    assert "stale" in capsys.readouterr().err


def test_check_fails_when_output_is_missing(tmp_path: Path) -> None:
    tokens = write_tokens(tmp_path, token_document())
    assert gen.main(["--tokens", str(tokens), "--output", str(tmp_path / "no.rs"), "--check"]) == 1


def test_bad_token_file_exits_one_with_the_token_name(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    document = token_document([{"name": "odd-one", "value": "red", "usage": "x"}])
    tokens = write_tokens(tmp_path, document)
    assert gen.main(["--tokens", str(tokens), "--output", str(tmp_path / "g.rs")]) == 1
    assert "odd-one" in capsys.readouterr().err


def test_usage_text_backticks_bare_identifiers_but_not_code_spans() -> None:
    document = token_document(
        [{"name": "field", "value": "#000000", "usage": "From DESIGN_BIBLE and `a_b.c_d`."}]
    )
    assert "/// From `DESIGN_BIBLE` and `a_b.c_d`." in render(document)


def test_identical_colours_share_one_match_arm() -> None:
    document = token_document(
        [
            {"name": "a", "value": "#010203", "usage": "x"},
            {"name": "b", "value": "#010203", "usage": "x"},
        ]
    )
    assert "Self::A | Self::B => ([1, 2, 3, 255], [1, 2, 3, 255])," in render(document)


def test_unknown_top_level_section_is_an_error_that_names_it() -> None:
    document = token_document()
    document["motion"] = {"tokens": []}
    with pytest.raises(gen.TokenError, match="motion"):
        render(document)


def test_unknown_key_in_a_token_entry_is_an_error_that_names_it() -> None:
    document = token_document()
    document["spacing"] = {
        "tokens": [{"name": "space-2", "value": "2px", "usage": "x", "comment": "y"}]
    }
    with pytest.raises(gen.TokenError, match=r"space-2.*comment"):
        render(document)


def test_unknown_key_in_a_type_style_is_an_error_that_names_it() -> None:
    document = token_document()
    groups = document["type"]["groups"]  # type: ignore[index]
    groups[1]["styles"][0]["italic"] = True
    with pytest.raises(gen.TokenError, match=r"body.*italic"):
        render(document)


def test_shadow_with_unequal_offsets_is_an_error_that_names_the_token() -> None:
    document = token_document()
    document["shadow"] = {
        "tokens": [{"name": "shadow-key", "value": "4px 6px 0 #000000", "usage": "x"}]
    }
    with pytest.raises(gen.TokenError, match=r"shadow-key.*equal"):
        render(document)


def test_shadow_in_another_colour_is_an_error_that_names_the_token() -> None:
    document = token_document()
    document["shadow"] = {
        "tokens": [{"name": "shadow-key", "value": "4px 4px 0 #ff0000", "usage": "x"}]
    }
    with pytest.raises(gen.TokenError, match=r"shadow-key.*#000000"):
        render(document)


def test_shadow_with_blur_is_an_error_that_names_the_token() -> None:
    document = token_document()
    document["shadow"] = {
        "tokens": [{"name": "shadow-key", "value": "4px 4px 2px #000000", "usage": "x"}]
    }
    with pytest.raises(gen.TokenError, match="shadow-key"):
        render(document)


def test_missing_required_key_is_an_error_that_names_the_token_and_key() -> None:
    document = token_document()
    document["spacing"] = {"tokens": [{"name": "space-2", "usage": "x"}]}
    with pytest.raises(gen.TokenError, match=r"space-2.*value"):
        render(document)


def test_malformed_json_exits_one_through_main(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    tokens = tmp_path / "tokens.json"
    tokens.write_text("{not json", encoding="utf-8")
    assert gen.main(["--tokens", str(tokens), "--output", str(tmp_path / "g.rs")]) == 1
    assert "interface theme:" in capsys.readouterr().err


def test_doc_text_has_no_doubled_article() -> None:
    text = render(token_document())
    assert "Every colour token of the design system in file order." in text
    assert "Every type style of the design system in file order." in text
    assert "Every a " not in text
