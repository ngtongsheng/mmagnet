# Design rules

Read before any change in `app/`. The look lives in code: tokens in `app/src/design/tokens.css`, parts in
`app/src/design/`, every part in every state, light beside dark, in the gallery (`app/gallery.html`). Look and wording
follow the approved boards, kept outside this repository; where code and a board differ after release, the code wins.

## Principles
- Colour means state: blue downloading, yellow checking, coral held, green in Downloads, grey paused or waiting. A job
  that was rejected, failed or cancelled is grey too, with its state as text. Nothing else is coloured, but for the dot
  of the VPN lock.
- The active filter card is ink (light in the dark theme). A card with a count of 0 is neutral.
- One main action per card, black. The others are see-through on a coloured card. Red is only for the button of a
  dialog that may do harm.
- No captions that explain. A sentence says what is happening to a job, not how the screen works.
- Light and dark follow Windows. There is no switch.
- Font is Bricolage Grotesque Variable from the npm package, never a web URL.
- A long name ends in an ellipsis in a list and wraps in the panel. Names are from strangers: plain text only.
- What cannot act is faded with `--opacity-off`, not hidden. Keyboard focus shows a ring. Reduced motion stops
  movement, never the state change.

## Tokens (`app/src/design/tokens.css`)
Use `var(--name)` outside `app/src/design/`. `light-dark()` holds both themes in one list.

| Role | Tokens |
|---|---|
| Grounds | `--page`, `--surface` (white cards, header buttons), `--neutral` (chosen row, quiet button), `--track` (bar, idle card) |
| Text | `--ink`, `--ink-soft`, `--ink-inverse` (on an ink ground) |
| Job states, same in both themes | `--state-downloading`, `--state-checking`, `--state-held`, `--state-done`; on them `--ink-on-state`, `--ink-on-action` |
| Over a coloured card | `--surface-wash`, `--surface-wash-idle` (thinner in dark), `--curve-fill`, `--divider` |
| VPN lock | `--connected`, `--disconnected` |
| Dialog | `--scrim` (over the window), `--shadow` |
| Button that may do harm | `--danger` |
| Keyboard focus | `--focus-ring` |
| Type | `--font-app`; `--text-label` 14, `--text-name` 15, `--text-title` 22, `--text-drop` 28, `--text-count` 32, `--text-display` 36 px; `--weight-text` 500, `--weight-action` 600, `--weight-label` 700, `--weight-title` 800 |
| Corners | `--radius-bar` 4, `--radius-mark` 9, `--radius-graph` 10, `--radius-row` 12, `--radius-group` 14, `--radius-filter` 16, `--radius-card` 20 px, `--radius-pill` |
| Window layout | `--pad-window` 16, `--pad-window-top` 8, `--size-header` 44, `--size-setting` 46, `--width-panel` 380 px |
| Spacing | `--gap-hair` 2, `--gap-rows` 4, `--gap-text` 5, `--gap-buttons` 6, `--gap-tight` 8, `--gap-wide` 12, `--gap-header` 14, `--gap-card` 16 px |
| Other | `--opacity-off`, `--motion-slide` (0 ms under reduced motion) |

The sizes of a part stay in its CSS; they become a token when a second file needs them.

## Job tones
`job-tone.ts` names them (`downloading`, `checking`, `held`, `done`, `idle`) and their icons; `job-tone.css` gives their
colours. On a state colour text is `--ink-on-state` in both themes; on `idle` it is `--ink`. A part inside a job's card
takes these colours by itself.

## Parts (`app/src/design/`)
One file per part, its CSS in a file of the same name.

| Job | Part | Main props |
|---|---|---|
| Icon of the main screen | `Icon` | `name` (`IconName`, list in `icon.tsx`), `size` |
| Action with text | `Button` | `tone`: black, white, quiet, red; `button`'s own, such as `disabled` |
| Action with only an icon | `IconButton` | `icon`, `label`; `size`: small for the window's buttons |
| Box that stacks content | `Card` | `tone`: surface (white), wash (box on a coloured card), divided (under a line on a coloured card), a job tone (the job's card) |
| Title | `Heading` | `level`: page, title (a job's name, wraps), section |
| How far a download is | `ProgressBar` | `label`, `tone`, `value` 0 to 1; without it, waiting |
| A sentence about a job | `Notice` | `children`; `title` puts it in a box; `tone`: soft, held (a warning on coral); with a title, done, held, plain: a result box on white |
| What holds everything up | `NoticeBar` | `icon`, `title`, `text`, `label` and `onPick` of its action, `disabled` |
| A question or form over the window | `Dialog` | `title`, `size`: small 520, medium 560, large 600, xlarge 620 px; `onClose` (Escape), `locked`, `children`, `note` (left of the buttons), `actions` |
| A job's state as a square | `StateIcon` | `tone`; `icon`: list while waiting, close when over |
| Filter over the list | `FilterCard` | `label`, `count`, `tone` (idle is the white card for All), `icon`, `on`, `onPick` |
| A job in the list | `JobRow` | `name`, `tone`, `icon`, `text`, `strong`, `time`, `progress`, `selected`, `onPick` |
| Large number with unit | `Figure` | `value`, `unit` |
| Speed of the last five minutes | `SpeedCurve` | `samples` (bytes per second, oldest first) |
| The gate's checks | `Checkpoint` | `steps`: `name`, `state` (open, running, passed, failed), `word` |
| Files with sizes | `FileList` | `files`: `name` (unique in a job), `size` as text |
| State of the VPN lock | `StatusLine` | `tone`: connected, disconnected, off; `text` |
| The list with nothing in it | `EmptyArea` | `label`, `title`, `hint`, `onPick` (a click anywhere) |
| Over the window while a file is dragged onto it | `DropArea` | `title`, `name`, `inPlace` (fills its container, for the gallery) |
| A line of text | `TextField` | `label`, `captioned` (the label shows above), `value`, `placeholder`, `onChange` (without it read-only), `onEnter`, `focused` |
| One of a list to choose | `PickRow` | `icon`, `name`, `text` at the right (a long one wraps), `selected`, `tone` of the mark while selected: done, idle, else blue; `onPick` |
| A file or a choice to tick | `TickRow` | `name`, `badge` (warning), `note` (neutral badge), `size` as text, `on`, `onFlip`; without `size`, a sentence that wraps |
| A number of a setting | `Stepper` | `label`, `value` as text, `invalid`, `disabled`, `onChange`, `onStep` (buttons and arrow keys), `onLeave` |
| A setting that is on or off | `Switch` | `label`, `on`, `disabled`, `onFlip` |
| The card beside the tray icon | `Panel` | `title`, `aside` (a figure), `children`, `actions` (the main one first) |
| A running download in little room | `TransferRow` | `name`, `time`, `progress` 0 to 1 |

Not parts: `base.css` (page ground, font, focus ring; each part imports it), `class-names.ts`, `job-tone.ts`,
`speed-curve-path.ts`.

## Adding a part
1. Write `app/src/design/<name>.tsx` with `<name>.css`. Export one capitalised component, classes `ui-<name>`. Import
   `base.css`. Colours, fonts and shared sizes come from tokens.
2. Add every state to a file of `app/src/gallery/` (`controls`, `boxes`, `jobs`, `fields`) and register it in
   `app/src/gallery/parts.ts`.
3. Run `pnpm --dir app test`: `parts.test.ts` fails when a part exported from `design/` has no gallery section, or a
   section has no part.
4. Look at it in light and dark: `pnpm --dir app gallery`, then `gallery.html?section=<Name>`.
5. Add the part to the table above.

## Do
- Compose screens from parts. CSS beside a screen is layout only.
- Extend a part when it needs a new state or look, and show that in the gallery first.
- Use a token for every colour, font, length and motion time outside `design/`.

## Do not
- No raw `<button>`, `<input>`, `<select>`, `<textarea>`, `<dialog>` or `<progress>` in a screen.
- No ignore comments for `check:design`. A needed value becomes a token.
- No second copy of a part, and no screen CSS that reaches into a part's `ui-` classes.
- No generic AI look: no purple gradients, no glass blur, no emoji as icons.
- No Storybook, no CSS framework, no token build step.

## Checks
- `pnpm --dir app check:design` (run by `bash scripts/check-app.sh`): everywhere outside `design/` it finds colour
  literals, `font-size`, `font-family` and `ui-` selectors in CSS. Outside `design/` and `gallery/` it also finds `px`,
  `rem` and `em` lengths (bare numbers in a TSX style count) and raw controls. Tests:
  `app/scripts/check-design.test.mjs`.
- `pnpm --dir app test`: includes the gallery coverage test.
