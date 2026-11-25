// show-history, insert-history and delete-history on a real pane (psmux
// extensions; tmux has no command that edits a pane's history), and the two
// formats that give their row numbers.

use crate::copy_mode::test_copy_mode_snapshot::{app_with_pane, feed, filled, parked_live_term, view_term};

fn numbers(app: &crate::types::AppState) -> (u64, u64) {
    let s = crate::format::expand_format("#{history_first_line} #{history_end_line}", app);
    let mut it = s.split(' ').map(|n| n.parse::<u64>().expect(&s));
    (it.next().unwrap(), it.next().unwrap())
}

fn rows(app: &mut crate::types::AppState) -> Vec<(u64, String)> {
    crate::copy_mode::show_history(app, None, None, false)
        .expect("show-history")
        .lines()
        .map(|l| {
            let (n, t) = l.split_once('\t').expect(l);
            (n.parse().unwrap(), t.to_string())
        })
        .collect()
}

fn app_with_history() -> crate::types::AppState {
    let app = app_with_pane();
    feed(&view_term(&app), "row", 1, 41);
    app
}

#[test]
fn the_formats_give_the_history_numbers() {
    let app = app_with_history();
    let (first, end) = numbers(&app);
    assert_eq!(first, vt100::HISTORY_LINE_BASE);
    assert_eq!(end - first, filled(&view_term(&app)) as u64);
}

#[test]
fn show_history_numbers_every_row_and_keeps_to_the_range() {
    let mut app = app_with_history();
    let (first, end) = numbers(&app);
    let all = rows(&mut app);
    assert_eq!(all.len() as u64, end - first);
    assert_eq!(all[0], (first, "row 1".to_string()));
    let some = crate::copy_mode::show_history(&mut app, Some(first + 2), Some(first + 3), false).unwrap();
    assert_eq!(some, format!("{}\trow 3\n{}\trow 4\n", first + 2, first + 3));
    // Outside the history: cut to it, or nothing.
    let past = crate::copy_mode::show_history(&mut app, Some(end - 1), Some(end + 50), false).unwrap();
    assert_eq!(past.lines().count(), 1);
    assert_eq!(crate::copy_mode::show_history(&mut app, Some(end), None, false).unwrap(), "");
    let fresh = &mut app_with_pane();
    assert_eq!(crate::copy_mode::show_history(fresh, None, None, false).unwrap(), "");
}

#[test]
fn insert_from_a_named_buffer_and_from_the_newest() {
    let mut app = app_with_history();
    let (first, end) = numbers(&app);
    app.paste_set("hx", "one\ntwo".to_string());
    crate::window_ops::edit_active_pane_history(&mut app, end, 0, true, Some("hx")).unwrap();
    assert_eq!(numbers(&app), (first - 2, end));
    let all = rows(&mut app);
    assert_eq!(all[all.len() - 2..], [(end - 2, "one".to_string()), (end - 1, "two".to_string())]);
    // The older rows moved down by the two: row 4 is first + 1 now.
    let row4 = rows(&mut app).iter().find(|(_, t)| t == "row 4").unwrap().0;
    assert_eq!(row4, first + 1);
    app.paste_add("newest".to_string());
    crate::window_ops::edit_active_pane_history(&mut app, row4, 0, true, None).unwrap();
    let all = rows(&mut app);
    let at = all.iter().position(|(_, t)| t == "newest").unwrap();
    assert_eq!(all[at + 1], (row4, "row 4".to_string()), "row 4 kept its number");
}

#[test]
fn delete_and_replace_keep_the_later_numbers() {
    let mut app = app_with_history();
    let (first, _) = numbers(&app);
    crate::window_ops::edit_active_pane_history(&mut app, first + 1, 2, false, None).unwrap();
    let all = rows(&mut app);
    assert_eq!(all[..2], [(first + 2, "row 1".to_string()), (first + 3, "row 4".to_string())]);
    app.paste_set("r", "ROW 4".to_string());
    crate::window_ops::edit_active_pane_history(&mut app, first + 3, 1, true, Some("r")).unwrap();
    assert_eq!(rows(&mut app)[1], (first + 3, "ROW 4".to_string()));
}

#[test]
fn the_errors() {
    let mut app = app_with_history();
    let (first, end) = numbers(&app);
    let err = crate::window_ops::edit_active_pane_history(&mut app, end, 0, true, None).unwrap_err();
    assert_eq!(err, "no buffers");
    let err = crate::window_ops::edit_active_pane_history(&mut app, end, 0, true, Some("x")).unwrap_err();
    assert_eq!(err, "no buffer x");
    app.paste_set("x", "x".to_string());
    let err = crate::window_ops::edit_active_pane_history(&mut app, first - 1, 0, true, Some("x")).unwrap_err();
    assert_eq!(err, format!("line out of range: {}", first - 1));
    let err = crate::window_ops::edit_active_pane_history(&mut app, end + 1, 1, false, None).unwrap_err();
    assert_eq!(err, format!("line out of range: {}", end + 1));
    app.paste_set("big", "x".repeat(16 * 1024 * 1024 + 1));
    let err = crate::window_ops::edit_active_pane_history(&mut app, end, 0, true, Some("big")).unwrap_err();
    assert!(err.starts_with("buffer too large"), "{err}");
    assert_eq!(numbers(&app), (first, end), "nothing changed");
}

#[test]
fn copy_mode_keeps_its_snapshot_and_the_live_history_gets_the_rows() {
    let mut app = app_with_history();
    let (_, end) = numbers(&app);
    crate::copy_mode::enter_copy_mode(&mut app);
    assert!(parked_live_term(&app).is_some());
    let before = filled(&view_term(&app));
    app.paste_set("c", "in copy mode".to_string());
    crate::window_ops::edit_active_pane_history(&mut app, end, 0, true, Some("c")).unwrap();
    assert_eq!(filled(&view_term(&app)), before, "the snapshot copy mode shows is unchanged");
    assert_eq!(filled(&parked_live_term(&app).unwrap()), before + 1, "the live history has the row");
    crate::copy_mode::exit_copy_mode(&mut app);
    assert_eq!(rows(&mut app).last().map(|(_, t)| t.as_str()), Some("in copy mode"));
}

#[test]
fn show_history_e_keeps_the_colours() {
    let mut app = app_with_history();
    let (_, end) = numbers(&app);
    app.paste_set("red", "\x1b[31mred\x1b[m plain".to_string());
    crate::window_ops::edit_active_pane_history(&mut app, end, 0, true, Some("red")).unwrap();
    let styled = crate::copy_mode::show_history(&mut app, Some(end - 1), Some(end - 1), true).unwrap();
    assert!(styled.starts_with(&format!("{}\t", end - 1)), "{styled:?}");
    assert!(styled.contains("31mred"), "{styled:?}");
}
