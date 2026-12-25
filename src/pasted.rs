//! Text that the user pasted or typed into a place that adds a download. A paste can be anything that was on the
//! clipboard, so it is taken only in the forms below, and a refusal never quotes it.

use std::path::PathBuf;

const SCHEME: &str = "magnet:";
pub const REFUSED: &str = "only magnet links and .torrent files are taken";

/// The magnet link that the text is, in any case, or stands for as an info hash of 40 hex or 32 base32 characters.
pub fn link(text: &str) -> Option<String> {
    if let Some((scheme, rest)) = text.split_at_checked(SCHEME.len())
        && scheme.eq_ignore_ascii_case(SCHEME)
    {
        return Some(format!("{SCHEME}{rest}"));
    }
    let hash = match text.len() {
        40 if text.bytes().all(|b| b.is_ascii_hexdigit()) => text.to_owned(),
        // The link's parser reads base32 in capitals only.
        32 if text
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || matches!(b, b'2'..=b'7')) =>
        {
            text.to_ascii_uppercase()
        }
        _ => return None,
    };
    Some(format!("{SCHEME}?xt=urn:btih:{hash}"))
}

/// What to hand to `Source::read` for a paste: a magnet link, or the full path of a .torrent file.
pub fn read(text: &str) -> Result<PathBuf, &'static str> {
    // Explorer's "Copy as path" puts quotes around it.
    let text = text.trim().trim_matches('"').trim();
    if text.contains(|c: char| c == '"' || c.is_control()) {
        return Err(REFUSED);
    }
    if let Some(link) = link(text) {
        // A second link would be taken as part of the first.
        let one = !link[SCHEME.len()..].to_ascii_lowercase().contains(SCHEME);
        return if one {
            Ok(PathBuf::from(link))
        } else {
            Err(REFUSED)
        };
    }
    let path = PathBuf::from(text);
    let torrent = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent"));
    // Opening a path on another computer would sign in there, outside the VPN lock.
    let separator = |b: &u8| matches!(b, b'\\' | b'/');
    let remote = text
        .as_bytes()
        .iter()
        .take(2)
        .filter(|b| separator(b))
        .count()
        == 2;
    if torrent && path.is_absolute() && !remote {
        Ok(path)
    } else {
        Err(REFUSED)
    }
}

#[cfg(test)]
mod tests;
