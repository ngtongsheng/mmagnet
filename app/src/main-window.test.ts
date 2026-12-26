// The main window may not get smaller than the design library is made for. Owned by project-template: change it there.
import { describe, expect, it } from "vitest";

interface WindowConfig {
  label?: string;
  minWidth?: number;
  minHeight?: number;
}

const configs = import.meta.glob<{ app?: { windows?: WindowConfig[] } }>("../src-tauri/tauri.conf.json", {
  eager: true,
  import: "default",
});
// Tauri calls a window without a label "main". Tray and other small windows have a label of their own.
const main = Object.values(configs)
  .flatMap((config) => config.app?.windows ?? [])
  .find(({ label = "main" }) => label === "main");

describe("main window in tauri.conf.json", () => {
  it("never gets smaller than 1080 x 700", () => {
    expect(main, "no window labelled main").toBeDefined();
    expect(main?.minWidth ?? 0, "minWidth").toBeGreaterThanOrEqual(1080);
    expect(main?.minHeight ?? 0, "minHeight").toBeGreaterThanOrEqual(700);
  });
});
