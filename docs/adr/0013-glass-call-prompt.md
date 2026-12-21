# ADR 0013: A glass "Record this call?" window on macOS

Status: accepted (December 2026)

## Context

When a call starts, Wisp shows a small always-on-top window asking whether
to record it (FR-05.01). It should feel like the notifications macOS shows
at the top right: a rounded card on frosted glass. An opaque Tauri window
can only be a square box. Rounded corners and the system materials need a
transparent window with window effects, and on macOS Tauri allows
transparent windows only with its `macos-private-api` feature
(`app.macOSPrivateApi` in `tauri.conf.json`).

## Decision

- **Turn on `macos-private-api`.** It lets the prompt window be
  transparent. The only cost is that an app using it can't be sold in the
  Mac App Store. Wisp is distributed directly (signed DMG and the built-in
  updater, ADR 0009), so this changes nothing for users.
- **Only the prompt window uses it.** It asks for Liquid Glass
  (`LiquidGlassRegular`, macOS 26 and later) with the `Popover` material as
  the fallback on older macOS, an 18-point corner radius, and the effect
  always active (the window never takes focus). The main window is unchanged.
- **Windows and Linux keep the opaque window**: Linux has no window effects,
  and the card looks the same on Windows without them.
- **The text follows the Mac's appearance**, not Wisp's theme, because the
  glass does. The page is told it sits on glass by `?glass` in its address.
- **Settings → Recording → "Show a sample"** opens the window with a sample
  call, so the look can be checked without a real call. Answering the sample
  changes nothing.

## Consequences

If Wisp is ever submitted to the Mac App Store, the prompt must fall back to
an opaque window and the feature must be turned off.
