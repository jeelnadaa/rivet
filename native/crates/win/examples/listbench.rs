// Times raw enumeration against Rivet's list() for one folder.
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::*;
fn main() {
    let dir = std::env::args().nth(1).expect("folder");
    for _ in 0..3 {
        let t = std::time::Instant::now();
        let pat: Vec<u16> = format!(r"{dir}\*").encode_utf16().chain([0]).collect();
        let mut fd = WIN32_FIND_DATAW::default();
        let h = unsafe { FindFirstFileExW(PCWSTR(pat.as_ptr()), FindExInfoBasic, &mut fd as *mut _ as *mut _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) }.unwrap();
        let mut n = 0;
        while unsafe { FindNextFileW(h, &mut fd) }.is_ok() {
            n += 1;
        }
        unsafe { let _ = FindClose(h); }
        let raw = t.elapsed();
        let t = std::time::Instant::now();
        let dw: Vec<u16> = dir.encode_utf16().chain([0]).collect();
        let h = unsafe { CreateFileW(PCWSTR(dw.as_ptr()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }.unwrap();
        let mut buf = vec![0u64; 1 << 17]; // 1 MiB
        let mut m = 0;
        let mut class = FileFullDirectoryRestartInfo;
        loop {
            let ok = unsafe { GetFileInformationByHandleEx(h, class, buf.as_mut_ptr() as *mut _, (buf.len() * 8) as u32) };
            class = FileFullDirectoryInfo;
            if ok.is_err() { break; }
            let mut off = 0usize;
            loop {
                let e = unsafe { &*((buf.as_ptr() as *const u8).add(off) as *const FILE_FULL_DIR_INFO) };
                m += 1;
                if e.NextEntryOffset == 0 { break; }
                off += e.NextEntryOffset as usize;
            }
        }
        unsafe { let _ = windows::Win32::Foundation::CloseHandle(h); }
        println!("bulk {m} in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let items = rivet_win::fs::list(&dir, rivet_win::fs::Filter { hidden: true, protected: true }).unwrap();
        let full = t.elapsed();
        let t = std::time::Instant::now();
        let mut tn = 0;
        for i in &items { tn += rivet_win::shell::type_name(i).len(); }
        println!("raw {n} in {raw:?}; list {} in {full:?}; type names {:?} ({tn})", items.len(), t.elapsed());
    }
}
