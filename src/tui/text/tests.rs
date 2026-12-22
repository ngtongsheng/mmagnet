use super::*;

#[test]
fn text_is_cut_in_the_middle() {
    assert_eq!(fit("short", 5), "short");
    assert_eq!(fit("abcdefgh.exe", 8), "abc….exe");
    // Wide characters take two columns each.
    assert_eq!(fit("映画映画映画.mkv", 9), "映画….mkv");
    assert_eq!(fit("abc", 0), "…");
}
