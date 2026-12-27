# Release

A release is made when the owner asks for one. It is a tag and a GitHub release with notes and no program files.

## Commands
Run them in this order. Stop at the first one that fails.

1. Version: set the same number in `Cargo.toml` and twice in `app/src-tauri/Cargo.toml` (the app's own and that of the
   `mmagnet` dependency), then run `cargo update --workspace` for `Cargo.lock`.
2. Changelog: `uvx git-cliff@2.14.2 --tag v1.2.3 -o CHANGELOG.md`, then commit and push it with the version.
3. Checks: `bash scripts/check.sh` and `bash scripts/audit.sh`.
4. Smoke test: `bash scripts/smoke.sh`.
5. Manual list below, when the change touches one of its checks.
6. Tag: merge `dev` into `main`, push, then `git tag -a v1.2.3 -m "v1.2.3" origin/main` and `git push origin v1.2.3`.
   Then publish the notes, with no files: `gh release create v1.2.3 --verify-tag --title v1.2.3 --notes-file <file>`.
7. Install: nothing is built for others. `bash scripts/install.sh` installs the tagged version on this computer.

A pushed tag is never moved or reused; a fix gets the next patch version.

## Manual list
At most 10 checks that need ears, eyes or hardware; everything else belongs in `scripts/check.sh` or the smoke test. A person does
them. A release waits for a check only when the change since the last tag touches its files; the release notes name the checks
that were skipped.

| # | Do | Expect | Files |
|---|---|---|---|
| 1 | With links enabled, click a magnet link in a browser and double-click a .torrent file | The file list opens in Magnet; nothing is queued before the download button | `src/links.rs`, `src/open.rs`, `src/registry.rs`, `src/desktop_app.rs`, `app/src-tauri/src/clicked.rs` |
| 2 | Let a download finish and click its Windows notification | The notification shows, and the click opens Magnet on that download | `src/worker/notify.rs`, `app/src-tauri/src/clicked.rs` |
| 3 | Close the window, click the tray icon, then Quit | The window hides, the panel shows what downloads; Quit ends the app and downloads go on | `app/src-tauri/src/tray.rs`, `app/src-tauri/src/lib.rs`, `app/src/tray/`, `app/src/App.tsx`, `app/package.json` |
| 4 | Lock to a real VPN's adapter, run the check, then disconnect the VPN | The check says hidden; jobs wait and say why, and continue when the VPN is back | `src/worker/vpn.rs`, `src/worker/route.rs`, `src/worker/names.rs`, `src/worker/leak_check.rs`, `vendor/` |
| 5 | Finish a download of an allowed file with the real Defender, then open the file's Properties | It passes and reaches Downloads, and Windows says it came from another computer | `src/gate/` |
| 6 | Set Windows to dark and look through the window and the tray panel | Every text and control is readable | `app/src/design/`, `app/src/components/`, `app/src/tray/`, `app/package.json` |
| 7 | Drop one, then three .torrent files from Explorer on the window | The file list opens, for three the review list; nothing is queued | `app/src-tauri/src/paste_drop.rs`, `app/src/use-paste.ts`, `app/src/design/drop-area.tsx` |
| 8 | With keep-awake on, leave a moving download past the PC's sleep time | The PC stays awake while it moves and sleeps again after | `src/worker/awake.rs` |
