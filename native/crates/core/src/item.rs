//! Items shown in a folder view.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    Folder,
    File,
    Drive,
    /// A shortcut (.lnk) or a symbolic link / junction.
    Link,
    /// Virtual locations such as This PC or Recycle Bin.
    Virtual,
}

/// Windows file attribute bits we care about (same values as FILE_ATTRIBUTE_*).
pub mod attr {
    pub const READONLY: u32 = 0x1;
    pub const HIDDEN: u32 = 0x2;
    pub const SYSTEM: u32 = 0x4;
    pub const DIRECTORY: u32 = 0x10;
    pub const ARCHIVE: u32 = 0x20;
    pub const REPARSE_POINT: u32 = 0x400;
    pub const COMPRESSED: u32 = 0x800;
    pub const OFFLINE: u32 = 0x1000;
    pub const ENCRYPTED: u32 = 0x4000;
    pub const PINNED: u32 = 0x80000;
    pub const UNPINNED: u32 = 0x100000;
    pub const RECALL_ON_OPEN: u32 = 0x40000;
    pub const RECALL_ON_DATA_ACCESS: u32 = 0x400000;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Display name (for files, includes the extension unless hidden by settings at render time).
    pub name: String,
    /// Full path. Virtual items use a `rivet:` or `shell:` path.
    pub path: String,
    pub kind: ItemKind,
    /// Size in bytes (None for folders and virtual items).
    pub size: Option<u64>,
    /// Last write time as Windows FILETIME (100 ns since 1601), 0 if unknown.
    pub modified: u64,
    pub created: u64,
    pub accessed: u64,
    pub attributes: u32,
    /// Free / total bytes, for drives.
    pub capacity: Option<(u64, u64)>,
    /// Friendly type name ("Text Document"); filled lazily by the platform layer.
    pub type_name: Option<String>,
    /// Recycle Bin items: the folder the item was deleted from.
    pub origin: Option<String>,
}

impl Item {
    pub fn new(name: impl Into<String>, path: impl Into<String>, kind: ItemKind) -> Self {
        Item {
            name: name.into(),
            path: path.into(),
            kind,
            size: None,
            modified: 0,
            created: 0,
            accessed: 0,
            attributes: 0,
            capacity: None,
            type_name: None,
            origin: None,
        }
    }

    pub fn is_container(&self) -> bool {
        matches!(self.kind, ItemKind::Folder | ItemKind::Drive | ItemKind::Virtual)
    }

    pub fn is_hidden(&self) -> bool {
        self.attributes & attr::HIDDEN != 0
    }

    pub fn is_system(&self) -> bool {
        self.attributes & attr::SYSTEM != 0
    }

    /// Protected operating-system file: hidden and system together (Explorer hides these separately).
    pub fn is_protected(&self) -> bool {
        self.is_hidden() && self.is_system()
    }

    /// Cloud placeholder that is not available locally (OneDrive "online-only").
    pub fn is_online_only(&self) -> bool {
        self.attributes & (attr::RECALL_ON_DATA_ACCESS | attr::RECALL_ON_OPEN | attr::OFFLINE) != 0
    }

    /// Extension in lower case without the dot, or "" for folders and extensionless files.
    pub fn extension(&self) -> String {
        if self.is_container() {
            return String::new();
        }
        extension_of(&self.name)
    }

    /// Name without the extension (what Explorer shows with "File name extensions" off).
    pub fn stem(&self) -> &str {
        if self.is_container() {
            return &self.name;
        }
        match self.name.rfind('.') {
            Some(i) if i > 0 => &self.name[..i],
            _ => &self.name,
        }
    }
}

pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// Rough content category used for filters, colours and icons when the shell has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Folder,
    Document,
    Image,
    Audio,
    Video,
    Archive,
    Code,
    Executable,
    Font,
    Other,
}

pub fn category(item: &Item) -> Category {
    if item.is_container() {
        return Category::Folder;
    }
    match item.extension().as_str() {
        "txt" | "md" | "pdf" | "doc" | "docx" | "rtf" | "odt" | "xls" | "xlsx" | "csv" | "ppt" | "pptx" | "epub" => Category::Document,
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "avif" | "svg" | "ico" | "psd" | "raw" | "dng" => Category::Image,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => Category::Audio,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" => Category::Video,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "iso" => Category::Archive,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "c" | "h" | "cpp" | "hpp" | "cs" | "java" | "go" | "rb" | "php" | "json" | "toml"
        | "yaml" | "yml" | "xml" | "html" | "css" | "sh" | "ps1" | "bat" | "cmd" | "sql" | "kt" | "swift" | "lua" => Category::Code,
        "exe" | "msi" | "msix" | "appx" | "com" | "scr" => Category::Executable,
        "ttf" | "otf" | "woff" | "woff2" | "fon" => Category::Font,
        _ => Category::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_and_stems() {
        let f = Item::new("Report.Final.PDF", "C:\\x\\Report.Final.PDF", ItemKind::File);
        assert_eq!(f.extension(), "pdf");
        assert_eq!(f.stem(), "Report.Final");
        let dot = Item::new(".gitignore", "C:\\x\\.gitignore", ItemKind::File);
        assert_eq!(dot.extension(), "");
        assert_eq!(dot.stem(), ".gitignore");
        let dir = Item::new("a.b", "C:\\a.b", ItemKind::Folder);
        assert_eq!(dir.extension(), "");
        assert_eq!(category(&dir), Category::Folder);
    }

    #[test]
    fn protected_needs_both_bits() {
        let mut i = Item::new("x", "x", ItemKind::File);
        i.attributes = attr::HIDDEN;
        assert!(!i.is_protected());
        i.attributes |= attr::SYSTEM;
        assert!(i.is_protected());
    }
}
