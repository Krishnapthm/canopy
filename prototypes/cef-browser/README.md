# Linux browser prototype

One CEF windowless view per opened browser tab supplies live frames to Canopy. Open the fixture in the right-side Files panel and move it to the canvas to check whether the live page and its input survive the move. The feature is compiled only with `--features cef-prototype` on Linux, and needs a local helper. The normal Linux archive has no CEF files.

## Build on Linux

Use Ubuntu 22.04 and an absolute `CEF_ROOT` pointing to the extracted upstream **CEF 150.0.25+g326fdac+chromium-150.0.7871.290** minimal distribution for your architecture. CEF is BSD-3-Clause and the distribution has additional Chromium third-party notices. The minimal archives are roughly 315 MB for x86_64 and 397 MB for arm64. They are build inputs, so these are larger than the runtime-only payload. The prototype uses the existing Rust dependencies, CMake 3.21+, a C++20 toolchain, and the CEF SDK's C++ wrapper.

```sh
cef_build=$(mktemp -d)
cmake -S prototypes/cef-browser -B "$cef_build/build" \
  -DCMAKE_BUILD_TYPE=Release -DCEF_ROOT="$CEF_ROOT"
cmake --build "$cef_build/build" --target canopy-cef
mkdir "$cef_build/runtime"
cp -a "$CEF_ROOT/Release/." "$CEF_ROOT/Resources/." "$cef_build/runtime/"
cp "$cef_build/build/canopy-cef" "$cef_build/runtime/"

cargo build --locked --features cef-prototype
```

The helper needs a working Chromium sandbox, such as a host with unprivileged user namespaces available to it. Keep the sandbox enabled. Use the executable under your configured shared `CARGO_TARGET_DIR`.

## Run the fixture

In one terminal, serve the fixture on loopback. Stop it with Ctrl+C after the test.

```sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory prototypes/cef-browser
```

In another terminal, start Canopy on the current display. The launcher uses a temporary app home, skill home and core socket. Close the window normally to clean up its scratch core and files.

```sh
CANOPY_CEF_FRAME_LOG=1 prototypes/cef-browser/launch \
  "$CARGO_TARGET_DIR/debug/canopy" "$cef_build/runtime/canopy-cef"
```

1. On native GNOME Wayland, open **Browser** at the top right. Enter `http://127.0.0.1:8765/`. Confirm that the dot animates in the Files panel and the terminal prints frame dimensions.
2. Click the text area and type. Scroll inside the scroll box. Click **Pause animation**, click the Canopy address bar to remove page focus, and wait for the frame log to go quiet. Resume the animation to check that delivery starts again.
3. In **⋯**, choose **Move to canvas**. Check that the text and animation state survive the move. Click the page to type and scroll again. Pan the canvas and resize the pane, and check that foreground panes and their menus cover the page and are clickable. Use **Open in panel** to move it back. Close the tab and check that the helper exits.
4. Repeat using an X11 session. Check display scaling and Escape returning keyboard focus out of the page.

The prototype uses BGRA software frames. It accepts the supplied loopback origin and forwards left-click, move, wheel, printable keys, a subset of editing keys, and focus. It does not implement IME composition, page pinch, HiDPI backing pixels, local files, screenshots and annotation, pop-out or Inspector, persistent site data, or CLI load/read/shot replies. Browser navigation UI and tab menu are shared with the normal browser; the prototype address field does not follow in-page navigation.

The helper runs the CEF message loop. A blocking pipe reader hands the newest complete frame to GPUI with a bounded notification. GPUI owns the page hitbox and draws the frame as a normal child, so both placements use the same page entity and app overlays stack above it. Resizing uses measured bounds and sends the helper a message only when its size changes.
