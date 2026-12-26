use super::*;
#[test]
fn repeated_close_releases_preview_data_and_keeps_layout() {
    let prefs = crate::prefs::Prefs::default();
    let mut pv = PvWin::new(&prefs);
    pv.grid = false;
    pv.geom = Some([10., 20., 900., 600.]);
    for _ in 0..100 {
        pv.open = true;
        pv.path = Some("sample.zip".into());
        pv.texts.insert("file".into(), ("x".repeat(65536), false));
        pv.dirs_all.push("folder".into());
        let (tx, rx) = std::sync::mpsc::channel();
        pv.search_rx = Some(rx);
        pv.release_archive(&prefs);
        assert!(tx.send(Vec::new()).is_err());
        assert!(!pv.open && pv.path.is_none() && pv.texts.capacity() == 0);
        assert!(pv.dirs_all.is_empty() && !pv.grid);
        assert_eq!(pv.geom, Some([10., 20., 900., 600.]));
    }
}

#[test]
fn grid_fills_available_width_across_column_changes() {
    assert_eq!(grid_metrics(554.).0, 4);
    assert_eq!(grid_metrics(1058. - SIDE_W - PANEL_W).0, 3);
    assert_eq!(grid_metrics(0.).0, 1);
    for w in 300..1800 {
        let (cols, card, step) = grid_metrics(w as f32);
        assert!(card >= 115.99 && step - card >= 7.99);
        let occupied = (cols - 1) as f32 * step + card + 2. * GRID_PAD;
        assert!((occupied - w as f32).abs() < 0.01);
    }
}

#[test]
fn collapse_hides_all_descendants_and_keeps_sibling_branches() {
    let dirs = ["a", "a/b", "a/b/c", "a-d", "a-d/e"].map(str::to_owned);
    let mut open = std::collections::HashSet::from(["", "a/b", "a-d"].map(str::to_owned));
    assert_eq!(
        tree_rows(&dirs, &open),
        vec![
            ("", 0, true),
            ("a", 1, true),
            ("a-d", 1, true),
            ("a-d/e", 2, false)
        ]
    );
    open.insert("a".to_owned());
    assert_eq!(tree_rows(&dirs, &open)[3], ("a/b/c", 3, false));
    open.remove("");
    assert_eq!(tree_rows(&dirs, &open).len(), 1);
}
