use std::collections::VecDeque;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

/// Strict byte-budget for cached page bitmaps (16 MB max — keeps RAM ultra-lean while still
/// caching multiple crisp visible pages for instant scrolling).
pub const CACHE_BUDGET_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PageCacheKey {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    pub rotate: i32,
    pub dark_mode: bool,
}

struct CacheEntry {
    key: PageCacheKey,
    bitmap: ID2D1Bitmap,
    bytes: usize,
}

/// Bounded LRU cache holding only GPU/Direct2D bitmaps (CPU pixel buffers are freed immediately
/// after upload to halve RAM usage).
pub struct PageBitmapCache {
    entries: VecDeque<CacheEntry>,
    used_bytes: usize,
    budget_bytes: usize,
}

impl PageBitmapCache {
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            used_bytes: 0,
            budget_bytes,
        }
    }

    pub fn get_exact(&mut self, key: PageCacheKey) -> Option<ID2D1Bitmap> {
        let pos = self.entries.iter().position(|e| e.key == key)?;
        let entry = self.entries.remove(pos)?;
        let bmp = entry.bitmap.clone();
        self.entries.push_front(entry);
        Some(bmp)
    }

    /// Return any cached bitmap for the same page/rotation/theme to prevent white flash while zooming.
    pub fn get_fallback(
        &self,
        page_index: usize,
        rotate: i32,
        dark_mode: bool,
    ) -> Option<ID2D1Bitmap> {
        self.entries
            .iter()
            .find(|e| {
                e.key.page_index == page_index
                    && e.key.rotate == rotate
                    && e.key.dark_mode == dark_mode
            })
            .map(|e| e.bitmap.clone())
    }

    pub fn insert(&mut self, key: PageCacheKey, bitmap: ID2D1Bitmap) {
        let bytes = (key.width as usize)
            .saturating_mul(key.height as usize)
            .saturating_mul(4);

        // Remove existing exact match if present.
        if let Some(pos) = self.entries.iter().position(|e| e.key == key) {
            if let Some(old) = self.entries.remove(pos) {
                self.used_bytes = self.used_bytes.saturating_sub(old.bytes);
            }
        }

        while self.used_bytes.saturating_add(bytes) > self.budget_bytes && !self.entries.is_empty()
        {
            if let Some(old) = self.entries.pop_back() {
                self.used_bytes = self.used_bytes.saturating_sub(old.bytes);
            }
        }

        // Only cache if single page fits within budget (or if cache is empty).
        if bytes <= self.budget_bytes || self.entries.is_empty() {
            self.used_bytes = self.used_bytes.saturating_add(bytes);
            self.entries.push_front(CacheEntry { key, bitmap, bytes });
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.used_bytes = 0;
    }
}
