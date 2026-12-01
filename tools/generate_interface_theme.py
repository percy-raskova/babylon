#!/usr/bin/env python3
"""Generate the interface crate's theme constants from the design tokens.

Reads ``rust/crates/babylon-interface/tokens.json`` and writes
``rust/crates/babylon-interface/src/theme/generated.rs``. ``--check`` writes
nothing and exits 1 when the file on disk differs from what would be written.
Stdlib-only. Also invocable as ``mise run interface:theme`` and
``mise run check:interface-theme``. Specification:
``docs/agents/client-interface.md``.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
TOKENS_PATH = REPO_ROOT / "rust/crates/babylon-interface/tokens.json"
OUTPUT_PATH = REPO_ROOT / "rust/crates/babylon-interface/src/theme/generated.rs"

MAX_WIDTH = 100  # rustfmt max_width
THEMES = ("play", "observer")
FAMILIES = {"display": "Display", "body": "Body", "script": "Script"}

_HEX = re.compile(r"^#([0-9a-fA-F]{2})([0-9a-fA-F]{2})([0-9a-fA-F]{2})$")
_RGBA = re.compile(
    r"^rgba\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d+(?:\.\d+)?)\s*\)$"
)
_ALIAS = re.compile(r"^\{([a-z0-9-]+)\}$")
_PIXELS = re.compile(r"^(\d+)px$")
_EM = re.compile(r"^(\d+(?:\.\d+)?)em$")
_SHADOW = re.compile(r"^(\d+)px (\d+)px 0 (#[0-9a-fA-F]{6})$")
_NAME = re.compile(r"^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")

Rgba = tuple[int, int, int, int]

# What ``tokens.json`` holds today. Anything else is an error, never skipped.
SECTIONS = frozenset(
    {
        "name",
        "version",
        "color",
        "type",
        "spacing",
        "radius",
        "shadow",
        "cut",
        "stroke",
        "size",
        "meta",
    }
)
TOKEN_KEYS = frozenset({"name", "value", "usage"})
LENGTH_SECTION_KEYS = frozenset({"tokens"})
COLOR_SECTION_KEYS = frozenset({"themes", "tokens"})
THEME_KEYS = frozenset({"id", "name"})
TYPE_SECTION_KEYS = frozenset({"fonts", "families", "groups"})
GROUP_KEYS = frozenset({"name", "family", "styles"})
STYLE_KEYS = frozenset(
    {"name", "fontSize", "lineHeight", "fontWeight", "letterSpacing", "sample", "usage"}
)
SHADOW_COLOR_NAME = "shadow"


class TokenError(ValueError):
    """A token the grammar does not cover; the message names the token."""


@dataclass(frozen=True)
class ColorSpec:
    name: str
    usage: str
    play: str
    observer: str


@dataclass(frozen=True)
class LengthSpec:
    name: str
    usage: str
    pixels: Decimal


@dataclass(frozen=True)
class StyleSpec:
    name: str
    usage: str
    family: str
    size: Decimal
    line_height: Decimal
    weight: int
    letter_spacing: Decimal


@dataclass(frozen=True)
class Tokens:
    colors: tuple[ColorSpec, ...]
    spacing: tuple[LengthSpec, ...]
    sizes: tuple[LengthSpec, ...]
    cuts: tuple[LengthSpec, ...]
    strokes: tuple[LengthSpec, ...]
    shadows: tuple[LengthSpec, ...]
    styles: tuple[StyleSpec, ...]


# ---------------------------------------------------------------- parsing


def _mapping(value: object, where: str) -> Mapping[str, object]:
    if not isinstance(value, dict):
        raise TokenError(f"{where}: expected an object")
    return value


def _sequence(value: object, where: str) -> Sequence[object]:
    if not isinstance(value, list):
        raise TokenError(f"{where}: expected a list")
    return value


def _only_keys(entry: Mapping[str, object], allowed: frozenset[str], where: str) -> None:
    unknown = sorted(set(entry) - allowed)
    if unknown:
        raise TokenError(
            f"{where}: unknown key {unknown[0]!r}; the grammar allows {sorted(allowed)}"
        )


def _text(entry: Mapping[str, object], key: str, token: str) -> str:
    value = entry.get(key)
    if not isinstance(value, str):
        raise TokenError(f"token {token!r}: {key!r} must be a string")
    return value


def _name(entry: Mapping[str, object], where: str) -> str:
    name = entry.get("name")
    if not isinstance(name, str) or not _NAME.match(name):
        raise TokenError(f"{where}: name {name!r} must be lower-case words joined by '-'")
    return name


_BARE_IDENTIFIER = re.compile(r"\b[A-Za-z][A-Za-z0-9]*(?:_[A-Za-z0-9]+)+\b")
_CODE_SPAN = re.compile(r"(`[^`]*`)")


def _one_line(text: str) -> str:
    """Collapse whitespace and backtick bare snake-case words outside code spans."""
    parts = _CODE_SPAN.split(" ".join(text.split()))
    return "".join(
        part if index % 2 else _BARE_IDENTIFIER.sub(lambda m: f"`{m.group(0)}`", part)
        for index, part in enumerate(parts)
    )


def _color_forms(name: str, value: object) -> tuple[str, str]:
    if isinstance(value, str):
        return value, value
    if isinstance(value, dict) and set(value) == set(THEMES):
        play, observer = value["play"], value["observer"]
        if isinstance(play, str) and isinstance(observer, str):
            return play, observer
    raise TokenError(
        f"colour token {name!r}: value must be one string or an object with exactly "
        f"{THEMES[0]!r} and {THEMES[1]!r} strings"
    )


def _parse_colors(section: object) -> tuple[ColorSpec, ...]:
    block = _mapping(section, "color")
    _only_keys(block, COLOR_SECTION_KEYS, "color")
    theme_entries = [
        _mapping(t, "color.themes entry") for t in _sequence(block.get("themes"), "color.themes")
    ]
    for theme_entry in theme_entries:
        _only_keys(theme_entry, THEME_KEYS, "color.themes entry")
    themes = [t.get("id") for t in theme_entries]
    if tuple(themes) != THEMES:
        raise TokenError(f"color.themes must list exactly {list(THEMES)}, found {themes}")
    specs: list[ColorSpec] = []
    for raw in _sequence(block.get("tokens"), "color.tokens"):
        entry = _mapping(raw, "color.tokens entry")
        name = _name(entry, "color.tokens entry")
        _only_keys(entry, TOKEN_KEYS, f"token {name!r}")
        play, observer = _color_forms(name, entry.get("value"))
        specs.append(ColorSpec(name, _one_line(_text(entry, "usage", name)), play, observer))
    return tuple(specs)


def _parse_pixels(name: str, text: str) -> Decimal:
    match = _PIXELS.match(text)
    if not match:
        raise TokenError(f"token {name!r}: length {text!r} must be whole pixels such as '8px'")
    return Decimal(match.group(1))


def _shadow_offset(name: str, text: str, shadow_color: str) -> Decimal:
    """The offset of a hard shadow: equal x and y, zero blur, the shadow colour."""
    match = _SHADOW.match(text)
    if not match:
        raise TokenError(f"token {name!r}: shadow {text!r} must look like '4px 4px 0 #000000'")
    x, y, color = match.groups()
    if x != y:
        raise TokenError(f"token {name!r}: shadow {text!r} must have equal x and y offsets")
    if color.lower() != shadow_color.lower():
        raise TokenError(
            f"token {name!r}: shadow {text!r} must use the colour {shadow_color} "
            f"of the {SHADOW_COLOR_NAME!r} colour token"
        )
    return Decimal(x)


def _parse_lengths(
    document: Mapping[str, object], section: str, *, shadow_color: str | None = None
) -> tuple[LengthSpec, ...]:
    block = _mapping(document.get(section), section)
    _only_keys(block, LENGTH_SECTION_KEYS, section)
    specs: list[LengthSpec] = []
    for raw in _sequence(block.get("tokens"), f"{section}.tokens"):
        entry = _mapping(raw, f"{section}.tokens entry")
        name = _name(entry, f"{section}.tokens entry")
        _only_keys(entry, TOKEN_KEYS, f"token {name!r}")
        text = _text(entry, "value", name)
        if shadow_color is not None:
            pixels = _shadow_offset(name, text, shadow_color)
        else:
            pixels = _parse_pixels(name, text)
        specs.append(LengthSpec(name, _one_line(_text(entry, "usage", name)), pixels))
    return tuple(specs)


def _parse_radius(document: Mapping[str, object]) -> None:
    block = _mapping(document.get("radius"), "radius")
    _only_keys(block, LENGTH_SECTION_KEYS, "radius")
    entries = [
        _mapping(t, "radius.tokens entry") for t in _sequence(block.get("tokens"), "radius.tokens")
    ]
    for entry in entries:
        _only_keys(entry, TOKEN_KEYS, "radius.tokens entry")
    names = [entry.get("name") for entry in entries]
    if names != ["radius-0"]:
        raise TokenError(f"radius.tokens must hold only 'radius-0', found {names}")


def _parse_styles(section: object) -> tuple[StyleSpec, ...]:
    styles: list[StyleSpec] = []
    block = _mapping(section, "type")
    _only_keys(block, TYPE_SECTION_KEYS, "type")
    for raw_group in _sequence(block.get("groups"), "type.groups"):
        group = _mapping(raw_group, "type.groups entry")
        _only_keys(group, GROUP_KEYS, "type.groups entry")
        family = group.get("family")
        if not isinstance(family, str) or family not in FAMILIES:
            raise TokenError(
                f"type group {group.get('name')!r}: family {family!r} is not one of {sorted(FAMILIES)}"
            )
        for raw in _sequence(group.get("styles"), "type group styles"):
            entry = _mapping(raw, "type style")
            name = _name(entry, "type style")
            _only_keys(entry, STYLE_KEYS, f"type style {name!r}")
            weight = entry.get("fontWeight")
            if not isinstance(weight, int) or isinstance(weight, bool) or not 1 <= weight <= 1000:
                raise TokenError(
                    f"type style {name!r}: fontWeight must be an integer from 1 to 1000"
                )
            spacing_text = entry.get("letterSpacing")
            spacing = Decimal(0)
            if spacing_text is not None:
                match = _EM.match(spacing_text) if isinstance(spacing_text, str) else None
                if not match:
                    raise TokenError(
                        f"type style {name!r}: letterSpacing {spacing_text!r} must be in em, such as '0.14em'"
                    )
                spacing = Decimal(match.group(1))
            size = _parse_pixels(name, _text(entry, "fontSize", name))
            specs_line = _parse_pixels(name, _text(entry, "lineHeight", name))
            styles.append(
                StyleSpec(
                    name,
                    _one_line(_text(entry, "usage", name)),
                    family,
                    size,
                    specs_line,
                    weight,
                    spacing * size,
                )
            )
    return tuple(styles)


def parse_tokens(document: object) -> Tokens:
    """Check a token document against the grammar and return its typed form."""
    root = _mapping(document, "tokens file")
    unknown = sorted(set(root) - SECTIONS)
    if unknown:
        raise TokenError(f"tokens file: unknown section {unknown[0]!r}; known: {sorted(SECTIONS)}")
    _parse_radius(root)
    colors = _parse_colors(root.get("color"))
    shadow_rgba = resolve_colors(colors).get(SHADOW_COLOR_NAME)
    if shadow_rgba is None:
        raise TokenError(f"colour token {SHADOW_COLOR_NAME!r} is missing; shadows use its colour")
    r, g, b, _ = shadow_rgba[0]
    return Tokens(
        colors=colors,
        spacing=_parse_lengths(root, "spacing"),
        sizes=_parse_lengths(root, "size"),
        cuts=_parse_lengths(root, "cut"),
        strokes=_parse_lengths(root, "stroke"),
        shadows=_parse_lengths(root, "shadow", shadow_color=f"#{r:02x}{g:02x}{b:02x}"),
        styles=_parse_styles(root.get("type")),
    )


def load_tokens(path: Path) -> Tokens:
    """Read and parse the token file at ``path``."""
    return parse_tokens(json.loads(path.read_text(encoding="utf-8")))


# -------------------------------------------------------------- resolving


def _parse_color(name: str, text: str) -> Rgba | str:
    """Return bytes for a literal colour, or the aliased token name."""
    alias = _ALIAS.match(text)
    if alias:
        return alias.group(1)
    hexed = _HEX.match(text)
    if hexed:
        r, g, b = (int(part, 16) for part in hexed.groups())
        return (r, g, b, 255)
    rgba = _RGBA.match(text)
    if rgba:
        r, g, b = (int(part) for part in rgba.groups()[:3])
        alpha = Decimal(rgba.group(4))
        if max(r, g, b) <= 255 and alpha <= 1:
            return (r, g, b, int((alpha * 255).quantize(Decimal(1), rounding=ROUND_HALF_UP)))
    raise TokenError(
        f"colour token {name!r}: value {text!r} must be '#rrggbb', 'rgba(r, g, b, a)' "
        "with a from 0 to 1, or '{other-token}'"
    )


def resolve_colors(colors: Sequence[ColorSpec]) -> dict[str, tuple[Rgba, Rgba]]:
    """Resolve every colour, following aliases within the same theme."""
    by_name = {c.name: c for c in colors}
    if len(by_name) != len(colors):
        raise TokenError("colour token names must be unique")

    def resolve(name: str, theme: str, trail: tuple[str, ...]) -> Rgba:
        if name in trail:
            raise TokenError(f"colour token {name!r}: alias cycle {' -> '.join((*trail, name))}")
        spec = by_name[name]
        parsed = _parse_color(name, spec.play if theme == "play" else spec.observer)
        if isinstance(parsed, tuple):
            return parsed
        if parsed not in by_name:
            raise TokenError(f"colour token {name!r}: alias {{{parsed}}} names no token")
        return resolve(parsed, theme, (*trail, name))

    return {c.name: (resolve(c.name, "play", ()), resolve(c.name, "observer", ())) for c in colors}


# -------------------------------------------------------------- rendering


def _camel(name: str) -> str:
    return "".join(part.capitalize() for part in name.split("-"))


def _const(name: str) -> str:
    return name.upper().replace("-", "_")


def _number(value: Decimal) -> str:
    text = format(value.quantize(Decimal("0.0001")).normalize(), "f")
    return text if "." in text else f"{text}.0"


def _all_block(variants: Sequence[str]) -> list[str]:
    lines = [f"    pub const ALL: [Self; {len(variants)}] = ["]
    lines += [f"        Self::{v}," for v in variants]
    lines.append("    ];")
    return lines


def _plural_subject(doc: str) -> str:
    """The doc sentence without its leading article, lower-cased: 'A colour token...' -> 'colour token...'."""
    body = doc.rstrip(".")
    article, _, rest = body.partition(" ")
    if article not in ("A", "An"):
        raise TokenError(f"enum doc {doc!r} must start with 'A' or 'An'")
    return rest


def _enum_block(enum: str, doc: str, items: Sequence[tuple[str, str, str]]) -> list[str]:
    """Lines for an enum with ``ALL`` and ``name``; items are (variant, name, usage)."""
    lines = [
        f"/// {doc}",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]",
        f"pub enum {enum} {{",
    ]
    for variant, _, usage in items:
        lines += [f"    /// {usage}", f"    {variant},"]
    lines += [
        "}",
        "",
        f"impl {enum} {{",
        f"    /// Every {_plural_subject(doc)} in file order.",
    ]
    lines += _all_block([v for v, _, _ in items])
    lines += [
        "",
        "    /// The token's name in the design system.",
        "    #[must_use]",
        "    pub const fn name(self) -> &'static str {",
        "        match self {",
    ]
    lines += [f'            Self::{v} => "{n}",' for v, n, _ in items]
    lines += ["        }", "    }"]
    return lines


def _render_colors(tokens: Tokens) -> list[str]:
    resolved = resolve_colors(tokens.colors)
    items = [(_camel(c.name), c.name, c.usage) for c in tokens.colors]
    lines = _enum_block("ColorToken", "A colour token of the design system.", items)
    lines += [
        "",
        "    /// The token's colour in a theme as red, green, blue and alpha bytes.",
        "    #[must_use]",
        "    pub const fn rgba(self, theme: ThemeId) -> [u8; 4] {",
        "        let (play, observer) = match self {",
    ]
    groups: dict[tuple[Rgba, Rgba], list[str]] = {}
    for spec in tokens.colors:
        groups.setdefault(resolved[spec.name], []).append(f"Self::{_camel(spec.name)}")
    for (play, observer), patterns in groups.items():
        head = f"            {' | '.join(patterns)} => "
        value = f"({list(play)}, {list(observer)})"
        if len(head) + len(value) + 1 <= MAX_WIDTH:
            lines.append(f"{head}{value},")
        else:
            lines += [f"{head}{{", f"                {value}", "            }"]
    lines += [
        "        };",
        "        match theme {",
        "            ThemeId::Play => play,",
        "            ThemeId::Observer => observer,",
        "        }",
        "    }",
        "}",
    ]
    return lines


def _render_lengths(specs: Sequence[LengthSpec]) -> list[str]:
    lines: list[str] = []
    for spec in specs:
        lines += [
            f"/// {spec.usage}",
            f"pub const {_const(spec.name)}: f32 = {_number(spec.pixels)};",
            "",
        ]
    return lines


def _render_styles(tokens: Tokens) -> list[str]:
    items = [(_camel(s.name), s.name, s.usage) for s in tokens.styles]
    lines = [
        "/// A font family of the design system.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum FontFamily {",
        "    /// The condensed display face.",
        "    Display,",
        "    /// The body face.",
        "    Body,",
        "    /// The script face.",
        "    Script,",
        "}",
        "",
        "/// The measurements of a type style, in logical pixels.",
        "#[derive(Clone, Copy, Debug, PartialEq)]",
        "pub struct TypeSpec {",
        "    /// The font family.",
        "    pub family: FontFamily,",
        "    /// The font size.",
        "    pub size: f32,",
        "    /// The line height.",
        "    pub line_height: f32,",
        "    /// The font weight.",
        "    pub weight: u16,",
        "    /// The extra space between letters, already multiplied by the size.",
        "    pub letter_spacing: f32,",
        "}",
        "",
    ]
    lines += _enum_block("TypeStyle", "A type style of the design system.", items)
    lines += [
        "",
        "    /// The measurements of the style.",
        "    #[must_use]",
        "    #[expect(",
        "        clippy::too_many_lines,",
        '        reason = "one match arm for each type style of the design system"',
        "    )]",
        "    pub const fn spec(self) -> TypeSpec {",
        "        match self {",
    ]
    for style in tokens.styles:
        lines += [
            f"            Self::{_camel(style.name)} => TypeSpec {{",
            f"                family: FontFamily::{FAMILIES[style.family]},",
            f"                size: {_number(style.size)},",
            f"                line_height: {_number(style.line_height)},",
            f"                weight: {style.weight},",
            f"                letter_spacing: {_number(style.letter_spacing)},",
            "            },",
        ]
    lines += ["        }", "    }", "}"]
    return lines


def render_theme(tokens: Tokens) -> str:
    """Render the generated Rust module for a parsed token set."""
    lines = [
        "// Generated from tokens.json by tools/generate_interface_theme.py.",
        "// Do not edit: change tokens.json and run `mise run interface:theme`.",
        "",
        "/// A colour theme.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]",
        "pub enum ThemeId {",
        "    /// The player's view: known facts only.",
        "    Play,",
        "    /// The observer's full view.",
        "    Observer,",
        "}",
        "",
    ]
    lines += _render_colors(tokens)
    lines.append("")
    for group in (tokens.spacing, tokens.sizes, tokens.cuts, tokens.strokes, tokens.shadows):
        lines += _render_lengths(group)
    lines += _render_styles(tokens)
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------- command line


def main(argv: Sequence[str] | None = None) -> int:
    """Write the generated module, or with ``--check`` compare it; return the exit code."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="exit 1 if the file is stale")
    parser.add_argument("--tokens", type=Path, default=TOKENS_PATH)
    parser.add_argument("--output", type=Path, default=OUTPUT_PATH)
    args = parser.parse_args(argv)
    try:
        text = render_theme(load_tokens(args.tokens))
    except (TokenError, json.JSONDecodeError, OSError) as error:
        print(f"interface theme: {error}", file=sys.stderr)
        return 1
    if args.check:
        current = args.output.read_text(encoding="utf-8") if args.output.exists() else None
        if current != text:
            print(
                f"interface theme: {args.output} is stale; run `mise run interface:theme`",
                file=sys.stderr,
            )
            return 1
        return 0
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
