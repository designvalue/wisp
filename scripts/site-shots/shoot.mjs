// Drives headless Google Chrome over its DevTools pipe (no network port, no
// extra packages) and saves one PNG per shot. Run it through shoot.sh.
import { spawn } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";

const { OUT, URL: BASE, CHROME, TMP, SIZE } = process.env;
const SCALE = 2;
const [WIDTH, HEIGHT] = SIZE.split(",").map(Number);

/** The main window's screens, then the two small windows at their own sizes
 * (src-tauri/src/widget.rs and detection/mod.rs). */
const MAIN = ["home", "summary", "summary-sources", "transcript", "meeting-actions", "actions", "ask", "prepare", "memory", "meetings", "storage"];
const SMALL = {
  // The widget has no background of its own, so its PNG is transparent.
  widget: { width: 64, height: 120, transparent: true },
  detect: { width: 392, height: 92 },
};

/** More of the app, for a feature tour. */
const EXTRA = ["export", "import", "search", "calendars", "privacy", "models"];

const wanted = process.argv.slice(2).length ? process.argv.slice(2) : [...MAIN, ...EXTRA, ...Object.keys(SMALL)];

// A throwaway profile: the user's own Chrome profile is never touched.
const profile = path.join(TMP, "chrome-profile");
rmSync(profile, { recursive: true, force: true });
mkdirSync(profile, { recursive: true });
mkdirSync(OUT, { recursive: true });

const chrome = spawn(
  CHROME,
  [
    "--headless=new",
    "--remote-debugging-pipe",
    `--user-data-dir=${profile}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-component-update",
    "--hide-scrollbars",
    `--window-size=${WIDTH},${HEIGHT}`,
    "about:blank",
  ],
  { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
);
const toChrome = chrome.stdio[3];
const fromChrome = chrome.stdio[4];

// DevTools messages are JSON separated by a zero byte.
let seq = 0;
const waiting = new Map();
const listeners = new Set();
let buffered = Buffer.alloc(0);
fromChrome.on("data", (chunk) => {
  buffered = Buffer.concat([buffered, chunk]);
  for (let end = buffered.indexOf(0); end !== -1; end = buffered.indexOf(0)) {
    const message = JSON.parse(buffered.subarray(0, end).toString("utf8"));
    buffered = buffered.subarray(end + 1);
    if (message.id && waiting.has(message.id)) {
      const { resolve, reject } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.error) reject(new Error(message.error.message));
      else resolve(message.result);
    } else listeners.forEach((l) => l(message));
  }
});
function send(method, params = {}, sessionId) {
  const id = ++seq;
  toChrome.write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
  return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function shoot(name) {
  const small = SMALL[name];
  const width = small?.width ?? WIDTH;
  const height = small?.height ?? HEIGHT;
  const file = path.join(OUT, `${name}.png`);
  rmSync(file, { force: true });

  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => send(method, params, sessionId);

  // What the page logs: its own errors, and commands the mock has no sample answer for.
  const problems = [];
  const listen = (m) => {
    if (m.sessionId !== sessionId) return;
    if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    if (m.method === "Runtime.consoleAPICalled" && (m.params.type === "error" || m.params.type === "warning")) {
      problems.push(m.params.args.map((a) => a.value ?? a.description ?? "").join(" "));
    }
  };
  listeners.add(listen);
  try {
    await call("Page.enable");
    await call("Runtime.enable");
    await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: SCALE, mobile: false });
    await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
    if (small?.transparent) await call("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    await call("Page.navigate", { url: `${BASE}?shot=${name}` });

    // The page sets data-shot on <html> when it has reached the wanted screen.
    let state = "";
    for (let i = 0; i < 200 && !state; i++) {
      await sleep(100);
      const { result } = await call("Runtime.evaluate", { expression: "document.documentElement.dataset.shot || ''" }).catch(() => ({ result: { value: "" } }));
      state = result.value;
    }
    // Let fonts, scrolling and transitions finish.
    await call("Runtime.evaluate", { expression: "document.fonts.ready.then(() => true)", awaitPromise: true });
    await sleep(700);

    const { data } = await call("Page.captureScreenshot", { format: "png" });
    writeFileSync(file, Buffer.from(data, "base64"));

    const notes = [state === "ready" ? "" : state || "the page never said it was ready", ...problems].filter(Boolean);
    console.log(`${notes.length ? "!" : "✓"} ${name}.png  ${width * SCALE}×${height * SCALE}${notes.map((n) => `\n    ${n}`).join("")}`);
    return notes.length === 0;
  } finally {
    listeners.delete(listen);
    await send("Target.closeTarget", { targetId }).catch(() => {});
  }
}

let clean = true;
try {
  for (const name of wanted) clean = (await shoot(name)) && clean;
} finally {
  await send("Browser.close").catch(() => {});
  chrome.kill();
  await new Promise((done) => (chrome.exitCode === null ? chrome.once("exit", done) : done()));
  rmSync(profile, { recursive: true, force: true });
}
process.exit(clean ? 0 : 1);
