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
