# App standard
Owned by `project-template`: change it there. It holds for the React app of this repo: part names, props, token names, gallery and
pictures. What the app looks like is its own: token values, its own parts and its principles are in `docs/design.md`.

## Where things are
Paths start at the folder of `package.json`.

| Path | Holds |
|---|---|
| `src/design/tokens.css` | Every colour, font, shared size and motion time, named by role |
| `src/design/base.css` | Page ground, font, form reset, focus ring. Imports `tokens.css`; every part imports it |
| `src/design/<part>.tsx` and `<part>.css` | One part. `Icon` needs no CSS file |
| `src/design/*.ts` | Helpers of parts: tones, geometry, hooks |
| `src/components/` | Pieces of a screen, put together from parts. Knows the app's data; no look of its own |
| `src/gallery/`, `gallery.html` | Every part in every state |
| `src/preview/`, `preview.html` | Whole screens on invented data |
| `screens.json` | The screens that get a picture |

## Code pattern
- One exported component per file: `icon-button.tsx` exports `IconButton`. Plain CSS in the file of the same name.
- Every class starts with `ui-<part>`: `ui-button`, `ui-button-black`, `ui-card-head`. Screens never style a `ui-` class.
- A part takes plain values (text, numbers, a tone), never a type of the app's data. `ProjectCard` gets `name` and `tags`, not a project.
- Colours, fonts and shared sizes come from tokens. A size that only one part has stays in its CSS.
- State is visible to a screen reader: `aria-pressed` for on and off, `aria-current` for the chosen one, `role="alert"` for an error.
- No CSS framework, no Storybook, no build step for tokens.

## Props
One word for one meaning, in every part:

| Prop | Meaning |
|---|---|
| `tone` | Which look. A closed list of words, never a colour value |
| `size` | A word: `small`, `large`, `narrow`, `wide`. Left out: the normal size |
| `label` | Name of a control. Read out, and shown where the part shows a name |
| `name` | Name of a thing in the data: a song, a file, a project |
| `title`, `hint` | Heading of a box, and the quieter line under or beside it |
| `text` | A value as the user reads it, unit included |
| `icon` | An `IconName` |
| `value`, `onChange` | A value that is typed or dragged |
| `options`, `value`, `onPick` | One of a few |
| `selected`, `onPick` | A row or card in a list |
| `on`, `onFlip` | Two states |
| `onClose` | Close button and Escape |
| `onClick` | Any other action |
| `disabled`, `faded`, `open` | Cannot act now, off or unused, shown open |

## Shared parts
An app has only the parts it needs. When it needs one of these jobs, it uses this name and these props. More props are fine; another
name for the same job is not. A `tone` list may grow by the app's own words.

| Job | Part | Props |
|---|---|---|
| Drawing | `Icon` | `name`, `size` in px, `stroke`, `label` where no text names it |
| Action with text | `Button` | `tone`: black (main action), white, quiet (grey), outline, danger; `icon`, and what `button` takes |
| Action with only an icon, window buttons too | `IconButton` | `icon`, `label`, `tone`: quiet; `size`: small |
| Go to another page | `Tabs` | `label`, `options` of `id` and `label`, `value`, `onPick` |
| One of a few | `Segments` | `label`, `options`, `value`, `unavailable`, `onPick` |
| On or off | `Switch` | `label`, `on`, `onFlip`, `disabled` |
| Filter a list, in a row of filters | `FilterChip` | `label`, `count`, `tone`, `icon`, `on`, `onPick` |
| Filter a list, as a large card | `FilterCard` | as `FilterChip` |
| Number on a track | `Slider` | `label`, `value`, `min`, `max`, `step`, `text`, `disabled`, `onChange` |
| Slider with name and value | `LabelledSlider` | as `Slider`, `hint` |
| Number with steps | `Stepper` | `label`, `text`, `step`, `onSend` |
| Line of text input | `TextField` | `label`, `error`, and what `input` takes |
| Search input | `SearchField` | `label`, `value`, `placeholder`, `onChange` |
| Name, hint and value over any control | `Field` | `label`, `hint`, `text` |
| Folder or file to choose | `PathField` | `text`, `onBrowse` |
| Drop or browse for files | `DropZone` | `title`, `hint`, `over`, `onBrowse` |
| Box that groups content | `Card` | `tone`: surface (on the page), group (inside a card); `onClick`, then with `label` and `pressed` |
| Coloured section of the main screen | `Lane` | `tone`, `name` |
| Modal window | `Dialog` | `title`, `icon`, `hint`, `size`: narrow, wide; `controls`, `locked`, `onClose` |
| Small window at its button | `Popup` | `title`, `anchor`, `onClose` |
| Info note | `Tooltip` | `label`, `text`, `open` |
| Titles | `Heading` | `level`: page, title, section |
| Large number | `Figure` | `text`, `unit`, `hint` |
| Sentences | `Paragraph` | one text |
| Short text in a row | `Caption` | `tone`: strong, soft |
| Word on a thing, pressable or not | `Tag` | `label`; `on` and `onFlip` when it can be pressed |
| State of a thing | `Badge` | `tone`, one text |
| State of the app in one line | `StatusLine` | `tone`, `text` |
| Message in the page | `Notice` | `tone`: plain, done, warning, error; `title`, one text |
| Where there is nothing | `EmptyArea` | `title`, `hint`, `action` |
| How far something is | `ProgressBar` | `label`, `tone`, `value` 0 to 1, left out while unknown |
| Part that scrolls | `ScrollArea` | |
| Files with sizes | `FileList` | `files` of `name` and `size` |

Parts for one kind of thing are named after it: `<Thing>Row` in a list, `<Thing>Card` in a grid (`SongRow`, `JobRow`, `ProjectCard`), with
`name`, `selected` and `onPick`. Anything else that only this app has (a piano, a waveform) keeps its own name. A second app that needs it
adds it to this table first.

## Token names
Names are shared, values are not. Every app has these:

`--page` `--surface` `--ink` `--danger` `--focus-ring` `--font-app` `--text-label` `--text-title` `--weight-label` `--weight-title`
`--radius-card` `--radius-pill` `--gap-tight` `--gap-wide` `--pad-window`

When the app has one of these roles, the token has this name:

| Role | Name |
|---|---|
| Quieter text, text on an ink ground, text of a disabled control | `--ink-soft`, `--ink-inverse`, `--ink-disabled` |
| Quiet button or chosen row, box inside a card | `--neutral`, `--group` |
| Track of a bar or slider | `--track` |
| Line between things, veil behind a dialog | `--divider`, `--scrim` |
| Connection, or something that went well | `--connected`, `--done` |
| Colours of the app's sections, states, categories | `--lane-*`, `--status-*`, `--category-*` |
| See-through white over a colour | `--wash-*` |
| Type | `--text-small`, `--text-name`, `--text-display`, `--weight-text`, others as `--text-*`, `--weight-*` |
| Corners | `--radius-bar`, `--radius-control`, `--radius-group`, others as `--radius-*` |
| Space, edges, sizes, borders | `--gap-*`, `--pad-*` (`--pad-card`), `--size-*` (`--size-control`), `--width-*`, `--border-*` |
| Faded, depth, motion | `--opacity-off`, `--shadow-*`, `--motion-*` (`--motion-slide`) |

`--focus-ring` is a colour; `base.css` draws the ring. Motion tokens are 0 ms under reduced motion.

## Design check
`pnpm check:design`, also in `scripts/check.sh`. There are no ignore comments: a value that is needed becomes a token.

- Outside `src/design/`: no colour, font size, font family or length; no raw `button`, `input`, `select`, `textarea`, `dialog` or
  `progress`; no `ui-` selector. The gallery may use lengths and raw controls.
- Not a length of the design: zero (`var(--name, 0px)`), and a measured size that a script hands to CSS with
  `setProperty("--name", …)`.
- Inside `src/design/`: a part has its CSS file, every class starts with `ui-`, and colours are only in `tokens.css`.
- `tokens.css` has every name of the first list, and every `var(--name)` in `src/` exists.

## Gallery and pictures
- `pnpm gallery` opens it; `gallery.html?section=<Part>` shows one part. `src/gallery/parts.ts` lists the sections, and a test fails for a
  part without one.
- `preview.html?board=<name>` shows one screen. The names in `screens.json` are these.
- `pnpm screenshots <folder>` saves a picture of every screen in `screens.json`; add names for only those. `--gallery` does the same for
  the parts. It needs Edge or Chrome; `CHROME` names another one.
- A page sets `data-board-complete="true"` on `<html>` when everything on it is drawn. The script fails for a page that logs an error,
  never completes, or is wider than its window. `"scrolls": true` in `screens.json` allows a page to be higher.
- Pictures show invented data only. Before a release that changes a screen, make new ones and look at them.

## Adding a part
1. Look for its job in the table above, then take that name and those props.
2. Write the `.tsx` and the `.css`, and its states in the gallery.
3. Add it to the table in `docs/design.md`.
4. Run `bash scripts/check.sh`, and look at the part in the gallery.
