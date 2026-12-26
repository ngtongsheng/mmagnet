// A headless browser over the DevTools protocol, with Node's own WebSocket. Owned by project-template: change it there.
// Finding, starting and stopping a browser is separate from connecting to one, so a script can also connect to a web
// view that another program opened.

import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

/** How long one call to the browser, and its start and end, may take. */
const CALL_MS = 30_000;
const BROWSER_MS = 10_000;

function candidates(env, platform) {
  if (platform === "win32") {
    const under = (roots, path) => roots.filter(Boolean).map((root) => join(root, path));
    return [
      ...under([env["ProgramFiles(x86)"], env.ProgramFiles], "Microsoft/Edge/Application/msedge.exe"),
      ...under([env.ProgramFiles, env["ProgramFiles(x86)"], env.LOCALAPPDATA], "Google/Chrome/Application/chrome.exe"),
    ];
  }
  if (platform === "darwin") return ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"];
  const folders = (env.PATH ?? "").split(delimiter).filter(Boolean);
  return ["google-chrome", "chromium"].flatMap((name) => folders.map((folder) => join(folder, name)));
}

/** The browser to start: `CHROME` when it is set, otherwise the first one that is installed. */
export function findBrowser(env = process.env, platform = process.platform, exists = existsSync) {
  if (env.CHROME) return env.CHROME;
  const found = candidates(env, platform).find((path) => exists(path));
  if (!found) throw new Error("no Edge or Chrome found: set CHROME to the path of one");
  return found;
}

async function devToolsAddress(browser, profile) {
  const deadline = Date.now() + BROWSER_MS;
  while (Date.now() < deadline && !browser.over) {
    // The file is not there until the browser listens on the port it picked.
    const written = await readFile(join(profile, "DevToolsActivePort"), "utf8").catch(() => "");
    const [port, path] = written.split("\n");
    if (path) return `ws://127.0.0.1:${port}${path}`;
    await sleep(50);
  }
  throw new Error(
    `${browser.path} did not open a DevTools port${browser.failure ? `: ${browser.failure.message}` : ""}`,
  );
}

async function endsWithin(browser, ms) {
  const late = new AbortController();
  await Promise.race([browser.ended, sleep(ms, undefined, { signal: late.signal })]);
  late.abort();
  return browser.over;
}

/** Ends the process this script started, and no other: by its process id on Windows, by signals elsewhere. */
async function kill(browser) {
  const { child } = browser;
  if (browser.over || !child.pid) return;
  if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(child.pid), "/t", "/f"]);
  else child.kill("SIGTERM");
  if (await endsWithin(browser, BROWSER_MS)) return;
  child.kill("SIGKILL");
  await browser.ended;
}

/**
 * Starts a headless browser on its own profile in the temporary folder, so that no other window is touched.
 * `address` is what `connect` takes. `stop` ends the browser and removes the profile; given the connection, it first
 * asks the browser to close, so that it ends its own processes.
 */
export async function startBrowser() {
  const path = findBrowser();
  const profile = await mkdtemp(join(tmpdir(), "screenshots-"));
  const child = spawn(
    path,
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
      "--hide-scrollbars",
      "--mute-audio",
      // Edge lists its tabs in Task View, headless ones too, and Explorer keeps an entry when the browser ends before
      // the entry is removed. Other browsers ignore the name.
      "--disable-features=msWindowTabManagerPublic",
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  const browser = { child, path, over: false, failure: undefined };
  browser.ended = new Promise((end) => {
    const over = (failure) => {
      browser.over = true;
      browser.failure = failure instanceof Error ? failure : undefined;
      end();
    };
    child.once("exit", over);
    child.once("error", over);
  });

  async function stop(devTools) {
    if (devTools) {
      // The browser may drop the connection before it answers; whether it ended is checked next.
      devTools.send("Browser.close").catch(() => {});
      await endsWithin(browser, BROWSER_MS);
    }
    await kill(browser);
    devTools?.close();
    await rm(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  }

  try {
    return { address: await devToolsAddress(browser, profile), stop };
  } catch (error) {
    await stop();
    throw error;
  }
}

/** A DevTools connection: `send` calls a method, `listen` hears the events until the returned function is called. */
export async function connect(address) {
  const socket = new WebSocket(address);
  await new Promise((open, fail) => {
    socket.onopen = open;
    socket.onerror = () => fail(new Error(`cannot connect to ${address}`));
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
        const timer = setTimeout(() => fail(new Error(`${method}: no answer from the browser`)), CALL_MS);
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

/** What a DevTools event reports as an error of the page, if it is one. Needs the `Runtime` and `Log` domains. */
export function loggedError(method, params) {
  if (method === "Runtime.exceptionThrown") {
    return params.exceptionDetails.exception?.description ?? params.exceptionDetails.text;
  }
  if (method === "Runtime.consoleAPICalled" && ["error", "assert"].includes(params.type)) {
    return params.args.map((arg) => arg.value ?? arg.description).join(" ");
  }
  // The browser asks for an icon by itself, and a preview page has none.
  if (method === "Log.entryAdded" && params.entry.level === "error" && !params.entry.url?.endsWith("/favicon.ico")) {
    return `${params.entry.text} ${params.entry.url ?? ""}`;
  }
}
