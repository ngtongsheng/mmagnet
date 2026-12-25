//! A paste outside a text field, which a Windows terminal sends as single keys.

use super::super::super::fixtures::{job, listing};
use super::*;

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

/// The events of a paste or of typing that is all waiting at once, with a release after each key.
fn keys(text: &str) -> VecDeque<Event> {
    text.chars()
        .flat_map(|c| {
            let code = if c == '\n' {
                KeyCode::Enter
            } else {
                KeyCode::Char(c)
            };
            let release = KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Release);
            [KeyEvent::from(code), release].map(Event::Key)
        })
        .collect()
}

/// Rounds of the event loop until nothing is waiting.
fn arrive(app: &mut App, mut waiting: VecDeque<Event>) -> Vec<Request> {
    let mut sent = Vec::new();
    loop {
        read(
            app,
            &mut Regions::default(),
            Instant::now(),
            Duration::ZERO,
            |_| Ok(waiting.pop_front()),
            |request| sent.push(request),
        )
        .expect("input");
        if waiting.is_empty() && app.typed_ahead.is_empty() {
            return sent;
        }
    }
}

fn queue() -> App {
    listing(vec![job("1", "Show", JobState::Downloading, Vec::new())])
}

#[test]
fn a_pasted_link_opens_the_picker_as_typing_it_would() {
    let link = format!("magnet:?xt=urn:btih:{HASH}");
    // Its letters include keys of the queue: a, d, p, s.
    for text in [link.clone(), HASH.to_owned(), format!("\"{link}\"\n")] {
        let mut app = queue();
        let source = Source::Magnet(link.clone());
        assert_eq!(
            arrive(&mut app, keys(&text)),
            [Request::Preview { source }],
            "{text:?}"
        );
        assert!(matches!(app.screen, Screen::Loading { .. }));
    }
}

#[test]
fn a_pasted_sentence_presses_no_key_and_is_refused() {
    let mut app = queue();
    let sent = arrive(&mut app, keys("please do not quit, q and d\nand s, v"));
    assert_eq!(sent, []);
    assert!(!app.quit && !app.asking());
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(app.notice.as_deref(), Some(mmagnet::pasted::REFUSED));
}

#[test]
fn a_pasted_web_link_says_where_it_is_taken() {
    let mut app = queue();
    assert_eq!(arrive(&mut app, keys("https://example.org/a.srt")), []);
    assert!(matches!(app.screen, Screen::Queue));
    let notice = app.notice.as_deref();
    assert_eq!(notice, Some("use Magnet or `mmagnet add` for web links"));
}

#[test]
fn a_paste_does_not_answer_a_question() {
    let mut app = asking();
    assert_eq!(arrive(&mut app, keys("yes yes yes yes yes yes\n")), []);
    assert!(app.asking());
}

#[test]
fn single_fast_keys_still_work() {
    let mut app = queue();
    assert_eq!(arrive(&mut app, keys("jkd")), []);
    assert!(app.asking());

    let mut app = queue();
    arrive(&mut app, keys("q"));
    assert!(app.quit);
}
