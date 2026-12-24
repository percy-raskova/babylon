"""What the cards sound like: paper and wood, made from noise, with no recording.

Run it from the repository, with `ffmpeg` on the path. It writes the sounds in `assets/cards`.
"""

import subprocess
from pathlib import Path

import numpy as np

RATE = 44_100
OUT = Path(__file__).resolve().parents[3] / "assets" / "cards"


def noise(seconds: float, low: float, high: float, seed: int) -> np.ndarray:
    """Noise between two pitches, loudest 1."""
    count = int(RATE * seconds)
    spectrum = np.fft.rfft(np.random.default_rng(seed).standard_normal(count))
    pitch = np.fft.rfftfreq(count, 1 / RATE)
    spectrum *= np.exp(-((np.maximum(low - pitch, 0) / (low * 0.3)) ** 2))
    spectrum *= np.exp(-((np.maximum(pitch - high, 0) / (high * 0.3)) ** 2))
    sound = np.fft.irfft(spectrum, count)
    return sound / np.abs(sound).max()


def fade(count: int, rise: float, fall: float) -> np.ndarray:
    """Up in `rise` seconds, then down by two thirds every `fall`."""
    time = np.arange(count) / RATE
    return np.minimum(time / rise, 1) * np.exp(-np.maximum(time - rise, 0) / fall)


def thud(seconds: float, pitch: float, fall: float) -> np.ndarray:
    """A knock on a table: a low note that drops."""
    time = np.arange(int(RATE * seconds)) / RATE
    drop = pitch * (1 + 0.9 * np.exp(-time / 0.012))
    return np.sin(2 * np.pi * np.cumsum(drop) / RATE) * fade(len(time), 0.001, fall)


def paper(seconds: float, band: tuple[float, float], fall: float, seed: int) -> np.ndarray:
    sound = noise(seconds, *band, seed)
    return sound * fade(len(sound), 0.002, fall)


def after(sound: np.ndarray, wait: float, length: float) -> np.ndarray:
    whole = np.zeros(int(RATE * length))
    start = int(RATE * wait)
    end = min(len(whole), start + len(sound))
    whole[start:end] = sound[: end - start]
    return whole


def landed() -> np.ndarray:
    """A card thrown down on a wooden table."""
    return 0.8 * paper(0.22, (900, 5200), 0.022, 3) + 0.55 * thud(0.22, 120, 0.03)


def lifted() -> np.ndarray:
    """A corner picked up from the pile."""
    brush = noise(0.16, 2200, 7000, 11)
    swell = np.sin(np.linspace(0, np.pi, len(brush))) ** 2
    return 0.4 * brush * swell


def fed() -> np.ndarray:
    """A form fed by a machine: two teeth of a ratchet, then the paper."""
    length = 0.24
    tooth = paper(0.05, (1600, 3600), 0.006, 21)
    slide = noise(0.13, 700, 2600, 23)
    slide *= np.sin(np.linspace(0, np.pi, len(slide)))
    return (
        0.7 * after(tooth, 0.0, length)
        + 0.7 * after(tooth, 0.045, length)
        + 0.5 * after(slide, 0.05, length)
        + 0.5 * after(thud(0.08, 210, 0.012), 0.15, length)
    )


def stamped() -> np.ndarray:
    """A stamp brought down hard."""
    return 0.9 * thud(0.5, 74, 0.085) + 0.6 * paper(0.5, (300, 2400), 0.03, 31)


def write(sound: np.ndarray, name: str, loudest: float) -> None:
    sound = sound / np.abs(sound).max() * loudest
    end = np.minimum(np.arange(len(sound))[::-1] / (RATE * 0.01), 1)
    samples = (sound * end * 32_767).astype("<i2").tobytes()
    source = ["-f", "s16le", "-ar", str(RATE), "-ac", "1", "-i", "pipe:0"]
    exact = ["-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact"]
    subprocess.run(  # noqa: S603
        ["ffmpeg", "-v", "error", "-y", *source, "-c:a", "libvorbis", "-q:a", "4", *exact]  # noqa: S607
        + [str(OUT / f"{name}.ogg")],
        input=samples,
        check=True,
    )


def main() -> None:
    write(landed(), "landed", 0.7)
    write(lifted(), "lifted", 0.25)
    write(fed(), "fed", 0.55)
    write(stamped(), "stamped", 0.9)


if __name__ == "__main__":
    main()
