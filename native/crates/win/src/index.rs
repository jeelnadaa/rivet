//! Windows Search index queries (names and file contents), the provider Explorer's search box
//! uses for indexed locations. Talks to the local `SystemIndex` catalog through OLE DB with
//! Windows Search SQL; nothing leaves the machine.

use crate::fs::Filter;
use crate::search::Event;
use rivet_core::query::Query;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use windows::core::{Interface, GUID, HSTRING, IUnknown};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER};
use windows::Win32::System::Search::*;

/// CLSID_CollatorDataSource ("Search.CollatorDSO").
const COLLATOR: GUID = GUID::from_u128(0x9e175b8b_f52a_11d8_b9a5_505054503030);
/// DBGUID_DEFAULT: the provider's own SQL dialect.
const DIALECT: GUID = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);

/// True when `root` is inside the index's crawl scope.
pub fn indexed(root: &str) -> bool {
    unsafe {
        let Ok(m) = CoCreateInstance::<_, ISearchManager>(&CSearchManager, None, CLSCTX_LOCAL_SERVER) else { return false };
        let Ok(cat) = m.GetCatalog(windows::core::w!("SystemIndex")) else { return false };
        let Ok(scope) = cat.GetCrawlScopeManager() else { return false };
        let mut url = format!("file:///{}", root.replace('\\', "/"));
        if !url.ends_with('/') {
            url.push('/');
        }
        scope.IncludedInCrawlScope(&HSTRING::from(url)).map(|b| b.as_bool()).unwrap_or(false)
    }
}

fn sql_str(s: &str) -> String {
    s.replace('\'', "''")
}

/// Windows Search SQL for the plain words of `query` under `root`.
pub fn build_sql(root: &str, words: &[String], recursive: bool, limit: usize) -> String {
    let scope = format!("file:{}", root.trim_end_matches('\\').replace('\\', "/"));
    let mut sql = format!("SELECT TOP {limit} System.ItemPathDisplay FROM SystemIndex WHERE ");
    if recursive {
        sql.push_str(&format!("SCOPE='{}'", sql_str(&scope)));
    } else {
        sql.push_str(&format!("DIRECTORY='{}'", sql_str(&scope)));
    }
    for w in words {
        let w = sql_str(&w.replace('"', ""));
        // A word matches the file name anywhere, or the indexed contents and properties as a prefix.
        sql.push_str(&format!(" AND (System.FileName LIKE '%{w}%' OR CONTAINS(*, '\"{w}*\"'))"));
    }
    sql
}

/// Run a query and return the matching paths. Must be called on a thread with COM initialised.
pub fn query_paths(sql: &str, cancel: &AtomicBool, mut on_batch: impl FnMut(Vec<String>) -> bool) -> windows::core::Result<()> {
    unsafe {
        let ds: IDBInitialize = CoCreateInstance(&COLLATOR, None, CLSCTX_INPROC_SERVER)?;
        ds.Initialize()?;
        let cs: IDBCreateSession = ds.cast()?;
        let session = cs.CreateSession(None, &IDBCreateCommand::IID)?;
        let cc: IDBCreateCommand = session.cast()?;
        let cmd: ICommandText = cc.CreateCommand(None, &ICommandText::IID)?.cast()?;
        cmd.SetCommandText(&DIALECT, &HSTRING::from(sql))?;
        let mut out: Option<IUnknown> = None;
        cmd.Execute(None, &IRowset::IID, None, None, Some(&mut out))?;
        let rowset: IRowset = out.ok_or_else(windows::core::Error::empty)?.cast()?;
        let acc: IAccessor = rowset.cast()?;

        // One column, bound as a fixed-size wide string with its status and length.
        const MAX: usize = 1024; // UTF-16 units including the terminator
        #[repr(C)]
        struct Row {
            status: u32,
            len: usize,
            text: [u16; MAX],
        }
        let binding = DBBINDING {
            iOrdinal: 1,
            obValue: std::mem::offset_of!(Row, text),
            obLength: std::mem::offset_of!(Row, len),
            obStatus: std::mem::offset_of!(Row, status),
            dwPart: (DBPART_VALUE.0 | DBPART_LENGTH.0 | DBPART_STATUS.0) as u32,
            dwMemOwner: DBMEMOWNER_CLIENTOWNED.0 as u32,
            eParamIO: DBPARAMIO_NOTPARAM.0 as u32,
            cbMaxLen: MAX * 2,
            wType: DBTYPE_WSTR.0 as u16,
            ..Default::default()
        };
        let mut hacc = HACCESSOR::default();
        acc.CreateAccessor(DBACCESSOR_ROWDATA.0 as u32, 1, &binding, std::mem::size_of::<Row>(), &mut hacc, None)?;
        let mut row: Box<Row> = Box::new(Row { status: 0, len: 0, text: [0; MAX] });
        let mut handles = [0usize; 64];
        let result = loop {
            if cancel.load(Ordering::Relaxed) {
                break Ok(());
            }
            let mut got = 0usize;
            let mut ptr = handles.as_mut_ptr();
            let hr = (Interface::vtable(&rowset).GetNextRows)(rowset.as_raw(), DB_NULL_HCHAPTER as usize, 0, handles.len() as isize, &mut got, &mut ptr);
            if hr.is_err() {
                break Err(windows::core::Error::from_hresult(hr));
            }
            let mut batch = Vec::with_capacity(got);
            for h in &handles[..got] {
                if rowset.GetData(*h, hacc, &mut *row as *mut Row as *mut _).is_ok() && row.status == DBSTATUS_S_OK.0 as u32 {
                    let n = (row.len / 2).min(MAX);
                    batch.push(String::from_utf16_lossy(&row.text[..n]));
                }
            }
            if got > 0 {
                let _ = rowset.ReleaseRows(got, handles.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
            }
            if ptr != handles.as_mut_ptr() && !ptr.is_null() {
                CoTaskMemFree(Some(ptr as *const _));
            }
            if !batch.is_empty() && !on_batch(batch) {
                break Ok(());
            }
            // DB_S_ENDOFROWSET or a short read ends the set.
            if got < handles.len() {
                break Ok(());
            }
        };
        let _ = acc.ReleaseAccessor(hacc, None);
        result
    }
}

/// Stream index results for `query` under `root` as search events. Returns false when the index
/// can't answer (not indexed, service off, wildcard query), so the caller walks the folder.
pub fn run(root: &str, query: &Query, recursive: bool, filter: Filter, cancel: Arc<AtomicBool>, tx: Sender<Event>) -> bool {
    let words = query.words();
    if words.is_empty() || query.has_wildcards() || !indexed(root) {
        return false;
    }
    let now = crate::now_filetime();
    let sql = build_sql(root, &words, recursive, 20_000);
    let mut total = 0u64;
    let r = query_paths(&sql, &cancel, |paths| {
        let items: Vec<_> = paths
            .iter()
            .filter_map(|p| crate::fs::stat(p))
            .filter(|i| filter.allows(i.attributes) && query.matches_filters(i, now))
            .collect();
        total += items.len() as u64;
        let ok = items.is_empty() || tx.send(Event::Batch(items)).is_ok();
        let _ = tx.send(Event::Progress { folders: total, current: "Windows Search index".into() });
        ok
    });
    if r.is_err() && total == 0 {
        return false;
    }
    let _ = tx.send(Event::Done { folders: 0, cancelled: cancel.load(Ordering::Relaxed) });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_is_escaped_and_scoped() {
        let s = build_sql(r"C:\Users\Ana's", &["o'neil".into()], true, 10);
        assert!(s.contains("SCOPE='file:C:/Users/Ana''s'"), "{s}");
        assert!(s.contains("LIKE '%o''neil%'"), "{s}");
        let s = build_sql(r"C:\x", &["a".into()], false, 10);
        assert!(s.contains("DIRECTORY='file:C:/x'"), "{s}");
    }
}
