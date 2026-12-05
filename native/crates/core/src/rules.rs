//! Automation rules: "when a file matching a pattern lands in a folder, do something with it".
//! Written in one line, for example
//!   `*.pdf in Downloads -> move to D:\Docs\PDF`
//!   `*.jpg;*.png in Desktop -> copy to Pictures\Inbox`
//!   `invoice* in Downloads -> tag Invoices`
//!   `*.tmp in D:\Work -> color red`

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Move(String),
    Copy(String),
    Tag(String),
    Color(u8),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// Name patterns, any of which matches (`*`, `?` wildcards; case-insensitive).
    pub patterns: Vec<String>,
    /// Watched folder, as typed (resolved by the app: "Downloads", "Desktop" or a full path).
    pub folder: String,
    pub action: Action,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

impl Rule {
    pub fn matches(&self, name: &str) -> bool {
        self.patterns.iter().any(|p| crate::names::wildcard(p, name))
    }

    /// The rule written back in its one-line form.
    pub fn text(&self) -> String {
        let act = match &self.action {
            Action::Move(d) => format!("move to {d}"),
            Action::Copy(d) => format!("copy to {d}"),
            Action::Tag(t) => format!("tag {t}"),
            Action::Color(c) => format!("color {}", crate::meta::COLORS.get(*c as usize).map(|c| c.0.to_lowercase()).unwrap_or_default()),
        };
        format!("{} in {} -> {act}", self.patterns.join(";"), self.folder)
    }
}

/// Parse `<patterns> in <folder> -> <action>`.
pub fn parse(text: &str) -> Result<Rule, String> {
    let (lhs, rhs) = text.split_once("->").ok_or("Write the rule as: *.pdf in Downloads -> move to D:\\Docs")?;
    let lower = lhs.to_lowercase();
    let at = lower.find(" in ").ok_or("Say which folder to watch: \u{2026} in Downloads -> \u{2026}")?;
    let patterns: Vec<String> = lhs[..at].split([';', ',']).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    let folder = lhs[at + 4..].trim().trim_matches('"').to_string();
    if patterns.is_empty() {
        return Err("Add a name pattern such as *.pdf".into());
    }
    if folder.is_empty() {
        return Err("Add the folder to watch".into());
    }
    let rhs = rhs.trim();
    let rl = rhs.to_lowercase();
    let arg = |n: usize| rhs[n..].trim().trim_matches('"').to_string();
    let action = if rl.starts_with("move to ") {
        Action::Move(arg(8))
    } else if rl.starts_with("copy to ") {
        Action::Copy(arg(8))
    } else if rl.starts_with("tag ") {
        Action::Tag(arg(4))
    } else if rl.starts_with("color ") || rl.starts_with("colour ") {
        let c = arg(if rl.starts_with("color ") { 6 } else { 7 }).to_lowercase();
        let i = crate::meta::COLORS.iter().position(|(n, _)| n.to_lowercase() == c).ok_or_else(|| format!("Colours: {}", crate::meta::COLORS[1..].iter().map(|c| c.0.to_lowercase()).collect::<Vec<_>>().join(", ")))?;
        Action::Color(i as u8)
    } else {
        return Err("Actions: move to <folder>, copy to <folder>, tag <name>, color <name>".into());
    };
    match &action {
        Action::Move(d) | Action::Copy(d) | Action::Tag(d) if d.is_empty() => return Err("The action needs a target".into()),
        _ => {}
    }
    Ok(Rule { patterns, folder, action, enabled: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rules() {
        let r = parse("*.pdf;*.PDF in Downloads -> move to D:\\Docs\\PDF").unwrap();
        assert_eq!(r.folder, "Downloads");
        assert_eq!(r.action, Action::Move("D:\\Docs\\PDF".into()));
        assert!(r.matches("Report.Pdf"));
        assert!(!r.matches("a.txt"));
        assert_eq!(parse(&r.text()).unwrap(), r);
        assert_eq!(parse("invoice* in \"C:\\In Box\" -> tag Invoices").unwrap().action, Action::Tag("Invoices".into()));
        assert_eq!(parse("*.tmp in D:\\Work -> colour Red").unwrap().action, Action::Color(1));
        assert!(parse("*.pdf -> move to x").is_err());
        assert!(parse("*.pdf in x -> delete").is_err());
        assert!(parse("*.pdf in x -> color teal").is_err());
    }
}
