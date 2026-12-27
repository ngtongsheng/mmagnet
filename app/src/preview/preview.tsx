// The window with a mocked backend, showing one board: `preview.html?board=Main`. For screenshots only; it is not part
// of the build and reaches no backend. `data-board-complete` on the page says that the board stands.
// With `&live` the queue keeps answering with changing speeds, to watch the chart move.

import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "../App.tsx";
import type { Queue } from "../api.ts";
import { TrayPanel } from "../tray/tray-panel.tsx";
import { BOARDS, PREVIEW, REPEAT_PREVIEW, REVIEW, SETTINGS, SUGGESTIONS, VPN_CHOICES, WEB_PREVIEW } from "./boards.ts";
import "./preview.css";

const query = new URLSearchParams(window.location.search);
const name = query.get("board") ?? "Main";
const board = BOARDS[name];
if (!board) throw new Error(`no board ${name}; try one of ${Object.keys(BOARDS).join(", ")}`);
const root = document.getElementById("root");
if (!root) throw new Error("preview.html has no #root element");

// The app follows Windows; a board fixes its theme.
document.documentElement.style.colorScheme = board.dark ? "dark" : "light";
mockWindows("main");
// Answers once for each mount (the strict mode mounts twice in development only), then fails once if the board's worker
// stops, and then no more: a board stands still.
let answers = import.meta.env.DEV ? 2 : 1;
let failures = board.stopped ? 1 : 0;
const review = board.review ?? REVIEW;
mockIPC(
  (command, args) => {
    if (command === "plugin:window|is_visible") return true;
    if (command === "plugin:window|is_minimized") return false;
    if (command === "list_suggestions") return SUGGESTIONS;
    if (command === "vpn_choices") return board.vpn ?? VPN_CHOICES;
    if (command === "read_settings") return SETTINGS;
    // The list of a magnet link never arrives: that board shows the wait.
    if (command === "open_preview") {
      if (board.add === "loading") return new Promise(() => {});
      if (board.add === "repeat") return REPEAT_PREVIEW;
      if (board.add === "review") return review.preview;
      return board.add === "web" ? WEB_PREVIEW : PREVIEW;
    }
    if (command === "list_entry") {
      const list = review.lists[(args as { entry: number }).entry];
      if (typeof list === "string") return Promise.reject(list);
      return list ?? new Promise(() => {});
    }
    if (command !== "read_queue") return null;
    if (query.has("live")) return moved(board.queue);
    if (answers-- > 0) return board.queue;
    if (failures-- > 0) return Promise.reject({ kind: "worker", message: "Cannot read the queue: it stopped" });
    return new Promise(() => {});
  },
  { shouldMockEvents: true },
);

/** The queue with another speed for each job that has one. */
function moved(queue: Queue): Queue {
  const jobs = queue.jobs.map((job) =>
    job.progress?.bytesPerSecond
      ? { ...job, progress: { ...job.progress, bytesPerSecond: (6 + Math.random() * 8) * 1e6 } }
      : job,
  );
  return { ...queue, jobs };
}

const speeds = board.speeds ?? [];
const samples = speeds.map((bytesPerSecond, at) => ({ at: Date.now() - (speeds.length - at) * 1000, bytesPerSecond }));

createRoot(root).render(
  <StrictMode>
    {board.panel ? (
      <div className="preview-panel">
        <TrayPanel />
      </div>
    ) : (
      <App speedsBefore={new Map([[board.queue.jobs[0]?.id ?? "", samples]])} />
    )}
  </StrictMode>,
);

/** Waits for an element that the first renders have not drawn yet. */
function whenThere(find: () => HTMLElement | null | undefined, then: (element: HTMLElement) => void, tries = 50) {
  const element = find();
  if (element) then(element);
  else if (tries > 0) setTimeout(() => whenThere(find, then, tries - 1), 100);
  else console.error(`the board ${name} is incomplete`);
}

const the = (selector: string) => () => document.querySelector<HTMLElement>(selector);
const filterCard = (label: string) => () =>
  [...document.querySelectorAll<HTMLElement>(".ui-filter-card")].find((card) => card.textContent?.endsWith(label));
const row = (job: string) => () =>
  document.querySelector<HTMLElement>(`.ui-job-row-name[title="${job}"]`)?.closest<HTMLElement>(".ui-job-row");

/** Says that the board is complete once the last thing on it is there, drawn, and in its font. */
function completeWhen(find: () => HTMLElement | null | undefined) {
  whenThere(find, () =>
    requestAnimationFrame(() =>
      document.fonts.ready.then(() => {
        document.documentElement.dataset.boardComplete = "true";
      }),
    ),
  );
}

function chooseRow(job: string, ask?: string) {
  whenThere(row(job), (element) => {
    element.click();
    const chosen = () => (row(job)()?.ariaPressed === "true" ? element : null);
    if (ask === undefined) return completeWhen(chosen);
    whenThere(chosen, () =>
      whenThere(button(ask), (opens) => {
        opens.click();
        completeWhen(the("dialog[open]"));
      }),
    );
  });
}

function chooseSeveral([first, ...others]: string[], ask?: string) {
  whenThere(row(first ?? ""), (element) => {
    element.click();
    for (const job of others) row(job)()?.dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
    const chosen = text(".details", `${others.length + 1} selected`);
    if (ask === undefined) return completeWhen(chosen);
    whenThere(chosen, () =>
      whenThere(button(ask), (opens) => {
        opens.click();
        completeWhen(the("dialog[open]"));
      }),
    );
  });
}

const button = (label: string) => () =>
  [...document.querySelectorAll<HTMLButtonElement>("button")].find(
    (button) => button.textContent === label && !button.disabled,
  );
const text = (selector: string, part: string) => () => {
  const element = the(selector)();
  return element?.textContent?.includes(part) ? element : null;
};

/** Types into a field the way a user would: React listens to the input event, not to the value. */
function type(field: HTMLElement, value: string) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

/** Opens the Add dialog and goes as far in it as the board shows. */
function openAdd(state: NonNullable<typeof board.add>) {
  whenThere(row(board.queue.jobs[0]?.name ?? ""), () => {
    button("Add")()?.click();
    whenThere(the(".ui-tick-row"), () => {
      if (state === "start") return completeWhen(the(".ui-tick-row"));
      if (state === "several") {
        for (const box of [...document.querySelectorAll<HTMLInputElement>(".ui-tick-row input")].slice(1, 3)) {
          box.click();
        }
        return completeWhen(() => (document.querySelectorAll("input:checked").length === 3 ? document.body : null));
      }
      if (state === "review") {
        button("Next")()?.click();
        // The last list to arrive: rows that wait or failed stay so.
        return completeWhen(text("dialog", board.review ? "Open movie 50" : "Already downloaded"));
      }
      if (state === "files") {
        button("Next")()?.click();
        return completeWhen(text("dialog", "bbb-codec-setup.exe"));
      }
      if (state === "repeat") {
        button("Next")()?.click();
        return completeWhen(button("Show it"));
      }
      const field = the(".ds-field input")();
      if (state === "web") {
        if (field) type(field, "https://download.example.org/films/spring-open-movie.mp4");
        return whenThere(button("Next"), (next) => {
          next.click();
          completeWhen(text("dialog", "SHA-256"));
        });
      }
      if (field) type(field, "magnet:?xt=urn:btih:88594aaacbde40ef3e25…");
      whenThere(button("Next"), (next) => {
        next.click();
        whenThere(the(".ds-progress:indeterminate"), () => {
          // The picture shows a wait of 12 seconds.
          const now = Date.now;
          Date.now = () => now() + 12_000;
          completeWhen(text("dialog", "12 seconds"));
        });
      });
    });
  });
}

/** Opens a dialog of the header. */
function openDialog(label: NonNullable<typeof board.dialog>) {
  whenThere(row(board.queue.jobs[0]?.name ?? ""), () => {
    document.querySelector<HTMLElement>(`button[aria-label="${label}"]`)?.click();
    if (label === "Settings") return completeWhen(the('[role="switch"][aria-checked="true"]'));
    const pick = board.pick;
    if (pick !== undefined) return chooseUnlisted(pick);
    completeWhen(text(".vpn-lock-state", board.vpn ? "No VPN found" : "connected"));
  });
}

/** Opens "My VPN is not listed" and chooses the adapter of this name. */
function chooseUnlisted(adapter: string) {
  const pickRow = (name: string) => () =>
    document.querySelector<HTMLElement>(`.ui-pick-row-name[title="${name}"]`)?.closest<HTMLElement>("button");
  whenThere(pickRow("My VPN is not listed"), (opens) => {
    opens.click();
    whenThere(pickRow(adapter), (element) => {
      element.click();
      completeWhen(the(".ds-message"));
    });
  });
}

/** Drags a file over the window, once it listens. */
function dragOver(dragged: string | number) {
  whenThere(row(board.queue.jobs[0]?.name ?? ""), () => {
    emit("dragged", typeof dragged === "string" ? { file: dragged } : { file: null, several: dragged });
    completeWhen(the(".ui-drop-area"));
  });
}

const { filter, job, several, ask, stopped, add, dialog, panel, drag } = board;
if (panel) completeWhen(the(".ui-transfer-row"));
else if (add) openAdd(add);
else if (drag !== undefined) dragOver(drag);
else if (dialog) openDialog(dialog);
else if (stopped) completeWhen(the("dialog[open]"));
else if (filter) {
  whenThere(filterCard(filter), (card) => {
    card.click();
    completeWhen(the('.ui-filter-card[aria-pressed="true"]:not(:first-child)'));
  });
} else if (several) chooseSeveral(several, ask);
else if (job) chooseRow(job, ask);
else completeWhen(the(board.queue.jobs.length > 0 ? ".ui-job-row" : ".app-empty"));
