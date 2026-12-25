import { describe, expect, it } from "vitest";
import { PARTS } from "./parts.ts";

// Components are the capitalised functions of the .tsx files; hooks and helpers are in .ts files.
const modules = import.meta.glob<Record<string, unknown>>("../design/*.tsx", { eager: true });
const exported = Object.values(modules)
  .flatMap((module) => Object.entries(module))
  .filter(([name, value]) => /^[A-Z][a-z]/.test(name) && typeof value === "function")
  .map(([name]) => name);

describe("gallery", () => {
  it("has a section for every part design/ exports, and no other", () => {
    expect(Object.keys(PARTS).sort()).toEqual(exported.sort());
  });
});
