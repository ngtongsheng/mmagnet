use super::*;

/// The text with `|` where the caret is.
fn marked(field: &Field) -> String {
    let (before, after) = field.text.split_at(field.caret);
    format!("{before}|{after}")
}

fn moved(field: &mut Field, to: Caret, steps: usize) {
    for _ in 0..steps {
        field.move_caret(to);
    }
}

#[test]
fn edits_happen_at_the_caret_in_the_middle_and_at_both_ends() {
    let mut field = Field::new("abcd".to_owned());
    field.erase_ahead();
    assert_eq!(marked(&field), "abcd|");
    field.erase();
    field.insert('e');
    assert_eq!(marked(&field), "abce|");

    moved(&mut field, Caret::Left, 2);
    field.insert('x');
    assert_eq!(marked(&field), "abx|ce");
    field.erase();
    field.erase_ahead();
    assert_eq!(marked(&field), "ab|e");

    field.move_caret(Caret::Home);
    field.erase();
    assert_eq!(marked(&field), "|abe");
    field.erase_ahead();
    field.insert('z');
    assert_eq!(marked(&field), "z|be");
    field.move_caret(Caret::End);
    assert_eq!(marked(&field), "zbe|");
}

#[test]
fn the_caret_stops_at_the_ends_and_never_splits_a_character() {
    let mut field = Field::new("é映🎬".to_owned());
    field.move_caret(Caret::Right);
    assert_eq!(marked(&field), "é映🎬|");
    moved(&mut field, Caret::Left, 2);
    assert_eq!(marked(&field), "é|映🎬");
    field.insert('ü');
    assert_eq!(marked(&field), "éü|映🎬");
    field.erase_ahead();
    field.erase();
    assert_eq!(marked(&field), "é|🎬");
    moved(&mut field, Caret::Left, 5);
    assert_eq!(marked(&field), "|é🎬");
    moved(&mut field, Caret::Right, 5);
    assert_eq!(marked(&field), "é🎬|");
}

fn typed(text: &str) -> Field {
    let mut field = Field::new(String::new());
    for c in text.chars() {
        field.insert(c);
    }
    field
}

#[test]
fn quotes_around_the_whole_field_are_removed_at_once() {
    assert_eq!(marked(&typed("\"C:\\a b.torrent\"")), "C:\\a b.torrent|");
    assert_eq!(marked(&typed("  \"é\"")), "  é|");
    assert_eq!(marked(&typed("\"")), "\"|");
    assert_eq!(marked(&typed("say \"a\"")), "say \"a\"|");

    // The last quote to arrive can be the first one, or an edit can leave the two at the ends.
    let mut field = typed("a\"");
    field.move_caret(Caret::Home);
    field.insert('"');
    assert_eq!(marked(&field), "|a");
    let mut field = typed("x\"a\"");
    field.move_caret(Caret::Home);
    field.erase_ahead();
    assert_eq!(marked(&field), "|a");
    let mut field = typed("\"ab");
    moved(&mut field, Caret::Left, 1);
    field.move_caret(Caret::End);
    field.insert('"');
    field.insert(' ');
    assert_eq!(marked(&field), "ab |");
}

#[test]
fn a_long_text_shows_the_part_around_the_caret() {
    let window = |field: &Field| field.window(6);
    let shown = |before: &str, after: &str| (before.to_owned(), after.to_owned());
    let mut field = Field::new("0123456789".to_owned());
    assert_eq!(window(&field), shown("456789", ""));
    moved(&mut field, Caret::Left, 2);
    assert_eq!(window(&field), shown("4567", "89"));
    moved(&mut field, Caret::Left, 3);
    assert_eq!(window(&field), shown("234", "567"));
    moved(&mut field, Caret::Left, 4);
    assert_eq!(window(&field), shown("0", "12345"));
    field.move_caret(Caret::Home);
    assert_eq!(window(&field), shown("", "012345"));

    // A wide character takes two columns and is not cut in half.
    let mut field = Field::new("映画映画映画".to_owned());
    moved(&mut field, Caret::Left, 3);
    assert_eq!(field.window(7), shown("画映", "画"));
    assert_eq!(field.window(1), shown("", ""));
}
