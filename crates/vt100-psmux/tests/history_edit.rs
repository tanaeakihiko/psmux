// History editing, what psmux's insert-history and delete-history do (a
// psmux extension; tmux has no command that edits a pane's history).  Rows
// are numbered from HISTORY_LINE_BASE; an edit keeps the numbers of the rows
// from the edit point on and of the screen, and moves the older ones.

use vt100_psmux as vt100;

const ROWS: u16 = 5;
const COLS: u16 = 20;

fn parser(lines: usize, limit: usize) -> vt100::Parser {
    let mut p = vt100::Parser::new(ROWS, COLS, limit);
    for i in 1..=lines {
        p.process(format!("line{}\r\n", i).as_bytes());
    }
    p
}

/// The history rows, oldest first, as (number, text).
fn history(p: &mut vt100::Parser) -> Vec<(u64, String)> {
    let first = p.screen().history_first_line();
    let n = p.screen().scrollback_filled();
    let mut out = Vec::new();
    for back in (1..=n).rev() {
        p.screen_mut().set_scrollback(back);
        let text = p.screen().rows(0, COLS).next().unwrap_or_default().trim_end().to_string();
        out.push((first + (n - back) as u64, text));
    }
    p.screen_mut().set_scrollback(0);
    out
}

fn texts(p: &mut vt100::Parser) -> Vec<String> {
    history(p).into_iter().map(|(_, t)| t).collect()
}

#[test]
fn numbers_start_at_the_base_and_stay_with_their_rows() {
    let mut p = parser(10, 100);
    let first = p.screen().history_first_line();
    assert_eq!(first, vt100::HISTORY_LINE_BASE);
    assert_eq!(p.screen().history_end_line(), first + 6);
    assert_eq!(history(&mut p)[0], (first, "line1".to_string()));
    // Rows going past the limit do not renumber the others.
    let mut q = parser(10, 3);
    let h = history(&mut q);
    assert_eq!(h.len(), 3);
    assert_eq!(h[0], (vt100::HISTORY_LINE_BASE + 3, "line4".to_string()));
}

#[test]
fn insert_at_the_end_and_in_the_middle() {
    let mut p = parser(10, 100);
    let screen = p.screen().contents();
    let end = p.screen().history_end_line();
    let first = p.screen().history_first_line();
    p.screen_mut().insert_history(end, 0, "tail a\ntail b\n", 100).unwrap();
    assert_eq!(p.screen().history_end_line(), end, "the screen keeps its number");
    assert_eq!(p.screen().history_first_line(), first - 2, "the older rows move");
    assert_eq!(texts(&mut p)[6..], ["tail a", "tail b"]);
    // Before line3: line3 and later keep their numbers.
    let line3 = history(&mut p).iter().find(|(_, t)| t == "line3").unwrap().0;
    p.screen_mut().insert_history(line3, 0, "mid", 100).unwrap();
    let h = history(&mut p);
    let at = h.iter().position(|(_, t)| t == "mid").unwrap();
    assert_eq!(h[at + 1], (line3, "line3".to_string()));
    assert_eq!(h[at].0, line3 - 1);
    assert_eq!(p.screen().contents(), screen, "the screen is untouched");
}

#[test]
fn delete_and_replace() {
    let mut p = parser(10, 100);
    let h = history(&mut p);
    let line2 = h[1].0;
    p.screen_mut().delete_history(line2, 2).unwrap();
    assert_eq!(texts(&mut p), ["line1", "line4", "line5", "line6"]);
    let line4 = history(&mut p)[1].0;
    assert_eq!(line4, line2 + 2, "line4 kept its number");
    p.screen_mut().insert_history(line4, 1, "LINE4", 100).unwrap();
    assert_eq!(texts(&mut p), ["line1", "LINE4", "line5", "line6"]);
    // A count past the history removes the history only.
    let line5 = history(&mut p)[2].0;
    p.screen_mut().delete_history(line5, 99).unwrap();
    assert_eq!(texts(&mut p), ["line1", "LINE4"]);
    assert!(p.screen().contents().contains("line10"));
}

#[test]
fn out_of_range_is_refused() {
    let mut p = parser(10, 100);
    let first = p.screen().history_first_line();
    let end = p.screen().history_end_line();
    assert!(p.screen_mut().insert_history(first - 1, 0, "x", 100).is_err());
    assert!(p.screen_mut().insert_history(end + 1, 0, "x", 100).is_err());
    assert!(p.screen_mut().delete_history(end, 1).is_ok(), "nothing to delete there, no error");
    assert_eq!(texts(&mut p).len(), 6);
}

#[test]
fn the_limit_holds() {
    let mut p = parser(10, 6);
    let end = p.screen().history_end_line();
    p.screen_mut().insert_history(end, 0, "a\nb\nc", 100).unwrap();
    let t = texts(&mut p);
    assert_eq!(t.len(), 6);
    assert_eq!(t[3..], ["a", "b", "c"]);
    // max_rows bounds one insert, keeping the newest rows.
    let end = p.screen().history_end_line();
    p.screen_mut().insert_history(end, 0, "1\n2\n3\n4", 2).unwrap();
    assert_eq!(texts(&mut p)[4..], ["3", "4"]);
}

#[test]
fn a_long_line_wraps_and_a_wide_character_moves_to_the_next_row() {
    let mut p = parser(10, 100);
    let end = p.screen().history_end_line();
    p.screen_mut().insert_history(end, 0, &format!("{}\n{}あ", "x".repeat(25), "y".repeat(19)), 100).unwrap();
    let t = texts(&mut p);
    assert_eq!(t[6..], ["x".repeat(20), "x".repeat(5), "y".repeat(19), "あ".to_string()]);
}

#[test]
fn sgr_and_links_are_kept_and_other_sequences_left_out() {
    let mut p = parser(10, 100);
    let end = p.screen().history_end_line();
    let text = "\x1b[31mred\x1b[m \x1b]8;;https://example.com/x\x1b\\link\x1b]8;;\x1b\\\x1b[2J\x1b[Hend\x07!";
    p.screen_mut().insert_history(end, 0, text, 100).unwrap();
    assert_eq!(texts(&mut p)[6], "red linkend!");
    assert!(p.screen().contents().contains("line10"), "2J did not reach the screen");
    let n = p.screen().scrollback_filled();
    p.screen_mut().set_scrollback(1);
    let cell = p.screen().cell(0, 0).unwrap().clone();
    assert_eq!(cell.fgcolor(), vt100::Color::Idx(1));
    let link = p.screen().cell(0, 4).unwrap().hyperlink_id();
    assert_eq!(p.screen().hyperlink_uri(link), Some("https://example.com/x"));
    assert_eq!(p.screen().cell(0, 9).unwrap().hyperlink_id(), 0);
    p.screen_mut().set_scrollback(0);
    assert_eq!(n, 7);
}

#[test]
fn each_line_starts_plain() {
    let mut p = parser(10, 100);
    let end = p.screen().history_end_line();
    p.screen_mut().insert_history(end, 0, "\x1b[1mbold\nplain", 100).unwrap();
    p.screen_mut().set_scrollback(1);
    assert!(!p.screen().cell(0, 0).unwrap().bold());
    p.screen_mut().set_scrollback(2);
    assert!(p.screen().cell(0, 0).unwrap().bold());
    p.screen_mut().set_scrollback(0);
}

#[test]
fn on_the_alternate_screen_it_edits_the_normal_screens_history() {
    let mut p = parser(10, 100);
    p.process(b"\x1b[?1049h\x1b[HALT");
    let end = p.screen().history_end_line();
    p.screen_mut().insert_history(end, 0, "added", 100).unwrap();
    assert!(p.screen().alternate_screen());
    assert_eq!(p.screen().contents().trim_end(), "ALT");
    p.process(b"\x1b[?1049l");
    assert_eq!(texts(&mut p).last().map(String::as_str), Some("added"));
}

#[test]
fn a_snapshot_taken_before_keeps_its_history() {
    let mut p = parser(10, 100);
    let mut snap = p.snapshot();
    let end = p.screen().history_end_line();
    p.screen_mut().insert_history(end, 0, "new", 100).unwrap();
    assert_eq!(texts(&mut snap).len(), 6);
    assert_eq!(texts(&mut p).len(), 7);
}

/// An image two cells wide and one high.
const IMAGE: &str = "\x1bPq#0;2;100;0;0#0~~~~~~~~~~~~~~~~~~~~\x1b\\";

#[test]
fn images_move_with_their_rows() {
    let mut p = vt100::Parser::new(ROWS, COLS, 100);
    p.process(format!("a\r\n{}\r\nb\r\nc\r\n", IMAGE).as_bytes());
    for i in 0..10 {
        p.process(format!("x{}\r\n", i).as_bytes());
    }
    let img = p.screen().images()[0].anchor_line;
    let h = history(&mut p);
    let after = h.iter().find(|(n, _)| *n > img).unwrap().0;
    // Inserting after the image moves it down with the older rows.
    p.screen_mut().insert_history(after, 0, "one\ntwo", 100).unwrap();
    assert_eq!(p.screen().images()[0].anchor_line, img - 2);
    // Deleting the image's row removes it.
    p.screen_mut().delete_history(img - 2, 1).unwrap();
    assert!(p.screen().images().is_empty());
}
