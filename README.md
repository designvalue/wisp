# Wisp website

The one-page marketing site for Wisp. Plain HTML, CSS and a small script:
no build step, no web fonts, no cookies, no trackers, no third-party requests.

This `website` branch holds only the site. The app lives on
[`main`](https://github.com/designvalue/wisp/tree/main), and the two never mix:
pushes here don't build or release the app.

```
index.html   the page
styles.css   styles (system fonts; paper, ink, one warm accent)
main.js      scroll effects and the "Download for <your computer>" label
assets/      icon, favicon and shots/ (screens of the app)
vercel.json  clean URLs, a strict Content-Security-Policy, caching
```

## Preview

```bash
python3 -m http.server 4173
```

Then open http://localhost:4173.

## Publish on Vercel

1. Import the `designvalue/wisp` repository in Vercel.
2. In **Settings → Git**, set the **Production Branch** to `website`.
3. Leave **Root Directory** empty, framework preset **Other**, and the build
   command and output directory empty.

Every push to `website` then publishes the site. The download buttons link to the
latest GitHub release, so they need no changes when a new version ships.

## Screens of the app

The window at the top of the page is a small demo: `main.js` lays clear buttons
over the real screen's own controls and swaps in the screen each one opens. If
the app's layout changes, retake the shots and re-measure those boxes.

The images in `assets/shots/` are the real Wisp interface showing a made-up
sample meeting (never anyone's real meetings). To take them again after the
app's look changes, use [scripts/site-shots](https://github.com/designvalue/wisp/tree/main/scripts/site-shots)
on `main` and copy the new images into `assets/shots/` here.

## Rules for this page

- Say only what the app does today; check claims against
  [CHANGELOG.md](https://github.com/designvalue/wisp/blob/main/CHANGELOG.md).
- "Wisp Speech", "Wisp AI" and "Wisp Search", as in the app.
- The Content-Security-Policy allows only this site's own files: no inline
  scripts or `style=""` attributes, no external images or fonts.
- Keep the "An open-source initiative by Design Value and srini.design" credit in the footer.

The call-app logos in "Works with every call" (Zoom, Google Meet, Webex,
Discord) are inline SVG paths from Simple Icons (CC0), used only to name the
apps Wisp works with; the marks belong to their owners. Microsoft Teams, Slack
and FaceTime aren't in Simple Icons, so they show plain drawings instead.
