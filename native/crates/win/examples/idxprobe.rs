//! Probe the Windows Search index: `cargo run -p rivet-win --example idxprobe -- <folder> <query>`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let q = rivet_core::query::Query::parse(&a[1], rivet_win::now_filetime());
    let (tx, rx) = std::sync::mpsc::channel();
    let t = std::time::Instant::now();
    let ok = rivet_win::index::run(&a[0], &q, true, Default::default(), Default::default(), tx);
    println!("indexed={} ran={ok} in {:?}", rivet_win::index::indexed(&a[0]), t.elapsed());
    for e in rx {
        if let rivet_win::search::Event::Batch(b) = e {
            for i in b.iter().take(10) {
                println!("  {}", i.path);
            }
        }
    }
}
