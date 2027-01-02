#!/usr/bin/python3 -I
"""Run Babylon's desktop setup as the player. Only apt runs under system authorization."""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import queue
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import threading
import zipfile
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING or __package__:
    from . import setup_preferences as prefs
else:
    # The packaged script runs with -I. Only its own installed directory or zipapp can supply the sibling.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import setup_preferences as prefs

try:
    import tkinter as tk
except ImportError:
    tk = None  # type: ignore[assignment]

CUES = ("wizard", "forward", "back", "disk", "complete")
SYSTEM_PREFIX = Path("/usr")
SYSTEM_ENV = {"PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "LC_ALL": "C"}
FIELDS = r"${Package}\t${Version}\t${Architecture}\n"


@dataclass(frozen=True)
class Package:
    path: Path
    version: str
    sha256: str


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require_player() -> None:
    if os.geteuid() == 0 or os.getuid() != os.geteuid():
        raise ValueError("Run Setup as your regular desktop account.")


def _read_command(*args: str, allow_absent: bool = False) -> bytes:
    try:
        result = subprocess.run(
            args,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            env=SYSTEM_ENV,
            cwd="/",
            timeout=300,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise ValueError("Checking the Debian package took too long.") from error
    if allow_absent and result.returncode == 1 and not result.stdout:
        return b""
    if result.returncode:
        raise ValueError(f"Cannot verify the package with {Path(args[0]).name}.")
    return result.stdout


def identity(package: Package) -> bytes:
    return f"babylon\t{package.version}\tamd64\n".encode("ascii")


def check_package(package: Package) -> None:
    if (
        package.path.name != f"babylon_{package.version}_amd64.deb"
        or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", package.version)
        or not stat.S_ISREG(package.path.lstat().st_mode)
    ):
        raise ValueError("Unexpected package name or file type.")
    if digest(package.path) != package.sha256:
        raise ValueError(
            "The package checksum differs from this wizard. Download the matching files again."
        )
    actual = _read_command(
        "/usr/bin/dpkg-deb", "--show", f"--showformat={FIELDS}", str(package.path)
    )
    if actual != identity(package):
        raise ValueError("Unexpected package identity. Check the name, version and architecture.")


def authorize(path: Path) -> None:
    """No shell, terminal password prompt, user-controlled flags or privileged Python."""
    require_player()
    result = subprocess.run(
        [
            "/usr/bin/pkexec",
            "--disable-internal-agent",
            "/usr/bin/apt-get",
            "--yes",
            "--no-remove",
            "install",
            str(path),
        ],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=SYSTEM_ENV,
        cwd="/",
        check=False,
    )
    if result.returncode in (126, 127):
        raise ValueError(
            "Authorization cancelled or unavailable. Use your desktop’s package installer or try again."
        )
    if result.returncode:
        raise ValueError(
            "The system could not install Babylon. Check disk space and network access, then try again."
        )


def installed_identity() -> bytes:
    # dpkg-query exits 1 when the package is absent, 2 on a database error.
    return _read_command(
        "/usr/bin/dpkg-query",
        "--show",
        r"--showformat=${Status}\t" + FIELDS,
        "babylon",
        allow_absent=True,
    )


def verify_installed(package: Package) -> None:
    check_package(package)
    if installed_identity() != b"install ok installed\t" + identity(package):
        raise ValueError(
            "The installed Babylon version or architecture does not match the download."
        )
    # A different build can have the same version. Match the file inventory to this exact package.
    control = _read_command("/usr/bin/dpkg-deb", "--ctrl-tarfile", str(package.path))
    try:
        with tarfile.open(fileobj=io.BytesIO(control)) as archive:
            recorded = archive.extractfile("./md5sums")
            if recorded is None or not (contents := recorded.read()):
                raise ValueError("Missing package file inventory.")
    except (KeyError, tarfile.TarError) as error:
        raise ValueError("Cannot read the package file inventory.") from error
    if _read_command(
        "/usr/bin/dpkg-query", "--control-show", "babylon", "md5sums"
    ) != contents or _read_command("/usr/bin/dpkg", "--verify", "babylon"):
        raise ValueError("Some installed files differ from this package. Check your installation.")
    # dpkg's content checks omit the launcher link and executable permissions.
    command = SYSTEM_PREFIX / "bin/babylon"
    if not command.is_symlink() or command.readlink() != Path("../lib/babylon/babylon"):
        raise ValueError("The Babylon launcher link is missing or incorrect. Repair the package.")
    for name in (
        "babylon",
        "bin/babylon-client",
        "bin/babylon-runtime",
        "bin/babylon-economic-projections",
    ):
        program = SYSTEM_PREFIX / "lib/babylon" / name
        if program.is_symlink() or not program.is_file() or not os.access(program, os.X_OK):
            raise ValueError(f"Cannot run {program.name}. Check your installation.")


def install(package: Package, stage: Callable[[str], None]) -> None:
    """An untrusted download name never reaches apt. Keep the checked copy private until verification."""
    require_player()
    stage("Checking package and version…")
    with tempfile.TemporaryDirectory(prefix="babylon-setup-", dir="/var/tmp") as folder:
        snapshot = Package(Path(folder) / package.path.name, package.version, package.sha256)
        with os.fdopen(
            os.open(package.path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb"
        ) as source:
            if not stat.S_ISREG(os.fstat(source.fileno()).st_mode):
                raise ValueError("The download must be a regular Debian package file.")
            with snapshot.path.open("xb") as output:
                shutil.copyfileobj(source, output)
        snapshot.path.chmod(0o400)
        check_package(snapshot)
        # Reinstallation runs prerm and can stop other players' databases.
        # Require the exact inventory below even when the version already matches.
        if installed_identity() == b"install ok installed\t" + identity(snapshot):
            stage("This version is already installed. Checking its identity…")
        else:
            stage("Waiting for authorization and installing with apt…")
            authorize(snapshot.path)
        stage("Checking the installed files…")
        verify_installed(snapshot)


class Sounds:
    """Optional playback. Missing audio software or a silent desktop never prevents setup."""

    def __init__(self, folder: Path) -> None:
        self.folder = folder
        self.playing: list[subprocess.Popen[bytes]] = []
        self.started = False

    def play(self, name: str, enabled: bool) -> None:
        if name == "forward" and not self.started:
            self.started = True
            name = "wizard"
        if not enabled:
            return
        self.playing = [process for process in self.playing if process.poll() is None]
        try:
            self.playing.append(
                subprocess.Popen(
                    ["/usr/bin/paplay", str(self.folder / f"{name}.ogg")],
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            )
        except OSError:
            return

    def stop(self) -> None:
        for process in self.playing:
            if process.poll() is None:
                try:
                    process.terminate()
                except ProcessLookupError:
                    continue
        self.playing.clear()


GREY = "#c6c6c6"
BLUE = "#000080"
NIGHT = "#181932"
EMBER = "#d34c3a"
GOLD = "#ffdb82"
FACE = "Liberation Sans"


def factory(parent: tk.Frame) -> None:
    """A dusk skyline built from square pixels, with sawtooth roofs and a lit shift."""
    canvas = tk.Canvas(parent, width=182, height=306, background=NIGHT, highlightthickness=0)
    canvas.pack(side="left", fill="y", padx=(0, 20))
    for y in range(0, 208, 2):
        tint = f"#{26 + y:02x}{24 + y // 4:02x}{65 - y // 16:02x}"
        canvas.create_rectangle(0, y, 182, y + 2, fill=tint, outline="")
    # fmt: off
    canvas.create_polygon(
        43, 86, 43, 79, 58, 79, 58, 71, 86, 71,
        86, 65, 97, 65, 97, 59, 134, 59, 134, 51,
        160, 51, 160, 40, 182, 40, 182, 63, 144, 63,
        144, 70, 118, 70, 118, 77, 79, 77, 79, 82,
        60, 82, 60, 86,
        fill="#97748a",
    )
    # fmt: on
    # fmt: off
    canvas.create_polygon(
        73, 106, 73, 99, 91, 99, 91, 94, 119, 94,
        119, 86, 147, 86, 147, 78, 182, 78, 182, 92,
        156, 92, 156, 98, 118, 98, 118, 105, 93, 105,
        93, 109,
        fill="#996682",
    )
    # fmt: on
    canvas.create_rectangle(0, 0, 182, 209, fill=NIGHT, stipple="gray25", outline="")
    canvas.create_oval(90, 110, 154, 174, fill=GOLD, outline="")
    # fmt: off
    canvas.create_polygon(
        0, 170, 12, 170, 12, 146, 19, 146, 19, 136,
        24, 136, 24, 158, 80, 158, 80, 165, 131, 165,
        131, 157, 149, 157, 149, 137, 170, 137, 170, 151,
        182, 151, 182, 210, 0, 210,
        fill=EMBER,
    )
    # fmt: on
    # fmt: off
    canvas.create_polygon(
        0, 173, 21, 173, 21, 158, 36, 158, 36, 172,
        68, 172, 68, 178, 111, 160, 111, 177, 142, 162,
        142, 178, 161, 178, 161, 154, 182, 154, 182, 215,
        0, 215,
        fill=NIGHT,
    )
    # fmt: on
    for x, top in ((42, 88), (72, 110)):
        canvas.create_rectangle(x, top, x + 14, 180, fill=NIGHT, outline="")
        canvas.create_rectangle(x - 2, top, x + 16, top + 4, fill=NIGHT, outline="")
        for stripe in (11, 23):
            canvas.create_rectangle(
                x + 2, top + stripe, x + 12, top + stripe + 4, fill=EMBER, outline=""
            )
    for x in range(8, 176, 9):
        for y in range(186, 214, 9):
            if x // 9 not in (5, 6, 13) and (x + y) % 7 != 3:
                canvas.create_rectangle(x, y, x + 5, y + 4, fill=GOLD, outline="")
    for y in (236, 276):
        canvas.create_line(17, y, 165, y, fill=EMBER)
    canvas.create_text(91, 256, text="B A B Y L O N", fill=GOLD, font=(FACE, -20, "bold"))


class Wizard:
    def __init__(
        self,
        root: tk.Tk,
        package: Package | None,
        choices: prefs.Preferences,
        sounds: Sounds,
        preview: bool = False,
        warning: str = "",
    ) -> None:
        self.root, self.package, self.sounds, self.preview = root, package, sounds, preview
        self.narration = tk.BooleanVar(root, value=choices.narration)
        self.city_pd = tk.BooleanVar(root, value=choices.city_pd)
        self.sound = tk.BooleanVar(root, value=choices.sound)
        self.warning = warning
        self.status = 1
        self.installed = False
        self.events: queue.SimpleQueue[tuple[str, str]] = queue.SimpleQueue()
        root.title("Babylon Setup")
        root.resizable(False, False)
        root.option_add("*Font", (FACE, -15))
        root.option_add("*Background", GREY)
        root.option_add("*Foreground", "#101010")
        root.option_add("*activeBackground", GREY)
        root.option_add("*highlightBackground", GREY)
        root.option_add("*highlightColor", "#101010")
        frame = tk.Frame(root, relief="raised", bd=3)
        frame.pack()
        title = tk.Frame(frame, bg=BLUE)
        title.pack(fill="x", padx=2, pady=2)
        disk = tk.Canvas(title, width=18, height=18, highlightthickness=0, bg=BLUE)
        disk.pack(side="left", padx=6)
        disk.create_polygon(1, 1, 14, 1, 17, 4, 17, 17, 1, 17, fill=GREY, outline="#111111")
        disk.create_rectangle(4, 1, 13, 7, fill="#777777")
        disk.create_rectangle(10, 1, 12, 6, fill="#222222")
        disk.create_rectangle(4, 10, 14, 17, fill="white")
        disk.create_line(6, 12, 12, 12, fill=EMBER)
        caption = "Babylon Setup" + ("   [Preview]" if preview else "")
        tk.Label(title, text=caption, font=(FACE, -15, "bold"), fg="white", bg=BLUE).pack(
            side="left"
        )
        self.close = tk.Button(
            title,
            text="×",
            font=(FACE, -15, "bold"),
            padx=4,
            pady=0,
            command=self.cancel,
            takefocus=False,
        )
        self.close.pack(side="right", padx=3, pady=2)
        body = tk.Frame(frame)
        body.pack(padx=14, pady=14)
        factory(body)
        self.copy = tk.Frame(body, width=424, height=306)
        self.copy.pack(side="left", fill="both")
        self.copy.pack_propagate(False)
        tk.Frame(frame, relief="sunken", bd=1, height=2).pack(fill="x", padx=14)
        bar = tk.Frame(frame)
        bar.pack(fill="x", padx=12, pady=10)
        tk.Checkbutton(
            bar, text="Setup sounds", variable=self.sound, selectcolor="white", command=self.mute
        ).pack(side="left")
        self.quit_button = tk.Button(bar, width=8, text="Cancel", command=self.cancel)
        self.quit_button.pack(side="right", padx=(10, 0))
        self.next_button = tk.Button(bar, width=9, command=self.advance, default="active")
        self.next_button.pack(side="right")
        self.back_button = tk.Button(bar, width=9, text="< Back", command=self.back)
        self.back_button.pack(side="right")
        root.protocol("WM_DELETE_WINDOW", self.cancel)
        root.bind("<Escape>", lambda _event: self.cancel())
        root.bind("<Return>", lambda _event: self.enter())
        self.page("welcome")

    def enter(self) -> str:
        focused = self.root.focus_get()
        if isinstance(focused, (tk.Button, tk.Checkbutton)):
            focused.invoke()
        else:
            self.next_button.invoke()
        return "break"

    def mute(self) -> None:
        if not self.sound.get():
            self.sounds.stop()

    def say(self, text: str, *, heading: bool = False) -> tk.Label:
        label = tk.Label(
            self.copy,
            text=text,
            anchor="w",
            justify="left",
            wraplength=416,
            font=(FACE, -22, "bold") if heading else (FACE, -15),
        )
        label.pack(fill="x", pady=(4 if heading else 0, 14 if heading else 10))
        return label

    def page(self, name: str, error: str = "") -> None:
        self.current = name
        for child in self.copy.winfo_children():
            child.destroy()
        action = "Next >"
        if name == "welcome":
            self.say("Welcome to Babylon Setup", heading=True)
            self.say(
                "This wizard will install Babylon on your computer."
                if self.package
                else "Choose how Babylon will run on this computer."
            )
            self.say(self.warning or "Your saved campaigns will stay where they are.")
            self.say("Click Next to continue.")
        elif name == "choices":
            self.say("Choose components", heading=True)
            self.say("The game and factual reports work without either download.")
            for label, variable in (
                ("Local narration and headlines   (about 1.1 GB)", self.narration),
                ("City PD decisions   (about 1.9 GB)", self.city_pd),
            ):
                tk.Checkbutton(
                    self.copy, text=label, variable=variable, selectcolor="white", anchor="w"
                ).pack(fill="x")
            self.say(
                "The game downloads selected models later. They share one 37 MB program, llama.cpp."
            )
            self.say("Both models run locally. See the LFM Open License v1.0 in Babylon’s notices.")
            tk.Button(self.copy, text="Skip both downloads", command=self.skip).pack(anchor="w")
        elif name == "ready":
            installing = self.package is not None and not self.installed
            self.say("Ready to install" if installing else "Ready to save", heading=True)
            if self.preview:
                self.say("Preview only. No files or settings will change.")
            elif installing and self.package:
                self.say(
                    f"Babylon {self.package.version}  ·  Debian amd64\nIf installation is needed, your system will ask for permission. Close running games before upgrading."
                )
                self.say(
                    "Docker access is separate. Setup leaves your account and saved games alone."
                )
            else:
                self.say("These choices apply only to your desktop account.")
            self.say(self.summary())
            action = "Finish" if self.preview else "Install" if installing else "Save"
        elif name == "working":
            self.say("Installing Babylon", heading=True)
            self.stage_count = 0
            self.stage = self.say("Preparing the package…")
            self.meter = tk.Canvas(
                self.copy, width=405, height=19, highlightthickness=0, relief="sunken", bd=2
            )
            self.meter.pack(anchor="w", pady=(4, 18))
            self.say("Leave Setup open while the system package manager finishes.")
            action = "Install"
        elif name == "error":
            self.say("Setup could not finish", heading=True)
            self.say(error)
            self.say("Your preferences have not been changed.")
            action = "Retry"
        else:
            self.say("Setup is complete", heading=True)
            self.say(
                "Babylon is installed. Start it from the applications menu."
                if self.package
                else "Your choices are saved."
            )
            self.say(self.summary())
            action = "Finish"
        self.back_button.configure(
            state="normal" if name in ("choices", "ready", "error") else "disabled"
        )
        self.next_button.configure(text=action, state="disabled" if name == "working" else "normal")
        self.quit_button.configure(state="disabled" if name in ("working", "done") else "normal")
        self.close.configure(state="disabled" if name == "working" else "normal")
        self.next_button.focus_set()

    def summary(self) -> str:
        narration = "on" if self.narration.get() else "off"
        police = "on" if self.city_pd.get() else "off"
        return f"Local narration is {narration}.\nCity PD’s decision model is {police}."

    def skip(self) -> None:
        self.narration.set(False)
        self.city_pd.set(False)
        self.advance()

    def cancel(self) -> None:
        if self.current != "working":
            self.sounds.stop()
            self.root.destroy()

    def back(self) -> None:
        self.sounds.play("back", self.sound.get())
        self.page("welcome" if self.current == "choices" else "choices")

    def advance(self) -> None:
        if self.current == "done" or (self.preview and self.current == "ready"):
            self.status = 0
            self.cancel()
            return
        self.sounds.play("forward", self.sound.get())
        if self.current in ("welcome", "choices"):
            self.page("choices" if self.current == "welcome" else "ready")
        elif self.package and not self.installed:
            self.page("working")
            threading.Thread(target=self._worker, args=(self.package,)).start()
            self.root.after(60, self._poll)
        else:
            self._save()

    def _worker(self, package: Package) -> None:
        # Tk is confined to the main thread. Every progress event corresponds to real work.
        try:
            install(package, lambda message: self.events.put(("stage", message)))
        except (OSError, ValueError) as error:
            self.events.put(("error", str(error)))
        else:
            self.events.put(("verified", ""))

    def _poll(self) -> None:
        # Paint one real transition per frame, even if apt finished between polls.
        try:
            event, message = self.events.get_nowait()
        except queue.Empty:
            self.root.after(60, self._poll)
            return
        if event == "error":
            self.page("error", message)
            return
        self.stage_count += 1
        self.stage.configure(text="Installed files verified." if event == "verified" else message)
        if self.stage_count > 1:
            offset = len(self.meter.find_all()) * 15
            for x in range(offset, offset + 135, 15):
                self.meter.create_rectangle(x + 4, 4, x + 16, 18, fill=BLUE, outline="")
            self.sounds.play("disk", self.sound.get())
        if event == "verified":
            self.installed = True
            self.root.after(300, self._save)
        else:
            self.root.after(120, self._poll)

    def _save(self) -> None:
        try:
            prefs.save(
                os.environ,
                prefs.Preferences(self.narration.get(), self.city_pd.get(), self.sound.get()),
            )
        except (OSError, ValueError) as error:
            self.page("error", f"Could not save your choices. {error}")
            return
        self.status = 0
        self.sounds.play("complete", self.sound.get())
        self.page("done")


def initial_choices() -> tuple[prefs.Preferences, str]:
    """An invalid file stays untouched until the player explicitly saves new choices."""
    try:
        return prefs.load(os.environ) or prefs.Preferences(True, True, True), ""
    except ValueError:
        return (
            prefs.Preferences(False, False, False),
            "Setup cannot read your choices. Save new choices to replace them or click Cancel.",
        )


def main(release: tuple[str, str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--configure", action="store_true", help="only change this user's setup choices"
    )
    parser.add_argument(
        "--preview", action="store_true", help="try the wizard without installing or saving"
    )
    args = parser.parse_args()
    if not (args.configure or args.preview or release):
        parser.error("use --configure for an installed copy of Babylon")
    if tk is None:
        print("Babylon Setup needs python3-tk. You can install the .deb directly.", file=sys.stderr)
        return 2
    try:
        require_player()
        choices, warning = initial_choices()
        app = Path(sys.argv[0]).resolve()
        package = None
        if release and not args.configure:
            version, expected = release
            package = Package(app.with_name(f"babylon_{version}_amd64.deb"), version, expected)
        try:
            root = tk.Tk()
        except tk.TclError:
            print("Babylon Setup cannot open a window.", file=sys.stderr)
            return 2
        with tempfile.TemporaryDirectory(prefix="babylon-audio-") as folder:
            sounds = app.parent.parent / "assets/setup"
            if release:
                sounds = Path(folder)
                with zipfile.ZipFile(app) as archive:
                    for name in CUES:
                        (sounds / f"{name}.ogg").write_bytes(
                            archive.read(f"assets/setup/{name}.ogg")
                        )
            window = Wizard(root, package, choices, Sounds(sounds), args.preview, warning)
            root.mainloop()
            return window.status
    except (OSError, ValueError, tk.TclError, zipfile.BadZipFile, KeyError) as error:
        print(f"Babylon Setup could not start. {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
