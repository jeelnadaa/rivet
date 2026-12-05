//! Plugins: actions defined in JSON files in Rivet's plugins folder. Each runs a program with
//! the selection, and shows up in the context menu and the command palette. Plugins never run
//! on their own; only when the user picks them.
//!
//! ```json
//! { "name": "Open in VS Code", "command": "code", "args": ["{paths}"], "for": "any" }
//! { "name": "Optimize PNG", "command": "oxipng.exe", "args": ["-o", "4", "{path}"],
//!   "for": "files", "extensions": ["png"], "wait": true }
//! ```
//!
//! Placeholders: `{path}` (each selected item, one run per item), `{paths}` (all selected items
//! as separate arguments), `{folder}` (the open folder), `{name}` (file name of `{path}`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Applies {
    /// Files and folders.
    #[default]
    Any,
    Files,
    Folders,
    /// The open folder itself (the background menu); no selection needed.
    Background,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plugin {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, rename = "for")]
    pub applies: Applies,
    /// Only for these extensions (lower case, no dot); empty = all.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Refresh the folder when the program exits.
    #[serde(default)]
    pub wait: bool,
    /// Where the definition came from (set when loading).
    #[serde(skip)]
    pub file: String,
}

/// Parse one plugin file: a single object or an array of them.
pub fn parse(text: &str, file: &str) -> Result<Vec<Plugin>, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("{file}: {e}"))?;
    let list = match v {
        serde_json::Value::Array(a) => a,
        o => vec![o],
    };
    let mut out = Vec::new();
    for item in list {
        let mut p: Plugin = serde_json::from_value(item).map_err(|e| format!("{file}: {e}"))?;
        if p.name.trim().is_empty() || p.command.trim().is_empty() {
            return Err(format!("{file}: a plugin needs a name and a command"));
        }
        p.file = file.to_string();
        p.extensions = p.extensions.iter().map(|e| e.trim_start_matches('.').to_lowercase()).collect();
        out.push(p);
    }
    Ok(out)
}

fn ext(path: &str) -> String {
    let leaf = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match leaf.rfind('.') {
        Some(i) if i > 0 => leaf[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

impl Plugin {
    /// Does the plugin apply to this selection? `items` is (path, is_folder).
    pub fn applies_to(&self, items: &[(String, bool)]) -> bool {
        match self.applies {
            Applies::Background => items.is_empty(),
            _ if items.is_empty() => false,
            Applies::Any => items.iter().all(|(p, d)| *d || self.ext_ok(p)),
            Applies::Files => items.iter().all(|(p, d)| !*d && self.ext_ok(p)),
            Applies::Folders => items.iter().all(|(_, d)| *d),
        }
    }

    fn ext_ok(&self, p: &str) -> bool {
        self.extensions.is_empty() || self.extensions.contains(&ext(p))
    }

    /// The argument lists to run: one per item when `{path}` or `{name}` is used, else one.
    pub fn invocations(&self, paths: &[String], folder: &str) -> Vec<Vec<String>> {
        let per_item = self.args.iter().any(|a| a.contains("{path}") || a.contains("{name}"));
        let one = |item: Option<&str>| -> Vec<String> {
            let mut out = Vec::new();
            for a in &self.args {
                if a == "{paths}" {
                    out.extend(paths.iter().cloned());
                    continue;
                }
                let mut s = a.replace("{folder}", folder);
                if let Some(p) = item {
                    let name = p.rsplit('\\').next().unwrap_or(p);
                    s = s.replace("{path}", p).replace("{name}", name);
                }
                out.push(s);
            }
            out
        };
        if per_item && !paths.is_empty() {
            paths.iter().map(|p| one(Some(p))).collect()
        } else {
            vec![one(None)]
        }
    }
}

/// An example written into an empty plugins folder so people can see the format.
pub const EXAMPLE: &str = r#"[
  {
    "name": "Open in Notepad",
    "command": "notepad.exe",
    "args": ["{path}"],
    "for": "files",
    "extensions": ["txt", "md", "log", "ini", "json"]
  },
  {
    "name": "Command Prompt here",
    "command": "cmd.exe",
    "args": ["/k", "cd", "/d", "{folder}"],
    "for": "background"
  }
]
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_expand() {
        let ps = parse(EXAMPLE, "example.json").unwrap();
        assert_eq!(ps.len(), 2);
        let np = &ps[0];
        assert!(np.applies_to(&[("C:\\a\\b.TXT".into(), false)]));
        assert!(!np.applies_to(&[("C:\\a\\b.png".into(), false)]));
        assert!(!np.applies_to(&[("C:\\a".into(), true)]));
        assert!(!np.applies_to(&[]));
        let inv = np.invocations(&["C:\\a\\1.txt".into(), "C:\\a\\2.txt".into()], "C:\\a");
        assert_eq!(inv, vec![vec!["C:\\a\\1.txt".to_string()], vec!["C:\\a\\2.txt".to_string()]]);
        let bg = &ps[1];
        assert!(bg.applies_to(&[]));
        assert_eq!(bg.invocations(&[], "D:\\x"), vec![vec!["/k", "cd", "/d", "D:\\x"].into_iter().map(String::from).collect::<Vec<_>>()]);
        let all = Plugin { name: "n".into(), command: "c".into(), args: vec!["-a".into(), "{paths}".into()], applies: Applies::Any, extensions: vec![], wait: false, file: String::new() };
        assert_eq!(all.invocations(&["x".into(), "y".into()], ""), vec![vec!["-a".to_string(), "x".into(), "y".into()]]);
        assert!(parse("{\"name\":\"\",\"command\":\"x\"}", "f").is_err());
    }
}
