use super::*;

const HEX: &str = "0123456789abcdef0123456789ABCDEF01234567";
const BASE32: &str = "abcdefghijklmnopqrstuvwxyz234567";

fn full_path() -> String {
    let folder = std::env::temp_dir().join("Some Folder");
    folder.join("A b.TORRENT").display().to_string()
}

#[test]
fn each_form_is_taken_with_quotes_spaces_and_capitals() {
    let hex_link = format!("magnet:?xt=urn:btih:{HEX}");
    let base32_link = format!("magnet:?xt=urn:btih:{}", BASE32.to_ascii_uppercase());
    let path = full_path();
    for (form, taken) in [
        (
            "magnet:?xt=urn:btih:aa&dn=Ok",
            "magnet:?xt=urn:btih:aa&dn=Ok",
        ),
        ("MaGnEt:?xt=urn:btih:AA", "magnet:?xt=urn:btih:AA"),
        (HEX, hex_link.as_str()),
        (BASE32, base32_link.as_str()),
        (path.as_str(), path.as_str()),
    ] {
        for pasted in [
            form.to_owned(),
            format!("  {form}\r\n"),
            format!("\"{form}\""),
            format!(" \" {form} \" "),
        ] {
            assert_eq!(read(&pasted), Ok(PathBuf::from(taken)), "{pasted:?}");
        }
    }
}

#[test]
fn hostile_text_is_refused_without_quoting_it() {
    let two = "magnet:?xt=urn:btih:aa magnet:?xt=urn:btih:bb";
    for text in [
        "",
        "   ",
        "magnet:?x\u{1b}[2J",
        "magnet:?x\0",
        "magnet:?x=1\nmagnet:?x=2",
        "magnet:?x\tb",
        "magnet:?x\" --json",
        two,
        "MAGNET:?xt=urn:btih:aaMAGNET:?b",
        r"\\evil\share\a.torrent",
        "//evil/share/a.torrent",
        r"\/evil\share\a.torrent",
        r"\\?\UNC\evil\share\a.torrent",
        &HEX[1..],
        &format!("{HEX}0"),
        &format!("{}1", &BASE32[1..]),
        "a.torrent",
        r"folder\a.torrent",
        r"C:a.torrent",
        r"C:\a.exe",
        "http://example.com/a.torrent",
        "a sentence with d and q in it",
    ] {
        assert_eq!(read(text), Err(REFUSED), "{text:?}");
    }
}

#[test]
fn an_https_link_to_a_torrent_file_is_taken() {
    for link in [
        "https://example.org/a.torrent",
        "HTTPS://example.org/dir/A.Torrent?key=1#x",
    ] {
        assert!(torrent_link(link), "{link}");
        assert_eq!(read(link), Ok(PathBuf::from(link)));
    }
    for text in [
        "http://example.org/a.torrent",
        "https://example.torrent",
        "https://example.org/a.iso?b=.torrent",
        "https://example.org/a.torrent https://example.org/b.torrent",
    ] {
        assert!(!torrent_link(text), "{text}");
        assert_eq!(read(text), Err(REFUSED), "{text}");
    }
}

#[test]
fn any_other_https_link_is_a_web_link() {
    for link in [
        "https://example.org/a.iso?b=.torrent",
        "HTTPS://example.org",
        "https://example.torrent",
    ] {
        assert!(web_link(link) && !torrent_link(link), "{link}");
    }
    for text in [
        "http://example.org/a.iso",
        "https://",
        "https:///a.iso",
        "https://example.org/a.torrent?key=1",
        "https://example.org/a b.iso",
        "magnet:?xt=urn:btih:aa",
    ] {
        assert!(!web_link(text), "{text}");
    }
}

#[test]
fn a_sha256_is_taken_as_sites_write_it() {
    let hash = "0123456789abcdef".repeat(4);
    for text in [
        hash.clone(),
        format!(" SHA256: {} \n", hash.to_uppercase()),
        format!("sha256:{hash}"),
    ] {
        assert_eq!(sha256(&text), Some(hash.clone()), "{text:?}");
    }
    for text in [
        "",
        "sha256:",
        &hash[1..],
        &format!("{hash}0"),
        &"g".repeat(64),
    ] {
        assert_eq!(sha256(text), None, "{text:?}");
    }
}
