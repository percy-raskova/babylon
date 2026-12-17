Virtual Display
===============

Reference for running the Bevy client on a private Xvfb display. For the
steps, see :doc:`/how-to/check-the-client-on-a-virtual-display`.

Tasks
-----

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Task
     - Effect
   * - ``mise run xvfb:install``
     - Runs ``tools/install_virtual_display.sh``. Installs the missing
       packages below with ``apt-get install --no-install-recommends``.
       Needs ``sudo``. Debian and Ubuntu only; elsewhere it prints the list
       and exits 2.
   * - ``mise run xvfb:check``
     - Same script with ``--check``. Lists missing packages, needs no
       ``sudo``, exits 1 when any are missing.
   * - ``mise run xvfb:run -- [OPTIONS] COMMAND``
     - Runs ``tools/run_on_virtual_display.sh``. Starts Xvfb, runs
       ``COMMAND`` on it, stops Xvfb, and exits with the command's status.

Packages
--------

The array ``PACKAGES`` in ``tools/install_virtual_display.sh`` is the only
list of these packages. Edit it there.

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Package
     - Use
   * - ``xvfb``
     - The virtual X server.
   * - ``mesa-vulkan-drivers``
     - lavapipe, the CPU Vulkan driver the client renders with. The setup
       guide's build packages already include it.
   * - ``libvulkan1``
     - The Vulkan loader.
   * - ``libxkbcommon-x11-0``
     - The X11 keyboard map library. winit stops with a panic on X11
       without it. A desktop install usually has it already.
   * - ``xdotool``
     - Moves the pointer, clicks, types, and finds windows.
   * - ``scrot``
     - Captures the virtual screen to a PNG file.
   * - ``x11-utils``
     - ``xwininfo`` and ``xdpyinfo``, to inspect windows and the screen.

The wrapper starts ``Xvfb`` itself and does not use ``xvfb-run``, so it does
not need ``xauth``.

Wrapper options
---------------

``--size WxHxD``
   Screen width, height, and colour depth. Default ``1920x1080x24``. Depth
   is 8, 16, 24, or 32.

``--display-file PATH``
   Writes the display name, for example ``:1``, to ``PATH`` once the display
   accepts connections. The wrapper deletes the file when it exits.

``--``
   Ends the options. Everything after it is the command.

Environment the command sees
----------------------------

.. list-table::
   :header-rows: 1
   :widths: 30 70

   * - Variable
     - Value and reason
   * - ``DISPLAY``
     - The new display. Xvfb picks a free number with ``-displayfd``, so
       several runs at once never share a display.
   * - ``WAYLAND_DISPLAY``
     - Removed. The client builds Bevy with both X11 and Wayland support,
       and winit prefers Wayland when this variable is set, which would open
       the window on the desktop.
   * - ``XDG_SESSION_TYPE``
     - ``x11``.
   * - ``VK_DRIVER_FILES``, ``VK_ICD_FILENAMES``
     - The lavapipe driver file under ``/usr/share/vulkan/icd.d/``. A GPU
       driver cannot present to Xvfb. Set ``BABYLON_VDISPLAY_GPU=1`` to keep
       the host's Vulkan drivers.
   * - ``ALSA_CONFIG_PATH``
     - A temporary ALSA configuration whose default device is the null
       sink. It replaces the host's ALSA configuration for this command
       only, so no sound reaches PulseAudio or PipeWire. Set
       ``BABYLON_VDISPLAY_AUDIO=1`` to keep the host's sound.

Limits
------

- **Software rendering only.** lavapipe draws on the CPU. Frame rates and
  timings say nothing about the game on a GPU. Shaders and layout are the
  same, so screenshots show what a player sees.
- **Silent audio.** The client opens its audio device and plays to the null
  sink. A run cannot check sound.
- **X11 only.** The window uses winit's X11 back end, not Wayland.
- **Local access.** Xvfb listens on a local socket only (``-nolisten tcp``)
  and without an access cookie, so other accounts on the same machine can
  connect to the display while it runs.
- **Not the headless client.** ``babylon-client --headless`` runs dossier
  commands with no window at all. This page is about the full windowed
  client on a display nobody sees.
