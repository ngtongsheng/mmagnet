# Decisions

Behaviour decisions made during loops. Plan-level decisions live with the loop plans, outside this repo.

## 2026-12-22 · task 01 · keep Magika, although it cannot name avi or ass
Magika 1.1.0 builds and runs on Windows and names mp4, mkv, srt and executables correctly, so the `infer` fallback
is not taken (`infer` has no subtitle detection at all). Its model has no `avi` or `ass` label: real AVI files come out
as `wav` and ASS files as `csv`. Both are on the default allowlist, so the gate needs an extra check for those two
extensions. Proposed for the gate task: require the container header (`RIFF....AVI ` for avi, `[Script Info]` for
ass) on top of the Magika label.

## 2026-12-22 · task 01 · ort without `copy-dylibs`
`ort` 2.0.0-rc.12 (pinned by magika 1.1.0) has a build script that assumes cargo's old build directory layout and
panics on cargo 1.100 when copying DLLs. ONNX Runtime is linked statically, so the feature is not needed.

## 2026-12-22 · task 03 · what counts as a clean Defender scan
MpCmdRun exits 0 for a clean file, but also for a file it could not open (`... was skipped.`), and exits 2 both for a
threat and for a failed scan (`CmdTool: Failed with hr = ...`). Clean therefore needs exit code 0 and a last line
`Scanning <path> found no threats.` A threat is `found <n> threats.` or the `LIST OF DETECTED THREATS` block; those
formats were read from the templates inside MpCmdRun.exe, because no malware sample is ever written to disk.
Exit 2 counts as a failed scan only if a line starts with `CmdTool: Failed with hr = `. Any other exit 2 is a threat, so
a detection in a changed or localised format can never be released as `unscanned`.

## 2026-12-22 · task 03 · gate order and extra held reason
- The scan runs first and always, so a file held for its extension or type is known to be scanned before the user
  releases it. A threat outranks every other reason.
- `not-moved` was added to the held reasons: the file passed, but could not be marked or moved (destination exists,
  no Mark of the Web, link in the path). It can be released, which tries the move again.
- Links and junctions are refused below the quarantine job folder (included) and below the output folder. The
  output folder itself may be a junction, because users relocate Downloads that way.
- Moving uses a hard link plus delete, which never replaces an existing file. Across volumes it copies.
- Extensions other than avi and ass must be listed by Magika for the detected type, so an extension Magika does not
  know is always held as `type-mismatch`.
