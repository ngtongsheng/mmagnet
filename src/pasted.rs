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

/// Whether the text is an https link to a .torrent file. The worker fetches it: no client opens a connection.
pub fn torrent_link(text: &str) -> bool {
    https_address(text).is_some_and(names_torrent)
}

/// Whether the text is an https link to anything else, which is a file to download. The worker asks for it.
pub fn web_link(text: &str) -> bool {
    https_address(text).is_some_and(|address| !address.starts_with('/') && !names_torrent(address))
}

/// Host and path of an https link.
fn https_address(text: &str) -> Option<&str> {
    const HTTPS: &str = "https://";
    let (scheme, rest) = text.split_at_checked(HTTPS.len())?;
    let address = rest.split(['?', '#']).next()?;
    let is_link = scheme.eq_ignore_ascii_case(HTTPS)
        && !text.contains(|c: char| c.is_whitespace() || c.is_control());
    (is_link && !address.is_empty()).then_some(address)
}

fn names_torrent(address: &str) -> bool {
    address
        .split_once('/')
        .is_some_and(|(_, path)| path.to_ascii_lowercase().ends_with(".torrent"))
}

/// A SHA-256 as sites write it, in the form the worker compares: 64 hex characters in lower case.
pub fn sha256(text: &str) -> Option<String> {
    const LABEL: &str = "sha256:";
    let text = text.trim().to_ascii_lowercase();
    let hash = text.strip_prefix(LABEL).unwrap_or(&text).trim();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_owned())
}

/// Without the quotes that Explorer's "Copy as path" puts around a path.
pub fn unquoted(text: &str) -> &str {
    text.trim().trim_matches('"').trim()
}

/// What a paste names: a magnet link, a link to a .torrent file, or the full path of one. All but the link to a file
/// are for `Source::read`.
pub fn read(text: &str) -> Result<PathBuf, &'static str> {
    let text = unquoted(text);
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
    if torrent_link(text) {
        return Ok(PathBuf::from(text));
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
