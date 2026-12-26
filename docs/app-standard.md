# App standard
Owned by `project-template`: change it there. It holds for the React app of this repo, which is built with the library
`@ngtongsheng/design-system`. Shared parts, icons, tokens and space come from the library. Its reference is its types
(`node_modules/@ngtongsheng/design-system/src/index.ts`), its `README.md` there, and its site,
https://ngtongsheng.github.io/design-system/. This page is about what the app adds; its own parts, values and principles
are in `docs/design.md`.

## Where things are
Paths start at the folder of `package.json`.

| Path | Holds |
|---|---|
| `src/design/tokens.css` | The app's own values, named by role, and its dark values |
| `src/design/base.css` | Imports `@ngtongsheng/design-system/base.css`, then `tokens.css`; every own part imports it |
| `src/design/<part>.tsx` and `<part>.css` | One own part |
| `src/design/icon.tsx` | Icons only this app has, drawn with the library's `Drawing`. Needs no CSS file |
| `src/design/*.ts` | Helpers of parts: tones, geometry, hooks |
| `src/components/` | Pieces of a screen, put together from parts. Knows the app's data; no look of its own |
| `src/gallery/`, `gallery.html` | Every own part in every state |
| `src/preview/`, `preview.html` | Whole screens on invented data |
| `screens.json` | The screens that get a picture |

## App ID and window
For an app with Tauri.

- The `identifier` in `tauri.conf.json` of a new app is `io.github.ngtongsheng.<app>`: the app's name in lower case, without spaces.
- An app that already has another ID keeps it, because a changed ID can move its data. Its `docs/decisions.md` says so.
- The window labelled `main` has a `minWidth` of at least 1080 and a `minHeight` of at least 700. `src/main-window.test.ts`
  checks it. A tray or other small window is exempt.

## Code pattern
- A job that a part of the library does gets that part. Never copy one, and never style a `ds-` class.
- Space between things is the `gap` of `Stack` or `Grid`: 8 belongs together, 16 separates, 24 starts a section. No margins
  and no `gap` in CSS.
- One exported component per file: `song-row.tsx` exports `SongRow`. Plain CSS in the file of the same name.
- Every class of an own part starts with `ui-<part>`: `ui-song-row`, `ui-song-row-name`. Screens never style a `ui-` class.
- A part takes plain values (text, numbers, a tone), never a type of the app's data. `ProjectCard` gets `name` and `tags`, not a project.
- Colours, fonts and shared sizes come from tokens. A size that only one part has stays in its CSS.
- State is visible to a screen reader: `aria-pressed` for on and off, `aria-current` for the chosen one, `role="alert"` for an error.
- No CSS framework, no Storybook, no build step for tokens.

## Tokens
- Use the library's token when it has the role. `src/design/tokens.css` holds only what the library lacks, named by role
  (`--width-panel`, `--opacity-off`), never by value.
- The library is light only. An app with a dark theme keeps the dark values itself, under the library's names: `tokens.css` sets
  `color-scheme: light dark` and gives the neutral names `light-dark()` values. The light side stays the library's. Hues get
  no dark value: a coloured ground looks the same in both themes.
- An own motion token is 0 ms under reduced motion.

## Props
Own parts use the words of the library, one for one meaning:

| Prop | Meaning |
|---|---|
| `tone` | Which look. A closed list of words, never a colour value |
| `hue` | The colour of a ground, by the library's names |
| `size` | A word: `small`, `large`, `narrow`, `wide`. Left out: the normal size |
| `label` | Name of a control. Read out, and shown where the part shows a name |
| `name` | Name of a thing in the data: a song, a file, a project |
| `title`, `hint` | Heading of a box, and the quieter line under or beside it |
| `text` | A value as the user reads it, unit included |
| `icon` | An `IconSlot`: the name of a shared icon, or an own `Drawing` |
| `value`, `onChange` | A value that is typed or dragged |
| `options`, `value`, `onPick` | One of a few |
| `selected`, `onPick` | A row or card in a list |
| `on`, `onFlip` | Two states |
| `onClose` | Close button and Escape |
| `onClick` | Any other action |
| `disabled`, `busy`, `faded`, `open` | Cannot act now, at work, off or unused, shown open |

## Own parts
The library has no part for these jobs. An app that needs one writes it in `src/design/` from `Stack` and the library's parts, with
this name and these props. More props are fine; another name for the same job is not. The table fits the library from `v0.6.0`.

| Job | Part | Props |
|---|---|---|
| Filter a list, in a row of filters | `FilterChip` | `label`, `count`, `tone`, `icon`, `on`, `onPick` |
| Filter a list, as a large card | `FilterCard` | as `FilterChip` |
| Name, hint and value over any control | `Field` | `label`, `hint`, `text` |
| Info note | `Tooltip` | `label`, `text`, `open` |
| Short text in a row | `Caption` | `tone`: strong, soft |
| Word on a thing, pressable or not | `Tag` | `label`; `on` and `onFlip` when it can be pressed |
| State of the app in one line | `StatusLine` | `tone`, `text` |
| Files with sizes | `FileList` | `files` of `name` and `size` |

Parts for one kind of thing are named after it: `<Thing>Row` in a list, `<Thing>Card` in a grid (`SongRow`, `JobRow`, `ProjectCard`), with
`name`, `selected` and `onPick`. Anything else that only this app has (a piano, a waveform) keeps its own name. A part that a
second app needs goes to the library, not to this table.

## Design check
`pnpm check:design`, also in `scripts/check.sh`, runs the library's `check-design src`. What it reports is in the library's
`README.md` under "Check the app". An own part never has the name of a library component, and the check fails for it: use
the library's part, or rename the own one when it does another job. There are no ignore comments: a value that is needed
becomes a token. The gallery may use lengths and raw controls.

## Gallery and pictures
- `pnpm gallery` opens it; `gallery.html?section=<Part>` shows one part. It shows the parts of `src/design/`;
  the library's are on its site. `src/gallery/parts.ts` lists the sections, and a test fails for a part without one.
- `preview.html?board=<name>` shows one screen. The names in `screens.json` are these.
- `pnpm screenshots <folder>` saves a picture of every screen in `screens.json`; add names for only those. `--gallery` does the same for
  the parts. It needs Edge or Chrome; `CHROME` names another one.
- A page sets `data-board-complete="true"` on `<html>` when everything on it is drawn. The script fails for a page that logs an error,
  never completes, or is wider than its window. `"scrolls": true` in `screens.json` allows a page to be higher.
- Pictures show invented data only. Before a release that changes a screen, make new ones and look at them.

## Adding a part
1. Look for its job in the library, then in the table above. The library's part is used as it is.
2. When the library has no part that can do the job, it is an own part. When a second app needs it too, change the library
   instead: its `README.md` says how under "Contributing".
3. Write the `.tsx` and the `.css`, and its states in the gallery.
4. Add it to the table in `docs/design.md`.
5. Run `bash scripts/check.sh`, and look at the part in the gallery.
