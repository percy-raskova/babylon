<!-- vale ste.UnapprovedWords = NO -->
<!-- vale Vale.Spelling = NO -->

# Bevy asset provenance

This file is the authoritative provenance and license record for the assets in
`manifest.toml`. Every asset in this estate uses `AGPL-3.0-or-later`.

## Original interface work

The project created the six interface assets as original SVG work on 2026-08-22. The Director
approved the visual direction. Codex authored the geometry and exported the PNG runtime files under
that direction. The work does not copy third-party art, icons, logos, or font outlines.

| Asset | Editable source | Runtime export |
| --- | --- | --- |
| `title-mark` | `sources/title-mark.svg` | `title-mark.png` |
| `interface-atlas` | `sources/interface-atlas.svg` | `interface-atlas.png` |
| `marker-atlas` | `sources/marker-atlas.svg` | `marker-atlas.png` |
| `provenance-atlas` | `sources/provenance-atlas.svg` | `provenance-atlas.png` |
| `frame-atlas` | `sources/frame-atlas.svg` | `frame-atlas.png` |
| `surface-atlas` | `sources/surface-atlas.svg` | `surface-atlas.png` |

Inkscape produced the runtime PNG files from the SVG masters. The source geometry, runtime bytes,
and SHA-256 digests remain in the repository for review.

## Economic map symbols

On 2026-11-15, Codex drew eight original symbols for the Director’s economic and aid maps. The
editable master is `sources/economic-map-atlas.svg`. The game uses its transparent raster
export, `economic-map-atlas.png`. Each cell identifies the same kind of place or partner when an
artist supplies a replacement.

On 2026-11-16, Codex recolored the shop with a blue and white awning. Inkscape produced the
updated atlas and the 24- and 30-pixel symbol key. The earlier Wayne period 2 screenshot
shows the original warm-colored shop.

On 2026-11-18, Codex added a hearing docket in the first cell of a third row. Inkscape rendered
the docket from the editable master. The eight earlier stamps keep their original pixels.

## OpenAI-generated illustrations

OpenAI's built-in image-generation tool created the ten illustration masters on 2026-08-22. The
process used no input image or third-party reference image. Each linked prompt record contains the
complete final prompt verbatim.

The work used human-directed curation: the Director approved the three-mode visual family and its
constraints, and Codex selected and inspected one output per prompt. Selection required a clear
thumbnail subject, usable negative space for a Bevy text overlay, and no invented gameplay claim.

| Asset | Prompt record | OpenAI generated-master identifier |
| --- | --- | --- |
| `hero-red-apparatus` | `prompts/hero-red-apparatus.md` | `exec-0905f191-1fe1-4057-8bf9-f340c018e319.png` |
| `hero-empire-anatomized` | `prompts/hero-empire-anatomized.md` | `exec-5e9bbdfc-ac62-40a9-950e-38cba7867392.png` |
| `concept-bunker-oracle` | `prompts/concept-bunker-oracle.md` | `exec-9fa2af1f-592f-4162-b907-22f7e3824ead.png` |
| `concept-living-map` | `prompts/concept-living-map.md` | `exec-bb026837-8a2c-4c68-86a5-807785dfd2cb.png` |
| `concept-carceral-circuit` | `prompts/concept-carceral-circuit.md` | `exec-10d63720-b2c6-4dec-bd90-9b2cf405d82f.png` |
| `concept-metabolic-rift` | `prompts/concept-metabolic-rift.md` | `exec-d826bc34-1842-4c00-8cb8-6185575f8a42.png` |
| `banner-counties` | `prompts/banner-counties.md` | `exec-855a37a8-7b47-4c48-8c0a-85d456277915.png` |
| `banner-carceral` | `prompts/banner-carceral.md` | `exec-567de97a-c26d-4c6a-beb8-62b7be67dc7c.png` |
| `banner-topology` | `prompts/banner-topology.md` | `exec-48bfea31-cdc9-45e4-b2fb-b9e0ace76b56.png` |
| `banner-collapse` | `prompts/banner-collapse.md` | `exec-1ad583b3-1b97-4a74-b6d5-cd86b88135df.png` |

ImageMagick applied only deterministic resize and center-crop operations. `cwebp` encoded each
selected result at quality 82 with method 6. The committed WebP files record the selected outputs.
`manifest.toml` pins their dimensions and SHA-256 digests.

## License disposition

The project distributes the SVG masters, prompt records, interface PNG files, and generated WebP
files under `AGPL-3.0-or-later`. This disposition covers all twenty manifest rows. It does not
change the separate CC0-1.0 classification of Babylon's shipped audio estates.

## Liberty and the production entrance

The Director selected Liberty on 13 September 2026 and asked to remove the
floating torch. The edited hero retains the composition and lighting of that
selected ChatGPT image. `prompts/hero-liberty.md` records the source and exact
object-removal prompt. The runtime WebP uses quality 93 with no crop or resize.

The separate production entrance uses Pinyon Script under SIL OFL 1.1; its font
and bundled license are recorded in `assets/fonts/manifest.toml`. The generated
signature coverage and pen trajectory derive from that font, not the hero art.
`signature-ink.png` packs stroke times into linear RG16 channels and glyph
coverage into alpha. `signature-pen.json` follows those strokes. The shader adds
the quill and the gold/pink burst at the fanfare's 6.5-second impact.
These are presentation assets and do not enter game hashes or mechanics.

Regenerate the ink texture and synchronized pen path from the bundled font:

```bash
mise exec -- uv run --frozen python design/bevy-assets/sources/generate_signature.py \
  --font assets/fonts/PinyonScript-Regular.ttf --output assets/opening
```

## Wayne group portraits

OpenAI built-in `image_gen__imagegen` created three original group illustrations on 2026-11-05.
The tool received no input image. The operator inspected existing Babylon art before prompting.
These scenes portray anonymous groups. They give no evidence of membership or observed events.
Each prompt record retains the exact prompt, generated-master identifier and original PNG hash.

| Asset | Prompt record | Original PNG SHA-256 |
| --- | --- | --- |
| `group-wayne-collective` | `prompts/group-wayne-collective.md` | `4f4977f5f5a9d0d03bb35c6653ef6da05441b859651e5c166dd19dabd9c648df` |
| `group-workplace-committee` | `prompts/group-workplace-committee.md` | `bda5d5fe29448ade12488f86f6f9aa27526aacc4df476352f5c194274e3a1621` |
| `group-neighborhood-contact` | `prompts/group-neighborhood-contact.md` | `73415344a7d673fddc358d1f3e8a580d1929ea8bba2b937ddcb104bfae407ed9` |

`cwebp -resize 512 512 -q 82 -m 6` encoded each final square composition without a crop.
The three opaque WebP files use linear sampling and the same AGPL-3.0-or-later disposition.
They are presentation only and make no mechanical claims.

## Card sheets

`cards/make_cards.py` draws every file in `assets/cards`. The paper, the frames, the backs and the
glyphs are drawn by program and use no outside art or font. The pictures on the Contact cards, the
two over the end of a strike, and the four over a count and over a vote of the county's commission,
are two-ink prints cut from Babylon's own illustrations.
`cards/cards.toml` names the illustration each one is cut from and pins every file.
`cards/card_sounds.py` makes the four card sounds from computed noise and tones. They use no recording and no sampled instrument. The project distributes them under `AGPL-3.0-or-later`.

## The sign of imperial rent

`imperial-rent/make_sign.py` forges every picture in `assets/imperial-rent` by program: a solid drawn
from formulas, seen once, and computed noise. It uses no outside art or font. `sign.wesl` there is
the shader that lights it. `imperial-rent/sign.toml` pins every picture. The project distributes them
under `AGPL-3.0-or-later`.
