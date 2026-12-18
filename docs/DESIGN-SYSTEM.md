# Design system

Calm, content-first, warm neutrals (PRD §8). Tokens live in
[`src/styles.css`](../src/styles.css) as CSS variables and are exposed to
Tailwind as colours (`bg-panel`, `text-ink-3`, …). Components never use raw hex.

## Themes

Light, dark and system (follows the OS, live). The choice is stored in
`localStorage` (`wisp.theme`) and applied as a `dark` class on `<html>`; native
controls (date inputs, selects, the audio player, scrollbars) follow through
`color-scheme`. Choose System / Light / Dark in **Settings → Appearance**, or
flip between light and dark with the sun/moon button at the bottom of the
sidebar (this sets an explicit choice; pick System in Settings to follow the OS again).

## Colour tokens

| Token | Light | Dark | Use |
|---|---|---|---|
| `canvas` | `#fbfaf7` | `#17161b` | Main background |
| `panel` | `#f3f1ec` | `#1e1d23` | Sidebar, cards |
| `sunken` | `#ece9e2` | `#26252c` | Hover, selected, meter track |
| `ink` | `#1d1c21` | `#eeebe6` | Primary text |
| `ink-2` | `#5d5a63` | `#aeaab4` | Secondary text |
| `ink-3` | `#6b6771` | `#8e8a96` | Meta text, placeholders, icons |
| `line` | `#dfdad1` | `#2e2d35` | Borders, dividers |
| `accent` | `#8f4f0a` | `#e8a24a` | Favourites, focus ring, attention badges |
| `rec` | `#b52a2a` | `#f0605f` | Recording state text/dots only |
| `rec-solid` | `#b52a2a` | `#d23c3c` | Background of record/stop buttons (white text) |
| `ok` | `#23703f` | `#57b986` | Level meter, privacy indicator |

## Accessibility (WCAG 2.2 AA)

Every text token is ≥ 4.5:1 against `canvas`, `panel` and `sunken`, and badge
text is ≥ 4.5:1 on its own 10 % tint (`bg-rec/10 text-rec`). White on
`rec-solid` is ≥ 4.5:1 in both themes. Re-measure when changing a token.

Other rules: visible focus ring (`accent`) on every control; icon-only buttons
carry `aria-label`; the recording bar is `role="status"`; the level meter is a
`role="meter"`; the recording dot's pulse stops under `prefers-reduced-motion`.

## Type and spacing

System UI font (Inter if installed), with Noto fallbacks for Tamil and
Devanagari. Base 14 px; page titles 24–26 px semibold; meta text 12–13 px.
Radius 8 px for controls, 12–16 px for cards. Content column max 672–768 px.
