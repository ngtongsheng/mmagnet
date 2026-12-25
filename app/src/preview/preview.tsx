// The window with a mocked backend, showing one board: `preview.html?board=Main`. For screenshots only; it is not part
// of the build and reaches no backend. `data-board-complete` on the page says that the board stands.

import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "../App.tsx";
import { BOARDS } from "./boards.ts";

const name = new URLSearchParams(window.location.search).get("board") ?? "Main";
const board = BOARDS[name];
if (!board) throw new Error(`no board ${name}; try one of ${Object.keys(BOARDS).join(", ")}`);
const root = document.getElementById("root");
if (!root) throw new Error("preview.html has no #root element");

// The app follows Windows; a board fixes its theme.
document.documentElement.style.colorScheme = board.dark ? "dark" : "light";
mockWindows("main");
// Answers twice, once for each mount of the strict mode, then fails once if the board's worker stops, and then no more:
// a board stands still.
let answers = 2;
let failures = board.stopped ? 1 : 0;
mockIPC((command) => {
  if (command !== "read_queue") return null;
  if (answers-- > 0) return board.queue;
  if (failures-- > 0) return Promise.reject({ kind: "worker", message: "Cannot read the queue: it stopped" });
  return new Promise(() => {});
});

const speeds = board.speeds ?? [];
const samples = speeds.map((bytesPerSecond, at) => ({ at: Date.now() - (speeds.length - at) * 1000, bytesPerSecond }));

createRoot(root).render(
  <StrictMode>
    <App speedsBefore={new Map([[board.queue.jobs[0]?.id ?? "", samples]])} />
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

function chooseRow(job: string) {
  whenThere(row(job), (element) => {
    element.click();
    completeWhen(() => (row(job)()?.ariaCurrent === "true" ? element : null));
  });
}

const { filter, job, stopped } = board;
if (stopped) completeWhen(the("dialog[open]"));
else if (filter) {
  whenThere(filterCard(filter), (card) => {
    card.click();
    completeWhen(the('.ui-filter-card[aria-pressed="true"]:not(:first-child)'));
  });
} else if (job) chooseRow(job);
else completeWhen(the(board.queue.jobs.length > 0 ? ".ui-job-row" : ".ui-empty-area"));
