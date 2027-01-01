"""Compose and render the five original setup cues.

Run ``mise exec -- uv run --frozen python -m tools.audio.generate_setup``.
Add ``--check`` to verify the MIDI, Ogg and provenance bytes without writing them.
"""

from __future__ import annotations

import argparse
import io
import json
import shutil
import tempfile
from pathlib import Path

from tools.audio import render_observer_audio as audio
from tools.audio.music.composer import PERCUSSION_CHANNEL, Score

SETUP = audio.ROOT / "assets" / "setup"


def wizard() -> Score:
    """Two breaths of low brass over a tightening drum roll, then a glassy synth chord."""
    score = Score("wizard", "setup", "The machine wakes up", bpm=96)
    for channel, program, pan in [
        (0, 58, 63),  # Tuba
        (1, 57, 49),  # Trombone
        (2, 60, 79),  # French horn
        (3, 89, 59),  # Warm pad
        (4, 88, 71),  # Fantasia
    ]:
        score.program(channel, program)
        score.cc(channel, 10, 0, pan)

    # Hold the E pedal under both swells. The upper voices open out on the second.
    for channel in (0, 1, 2):
        score.cc_ramp(channel, 11, 0, 2.75, 37, 91, steps=32)
        score.cc_ramp(channel, 11, 2.8, 4.1, 91, 53)
        score.cc_ramp(channel, 11, 4.15, 9.35, 53, 120, steps=64)
        score.cc_ramp(channel, 11, 9.4, 10.15, 120, 25)
    score.note(0, 40, 0, 10.1, 93)
    score.note(1, 47, 0.08, 3.83, 82)
    score.note(2, 55, 0.28, 3.58, 79)
    score.chord(1, (47, 52), 4.05, 5.94, 86, spread=0.05)
    score.chord(2, (57, 62), 4.22, 5.76, 83, spread=0.04)

    # Stagger the hands slightly and let the left play softer than the right.
    for beat, strokes in enumerate((4, 5, 6, 6, 7, 8, 8, 9, 10, 12)):
        for hit in range(strokes):
            left = hit % 2
            start = beat + hit / strokes + 0.006 * left
            strength = 32 + round(5.4 * start) + (8 if hit == 0 else 0) - 7 * left
            score.note(PERCUSSION_CHANNEL, 38, start, 0.04, strength)
    score.note(PERCUSSION_CHANNEL, 38, 10, 0.08, 101)

    # Leave air after the last stroke. The upper pad carries the attack and rings on.
    score.chord(3, (52, 59, 62, 67), 10.36, 2.65, 86, spread=0.016)
    score.chord(4, (64, 71, 79), 10.39, 2.55, 83, spread=0.012)
    for channel in (3, 4):
        score.cc_ramp(channel, 11, 11.65, 13.8, 112, 5, steps=30)
    return score


def relay(*, back: bool) -> Score:
    """The switch closes twice. The return spring hits a lower block on Back."""
    score = Score("back" if back else "forward", "setup", "Relay contacts", bpm=60)
    score.note(PERCUSSION_CHANNEL, 37, 0, 0.012, 81)
    score.note(PERCUSSION_CHANNEL, 77 if back else 76, 0.008, 0.02, 91)
    score.note(PERCUSSION_CHANNEL, 42, 0.029, 0.012, 48)
    score.cc_ramp(PERCUSSION_CHANNEL, 11, 0.036, 0.08, 127, 0, steps=8)
    return score


def disk() -> Score:
    """Two short runs of uneven drive-head chatter, each ending with a latch."""
    score = Score("disk", "setup", "The drive seeks", bpm=60)
    for start, count in [(0.0, 6), (0.168, 4)]:
        for step in range(count):
            tick = start + 0.014 * step + 0.001 * step * step
            score.note(PERCUSSION_CHANNEL, 37, tick, 0.009, 69 - step * 4)
            score.note(PERCUSSION_CHANNEL, 42, tick + 0.005, 0.006, 45 - step * 3)
        score.note(PERCUSSION_CHANNEL, 77, start + 0.12, 0.01, 65)
    score.cc_ramp(PERCUSSION_CHANNEL, 11, 0.31, 0.38, 127, 0, steps=10)
    return score


def complete() -> Score:
    """Two rising bells with a soft electric-piano body."""
    score = Score("complete", "setup", "The last stage closes", bpm=60)
    score.program(0, 10)
    score.program(1, 5)
    for pitch, start, velocity in [(71, 0.0, 83), (76, 0.18, 92)]:
        score.note(0, pitch, start, 0.42, velocity)
        score.note(1, pitch - 12, start, 0.32, velocity - 23)
    for channel in (0, 1):
        score.cc_ramp(channel, 11, 0.35, 0.79, 127, 0, steps=26)
    return score


def publish(target: Path, content: bytes, *, check: bool) -> None:
    if check:
        if target.read_bytes() != content:
            raise ValueError(f"setup audio drift in {target}")
    else:
        target.write_bytes(content)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if audio.digest(audio.SOUNDFONT) != audio.SOUNDFONT_SHA256:
        raise ValueError(f"unrecognized soundfont {audio.SOUNDFONT}")
    if not args.check:
        SETUP.mkdir(exist_ok=True)
    rows = []
    with tempfile.TemporaryDirectory(prefix="babylon-setup-") as temporary:
        for score in (wizard(), relay(back=False), relay(back=True), disk(), complete()):
            midi = score.render()
            music = score.name == "wizard"
            # The renderer adds the release. Skip the two-beat pause between soundtrack tracks.
            midi.tracks[0][-1].time = 0
            source = io.BytesIO()
            midi.save(file=source)
            publish(SETUP / f"{score.name}.mid", source.getvalue(), check=args.check)
            cue = audio.Cue(f"setup/{score.name}", "music" if music else "sfx")
            ogg, row = audio.render(cue, audio.SOUNDFONT, Path(temporary))
            publish(SETUP / f"{score.name}.ogg", ogg.read_bytes(), check=args.check)
            rows.append(row)
    binaries = {}
    for tool in ("fluidsynth", "ffmpeg", "ffprobe"):
        executable = shutil.which(tool)
        if executable is None:
            raise FileNotFoundError(tool)
        binaries[tool] = audio.digest(Path(executable))
    manifest = {
        "version": 1,
        "generator": "tools/audio/generate_setup.py",
        "renderer": "tools/audio/render_observer_audio.py",
        "origin": "Original General MIDI for the Babylon setup wizard",
        "soundfont": {
            "name": audio.SOUNDFONT.name,
            "sha256": audio.SOUNDFONT_SHA256,
            "license": "MIT",
            "notice": "assets/licenses/FluidR3-GM.txt",
        },
        "tool_sha256": binaries,
        "assets": rows,
    }
    metadata = json.dumps(manifest, indent=2, sort_keys=True) + "\n"
    publish(SETUP / "audio-renders.json", metadata.encode(), check=args.check)


if __name__ == "__main__":
    main()
