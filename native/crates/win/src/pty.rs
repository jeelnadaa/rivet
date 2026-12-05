//! A shell running under a Windows pseudo console (ConPTY), for Rivet's built-in terminal.

use crate::wide;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Console::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;

pub struct Pty {
    hpc: HPCON,
    input: std::fs::File,
    process: HANDLE,
}

unsafe impl Send for Pty {}

const PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE: usize = 0x0002_0016;

impl Pty {
    /// Start `cmdline` in `cwd` on a `cols` x `rows` console. `on_output` gets everything the
    /// console writes, on a background thread, and `None` once the shell exits.
    pub fn spawn(cmdline: &str, cwd: &str, cols: u16, rows: u16, on_output: impl Fn(Option<Vec<u8>>) + Send + 'static) -> windows::core::Result<Pty> {
        unsafe {
            let (mut in_read, mut in_write, mut out_read, mut out_write) = (HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default());
            CreatePipe(&mut in_read, &mut in_write, None, 0)?;
            CreatePipe(&mut out_read, &mut out_write, None, 0)?;
            let hpc = CreatePseudoConsole(COORD { X: cols as i16, Y: rows as i16 }, in_read, out_write, 0)?;
            // The console owns its ends now.
            let _ = CloseHandle(in_read);
            let _ = CloseHandle(out_write);

            let mut size = 0usize;
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
            let mut buf = vec![0u8; size];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr() as *mut _);
            InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
            UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, Some(hpc.0 as *const _), std::mem::size_of::<HPCON>(), None, None)?;
            let mut si = STARTUPINFOEXW::default();
            si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
            si.lpAttributeList = list;
            let mut pi = PROCESS_INFORMATION::default();
            let mut cmd = wide(cmdline);
            let dir = wide(cwd);
            let r = CreateProcessW(PCWSTR::null(), Some(PWSTR(cmd.as_mut_ptr())), None, None, false, EXTENDED_STARTUPINFO_PRESENT, None, PCWSTR(dir.as_ptr()), &si.StartupInfo, &mut pi);
            DeleteProcThreadAttributeList(list);
            if let Err(e) = r {
                ClosePseudoConsole(hpc);
                let _ = CloseHandle(in_write);
                let _ = CloseHandle(out_read);
                return Err(e);
            }
            let _ = CloseHandle(pi.hThread);
            let mut out = std::fs::File::from_raw_handle(out_read.0 as _);
            std::thread::Builder::new()
                .name("rivet-pty".into())
                .spawn(move || {
                    let mut buf = vec![0u8; 16 * 1024];
                    loop {
                        match out.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => on_output(Some(buf[..n].to_vec())),
                        }
                    }
                    on_output(None);
                })
                .ok();
            Ok(Pty { hpc, input: std::fs::File::from_raw_handle(in_write.0 as _), process: pi.hProcess })
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        let _ = self.input.write_all(bytes);
        let _ = self.input.flush();
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        unsafe {
            let _ = ResizePseudoConsole(self.hpc, COORD { X: cols.max(2) as i16, Y: rows.max(2) as i16 });
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        unsafe {
            // Closing the console ends the shell and lets the reader thread finish.
            ClosePseudoConsole(self.hpc);
            let _ = TerminateProcess(self.process, 0);
            let _ = CloseHandle(self.process);
        }
    }
}

/// The shell for the built-in terminal: PowerShell 7 if installed, else Windows PowerShell,
/// else cmd.
pub fn default_shell() -> String {
    for c in ["pwsh.exe", "powershell.exe"] {
        let found = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(c).exists())).unwrap_or(false);
        if found {
            return format!("{c} -NoLogo");
        }
    }
    "cmd.exe".into()
}
