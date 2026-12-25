// Enforces the section "Design check" of docs/app-standard.md. Owned by project-template: change it there.
// Finds colour literals, font sizes and font families written outside src/design/, so each one becomes a token, and
// `ui-` selectors in CSS, which would be a second copy of a part.
// Outside src/design/ and src/gallery/ it also finds px, rem and em lengths and raw form controls, so that sizes and
// controls come from parts. Inside src/design/ it asks for a CSS file per part, `ui-` classes and colours only in
// tokens.css; it also finds missing and undeclared tokens. Biome 2.6 covers only hex in CSS (style/noHexColors), hence
// this script. There are no ignore comments.

import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { join, sep } from "node:path";
import { fileURLToPath } from "node:url";

const NAMED_COLOURS = [
  ..."aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown".split(" "),
  ..."burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan".split(" "),
  ..."darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid".split(" "),
  ..."darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet".split(" "),
  ..."deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro".split(" "),
  ..."ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki".split(" "),
  ..."lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow".split(" "),
  ..."lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray".split(" "),
  ..."lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine".split(" "),
  ..."mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen".split(" "),
  ..."mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace".split(" "),
  ..."olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred".split(" "),
  ..."papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue".split(" "),
  ..."saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey".split(" "),
  ..."snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow".split(" "),
  "yellowgreen",
];

const NAMED = new RegExp(`(?<![\\w.#-])(?:${NAMED_COLOURS.join("|")})(?![\\w(-])`, "gi");
const HEX = /(?<![\w&])#(?:[\da-f]{8}|[\da-f]{6}|[\da-f]{3,4})(?![\w-])/gi;
const COLOUR_FUNCTION = /(?<![\w-])(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\((?:[^()]|\([^()]*\))*\)/gi;
const TOKEN_OR_KEYWORD = /^(?:var\(--[\w-]+\)|inherit|initial|unset|revert)(?:\s*!important)?$/;

const PART_SELECTOR = /\.ui-[\w-]*/g;
/** `[class^="ui-"]` and the like, read with strings kept. */
const PART_ATTRIBUTE = /\[\s*class\s*[~|^$*]?=\s*["']?[^\]]*?\bui-[^\]]*\]/g;
const CSS_DECLARATION = /(?<=^|[{};])(\s*)([-\w]+)\s*:([^{};]*)(?=[;}]|$)/g;
const CSS_COLOUR_PROPERTY = /^(?:--.*|.*color|fill|stroke|filter|(?:background|border|outline|mask)(?:-.*)?|.*shadow)$/;

const SCRIPT_COLOUR_KEY =
  /(?<![\w-])(?:color|background(?:Color)?|border(?:Top|Right|Bottom|Left)?(?:Color)?|outline(?:Color)?|(?:box|text)Shadow|fill|stroke|(?:stop|flood|accent|caret)Color|(?:stop|flood)-color)\s*[:=](?!=)\s*/g;
const SCRIPT_FONT_KEY = /(?<![\w-])(fontSize|fontFamily|font-size|font-family|font)["']?\s*[:=](?!=)\s*/g;

const LENGTH = /(?<![\w#.-])-?(?:\d*\.)?\d+(?:px|rem|em)(?![\w-])/gi;
/** In a script a length may also follow a placeholder, as in `${size}px`. */
const SCRIPT_LENGTH = /(?:(?<![\w#.-])-?(?:\d*\.)?\d+|(?<=\}))(?:px|rem|em)(?![\w-])/gi;
/** `0px` is no size of the design, and `calc()` and `min()` need the unit. */
const ZERO_LENGTH = /^-?[0.]+[a-z]/i;
/** `setProperty("--name", \`${measured}px\`)` hands CSS a size found while the app runs. */
const MEASURED_VALUE = /^\$\{[^}]*\}px$/;
const PROPERTY_SETTER = /\.setProperty\(\s*(["'`])--[\w-]+\1\s*,\s*$/;
const STYLE_OBJECT = /(?<![\w-])style=\{|:\s*CSSProperties\s*=\s*\{/g;
const STYLE_KEY = /(?<![\w$.-])([a-zA-Z]+)\s*:/g;
/** React adds px to a bare number in a style, except for these. `fontSize` is left to the font rule. */
const UNITLESS = new Set([
  "animationIterationCount",
  "aspectRatio",
  "columnCount",
  "fillOpacity",
  "flex",
  "flexGrow",
  "flexShrink",
  "fontSize",
  "fontWeight",
  "gridColumn",
  "gridColumnEnd",
  "gridColumnStart",
  "gridRow",
  "gridRowEnd",
  "gridRowStart",
  "lineHeight",
  "opacity",
  "order",
  "scale",
  "strokeOpacity",
  "tabSize",
  "zIndex",
]);
const NONZERO_NUMBER = /(?<![\w$.])(?!0+(?:\.0*)?(?![\d.]))(?:\d*\.)?\d+/;
const RAW_CONTROL = /<(?:button|input|select|textarea|dialog|progress)(?![\w.:-])/g;

/** The first token list of docs/app-standard.md. */
export const REQUIRED_TOKENS = [
  ..."--page --surface --ink --danger --focus-ring --font-app --text-label --text-title".split(" "),
  ..."--weight-label --weight-title --radius-card --radius-pill --gap-tight --gap-wide --pad-window".split(" "),
];

const TOKENS_FILE = "design/tokens.css";
/** The files of design/ that are not parts. */
const GLOBAL_CSS = new Set(["design/base.css", TOKENS_FILE]);
const SELECTOR = /[^{};]+(?=\{)/g;
const CLASS_NAME = /\.(-?[_a-z][\w-]*)/gi;
const CSS_TOKEN = /(?:(?<=^|[{};])\s*(?=--[\w-]+\s*:)|@property\s+)(--[\w-]+)/g;
const SCRIPT_TOKEN = /^--[\w-]+$/;
/** A `var()` with a fallback works without a declaration, so it is not matched. */
const TOKEN_USE = /var\(\s*(--[\w-]+)\s*\)/g;

const blank = (text) => text.replace(/[^\n]/g, " ");
const lineOf = (source, index) => source.slice(0, index).split("\n").length;

/** Blanks comments, keeping offsets, and lists the string literals. */
function read(source, isCss) {
  const strings = [];
  let code = "";
  let at = 0;
  while (at < source.length) {
    const char = source[at];
    const pair = source.slice(at, at + 2);
    if (pair === "/*" || (pair === "//" && !isCss)) {
      const close = pair === "/*" ? source.indexOf("*/", at + 2) : source.indexOf("\n", at);
      const end = close < 0 ? source.length : close + (pair === "/*" ? 2 : 0);
      code += blank(source.slice(at, end));
      at = end;
      continue;
    }
    const end = char === '"' || char === "'" || char === "`" ? closingQuote(source, at) : -1;
    if (end < 0) {
      code += char;
      at += 1;
      continue;
    }
    strings.push({ start: at, end, text: source.slice(at + 1, end) });
    code += source.slice(at, end + 1);
    at = end + 1;
  }
  return { code, strings };
}

/** -1 for a quote with no partner, such as an apostrophe in JSX text. */
function closingQuote(source, open) {
  const quote = source[open];
  for (let at = open + 1; at < source.length; at++) {
    if (source[at] === "\\") at += 1;
    else if (source[at] === quote) return at;
    else if (source[at] === "\n" && quote !== "`") return -1;
  }
  return -1;
}

/**
 * Where the value that starts at `start` ends: after a quoted or braced JSX attribute, otherwise at the next `,` `;`
 * `>` or line end outside brackets and quotes.
 */
function valueEnd(code, start) {
  const attribute = /["'`{]/.test(code[start]);
  let depth = 0;
  for (let at = start; at < code.length; at++) {
    const char = code[at];
    if (char === '"' || char === "'" || char === "`") {
      const close = closingQuote(code, at);
      if (close >= 0) at = close;
    } else if (char === "{" || char === "(" || char === "[") depth += 1;
    else if (char === "}" || char === ")" || char === "]") {
      if (depth === 0) return at;
      depth -= 1;
    } else if (depth === 0 && /[,;>\n]/.test(char)) return at;
    if (attribute && depth === 0) return at + 1;
  }
  return code.length;
}

function colourLiterals(text) {
  return [...text.matchAll(HEX), ...text.matchAll(COLOUR_FUNCTION)];
}

/** Where what starts at `start` ends: the next unmatched closing bracket, or `separator` outside brackets. */
function expressionEnd(code, start, separator) {
  let depth = 0;
  for (let at = start; at < code.length; at++) {
    const char = code[at];
    if (char === "{" || char === "(" || char === "[") depth += 1;
    else if (char === "}" || char === ")" || char === "]") {
      if (depth === 0) return at;
      depth -= 1;
    } else if (depth === 0 && char === separator) return at;
  }
  return code.length;
}

function blankStrings(code, strings) {
  let bare = code;
  for (const { start, end } of strings) {
    bare = bare.slice(0, start + 1) + blank(bare.slice(start + 1, end)) + bare.slice(end);
  }
  return bare;
}

/** CSS without comments (`code`), and without strings and urls too (`bare`), with offsets kept. */
function readCss(source) {
  const { code, strings } = read(source, true);
  return { code, bare: blankStrings(code, strings).replace(/url\([^)]*\)/g, blank) };
}

function cssColours(bare) {
  const found = [];
  for (const match of bare.matchAll(CSS_DECLARATION)) {
    const [whole, , property, rawValue] = match;
    const valueStart = match.index + whole.length - rawValue.length;
    const tokenless = rawValue.replace(/--[\w-]+/g, blank);
    const literals = colourLiterals(tokenless);
    if (CSS_COLOUR_PROPERTY.test(property)) literals.push(...tokenless.matchAll(NAMED));
    for (const literal of literals) found.push({ index: valueStart + literal.index, value: literal[0] });
  }
  return found;
}

/** Bare numbers in style objects, which React turns into px. */
function styleNumbers(code, strings) {
  const bare = blankStrings(code, strings);
  const found = [];
  for (const style of bare.matchAll(STYLE_OBJECT)) {
    const from = style.index + style[0].length;
    const block = bare.slice(from, expressionEnd(bare, from));
    for (const key of block.matchAll(STYLE_KEY)) {
      if (UNITLESS.has(key[1])) continue;
      const valueStart = key.index + key[0].length;
      const value = block.slice(valueStart, expressionEnd(block, valueStart, ",")).trim();
      // A nested object is read through its own keys.
      if (value.startsWith("{") || !NONZERO_NUMBER.test(value)) continue;
      found.push({ index: from + key.index, value: `${key[1]}: ${value}` });
    }
  }
  return found;
}

function cssStrays(source, sized) {
  const { code, bare } = readCss(source);

  // The whole file, so that a length in an at-rule counts too.
  const lengths = sized ? [...bare.matchAll(LENGTH)].filter((match) => !ZERO_LENGTH.test(match[0])) : [];
  const found = lengths.map((match) => ({ index: match.index, value: match[0] }));
  for (const [selector, text] of [
    [PART_SELECTOR, bare],
    [PART_ATTRIBUTE, code],
  ]) {
    for (const match of text.matchAll(selector)) found.push({ index: match.index, value: match[0] });
  }
  for (const match of bare.matchAll(CSS_DECLARATION)) {
    const [whole, lead, property, rawValue] = match;
    const value = rawValue.trim();
    const start = match.index + lead.length;
    const valueStart = match.index + whole.length - rawValue.length;
    const ownSize = (property === "font-size" || property === "font-family") && !TOKEN_OR_KEYWORD.test(value);
    const ownShorthand = property === "font" && /\d(?:px|pt|r?em|%)/.test(value);
    if (ownSize || ownShorthand) {
      found.push({
        index: start,
        value: `${property}: ${code.slice(valueStart, valueStart + rawValue.length).trim()}`,
      });
    }
  }
  return found.concat(cssColours(bare));
}

function scriptStrays(source, sized) {
  const { code, strings } = read(source, false);
  const found = sized ? styleNumbers(code, strings) : [];

  if (sized) {
    for (const { start, text } of strings) {
      if (MEASURED_VALUE.test(text) && PROPERTY_SETTER.test(code.slice(0, start))) continue;
      for (const length of text.matchAll(SCRIPT_LENGTH)) {
        if (ZERO_LENGTH.test(length[0])) continue;
        found.push({ index: start + 1 + length.index, value: length[0] });
      }
    }
    for (const control of code.matchAll(RAW_CONTROL)) {
      found.push({ index: control.index, value: `${control[0]}>` });
    }
  }

  for (const { start, text } of strings) {
    if (/(?:href=|url\()\s*\{?$/i.test(code.slice(0, start))) continue;
    for (const literal of colourLiterals(text.replace(/url\([^)]*\)/g, blank))) {
      found.push({ index: start + 1 + literal.index, value: literal[0] });
    }
  }

  // A named colour is only a colour where a style takes it; "tan" or "gold" elsewhere is a word.
  for (const key of code.matchAll(SCRIPT_COLOUR_KEY)) {
    const from = key.index + key[0].length;
    const to = valueEnd(code, from);
    for (const { start, end, text } of strings) {
      if (start < from || end > to) continue;
      for (const name of text.replace(/--[\w-]+/g, blank).matchAll(NAMED)) {
        found.push({ index: start + 1 + name.index, value: name[0] });
      }
    }
  }

  for (const key of code.matchAll(SCRIPT_FONT_KEY)) {
    const from = key.index + key[0].length;
    const value = code.slice(from, valueEnd(code, from)).trim();
    const bare = value.replace(/var\(--[\w-]+\)|inherit|initial|unset|revert/g, "");
    const own =
      key[1] === "font"
        ? /\d(?:px|pt|r?em|%)/.test(bare)
        : /\d/.test(bare) || /["'`][^"'`{}]*[a-z][^"'`]*["'`]/i.test(bare.replace(/===?\s*(["'])[^"']*\1/g, ""));
    if (own) found.push({ index: key.index, value: `${key[1]}: ${value}` });
  }
  return found;
}

/** The values in one file that bypass the design, in reading order. `file` is relative to `src`. */
export function findStrays(source, file) {
  // The gallery lays parts out with sizes of its own.
  const sized = !file.startsWith("gallery/");
  const found = file.endsWith(".css") ? cssStrays(source, sized) : scriptStrays(source, sized);
  return found.sort((a, b) => a.index - b.index).map(({ index, value }) => ({ line: lineOf(source, index), value }));
}

function unprefixedClasses(bare) {
  const found = [];
  for (const selector of bare.matchAll(SELECTOR)) {
    // At-rules have dots of their own, as in `@layer a.b`.
    if (selector[0].trimStart().startsWith("@")) continue;
    for (const { 0: written, 1: name, index } of selector[0].matchAll(CLASS_NAME)) {
      if (name.startsWith("ui-")) continue;
      found.push({ index: selector.index + index, value: `${written} does not start with ui-: rename it` });
    }
  }
  return found;
}

/** What is wrong with the parts themselves. */
function partFindings(sources) {
  const found = [];
  for (const [file, source] of sources) {
    if (!file.startsWith("design/")) continue;
    if (file.endsWith(".tsx") && file !== "design/icon.tsx") {
      const css = file.replace(/tsx$/, "css");
      if (!sources.has(css)) found.push({ file, value: `has no CSS file: add src/${css}` });
    }
    if (!file.endsWith(".css") || file === TOKENS_FILE) continue;
    const { bare } = readCss(source);
    const inFile = GLOBAL_CSS.has(file) ? [] : unprefixedClasses(bare);
    for (const { index, value } of cssColours(bare)) {
      inFile.push({ index, value: `${value} is a colour: make it a token in src/${TOKENS_FILE}` });
    }
    for (const { index, value } of inFile) found.push({ file, line: lineOf(source, index), value });
  }
  return found;
}

function declaredTokens(source, file) {
  if (file.endsWith(".css")) return [...readCss(source).bare.matchAll(CSS_TOKEN)].map((match) => match[1]);
  return read(source, false)
    .strings.map(({ text }) => text)
    .filter((text) => SCRIPT_TOKEN.test(text));
}

/** Required tokens that tokens.css lacks, and uses of a token that nothing declares. */
function tokenFindings(sources) {
  const inTokens = new Set(declaredTokens(sources.get(TOKENS_FILE) ?? "", TOKENS_FILE));
  const found = REQUIRED_TOKENS.filter((name) => !inTokens.has(name)).map((name) => ({
    file: TOKENS_FILE,
    value: `${name} is missing: declare it`,
  }));
  const declared = new Set([...sources].flatMap(([file, source]) => declaredTokens(source, file)));
  for (const [file, source] of sources) {
    const code = file.endsWith(".css") ? readCss(source).bare : read(source, false).code;
    for (const use of code.matchAll(TOKEN_USE)) {
      if (declared.has(use[1])) continue;
      const value = `${use[1]} is declared nowhere in src/: declare it, correct the name or give a fallback`;
      found.push({ file, line: lineOf(source, use.index), value });
    }
  }
  return found;
}

/** Every finding under `source`, by file and line. Tests are left out. */
export function checkDirectory(source) {
  if (!existsSync(join(source, "design"))) {
    return [{ file: "design/", value: "is missing: the parts and tokens.css of the app belong there" }];
  }
  const files = readdirSync(source, { recursive: true })
    .map((file) => file.split(sep).join("/"))
    .filter((file) => /\.(?:css|tsx?)$/.test(file) && !/\.test\.tsx?$/.test(file))
    .sort();
  const sources = new Map(files.map((file) => [file, readFileSync(join(source, file), "utf8")]));
  const strays = files
    .filter((file) => !file.startsWith("design/"))
    .flatMap((file) => findStrays(sources.get(file), file).map((stray) => ({ file, ...stray })));
  const order = (a, b) => files.indexOf(a.file) - files.indexOf(b.file) || (a.line ?? 0) - (b.line ?? 0);
  return [...strays, ...partFindings(sources), ...tokenFindings(sources)].sort(order);
}

// realpath: through a linked folder the two paths differ, and the check would pass without looking.
if (process.argv[1] && realpathSync(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const findings = checkDirectory(fileURLToPath(new URL("../src/", import.meta.url)));
  for (const { file, line, value } of findings) console.error(`src/${file}${line ? `:${line}` : ""}  ${value}`);
  if (findings.length > 0) {
    console.error(
      `${findings.length} finding(s), see "Design check" in docs/app-standard.md. A value written outside src/design/ ` +
        "becomes a token in src/design/tokens.css or comes from a part in src/design/.",
    );
    process.exit(1);
  }
}
