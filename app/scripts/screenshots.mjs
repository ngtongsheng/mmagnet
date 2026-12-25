// Writes pictures of the app from the preview boards: `screenshots.mjs <folder> [board ...]`. Vite serves the boards
// and headless Edge draws them, driven over the DevTools protocol; both are stopped at the end.

import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const BOARDS = [
  "Main",
  "MainDark",
  "Checking",
  "Held",
  "HeldDark",
  "Done",
  "Paused",
  "Stalled",
  "Empty",
  "Drop",
  "Worker",
  "Add",
  "Loading",
  "Files",
  "Delete",
  "Release",
  "Vpn",
  "VpnDark",
  "VpnDown",
  "Settings",
  "SettingsDark",
  "Tray",
];
const APP = fileURLToPath(new URL("..", import.meta.url));
const WINDOW = { width: 1200, height: 800, deviceScaleFactor: 1, mobile: false };
const COMPLETE = 'document.documentElement.dataset.boardComplete === "true" && document.fonts.status === "loaded"';
/** The window does not scroll, and nothing reaches past its right edge. */
const FITS = `document.documentElement.scrollWidth <= innerWidth && document.documentElement.scrollHeight <= innerHeight
  && [...document.querySelectorAll("body *")].every((element) => element.getBoundingClientRect().right <= innerWidth)`;
/** How long a board, one call to Edge, and Edge's start and end may take. */
const BOARD_MS = 30_000;
const CALL_MS = 30_000;
const BROWSER_MS = 10_000;

function edgePath() {
  const found = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles]
    .filter(Boolean)
    .map((root) => join(root, "Microsoft/Edge/Application/msedge.exe"))
    .find(existsSync);
  if (!found) throw new Error("Microsoft Edge is not installed");
  return found;
}

/** Starts a headless Edge on its own profile. It picks its DevTools port and writes it into the profile. */
function startEdge(profile) {
  const child = spawn(
    edgePath(),
    [
      "--headless=new",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--disable-extensions",
      // Drawn in software, so two runs give the same pixels and the graphics card is left alone.
      "--disable-gpu",
      "--force-color-profile=srgb",
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  const ended = new Promise((end) => {
    child.once("exit", end);
    child.once("error", end);
  });
  return { child, ended, profile };
}

async function devToolsAddress({ child, profile }) {
  const deadline = Date.now() + BROWSER_MS;
  while (Date.now() < deadline && child.exitCode === null) {
    // Not there until Edge listens.
    const written = await readFile(join(profile, "DevToolsActivePort"), "utf8").catch(() => "");
    const [port, path] = written.split("\n");
    if (path) return `ws://127.0.0.1:${port}${path}`;
    await sleep(50);
  }
  throw new Error("Edge did not open a DevTools port");
}

/** A DevTools connection: `send` calls a method, `listen` hears the events until the returned function is called. */
async function connect(address) {
  const socket = new WebSocket(address);
  await new Promise((open, fail) => {
    socket.onopen = open;
    socket.onerror = () => fail(new Error("cannot connect to Edge"));
  });
  const calls = new Map();
  const listeners = new Set();
  let last = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    const call = calls.get(message.id);
    if (!call) {
      for (const listener of listeners) listener(message);
      return;
    }
    calls.delete(message.id);
    clearTimeout(call.timer);
    if (message.error) call.fail(new Error(`${call.method}: ${message.error.message}`));
    else call.answer(message.result);
  };
  return {
    send: (method, params, sessionId) =>
      new Promise((answer, fail) => {
        const id = ++last;
        const timer = setTimeout(() => fail(new Error(`${method}: no answer from Edge`)), CALL_MS);
        calls.set(id, { method, answer, fail, timer });
        socket.send(JSON.stringify({ id, method, params, sessionId }));
      }),
    listen(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    close() {
      for (const { timer } of calls.values()) clearTimeout(timer);
      socket.close();
    },
  };
}

/** Asks Edge to close, so that it ends its own processes; kills them by its process id when it does not. */
async function stopEdge({ child, ended }, devTools) {
  // Edge may drop the connection before it answers; whether it ended is checked next.
  devTools?.send("Browser.close").catch(() => {});
  const late = new AbortController();
  await Promise.race([ended, sleep(BROWSER_MS, undefined, { signal: late.signal })]);
  late.abort();
  if (child.pid && child.exitCode === null) spawnSync("taskkill", ["/pid", String(child.pid), "/t", "/f"]);
  devTools?.close();
}

/** What an event of the page reports as an error, if it is one. */
function loggedError(method, params) {
  if (method === "Runtime.exceptionThrown") {
    return params.exceptionDetails.exception?.description ?? params.exceptionDetails.text;
  }
  if (method === "Runtime.consoleAPICalled" && ["error", "assert"].includes(params.type)) {
    return params.args.map((arg) => arg.value ?? arg.description).join(" ");
  }
  // Edge asks for an icon by itself, and the preview page has none.
  if (method === "Log.entryAdded" && params.entry.level === "error" && !params.entry.url?.endsWith("/favicon.ico")) {
    return `${params.entry.text} ${params.entry.url ?? ""}`;
  }
}

/** The board's picture as base64 PNG, taken when it is complete and two pictures in a row are the same. */
async function picture(devTools, url, board) {
  const { targetId } = await devTools.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await devTools.send("Target.attachToTarget", { targetId, flatten: true });
  const page = (method, params) => devTools.send(method, params, sessionId);
  const errors = [];
  const unlisten = devTools.listen((event) => {
    const error = event.sessionId === sessionId && loggedError(event.method, event.params);
    if (error) errors.push(error);
  });
  await Promise.all([page("Page.enable"), page("Runtime.enable"), page("Log.enable")]);
  await page("Emulation.setDeviceMetricsOverride", WINDOW);
  await page("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await page("Page.navigate", { url });
  const deadline = Date.now() + BOARD_MS;
  let previous;
  while (Date.now() < deadline) {
    if (errors.length > 0) throw new Error(`board ${board} logged an error: ${errors.join("; ")}`);
    const { result } = await page("Runtime.evaluate", { expression: COMPLETE, returnByValue: true });
    if (result.value) {
      const { data } = await page("Page.captureScreenshot", { format: "png" });
      if (data === previous && errors.length === 0) {
        const fits = await page("Runtime.evaluate", { expression: FITS, returnByValue: true });
        if (!fits.result.value) throw new Error(`board ${board} does not fit the window`);
        unlisten();
        await devTools.send("Target.closeTarget", { targetId });
        return data;
      }
      previous = data;
    }
    await sleep(200);
  }
  throw new Error(`board ${board} ${previous ? "did not stand still" : "never completed"}`);
}

const [folder, ...named] = process.argv.slice(2);
if (!folder) throw new Error("usage: screenshots <folder> [board ...]");
// pnpm runs a script in app/; a folder is meant from where the command was typed.
const out = resolve(process.env.INIT_CWD ?? process.cwd(), folder);
const boards = named.length > 0 ? named : BOARDS;

// The browser's own profile, so that no other Edge is touched.
const profile = await mkdtemp(join(tmpdir(), "magnet-screenshots-"));
let server;
let edge;
let devTools;
try {
  server = await createServer({
    root: APP,
    // Its own, so that a running dev server keeps its cache.
    cacheDir: join(APP, "node_modules/.vite-screenshots"),
    logLevel: "warn",
    // Nothing is watched: a watcher walks the Rust build folder and holds up every answer for seconds.
    server: { host: "127.0.0.1", port: 0, strictPort: false, hmr: false, watch: { ignored: ["**"] } },
  });
  await server.listen();
  const { port } = server.httpServer.address();

  edge = startEdge(profile);
  devTools = await connect(await devToolsAddress(edge));
  await mkdir(out, { recursive: true });
  for (const board of boards) {
    const url = `http://127.0.0.1:${port}/preview.html?board=${encodeURIComponent(board)}`;
    const file = join(out, `${board}.png`);
    await writeFile(file, Buffer.from(await picture(devTools, url, board), "base64"));
    console.log(file);
  }
} finally {
  if (edge) await stopEdge(edge, devTools);
  await server?.close();
  await rm(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
}
