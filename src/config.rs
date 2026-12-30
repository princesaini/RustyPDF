//! Zero-dependency persistent state (`%APPDATA%\RustyPDF\state.ini`).
//! Stores preferences, window placement, and up to 10 recent files with last-read pages.
use std::path::{Path, PathBuf};

pub const MAX_RECENT_FILES: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub last_page: usize,
}

#[derive(Clone, Debug, Default)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub original_colors: bool,
    pub two_page: bool,
    pub recent: Vec<RecentEntry>,
    pub win_rect: Option<(i32, i32, i32, i32)>, // (x, y, w, h) workspace normal/restored rect
    pub maximized: bool,
    pub fullscreen: bool,
    dirty: bool,
    recent_cleared: bool,
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("RustyPDF").join("state.ini"))
    }

    fn parse_str(content: &str) -> Self {
        let mut cfg = Self::default();
        for line in content.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("dark_mode=") {
                cfg.dark_mode = v == "1" || v.eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("original_colors=") {
                cfg.original_colors = v == "1" || v.eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("two_page=") {
                cfg.two_page = v == "1" || v.eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("maximized=") {
                cfg.maximized = v == "1" || v.eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("fullscreen=") {
                cfg.fullscreen = v == "1" || v.eq_ignore_ascii_case("true");
            } else if let Some(v) = line.strip_prefix("win_rect=") {
                let mut parts = v.split(',');
                if let (Some(x), Some(y), Some(w), Some(h)) = (
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                    parts.next().and_then(|s| s.parse::<i32>().ok()),
                ) {
                    if w >= 320 && h >= 240 {
                        cfg.win_rect = Some((x, y, w, h));
                    }
                }
            } else if let Some(v) = line.strip_prefix("recent=") {
                if cfg.recent.len() >= MAX_RECENT_FILES {
                    continue;
                }
                if let Some((page_str, path_str)) = v.split_once('|') {
                    let last_page = page_str.parse::<usize>().unwrap_or(0);
                    if !path_str.is_empty() {
                        cfg.recent.push(RecentEntry {
                            path: PathBuf::from(path_str),
                            last_page,
                        });
                    }
                }
            }
        }
        cfg
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse_str(&content)
    }

    fn merge_recent(local: &[RecentEntry], on_disk: &[RecentEntry], cleared: bool) -> Vec<RecentEntry> {
        if cleared {
            return local.iter().take(MAX_RECENT_FILES).cloned().collect();
        }
        let mut merged = Vec::with_capacity(MAX_RECENT_FILES);
        let push_unique = |out: &mut Vec<RecentEntry>, entry: &RecentEntry| {
            if out.len() >= MAX_RECENT_FILES {
                return;
            }
            let key = normalize_path_key(&entry.path);
            if !out.iter().any(|e| normalize_path_key(&e.path) == key) {
                out.push(entry.clone());
            }
        };
        for e in local {
            push_unique(&mut merged, e);
        }
        for e in on_disk {
            push_unique(&mut merged, e);
        }
        merged
    }

    pub fn save_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            if std::fs::create_dir_all(dir).is_err() {
                return;
            }
        }

        // Merge recent list with any entries added by another open RustyPDF window.
        let disk_recent = std::fs::read_to_string(&path)
            .ok()
            .map(|c| Self::parse_str(&c).recent)
            .unwrap_or_default();
        let merged_recent = Self::merge_recent(&self.recent, &disk_recent, self.recent_cleared);

        let mut out = String::with_capacity(512);
        out.push_str(if self.dark_mode {
            "dark_mode=1\n"
        } else {
            "dark_mode=0\n"
        });
        out.push_str(if self.original_colors {
            "original_colors=1\n"
        } else {
            "original_colors=0\n"
        });
        out.push_str(if self.two_page {
            "two_page=1\n"
        } else {
            "two_page=0\n"
        });
        if let Some((x, y, w, h)) = self.win_rect {
            out.push_str(&format!("win_rect={x},{y},{w},{h}\n"));
        }
        out.push_str(if self.maximized {
            "maximized=1\n"
        } else {
            "maximized=0\n"
        });
        out.push_str(if self.fullscreen {
            "fullscreen=1\n"
        } else {
            "fullscreen=0\n"
        });
        for entry in merged_recent.iter().take(MAX_RECENT_FILES) {
            let p = entry.path.to_string_lossy();
            if p.contains('\n') || p.contains('\r') {
                continue;
            }
            out.push_str(&format!("recent={}|{}\n", entry.last_page, p));
        }

        // Atomic write via sibling temp file so a crash never truncates state.
        let tmp = path.with_extension("ini.tmp");
        if std::fs::write(&tmp, out.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &path).or_else(|_| {
                let _ = std::fs::remove_file(&path);
                std::fs::rename(&tmp, &path)
            });
            self.recent = merged_recent;
            self.recent_cleared = false;
            self.dirty = false;
        }
    }

    pub fn set_dark_mode(&mut self, dark: bool) {
        if self.dark_mode != dark {
            self.dark_mode = dark;
            self.dirty = true;
        }
    }

    pub fn set_original_colors(&mut self, original: bool) {
        if self.original_colors != original {
            self.original_colors = original;
            self.dirty = true;
        }
    }

    pub fn set_two_page(&mut self, two_page: bool) {
        if self.two_page != two_page {
            self.two_page = two_page;
            self.dirty = true;
        }
    }

    pub fn set_window_state(
        &mut self,
        win_rect: Option<(i32, i32, i32, i32)>,
        maximized: bool,
        fullscreen: bool,
    ) {
        if self.win_rect != win_rect || self.maximized != maximized || self.fullscreen != fullscreen
        {
            self.win_rect = win_rect;
            self.maximized = maximized;
            self.fullscreen = fullscreen;
            self.dirty = true;
        }
    }

    /// Record a file at the front of the recent list, keeping at most MAX_RECENT_FILES entries.
    pub fn touch_recent(&mut self, path: &Path, page: usize) {
        let key = normalize_path_key(path);
        self.recent.retain(|e| normalize_path_key(&e.path) != key);
        self.recent.insert(
            0,
            RecentEntry {
                path: path.to_path_buf(),
                last_page: page,
            },
        );
        self.recent.truncate(MAX_RECENT_FILES);
        self.recent_cleared = false;
        self.dirty = true;
    }

    pub fn update_last_page(&mut self, path: &Path, page: usize) {
        let key = normalize_path_key(path);
        if let Some(entry) = self.recent.iter_mut().find(|e| normalize_path_key(&e.path) == key) {
            if entry.last_page != page {
                entry.last_page = page;
                self.dirty = true;
            }
        }
    }

    pub fn last_page_for(&self, path: &Path) -> Option<usize> {
        let key = normalize_path_key(path);
        self.recent
            .iter()
            .find(|e| normalize_path_key(&e.path) == key)
            .map(|e| e.last_page)
            .filter(|&p| p > 0)
    }

    pub fn clear_recent(&mut self) {
        if !self.recent.is_empty() {
            self.recent.clear();
            self.recent_cleared = true;
            self.dirty = true;
        }
    }
}

fn normalize_path_key(path: &Path) -> String {
    // Windows paths are case-insensitive.
    path.to_string_lossy().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_merge_recent() {
        let cfg = AppConfig::parse_str(
            "dark_mode=1\noriginal_colors=1\ntwo_page=1\nwin_rect=10,20,800,600\nmaximized=1\nfullscreen=0\nrecent=5|C:\\a.pdf\nrecent=2|C:\\b.pdf\n",
        );
        assert!(cfg.dark_mode);
        assert!(cfg.original_colors);
        assert!(cfg.two_page);
        assert_eq!(cfg.win_rect, Some((10, 20, 800, 600)));
        assert!(cfg.maximized);
        assert!(!cfg.fullscreen);
        assert_eq!(cfg.recent.len(), 2);

        let local = vec![RecentEntry {
            path: PathBuf::from("C:\\A.pdf"),
            last_page: 9,
        }];
        let merged = AppConfig::merge_recent(&local, &cfg.recent, false);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].last_page, 9);
        assert_eq!(merged[1].path, PathBuf::from("C:\\b.pdf"));

        let cleared = AppConfig::merge_recent(&[], &cfg.recent, true);
        assert!(cleared.is_empty());
    }
}
