//! Zero-dependency persistent state (`%APPDATA%\RustyPDF\state.ini`).
//! Stores only dark mode preference and up to 10 recent files with their last-read page.
use std::path::{Path, PathBuf};

pub const MAX_RECENT_FILES: usize = 10;

#[derive(Clone, Debug)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub last_page: usize,
}

#[derive(Clone, Debug, Default)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub two_page: bool,
    pub recent: Vec<RecentEntry>,
    pub win_rect: Option<(i32, i32, i32, i32)>, // (x, y, w, h) normal/restored rect
    pub maximized: bool,
    pub fullscreen: bool,
    dirty: bool,
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("RustyPDF").join("state.ini"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = std::fs::read_to_string(path) else {
            return Self::default();
        };

        let mut cfg = Self::default();
        for line in content.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("dark_mode=") {
                cfg.dark_mode = v == "1" || v.eq_ignore_ascii_case("true");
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

        let mut out = String::with_capacity(512);
        out.push_str(if self.dark_mode {
            "dark_mode=1\n"
        } else {
            "dark_mode=0\n"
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
        for entry in self.recent.iter().take(MAX_RECENT_FILES) {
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
            self.dirty = false;
        }
    }

    pub fn set_dark_mode(&mut self, dark: bool) {
        if self.dark_mode != dark {
            self.dark_mode = dark;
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
            self.dirty = true;
        }
    }
}

fn normalize_path_key(path: &Path) -> String {
    // Windows paths are case-insensitive.
    path.to_string_lossy().to_ascii_lowercase()
}
