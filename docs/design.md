# Design rules

Read before any change in `app/`. Magnet is built from [`@ngtongsheng/design-system`](https://ngtongsheng.github.io/design-system/):
the frame of the window, buttons, cards, dialogs, fields, switches, notices, progress bars, icons, type, space and
corners are the library's. This file holds only what is Magnet's own. Look and wording follow the approved boards, kept
outside this repository; where code and a board differ after release, the code wins.

The library's names for shared parts and tokens hold, also where [app-standard.md](app-standard.md) lists another one.
How Magnet's own parts are written is in app-standard.

## Principles
- Colour means state: blue downloading, yellow checking, coral held, green in Downloads. A job that is paused, waiting,
  rejected, failed or cancelled has no colour: a plain card with quiet buttons, and its state as text. Else coloured are
  only the dot of the VPN lock, coral for a warning, green for a check that went well and red for harm.
- The active filter card is ink (light in the dark theme). A card with a count of 0 is neutral.
- One main action per card or dialog, black. The others are white on a coloured card and quiet on a white one. Red is
  only for the button of a dialog that may do harm.
- No captions that explain. A sentence says what is happening to a job, not how the screen works.
- Light and dark follow Windows. There is no switch.
- A long name ends in an ellipsis in a list and wraps in the panel. Names are from strangers: plain text only.
- What cannot act is greyed, not hidden.

## Tokens
The library's [tokens](https://github.com/ngtongsheng/design-system/blob/main/src/tokens/tokens.css), and Magnet's own
values over them in `app/src/design/tokens.css`. The library is light only, so the dark theme is Magnet's: one
`light-dark()` list holds both. A coloured card keeps its light values in the dark theme.

| Token | Dark value |
|---|---|
| `--page`, `--surface` | `#111715`, `#1b2320` |
| `--ink`, `--ink-soft`, `--ink-disabled`, `--ink-pressed`, `--on-ink` | `#eef3f0`, `#a3b2ac`, `#6f7c77`, `#ffffff`, `#16211e` |
| `--neutral`, `--track`, `--track-off` | `#28322e`, `#34403b`, `#4a5752` |
| `--scrim` | black at 55% |

Magnet also has `--ink-placeholder` (words in an empty field), `--opacity-off` (a faded control of its own) and
`--width-panel` (the chosen job: at most 380, narrower in a small window).

A job's tone is `downloading`, `checking`, `held`, `done` or `idle`. `job-tone.ts` gives its icon and the card's hue,
`job-tone.css` the colour of a mark; `idle` is the grey of a track.

## Parts
Only the parts that the library does not have, in `app/src/design/`. Every one is in the gallery (`app/gallery.html`) in
every state, light beside dark.

| Job | Part | Main props |
|---|---|---|
| Title | `Heading` | `level`: page, title (a job's name, wraps), section |
| A sentence that wraps | `Paragraph` | `tone`: plain, soft |
| What went wrong, inside a dialog | `DialogError` | the sentence |
| A job's state as a square | `StateIcon` | `tone`; `icon`: list while waiting, close when over |
| Filter over the list | `FilterCard` | `label`, `count`, `tone` (idle is the white card for All), `icon`, `on`, `onPick` |
| A job in the list | `JobRow` | `name`, `tone`, `icon`, `text`, `strong`, `time`, `progress`, `selected`, `onPick` |
| Large number with unit | `Figure` | `text`, `unit` |
| Speed of the last five minutes | `SpeedCurve` | `samples` (bytes per second, oldest first) |
| The gate's checks | `Checkpoint` | `steps`: `name`, `state` (open, running, passed, failed), `word` |
| Files with sizes | `FileList` | `files`: `name` (unique in a job), `size` as text |
| State of the VPN lock | `StatusLine` | `tone`: connected, disconnected, off; `text` |
| The list with nothing in it | `EmptyArea` | `label`, `title`, `hint`, `onClick` (a click anywhere) |
| Over the window while a file is dragged onto it | `DropArea` | `title`, `name`, `inPlace` (fills its container, for the gallery) |
| One of a list to choose | `PickRow` | `icon`, `name`, `text`, `selected`, `tone` of the mark: done, idle, else blue; `onPick` |
| A file or a choice to tick | `TickRow` | `name`, `badge` (warning), `note`, `text` (a file's size), `on`, `onFlip` |
| A number of a setting | `Stepper` | `label`, `value` as text, `invalid`, `disabled`, `onChange`, `onStep`, `onLeave` |
| A setting and its control | `SettingRow` | `label`, the control |
| The card beside the tray icon | `Panel` | `title`, `aside` (a figure), `children`, `actions` (the main one first) |
| A running download in little room | `TransferRow` | `name`, `time`, `progress` 0 to 1 |

Not parts: `base.css` (the library's page plus Magnet's; each part imports it), `icon.tsx` (drawings that the library
lacks), `class-names.ts`, `job-tone.ts`, `speed-curve-path.ts`.

## Do not
- No generic AI look: no purple gradients, no glass blur, no emoji as icons.
- No own part for what a library part does. A fault in a library part is fixed in the library.
- No style on a `ds-` class, no margin for space (`Stack` and `Grid` have `gap`), no colour outside `tokens.css`.
