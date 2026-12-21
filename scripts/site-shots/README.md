# Website screenshots

Screenshots of the real Wisp UI (`src/`) with made-up sample data, for the
website, which lives on its own `website` branch. Nothing here ships in the
app: `mock.ts` stands in for the Tauri backend in a browser, so no real
meetings are ever shown.

```bash
git worktree add .site website          # once: the site's branch, checked out in .site/ (git-ignored)
pnpm dev                                # the UI on http://localhost:1420
scripts/site-shots/shoot.sh             # every shot → .site/assets/shots/
scripts/site-shots/shoot.sh ask memory  # only these
```

- `index.html` loads `mock.ts` (sample data, and `?shot=<name>` picks the screen) before the app.
- `shoot.mjs` drives headless Google Chrome with a throwaway profile and saves one PNG per shot
  (1120×740 at 2×; the widget and the "Record it?" prompt at their own sizes). No packages needed.
- Change the sample data or add a shot in `mock.ts` (`drive()`), then list it in `shoot.mjs`.
- `SIZE=1040,700 OUT=/some/dir scripts/site-shots/shoot.sh` overrides the window size and the folder.
- Open `http://localhost:1420/scripts/site-shots/index.html?shot=summary` to see a shot in a browser.
- Commit the new shots in `.site/` (that is the `website` branch). The README pictures use their own
  copies in `.github/assets/shots/`; copy any you change there and run `scripts/readme-art/render.sh`.
