// Times a copy, a same-drive move and a permanent delete of one folder with Rivet's engine
// and with IFileOperation (RIVET_SHELL_COPY forces the Shell).
use rivet_win::fileop::{run, Kind, Request};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (src, work) = (&a[0], &a[1]);
    rivet_win::com_init_sta();
    for shell in [false, true] {
        if shell {
            std::env::set_var("RIVET_SHELL_COPY", "1");
        }
        let name = if shell { "shell" } else { "rivet" };
        let dst = format!(r"{work}\{name}");
        let moved = format!(r"{work}\{name}-moved");
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::create_dir_all(&moved).unwrap();
        let req = |kind, s: String, d: Option<String>| Request { kind, sources: vec![s], dest: d, hwnd: 0, rename_on_collision: false };
        let leaf = src.rsplit(char::from(92)).next().unwrap();
        let t = std::time::Instant::now();
        let o = run(&req(Kind::Copy, src.clone(), Some(dst.clone())), Default::default());
        let c = t.elapsed();
        let t = std::time::Instant::now();
        let o2 = run(&req(Kind::Move, format!(r"{dst}\{leaf}"), Some(moved.clone())), Default::default());
        let m = t.elapsed();
        let t = std::time::Instant::now();
        let o3 = run(&req(Kind::Delete, format!(r"{moved}\{leaf}"), None), Default::default());
        let d = t.elapsed();
        println!("{name}: copy {c:?} ({} ok, {} failed), move {m:?} ({}), delete {d:?} ({})", o.completed.len(), o.failed.len(), o2.completed.len(), o3.completed.len());
    }
}
