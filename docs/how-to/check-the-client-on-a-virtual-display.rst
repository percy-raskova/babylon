Check the Client on a Virtual Display
=====================================

This guide opens the real Bevy client on a private virtual X display (Xvfb),
moves the pointer, and takes a screenshot. Use it to check interface work such
as tooltips without the window opening on your desktop, and to let an agent
check the client while you keep working.

The client renders on the CPU here. Use this to check what the interface
shows, not how fast it runs. :doc:`/reference/virtual-display` lists the
packages, the environment the wrapper sets, and the limits.

Install the packages once
-------------------------

On Debian or Ubuntu, from the repository root:

.. code-block:: bash

   mise run xvfb:install

The task installs only the packages that are missing and asks for ``sudo``.
To see what is missing without installing anything:

.. code-block:: bash

   mise run xvfb:check

Open the client on a virtual display
------------------------------------

Run any command after ``--``. The wrapper starts a new display, runs the
command on it, and stops the display when the command exits:

.. code-block:: bash

   mise run xvfb:run -- mise run play:small-world

``mise run play`` works the same way for the full observer game. The wrapper
prints the display it chose, for example
``run_on_virtual_display: DISPLAY=:1 (1920x1080x24) ready``.

Drive it and take screenshots
-----------------------------

Start the client in the background and ask the wrapper to write the display
name to a file:

.. code-block:: bash

   mise run xvfb:run -- --display-file /tmp/babylon-display \
     mise run play:small-world &
   until [ -s /tmp/babylon-display ] || ! kill -0 $! 2>/dev/null; do sleep 1; done
   export DISPLAY="$(cat /tmp/babylon-display)"

If the loop ends with no file, the client exited; read its output.

Wait for the window, then hover and capture:

.. code-block:: bash

   xdotool search --sync --onlyvisible --name Babylon
   xdotool mousemove 640 360
   sleep 1
   scrot /tmp/tooltip.png

The first frames are slow on the CPU, so wait for the screen to fill before
you act. To click, move the pointer first and let the interface see the hover,
then press and release:

.. code-block:: bash

   xdotool mousemove 333 899
   sleep 2
   xdotool mousedown 1; sleep 0.3; xdotool mouseup 1

A single ``xdotool mousemove X Y click 1`` can arrive before the interface
has drawn the hover and do nothing. ``xdotool key Escape`` sends a key.
``scrot`` captures the whole virtual screen.

Stop the client when you are done (for example ``kill %1``). The wrapper then
stops the display and deletes the display file.

Change the screen size
----------------------

.. code-block:: bash

   mise run xvfb:run -- --size 1280x720x24 mise run play:small-world

If the window does not appear
-----------------------------

- ``Xvfb is not installed`` or ``lavapipe is missing``: run
  ``mise run xvfb:install``.
- The window opens on your real desktop: you ran the client without the
  wrapper. The wrapper removes ``WAYLAND_DISPLAY`` for the command it runs.
- Bevy reports no suitable graphics adapter: check that ``vulkaninfo
  --summary`` run under the wrapper lists ``llvmpipe``. ``vulkaninfo`` is in
  the ``vulkan-tools`` package.
