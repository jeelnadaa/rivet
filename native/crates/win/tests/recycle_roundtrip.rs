//! Recycle a temp file, find it in the Recycle Bin by name and original folder, restore it.
//! Touches only a file this test creates.

use rivet_win::fileop::{run, Kind, Progress, Request};
use std::sync::Arc;

#[test]
fn recycle_find_restore() {
    rivet_win::com_init_sta();
    let dir = std::env::temp_dir().join(format!("rivet-rt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir_s = rivet_win::fs::normalize(&dir.to_string_lossy());
    let file = format!("{dir_s}\\roundtrip probe.txt");
    std::fs::write(&file, b"probe").unwrap();
    let req = Request { kind: Kind::Recycle, sources: vec![file.clone()], dest: None, hwnd: 0, rename_on_collision: false };
    let out = run(&req, Arc::new(Progress::default()));
    assert!(out.error.is_none(), "recycle failed: {:?}", out.error);
    assert!(!std::path::Path::new(&file).exists());

    let bin = rivet_win::shell::list_namespace(rivet_win::shell::RECYCLE_BIN).unwrap();
    let mut found = None;
    eprintln!("bin has {} items; sample: {:?}", bin.len(), bin.iter().take(5).map(|i| (&i.name, &i.path)).collect::<Vec<_>>());
    for it in &bin {
        if it.name.to_lowercase().starts_with("roundtrip probe") {
            let origin = it.origin.clone();
            eprintln!("bin item name={:?} path={:?} origin={:?}", it.name, it.path, origin);
            if origin.as_deref().map(|o| o.eq_ignore_ascii_case(&dir_s)).unwrap_or(false) {
                found = Some(it.path.clone());
            }
        }
    }
    let found = found.expect("recycled item not found by name + origin");
    rivet_win::menu::invoke_verb(windows::Win32::Foundation::HWND::default(), &[found], "undelete").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(std::path::Path::new(&file).exists(), "restore did not bring the file back");
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir(&dir);
}
