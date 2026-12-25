//! What `open` takes, in the command and in the app. A website chooses the argument, so anything but one magnet link or
//! one .torrent file is refused before a file is read or the worker is asked about it.

use std::ffi::OsString;
use std::path::PathBuf;

const SCHEME: &str = "magnet:";

/// What to hand to `Source::read`, or why the arguments are refused. The reason never quotes them.
pub fn check(args: &[OsString]) -> Result<PathBuf, &'static str> {
    // More than one means that the link broke out of the quotes around it.
    let [arg] = args else {
        return Err("refused: open takes exactly one magnet link or .torrent file");
    };
    if let Some((scheme, rest)) = arg.to_str().and_then(|s| s.split_at_checked(SCHEME.len()))
        && scheme.eq_ignore_ascii_case(SCHEME)
    {
        if rest.contains(|c: char| c == '"' || c.is_control()) {
            return Err("refused: the magnet link has a quote or a control character");
        }
        // Lower case is all that `Source` takes for a link.
        return Ok(PathBuf::from(format!("{SCHEME}{rest}")));
    }
    let path = PathBuf::from(arg);
    let torrent = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent"));
    if torrent && path.is_absolute() {
        Ok(path)
    } else {
        Err("refused: not a magnet link or the full path of a .torrent file")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(args: &[&str]) -> Result<PathBuf, &'static str> {
        check(&args.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn a_magnet_link_is_taken_as_text_with_a_lower_case_scheme() {
        for link in [
            "magnet:?xt=urn:btih:aa&dn=ok",
            "magnet:?x & calc %PATH% ^ | whoami",
            "magnet:?x\\",
            "magnet:?x -- worker ",
        ] {
            assert_eq!(checked(&[link]), Ok(PathBuf::from(link)), "{link}");
        }
        assert_eq!(
            checked(&["MAGNET:?xt=urn:btih:AA"]),
            Ok(PathBuf::from("magnet:?xt=urn:btih:AA"))
        );
    }

    #[test]
    fn a_link_with_a_quote_or_a_control_character_is_refused() {
        for link in [
            // How a link that ends in a backslash arrives.
            "magnet:?x\"",
            "magnet:?x\n--json",
            "magnet:?x\r",
            "magnet:?x\0",
            "MAGNET:?x\u{1b}[2J",
        ] {
            assert!(checked(&[link]).is_err(), "{link:?}");
        }
    }

    #[test]
    fn anything_but_exactly_one_argument_is_refused() {
        // What the quotes in the spike's links turned into.
        let cases: [&[&str]; 6] = [
            &[],
            &["magnet:?x", "--json", ""],
            &["magnet:?x", r"\\evil\share\a.torrent"],
            &["magnet:?x", "--", "worker", ""],
            &["magnet:?x", "&", "calc", "&", ""],
            &["magnet:?x", "magnet:?y"],
        ];
        for args in cases {
            assert!(checked(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn a_torrent_file_needs_its_full_path() {
        let folder = std::env::temp_dir().join("Some Folder");
        for name in ["a %1 & b.torrent", "A.TORRENT"] {
            let path = folder.join(name);
            let arg = [path.clone().into_os_string()];
            assert_eq!(check(&arg), Ok(path));
        }
        let program = folder.join("a.exe").display().to_string();
        for arg in [
            "a.torrent",
            r"folder\a.torrent",
            r"C:a.torrent",
            r"C:\a.exe",
            &program,
            "--json",
            "",
            "http://example.com/a.torrent",
        ] {
            assert!(checked(&[arg]).is_err(), "{arg}");
        }
    }
}
