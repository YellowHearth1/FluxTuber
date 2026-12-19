# iced_tiny_skia 0.14.1 with one FluxTuber change

This is the `iced_tiny_skia` 0.14.1 crate from crates.io (MIT, `LICENSE`), the software renderer
of iced. The settings window uses it through `[patch.crates-io]` in the workspace `Cargo.toml`.
The version is the same one `Cargo.lock` had before, so no dependency was updated.

## The change

`src/window/compositor.rs`: `const FULL_REDRAW: bool = true;` and `.filter(|_| !FULL_REDRAW)`
in `present()`. Every frame repaints the whole window instead of only the parts the renderer
thinks changed.

## Why

The damage tracking leaves old pixels behind: thin lines under the rounded edges of cards and
menu buttons after switching pages, hovering or scrolling. `scripts/window-check.sh` compares the
window with a full repaint after each of 64 steps: before this change 22 steps differed (up to
5 600 pixels), after it none. The same fix is used in the owner's RustTheater settings window.

The cost is small: frames are drawn only when something in the window changes, and a full frame
of 1080 × 720 takes a few milliseconds on the CPU.

## Updating

When iced is updated on purpose, copy the new `iced_tiny_skia` from crates.io here, apply the
same two lines, and run `sh scripts/window-check.sh`. Remove this folder and the patch entry once
iced fixes its damage tracking and the window check passes without it.
