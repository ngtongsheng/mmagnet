import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { checkDirectory, findStrays } from "./check-design.mjs";

const values = (source, file) => findStrays(source, file).map((stray) => stray.value);

describe("colours", () => {
  it("finds hex, functions and names in CSS, with their lines", () => {
    const css = ".a {\n  color: #123456;\n  border-color: rgb(22 33 30 / 12%);\n  background: white\n}";
    expect(findStrays(css, "a.css")).toEqual([
      { line: 2, value: "#123456" },
      { line: 3, value: "rgb(22 33 30 / 12%)" },
      { line: 4, value: "white" },
    ]);
  });

  it("finds them in a component's attributes, styles and ternaries", () => {
    const tsx = [
      'const LANE = "#ffcb52";',
      '<path fill="rgba(0,0,0,0.3)" stroke={on ? "red" : "var(--ink)"} />',
      "<span style={{ borderColor: 'tomato' }} />",
    ].join("\n");
    expect(findStrays(tsx, "a.tsx")).toEqual([
      { line: 1, value: "#ffcb52" },
      { line: 2, value: "rgba(0,0,0,0.3)" },
      { line: 2, value: "red" },
      { line: 3, value: "tomato" },
    ]);
  });

  it("leaves selectors, words, comments and keywords alone", () => {
    const css = [
      "#add:hover, .red { white-space: nowrap; fill: currentColor; background: transparent; }",
      "/* was #123456 */",
      '.b::after { content: "red #fff"; fill: url(#add); }',
    ].join("\n");
    const tsx = [
      "// the red bar was #123456",
      "const tan = Math.tan(1); this.#add(tan);",
      '<a href="#add">Gold channel isn\'t red</a>',
      '<path fill="url(#bad)" stroke="currentColor" />',
    ].join("\n");
    expect(values(css, "a.css")).toEqual([]);
    expect(values(tsx, "a.tsx")).toEqual([]);
  });
});

describe("fonts", () => {
  it("finds a size or family written in CSS", () => {
    const css = ".a { font-size: 13pt; font-family: system-ui; }\n.b { font: 700 14pt serif; }";
    expect(values(css, "a.css")).toEqual(["font-size: 13pt", "font-family: system-ui", "font: 700 14pt serif"]);
  });

  it("finds a size or family written in a component", () => {
    const tsx = [
      "<span style={{ fontSize: 13 }} />",
      '<text fontSize="11">100</text>',
      "<span style={{ fontFamily: 'serif' }} />",
    ].join("\n");
    expect(findStrays(tsx, "a.tsx").map((stray) => stray.line)).toEqual([1, 2, 3]);
  });
});

describe("lengths", () => {
  it("finds px, rem and em anywhere in CSS", () => {
    const css =
      ".a { padding: 3px 0 .5rem; margin-left: -2em }\n@media (max-width: 900px) { .a { --w: calc(100% - 1.5PX) } }";
    expect(values(css, "a.css")).toEqual(["3px", ".5rem", "-2em", "900px", "1.5PX"]);
  });

  it("accepts tokens, other units, zero and names that only look like lengths", () => {
    const css = [
      ".h2em:hover, #a1px { padding: var(--pad-card) 0; width: 100%; height: 100vh; flex: 1; z-index: 3 }",
      "/* was 3px */",
      '.b::after { content: "3px"; background: url(icon-2px.svg) }',
    ].join("\n");
    expect(values(css, "a.css")).toEqual([]);
  });

  it("finds a length written in a TSX style", () => {
    const tsx = [
      `<span style={{ padding: "3px", width: \`\${size}px\` }} />`,
      "<span style={{ width: 170, marginTop: big ? -4 : 0 }} />",
      'const box: CSSProperties = { gap: 8, margin: "0 1em" };',
      "<span style={{ width: share * 100 }} />",
    ].join("\n");
    expect(findStrays(tsx, "a.tsx")).toEqual([
      { line: 1, value: "3px" },
      { line: 1, value: "px" },
      { line: 2, value: "width: 170" },
      { line: 2, value: "marginTop: big ? -4 : 0" },
      { line: 3, value: "gap: 8" },
      { line: 3, value: "1em" },
      { line: 4, value: "width: share * 100" },
    ]);
  });

  it("accepts percentages, tokens, unitless values and numbers outside a style", () => {
    const tsx = [
      `<span style={{ width: \`\${share * 100}%\`, height: 0, flex: 1, opacity: 0.4, zIndex: 3 }} />`,
      '<span style={{ width: "var(--size-control)", top: offset }} />',
      "const frame = { width: 224, height: 96 };",
      '<Icon name="close" size={14} />;',
      "// 3px wide",
    ].join("\n");
    expect(values(tsx, "a.tsx")).toEqual([]);
  });
});

describe("raw controls", () => {
  it("finds each control a part stands for", () => {
    const tsx = [
      '<button type="button" />',
      "<input />",
      "<select></select>",
      "<textarea />",
      "<dialog open>",
      "<progress",
      "  max={1} />",
    ].join("\n");
    expect(findStrays(tsx, "components/a.tsx")).toEqual([
      { line: 1, value: "<button>" },
      { line: 2, value: "<input>" },
      { line: 3, value: "<select>" },
      { line: 4, value: "<textarea>" },
      { line: 5, value: "<dialog>" },
      { line: 6, value: "<progress>" },
    ]);
  });

  it("accepts parts, other elements and comments", () => {
    const tsx = [
      '<Button tone="black">Split</Button>;',
      "<IconButton />;",
      "<section><a href='#x'>inputs</a></section>;",
      "{/* a <button> would go here */}",
      "const x: Array<inputs> = [];",
    ].join("\n");
    expect(values(tsx, "a.tsx")).toEqual([]);
  });
});

describe("copies of parts", () => {
  it("finds ui- selectors in a screen's and the gallery's CSS", () => {
    const css = [".ui-button { display: none; }", ".screen > .ui-card-surface:hover { gap: 0; }"].join("\n");
    expect(findStrays(css, "screen.css")).toEqual([
      { line: 1, value: ".ui-button" },
      { line: 2, value: ".ui-card-surface" },
    ]);
    expect(values(".ui-card { gap: 0; }", "gallery/gallery.css")).toEqual([".ui-card"]);
  });

  it("finds them behind a class attribute selector", () => {
    expect(values('[class^="ui-notice"] { display: none; }', "screen.css")).toEqual(['[class^="ui-notice"]']);
  });

  it("accepts other names, comments and strings", () => {
    const css = '/* .ui-button */ .gui-row { grid-area: a; } .a::after { content: ".ui-card"; }';
    expect(values(css, "screen.css")).toEqual([]);
  });
});

describe("what passes", () => {
  it("accepts token uses", () => {
    const css = ".a { font: inherit; font-size: var(--text-label); color: var(--ink); background: var(--lane-ch1); }";
    const tsx = [
      '<span style={{ fontSize: "var(--text-label)", color: "var(--ink)" }} />',
      '<text fontSize={big ? "var(--text-title)" : "var(--text-label)"} />',
      "type Props = { fontSize: number; color: string };",
    ].join("\n");
    expect(values(css, "a.css")).toEqual([]);
    expect(values(tsx, "a.tsx")).toEqual([]);
  });

  it("accepts graph coordinates", () => {
    const tsx = '<path d="M224.6 0V168" /><circle cx="340" cy={84} r={13} strokeWidth="2" />';
    expect(values(tsx, "a.tsx")).toEqual([]);
  });
});

describe("a source tree", () => {
  it("asks only colours and fonts of the gallery", () => {
    const tsx = '<button style={{ width: 12, color: "red" }} />';
    expect(values(tsx, "gallery/a.tsx")).toEqual(["red"]);
    expect(values(".a { width: 12px; color: #fff }", "gallery/a.css")).toEqual(["#fff"]);
    expect(values(tsx, "components/a.tsx")).toEqual(["<button>", "width: 12", "red"]);
  });

  it("checks every file except design/ and tests", () => {
    const source = mkdtempSync(join(tmpdir(), "check-design-"));
    try {
      for (const file of ["design/tokens.css", "components/new.tsx", "curves.test.ts"]) {
        mkdirSync(join(source, file, ".."), { recursive: true });
        writeFileSync(join(source, file), 'const a = "#123456"; .a { color: #123456; }');
      }
      expect(checkDirectory(source)).toEqual([{ file: "components/new.tsx", line: 1, value: "#123456" }]);
    } finally {
      rmSync(source, { recursive: true });
    }
  });
});
