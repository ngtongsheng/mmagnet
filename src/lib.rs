//! mmagnet: torrent downloads land in quarantine and leave only after checks.

pub mod adapter_kind;
#[cfg(windows)]
pub mod autostart;
pub mod config;
#[cfg(windows)]
pub mod desktop_app;
pub mod disk;
pub mod gate;
pub mod handoff;
pub mod junk;
#[cfg(windows)]
pub mod links;
pub mod open;
pub mod pasted;
#[cfg(windows)]
mod registry;
pub mod safety;
pub mod settings;
pub mod suggestions;
pub mod text;
pub mod worker;

#[cfg(test)]
mod tests {
    // Fails if the prebuilt ONNX Runtime does not link and load on a CI platform.
    #[test]
    fn magika_identifies_content() {
        let mut session = magika::Session::new().expect("magika session");
        let script: &[u8] = b"#!/bin/sh\necho hello\n";
        let file_type = session.identify_content_sync(script).expect("identify");
        assert_eq!(file_type.info().label, "shell");
    }
}
