// Opens the built app once and reads its window: `smoke-window.mjs <program> <text>`. Owned by project-template:
// change it there. The web view of Windows is read over the DevTools protocol; the ones of macOS and Linux have no such
// port, so there the program only has to keep running.

import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { connect, loggedError } from "./browser.mjs";

/** How long the text may take to show, and how long errors are still heard after it did. */
const TEXT_MS = 30_000;
const SETTLE_MS = 1_000;
/** How long the program must keep running where its page cannot be read. */
const ALIVE_MS = 10_000;

async function freePort() {
  const server = createServer().listen(0, "127.0.0.1");
  await once(server, "listening");
  const { port } = server.address();
  server.close();
  return port;
}

function start(program, env) {
  // A group of its own outside Windows, so that its children can be ended with it.
  const child = spawn(program, [], { env, stdio: "inherit", detached: process.platform !== "win32" });
  const app = { child, over: undefined };
  child.once("error", (error) => {
    app.over = `did not start: ${error.message}`;
  });
  child.once("exit", (code, signal) => {
    app.over = `ended with ${signal ?? `exit code ${code}`}`;
  });
  return app;
}

/** Ends the program this script started, with its children, and nothing else. */
async function end(app) {
  if (app.over) return;
  const gone = once(app.child, "exit");
  if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(app.child.pid), "/t", "/f"]);
  else process.kill(-app.child.pid, "SIGKILL");
  await gone;
}

/** The windows of the web view; none while it does not listen yet. */
async function pages(port) {
  const answer = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(2_000) }).catch(
    () => undefined,
  );
  return answer ? (await answer.json()).filter((target) => target.type === "page") : [];
}

/** Passes once a window shows the text; fails for an error that any window logs. */
async function readPage(app, port, text) {
  const windows = new Map();
  const errors = [];
  const shows = `Boolean(document.body?.innerText.includes(${JSON.stringify(text)}))`;
  const deadline = Date.now() + TEXT_MS;
  let found;
  try {
    while (!found || Date.now() < found + SETTLE_MS) {
      const listed = await pages(port);
      // A window that closed, such as a splash screen, answers nothing any more.
      for (const [id, devTools] of windows) {
        if (listed.some((target) => target.id === id)) continue;
        devTools.close();
        windows.delete(id);
      }
      for (const { id, webSocketDebuggerUrl } of listed) {
        if (windows.has(id)) continue;
        const devTools = await connect(webSocketDebuggerUrl);
        windows.set(id, devTools);
        devTools.listen(({ method, params }) => {
          const error = loggedError(method, params);
          if (error) errors.push(error);
        });
        // Both also report what was logged before this connection.
        await Promise.all([devTools.send("Runtime.enable"), devTools.send("Log.enable")]);
      }
      for (const devTools of windows.values()) {
        if (found) break;
        const { result } = await devTools.send("Runtime.evaluate", { expression: shows, returnByValue: true });
        if (result.value) found = Date.now();
      }
      if (errors.length > 0) throw new Error(`the app logged an error: ${errors.join("; ")}`);
      if (app.over) throw new Error(`the app ${app.over}`);
      if (!found && Date.now() >= deadline) {
        const why = windows.size > 0 ? "" : ": no window could be read";
        throw new Error(`"${text}" is not on the page after ${TEXT_MS / 1000} seconds${why}`);
      }
      await sleep(200);
    }
  } finally {
    for (const devTools of windows.values()) devTools.close();
  }
}

async function main([program, text]) {
  if (!program || !text) throw new Error("usage: smoke-window <program> <text>");
  // Its own web view folder, so that an app that already runs is not touched.
  const folder = await mkdtemp(join(tmpdir(), "smoke-window-"));
  const port = await freePort();
  const app = start(program, {
    ...process.env,
    WEBVIEW2_USER_DATA_FOLDER: folder,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
  });
  try {
    if (process.platform === "win32") {
      await readPage(app, port, text);
      console.log(`pass  "${text}" is on the page, and no error was logged`);
    } else {
      await sleep(ALIVE_MS);
      if (app.over) throw new Error(`the app ${app.over}`);
      console.log(`pass  the app still runs after ${ALIVE_MS / 1000} seconds. The page was not read.`);
    }
  } finally {
    await end(app);
    await rm(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }
}

await main(process.argv.slice(2));
