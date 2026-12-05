//! Undo / redo journal for file operations (Explorer's Ctrl+Z / Ctrl+Y).
//! The platform layer performs the inverse; this crate only keeps the record.

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// Renamed `from` to `to` (full paths).
    Rename { from: String, to: String },
    /// Renamed several items at once (from, to) full paths.
    RenameMany { pairs: Vec<(String, String)> },
    /// Moved each (source, destination) pair.
    Move { pairs: Vec<(String, String)> },
    /// Copies created at these paths.
    Copy { created: Vec<String> },
    /// New empty folder or file.
    Create { path: String },
    /// Sent to the Recycle Bin from these original paths.
    Recycle { originals: Vec<String> },
}

impl Op {
    pub fn describe(&self) -> String {
        let n = |v: usize| if v == 1 { "1 item".to_string() } else { format!("{v} items") };
        match self {
            Op::Rename { to, .. } => format!("Rename to {}", crate::names::leaf(to)),
            Op::Move { pairs } => format!("Move {}", n(pairs.len())),
            Op::RenameMany { pairs } => format!("Rename {}", n(pairs.len())),
            Op::Copy { created } => format!("Copy {}", n(created.len())),
            Op::Create { path } => format!("New {}", crate::names::leaf(path)),
            Op::Recycle { originals } => format!("Delete {}", n(originals.len())),
        }
    }
}

#[derive(Debug, Default)]
pub struct Journal {
    undo: Vec<Op>,
    redo: Vec<Op>,
}

impl Journal {
    pub fn record(&mut self, op: Op) {
        self.undo.push(op);
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn take_undo(&mut self) -> Option<Op> {
        self.undo.pop()
    }
    pub fn take_redo(&mut self) -> Option<Op> {
        self.redo.pop()
    }
    /// After a successful undo, the op becomes redoable.
    pub fn undone(&mut self, op: Op) {
        self.redo.push(op);
    }
    /// After a successful redo, the op becomes undoable again without clearing redo.
    pub fn redone(&mut self, op: Op) {
        self.undo.push(op);
    }
    pub fn peek_undo(&self) -> Option<&Op> {
        self.undo.last()
    }
    pub fn peek_redo(&self) -> Option<&Op> {
        self.redo.last()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_cycle() {
        let mut j = Journal::default();
        j.record(Op::Create { path: "C:\\New folder".into() });
        let op = j.take_undo().unwrap();
        j.undone(op);
        assert_eq!(j.peek_redo().unwrap().describe(), "New New folder");
        let op = j.take_redo().unwrap();
        j.redone(op);
        assert!(j.peek_redo().is_none() && j.peek_undo().is_some());
        j.record(Op::Rename { from: "a".into(), to: "b".into() });
        assert!(j.peek_redo().is_none());
    }
}
