//! The Settings page: a full page with sections, switches and choice pills, opened from the
//! title bar, the command palette or Ctrl+, (Rivet's own; nothing from the Windows options box).

use crate::app::{App, Hit};
use crate::gfx::{Align, Font, Rect};
use crate::paint::g;
use crate::theme::Rgba;
use rivet_core::settings::{StartLocation, Theme};
use std::time::Instant;

pub struct Page {
    pub section: usize,
    pub scroll: f32,
    pub opened: Instant,
    /// When the section last changed (content fades in).
    pub switched: Instant,
}

pub enum Ctl {
    Toggle(bool),
    Choice(Vec<&'static str>, usize),
    Button(String),
}

pub struct Row {
    pub label: String,
    pub desc: String,
    pub ctl: Ctl,
}

/// Index of the automation rules section.
pub const RULES: usize = 4;
pub const PLUGINS: usize = 7;

pub const WINDOWS: usize = 8;

const SECTIONS: [(&str, u32); 10] = [("Appearance", 0xE790), ("Layout", 0xE8A1), ("Files and folders", 0xE8B7), ("Home and search", 0xE721), ("Automation rules", 0xE945), ("Updates", 0xE895), ("Privacy and data", 0xE72E), ("Plugins", 0xEA86), ("Windows", 0xE7F8), ("About", 0xE946)];

fn row(label: &str, desc: &str, ctl: Ctl) -> Row {
    Row { label: label.to_string(), desc: desc.to_string(), ctl }
}

impl App {
    pub fn open_settings_page(&mut self) {
        self.close_popup();
        if self.overlay.is_some() {
            self.close_overlay();
        }
        self.end_edit(false);
        self.page = Some(Page { section: 0, scroll: 0.0, opened: Instant::now(), switched: Instant::now() });
        self.invalidate();
    }

    pub fn open_settings_section(&mut self, section: usize) {
        self.open_settings_page();
        if let Some(pg) = self.page.as_mut() {
            pg.section = section.min(SECTIONS.len() - 1);
        }
    }

    pub fn close_settings_page(&mut self) {
        self.page = None;
        self.invalidate();
    }

    fn page_rows(&self, section: usize) -> Vec<Row> {
        let s = &self.settings;
        match section {
            0 => vec![
                row("Theme", "Graphite and OLED are dark, Daylight is light; System follows Windows.", Ctl::Choice(vec!["System", "Graphite", "Daylight", "OLED", "High contrast"], match s.theme {
                    Theme::System => 0,
                    Theme::Graphite => 1,
                    Theme::Daylight => 2,
                    Theme::Oled => 3,
                    Theme::HighContrast => 4,
                })),
                row("Compact rows", "Fit more items on screen.", Ctl::Toggle(s.compact_rows)),
                row("Touch mode (larger rows and targets)", "Bigger rows and buttons for fingers and pens.", Ctl::Toggle(s.touch_mode)),
                row("Layout direction", "Right to left mirrors the whole window.", Ctl::Choice(vec!["Automatic", "Left to right", "Right to left"], s.layout_direction.min(2) as usize)),
                row("Reduce motion", "Turn off menu, page and panel animations.", Ctl::Toggle(s.reduce_motion)),
            ],
            1 => vec![
                row("Navigation pane", "The sidebar with Home, pinned folders and drives.", Ctl::Toggle(s.show_nav_pane)),
                row("Details pane", "Facts about the selected item on the right.", Ctl::Toggle(s.show_inspector)),
                row("Preview pane", "A preview of the selected file on the right.", Ctl::Toggle(s.show_preview)),
                row("Status bar", "Item counts and selection size at the bottom.", Ctl::Toggle(s.show_status_bar)),
                row("Command bar", "New, cut, copy, paste, sort and view buttons.", Ctl::Toggle(s.show_command_bar)),
                row("Item check boxes", "Select items with check boxes.", Ctl::Toggle(s.show_checkboxes)),
                row("Expand navigation pane to the open folder", "Off: the pane highlights the nearest shown parent (a drive, a pinned folder) and leaves it collapsed.", Ctl::Toggle(s.expand_to_current)),
                row("Hide temporary folders in the navigation pane", "Leave out *.tmp, ~ and randomly named folders that apps leave behind.", Ctl::Toggle(s.tidy_tree)),
                row("File operations in their own window", "Copies, moves and deletes show in a separate window with speed, time left, pause and cancel. Off: cards in the corner.", Ctl::Toggle(s.ops_window)),
                row("Folder sizes in the list", "Work out each folder's size in the background when a folder opens, so the Size column fills in.", Ctl::Toggle(s.list_folder_sizes)),
                row("Show files in the navigation pane", "Expanded folders list their files under their subfolders. Off: folders only.", Ctl::Toggle(s.tree_files)),
            ],
            2 => vec![
                row("Show hidden items", "Files and folders marked hidden.", Ctl::Toggle(s.show_hidden)),
                row("Show file name extensions", "Show .txt, .jpg and so on after names.", Ctl::Toggle(s.show_extensions)),
                row("Show protected operating system files", "Files Windows needs to start. Changing them can break Windows.", Ctl::Toggle(s.show_protected)),
                row("Open items with a single click", "Point to select, click to open.", Ctl::Toggle(s.single_click_open)),
                row("Confirm before moving to the Recycle Bin", "Ask before deleting. Deletes can be undone with Ctrl+Z either way.", Ctl::Toggle(s.confirm_recycle)),
                row("Always show icons, never thumbnails", "Faster in folders full of photos and videos.", Ctl::Toggle(s.icons_only)),
                row("Display the full path in the title bar", r"C:\Users\you\Documents instead of Documents.", Ctl::Toggle(s.title_full_path)),
                row("Show compressed or encrypted files in color", "Compressed in blue, encrypted in green.", Ctl::Toggle(s.color_compressed)),
                row("Show pop-up description for items", "Type, size and dates when the pointer rests on an item.", Ctl::Toggle(s.infotips)),
                row("Display file size information in folder tips", "Folder pop-ups add up the size of what is inside.", Ctl::Toggle(s.folder_tip_size)),
                row("Hide empty drives", "Card readers and DVD drives with nothing in them.", Ctl::Toggle(s.hide_empty_drives)),
                row("Typing in the list goes to the search box", "Instead of selecting the item whose name starts with what you type.", Ctl::Toggle(s.type_to_search)),
                row("Show libraries in the navigation pane", "Documents, Music, Pictures and Videos libraries.", Ctl::Toggle(s.show_libraries)),
            ],
            3 => vec![
                row("Open Rivet to", "Where a new window starts.", Ctl::Choice(vec!["Home", "This PC", "Downloads", "Last session"], match s.start {
                    StartLocation::Home => 0,
                    StartLocation::ThisPc => 1,
                    StartLocation::Downloads => 2,
                    StartLocation::LastSession => 3,
                })),
                row("Show recent folders in Home", "Folders you opened lately.", Ctl::Toggle(s.show_recent_in_home)),
                row("Show frequent folders in Home", "Folders you open most.", Ctl::Toggle(s.show_frequent_in_home)),
                row("Search includes subfolders", "Search the whole tree below the open folder.", Ctl::Toggle(s.search_subfolders)),
                row("Use the Windows Search index (searches file contents)", "Faster results and text inside documents, where Windows has indexed them.", Ctl::Toggle(s.use_search_index)),
            ],
            RULES => {
                let mut v: Vec<Row> = s
                    .rules
                    .iter()
                    .map(|r| {
                        let watched = crate::organize::resolve_folder(&r.folder).unwrap_or_else(|| "folder not found".into());
                        Row { label: r.text(), desc: format!("Watching {watched}"), ctl: Ctl::Button("Remove".into()) }
                    })
                    .collect();
                v.push(row("Add a rule", "Example: *.pdf in Downloads -> move to D:\\Docs. Actions: move to, copy to, tag, color.", Ctl::Button("Add rule\u{2026}".into())));
                v
            }
            5 => vec![
                row("Install updates automatically", "Download signed updates in the background and install on restart.", Ctl::Toggle(s.auto_update)),
                row("Include pre-release updates", "Get new features earlier.", Ctl::Toggle(s.update_prerelease)),
                row("Check for updates", "Rivet checks GitHub releases; nothing else is sent.", Ctl::Button(self.update.label())),
            ],
            6 => vec![
                row("Clear recent and frequent folders", "Forget the folders Rivet remembers for Home.", Ctl::Button("Clear".into())),
                row("Reset all folder views", "Forget per-folder view, sort and column choices.", Ctl::Button("Reset".into())),
            ],
            PLUGINS => {
                let mut v: Vec<Row> = self
                    .plugins
                    .iter()
                    .map(|p| {
                        let what = match p.applies {
                            rivet_core::plugins::Applies::Any => "files and folders",
                            rivet_core::plugins::Applies::Files => "files",
                            rivet_core::plugins::Applies::Folders => "folders",
                            rivet_core::plugins::Applies::Background => "the open folder",
                        };
                        let exts = if p.extensions.is_empty() { String::new() } else { format!(" ({})", p.extensions.join(", ")) };
                        Row { label: p.name.clone(), desc: format!("Runs {} on {what}{exts} \u{00B7} {}", p.command, p.file), ctl: Ctl::Button("Edit".into()) }
                    })
                    .collect();
                for e in &self.plugin_errors {
                    v.push(Row { label: "A plugin file has a problem".into(), desc: e.clone(), ctl: Ctl::Button("Open folder".into()) });
                }
                v.push(row("Plugins folder", "Each .json file there adds actions to menus and the palette. See README.txt inside.", Ctl::Button("Open folder".into())));
                v.push(row("Reload plugins", "Read the plugins folder again after editing.", Ctl::Button("Reload".into())));
                v
            }
            WINDOWS => vec![
                row("Open folders and Win+E in Rivet", "Use Rivet instead of File Explorer for folders, drives and Win+E (this user only; turn off to undo).", Ctl::Toggle(self.default_fm)),
                row("Also catch apps that open File Explorer directly", "Some apps start File Explorer to show a file instead of asking Windows. While Rivet is open, those windows close and the file is shown in Rivet. Windows you open in File Explorer yourself stay there.", Ctl::Toggle(self.settings.explorer_redirect)),
                row("Start Rivet when I sign in", "Rivet opens minimized in the taskbar, so the first window is instant.", Ctl::Toggle(rivet_win::extra::runs_at_login())),
                row("Download links with Rivet", "Browsers and scripts can hand a link to rivet.exe --download=<address>; this registers the rivet-download: link type for this user.", Ctl::Toggle(rivet_win::extra::download_protocol_registered())),
                row("Export settings", "Save Rivet's settings to Documents\\Rivet settings.json.", Ctl::Button("Export".into())),
                row("Import settings", "Load them back from Documents\\Rivet settings.json.", Ctl::Button("Import".into())),
            ],
            _ => Vec::new(),
        }
    }

    fn set_choice(&mut self, label: &str, i: usize) {
        match label {
            "Theme" => {
                self.settings.theme = [Theme::System, Theme::Graphite, Theme::Daylight, Theme::Oled, Theme::HighContrast][i.min(4)];
                self.apply_theme();
            }
            "Layout direction" => self.settings.layout_direction = i.min(2) as u8,
            "Open Rivet to" => self.settings.start = [StartLocation::Home, StartLocation::ThisPc, StartLocation::Downloads, StartLocation::LastSession][i.min(3)],
            _ => return,
        }
        self.settings_dirty = true;
        self.save_settings();
        self.invalidate();
    }

    pub fn page_click(&mut self, h: &Hit) -> bool {
        let Some(pg) = self.page.as_mut() else { return false };
        match h {
            Hit::PageClose => self.close_settings_page(),
            Hit::PageSection(i) => {
                if pg.section != *i {
                    pg.section = *i;
                    pg.scroll = 0.0;
                    pg.switched = Instant::now();
                }
                self.invalidate();
            }
            Hit::PageRow(i) => {
                let sec = pg.section;
                let rows = self.page_rows(sec);
                if sec == RULES {
                    if *i + 1 == rows.len() {
                        self.open_overlay(crate::app::OverlayKind::AddRule);
                    } else {
                        self.remove_rule(*i);
                    }
                } else if sec == PLUGINS {
                    let n = self.plugins.len();
                    if *i < n {
                        let f = crate::extras::plugins_dir().join(&self.plugins[*i].file).to_string_lossy().into_owned();
                        let hwnd = self.hwnd;
                        self.modals.push(crate::app::Modal::Run(Box::new(move |_| {
                            let _ = rivet_win::shell::open(hwnd, &f);
                        })));
                    } else if *i + 1 == rows.len() {
                        self.load_plugins();
                        let msg = format!("{} plugin action{} loaded", self.plugins.len(), if self.plugins.len() == 1 { "" } else { "s" });
                        self.toast(msg, !self.plugin_errors.is_empty());
                    } else {
                        let d = crate::extras::plugins_dir().to_string_lossy().into_owned();
                        self.close_settings_page();
                        self.navigate(&d);
                    }
                } else if let Some(r) = rows.get(*i) {
                    let label = r.label.clone();
                    match r.ctl {
                        Ctl::Toggle(_) | Ctl::Button(_) => self.activate_label(&label),
                        Ctl::Choice(..) => {}
                    }
                }
            }
            Hit::PageChoice(i, o) => {
                let sec = pg.section;
                if let Some(r) = self.page_rows(sec).get(*i) {
                    let label = r.label.clone();
                    self.set_choice(&label, *o);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn page_key(&mut self, key: u16) -> bool {
        use rivet_core::commands::vk;
        let Some(pg) = self.page.as_mut() else { return false };
        match key {
            vk::ESCAPE => self.close_settings_page(),
            vk::UP => {
                pg.section = (pg.section + SECTIONS.len() - 1) % SECTIONS.len();
                pg.switched = Instant::now();
            }
            vk::DOWN => {
                pg.section = (pg.section + 1) % SECTIONS.len();
                pg.switched = Instant::now();
            }
            _ => return false,
        }
        self.invalidate();
        true
    }

    pub fn page_wheel(&mut self, delta: f32) {
        if let Some(pg) = self.page.as_mut() {
            pg.scroll = (pg.scroll - delta * 0.5).max(0.0);
            self.invalidate();
        }
    }

    /// Draw the page over the body (everything below the title bar).
    pub fn paint_settings_page(&mut self, area: Rect) {
        let Some(pg) = self.page.as_ref() else { return };
        let p = self.pal;
        let (section, scroll) = (pg.section, pg.scroll);
        let t_open = (pg.opened.elapsed().as_secs_f32() / crate::paint::motion(0.18)).min(1.0);
        let t_sec = (pg.switched.elapsed().as_secs_f32() / crate::paint::motion(0.16)).min(1.0);
        let rm = self.settings.reduce_motion;
        let ease = |t: f32| if rm { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        let (eo, es) = (ease(t_open), ease(t_sec));
        if eo < 1.0 || es < 1.0 {
            self.animating = true;
        }
        self.gfx.fill(area, p.workspace);
        self.hit(area, Hit::PageBack);
        self.gfx.push_opacity(eo);
        let lift = (1.0 - eo) * 16.0;
        // Header.
        let hx = area.x + 24.0;
        self.button(Rect::new(hx, area.y + 18.0 + lift, 36.0, 36.0), g::BACK, Hit::PageClose, true);
        self.gfx.text("Settings", Rect::new(hx + 48.0, area.y + 14.0 + lift, 300.0, 44.0), Font::Heading, p.text, Align::Left);
        // Sections.
        let side = Rect::new(area.x + 16.0, area.y + 78.0 + lift, 240.0, area.h - 90.0);
        let mut y = side.y;
        for (i, (name, glyph)) in SECTIONS.iter().enumerate() {
            let r = Rect::new(side.x, y, side.w, 40.0);
            let on = i == section;
            if on {
                self.gfx.round(r, 9.0, p.selection);
                self.gfx.round(Rect::new(r.x, r.y + 11.0, 3.0, r.h - 22.0), 2.0, p.action);
            } else if self.hovering(&Hit::PageSection(i)) {
                self.gfx.round(r, 9.0, p.hover);
            }
            self.gfx.glyph(*glyph, Rect::new(r.x + 12.0, r.y, 22.0, r.h), Font::Icon, if on { p.action } else { p.text2 });
            self.gfx.text(name, Rect::new(r.x + 44.0, r.y, r.w - 50.0, r.h), if on { Font::UiBold } else { Font::Ui }, p.text, Align::Left);
            self.hit(r, Hit::PageSection(i));
            y += 44.0;
        }
        // Content.
        let cx = side.r() + 32.0;
        let cw = (area.r() - cx - 32.0).min(760.0);
        let content = Rect::new(cx, area.y + 78.0, cw.max(200.0), area.h - 90.0);
        self.gfx.clip(Rect::new(content.x - 8.0, content.y - 4.0, content.w + 16.0, content.h + 8.0));
        let slide = (1.0 - es) * 12.0;
        let mut y = content.y - scroll + lift + slide;
        self.gfx.text(SECTIONS[section].0, Rect::new(content.x, y, content.w, 32.0), Font::Title, p.text, Align::Left);
        y += 42.0;
        if section == SECTIONS.len() - 1 {
            self.paint_about(content, y);
        }
        let rows = self.page_rows(section);
        for (i, r) in rows.iter().enumerate() {
            let h = if matches!(r.ctl, Ctl::Choice(..)) { 104.0 } else { 68.0 };
            let card = Rect::new(content.x, y, content.w, h);
            let hov = self.hovering(&Hit::PageRow(i));
            self.gfx.round(card, 12.0, if hov && !matches!(r.ctl, Ctl::Choice(..)) { p.raised } else { p.panel });
            self.gfx.round_stroke(card, 12.0, p.border, 1.0);
            self.hit(card, Hit::PageRow(i));
            self.gfx.text(&r.label, Rect::new(card.x + 18.0, card.y + 12.0, card.w - 170.0, 22.0), Font::UiBold, p.text, Align::Left);
            self.gfx.text(&r.desc, Rect::new(card.x + 18.0, card.y + 34.0, card.w - 170.0, 20.0), Font::Small, p.muted, Align::Left);
            match &r.ctl {
                Ctl::Toggle(on) => {
                    // The knob slides and grows; the track fills with colour.
                    let sw = Rect::new(card.r() - 64.0, card.y + (h - 24.0) / 2.0, 44.0, 24.0);
                    let v = self.tween(&format!("sw:{}", r.label), if *on { 1.0 } else { 0.0 }, 0.16);
                    self.gfx.round(sw, 12.0, p.raised);
                    self.gfx.round_stroke(sw, 12.0, p.muted.alpha(1.0 - v), 1.0);
                    self.gfx.round(sw, 12.0, p.action.alpha(v));
                    let kx = sw.x + 3.0 + (sw.w - 24.0) * v;
                    let knob = crate::theme::Rgba(p.muted.0 + (p.on_action.0 - p.muted.0) * v, p.muted.1 + (p.on_action.1 - p.muted.1) * v, p.muted.2 + (p.on_action.2 - p.muted.2) * v, 1.0);
                    self.gfx.circle(kx + 9.0, sw.y + 12.0, 6.0 + 2.0 * v, knob);
                }
                Ctl::Button(text) => {
                    let bw = (self.gfx.measure(text, Font::UiBold) + 32.0).max(90.0);
                    let br = Rect::new(card.r() - bw - 18.0, card.y + (h - 34.0) / 2.0, bw, 34.0);
                    self.gfx.round(br, 9.0, p.raised);
                    self.gfx.round_stroke(br, 9.0, p.border, 1.0);
                    self.gfx.text(text, br, Font::UiBold, p.text, Align::Center);
                }
                Ctl::Choice(opts, cur) => {
                    let mut x = card.x + 18.0;
                    let oy = card.y + 60.0;
                    for (o, name) in opts.iter().enumerate() {
                        let ow = self.gfx.measure(name, Font::Ui) + 28.0;
                        let or = Rect::new(x, oy, ow, 32.0);
                        let sel = o == *cur;
                        let hov = self.hovering(&Hit::PageChoice(i, o));
                        self.gfx.round(or, 16.0, if sel { p.action } else if hov { p.hover.alpha(0.12) } else { p.raised });
                        self.gfx.text(name, or, if sel { Font::UiBold } else { Font::Ui }, if sel { p.on_action } else { p.text }, Align::Center);
                        self.hit(or, Hit::PageChoice(i, o));
                        x += ow + 8.0;
                    }
                }
            }
            y += h + 10.0;
        }
        self.gfx.unclip();
        self.gfx.pop_opacity();
        // Keep the scroll inside the content.
        let total = y + scroll - content.y;
        if let Some(pg) = self.page.as_mut() {
            pg.scroll = pg.scroll.min((total - content.h).max(0.0));
        }
        self.scrollbar(crate::scrollbars::Area::Page, Rect::new(content.x, content.y, content.w + 16.0, content.h), content.h, total, true);
        let _ = Rgba(0.0, 0.0, 0.0, 0.0);
    }

    fn paint_about(&mut self, content: Rect, y: f32) {
        let p = self.pal;
        let card = Rect::new(content.x, y, content.w, 196.0);
        self.gfx.round(card, 12.0, p.panel);
        self.gfx.round_stroke(card, 12.0, p.border, 1.0);
        // The app's own icon, from the exe (the same image as the taskbar and Start).
        let logo = Rect::new(card.x + 20.0, card.y + 20.0, 56.0, 56.0);
        if let Ok(exe) = std::env::current_exe() {
            let key = crate::worker::IconKey::Own(exe.to_string_lossy().into_owned(), self.icon_px(56.0));
            if let Some(b) = self.bitmap_for(&key) {
                self.gfx.bitmap(&b, logo, 1.0);
            }
        }
        let tx = logo.x + logo.w + 18.0;
        self.gfx.text(&format!("Rivet {}", crate::updater::VERSION), Rect::new(tx, card.y + 22.0, card.w - (tx - card.x) - 20.0, 30.0), Font::Title, p.text, Align::Left);
        let lines = [
            "A fast file manager for Windows, written in Rust on Direct2D.",
            "Works offline. No accounts, no telemetry, no AI.",
            "Updates are signed and checked before they are installed.",
            "Press F1 or Ctrl+Shift+P for every command and shortcut.",
        ];
        let mut ly = card.y + 56.0;
        for l in lines {
            self.gfx.text(l, Rect::new(tx, ly, card.w - (tx - card.x) - 20.0, 24.0), Font::Ui, p.text2, Align::Left);
            ly += 28.0;
        }
    }
}
