import { describe, expect, it } from "vitest";
import { webLink } from "./web-link.ts";

describe("webLink", () => {
  it("takes an https link to a file, without quotes and reading direction marks", () => {
    expect(webLink(' "https://example.org/a.pdf?k=1" ')).toBe("https://example.org/a.pdf?k=1");
    expect(webLink("https://example.org/a\u{202E}fdp.exe")).toBe("https://example.org/afdp.exe");
  });

  it("takes no .torrent link and no other text", () => {
    for (const text of ["https://example.org/a.TORRENT?k=1", "http://example.org/a", "magnet:?x", "https:///a", ""]) {
      expect(webLink(text), text).toBeUndefined();
    }
  });
});
