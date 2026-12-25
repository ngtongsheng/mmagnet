// Writes pictures of the app: `screenshots.mjs <folder> [name ...]` of the screens in screens.json, and
// `screenshots.mjs <folder> --gallery [Part ...]` of the gallery. Owned by project-template: change it there.
// Vite serves the pages and a headless browser draws them; both are stopped at the end. What a page promises is in the
// section "Gallery and pictures" of docs/app-standard.md.

import { realpathSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { connect, loggedError, startBrowser } from "./browser.mjs";

const USAGE = "usage: screenshots <folder> [name ...] | screenshots <folder> --gallery [Part ...]";
const APP = fileURLToPath(new URL("..", import.meta.url));
/** How long one page may take to complete and stand still. */
const PAGE_MS = 30_000;
const COMPLETE = 'document.documentElement.dataset.boardComplete === "true" && document.fonts.status === "loaded"';
const PARTS = '[...document.querySelectorAll("[data-section]")].map((element) => element.dataset.section)';
const HEIGHT = "document.documentElement.scrollHeight";
/**
 * The page's width, and whether it can be scrolled sideways or something reaches past its right edge. What a box inside
 * the window cuts off, such as a row of tags, does not count.
 */
const WIDTH = `(() => {
  const cut = (element) => {
    for (let box = element.parentElement; box && box !== document.body; box = box.parentElement) {
      if (getComputedStyle(box).overflowX !== "visible" && box.getBoundingClientRect().right <= innerWidth) return true;
    }
    return false;
  };
  const reach = [...document.querySelectorAll("body *")]
    .filter((element) => !cut(element))
    .reduce((right, element) => Math.max(right, element.getBoundingClientRect().right), 0);
  return Math.ceil(Math.max(reach, document.documentElement.scrollWidth));
})()`;

/** A name becomes a file name. */
const NAME = /^[A-Za-z0-9][\w.-]*$/;

function object(value, where, keys) {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error(`screens.json: ${where} must be an object`);
  }
  const unknown = Object.keys(value).find((key) => keys && !keys.includes(key));
  if (unknown !== undefined) throw new Error(`screens.json: ${where} has an unknown key "${unknown}"`);
  return value;
}

function positive(value, where, whole) {
  if (typeof value === "number" && value > 0 && (!whole || Number.isInteger(value))) return value;
  throw new Error(`screens.json: ${where} must be a ${whole ? "whole " : ""}number above 0`);
}

function size(given, fallback, where) {
  return {
    width: positive(given.width ?? fallback.width, `${where}.width`, true),
    height: positive(given.height ?? fallback.height, `${where}.height`, true),
    scale: positive(given.scale ?? fallback.scale, `${where}.scale`, false),
  };
}

/** The window and screens of the text of screens.json, each with its full size. */
export function readScreens(text) {
  const file = object(JSON.parse(text), "the file", ["window", "screens"]);
  const window = size(object(file.window, "window", ["width", "height", "scale"]), { scale: 1 }, "window");
  const screens = new Map();
  for (const [name, given] of Object.entries(object(file.screens, "screens"))) {
    if (!NAME.test(name)) throw new Error(`screens.json: "${name}" cannot be a file name`);
    const screen = object(given, `screens.${name}`, ["width", "height", "scale", "scrolls"]);
    const { scrolls = false } = screen;
    if (typeof scrolls !== "boolean") throw new Error(`screens.json: screens.${name}.scrolls must be true or false`);
    screens.set(name, { ...size(screen, window, `screens.${name}`), scrolls });
  }
  return { window, screens };
}

export function readArguments(args) {
  const gallery = args.includes("--gallery");
  const [folder, ...names] = args.filter((arg) => arg !== "--gallery");
  if (folder === undefined || [folder, ...names].some((arg) => arg.startsWith("-"))) throw new Error(USAGE);
  const wrong = names.find((name) => !NAME.test(name));
  if (wrong !== undefined) throw new Error(`"${wrong}" is not a name of a screen or part\n${USAGE}`);
  return { folder, gallery, names };
}

/** Opens a page, waits until it says it is drawn, and fails for what it logs as an error from then on. */
async function openPage(devTools, url, label, { width, height, scale }) {
  const { targetId } = await devTools.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await devTools.send("Target.attachToTarget", { targetId, flatten: true });
  const send = (method, params) => devTools.send(method, params, sessionId);
  const errors = [];
  const unlisten = devTools.listen((event) => {
    const error = event.sessionId === sessionId && loggedError(event.method, event.params);
    if (error) errors.push(error);
  });
  const deadline = Date.now() + PAGE_MS;
  const page = {
    send,
    async evaluate(expression) {
      const { result } = await send("Runtime.evaluate", { expression, returnByValue: true });
      return result.value;
    },
    resize: (high) =>
      send("Emulation.setDeviceMetricsOverride", { width, height: high, deviceScaleFactor: scale, mobile: false }),
    /** Waits a moment between two looks at the page; `problem` says what is still wrong when the time is up. */
    async wait(problem) {
      if (errors.length === 0 && Date.now() < deadline) await sleep(200);
      page.check();
      if (Date.now() >= deadline) throw new Error(`${label} ${problem}`);
    },
    check() {
      if (errors.length > 0) throw new Error(`${label} logged an error: ${errors.join("; ")}`);
    },
    async close() {
      unlisten();
      await devTools.send("Target.closeTarget", { targetId });
    },
  };
  await Promise.all([send("Page.enable"), send("Runtime.enable"), send("Log.enable")]);
  await page.resize(height);
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await send("Page.navigate", { url });
  page.check();
  while (!(await page.evaluate(COMPLETE))) await page.wait("never completed");
  page.check();
  return page;
}

/**
 * The page's picture as PNG, taken when two in a row are the same. `whole` makes the window as high as the page first;
 * without it and without `scrolls`, a page higher than its window fails.
 */
async function picture(devTools, url, label, { width, height, scale, scrolls, whole }) {
  const page = await openPage(devTools, url, label, { width, height, scale });
  let high = height;
  let previous;
  for (;;) {
    const needed = await page.evaluate(HEIGHT);
    if (whole && needed > high) {
      high = needed;
      previous = undefined;
      await page.resize(high);
    } else {
      const { data } = await page.send("Page.captureScreenshot", { format: "png" });
      page.check();
      if (data === previous) break;
      previous = data;
    }
    await page.wait("did not stand still");
  }
  const reach = await page.evaluate(WIDTH);
  if (reach > width) throw new Error(`${label} is too wide: ${reach} px in a window of ${width} px`);
  const needed = await page.evaluate(HEIGHT);
  if (!scrolls && !whole && needed > height) {
    throw new Error(`${label} is too high: ${needed} px in a window of ${height} px; "scrolls": true allows it`);
  }
  await page.close();
  return Buffer.from(previous, "base64");
}

/** The parts that gallery.html lists, or those of them that are asked for. */
async function galleryParts(devTools, url, window, asked) {
  const page = await openPage(devTools, url, "gallery.html", window);
  const listed = await page.evaluate(PARTS);
  await page.close();
  if (listed.length === 0) throw new Error("gallery.html lists no part: add one in src/gallery/parts.ts");
  const unknown = asked.find((name) => !listed.includes(name));
  if (unknown !== undefined) throw new Error(`gallery.html lists no part "${unknown}": it has ${listed.join(", ")}`);
  return asked.length > 0 ? asked : listed;
}

/** What to take a picture of: name, address below the server, and size. */
async function shots(devTools, origin, { window, screens }, { gallery, names }) {
  if (gallery) {
    const parts = await galleryParts(devTools, `${origin}/gallery.html`, window, names);
    return parts.map((name) => ({
      name,
      label: `part ${name}`,
      url: `${origin}/gallery.html?section=${encodeURIComponent(name)}`,
      size: { ...window, whole: true },
    }));
  }
  const listed = names.length > 0 ? names : [...screens.keys()];
  if (listed.length === 0) throw new Error('screens.json lists no screen: add one under "screens"');
  return listed.map((name) => ({
    name,
    label: `screen ${name}`,
    url: `${origin}/preview.html?board=${encodeURIComponent(name)}`,
    size: screens.get(name) ?? window,
  }));
}

async function main(args) {
  const asked = readArguments(args);
  const screens = readScreens(await readFile(join(APP, "screens.json"), "utf8"));
  // pnpm runs a script in the folder of package.json; a folder is meant from where the command was typed.
  const out = resolve(process.env.INIT_CWD ?? process.cwd(), asked.folder);
  // The app's own Vite; loaded here, so that the readers above work without it.
  const { createServer } = await import("vite");

  let server;
  let browser;
  let devTools;
  try {
    server = await createServer({
      root: APP,
      // Its own, so that a running dev server keeps its cache.
      cacheDir: join(APP, "node_modules/.vite-screenshots"),
      logLevel: "warn",
      // Nothing is watched: a watcher walks a Rust build folder and holds up every answer for seconds.
      server: { host: "127.0.0.1", port: 0, strictPort: false, open: false, hmr: false, watch: { ignored: ["**"] } },
    });
    await server.listen();
    const origin = `http://127.0.0.1:${server.httpServer.address().port}`;

    browser = await startBrowser();
    devTools = await connect(browser.address);
    await mkdir(out, { recursive: true });
    for (const { name, label, url, size } of await shots(devTools, origin, screens, asked)) {
      const file = join(out, `${name}.png`);
      await writeFile(file, await picture(devTools, url, label, size));
      console.log(file);
    }
  } finally {
    await browser?.stop(devTools);
    await server?.close();
  }
}

// realpath: through a linked folder the two paths differ, and nothing would run.
if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main(process.argv.slice(2));
}
