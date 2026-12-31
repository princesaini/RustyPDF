use std::collections::VecDeque;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

/// Base byte-budget for cached page bitmaps (16 MB floor; scales up to 3x viewport up to 64 MB
/// so two visible Fit Width pages on 1080p/1440p monitors never thrash).
pub const CACHE_BUDGET_MIN_BYTES: usize = 16 * 1024 * 1024;
pub const CACHE_BUDGET_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const CACHE_BUDGET_BYTES: usize = CACHE_BUDGET_MIN_BYTES;
/// Compact byte-budget for sidebar page thumbnails (holds ~36 crisp thumbnails).
pub const THUMB_CACHE_BUDGET_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageCacheKey {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    /// Non-zero when rendering a zoomed tile rather than the full page.
    pub tile_x: u32,
    pub tile_y: u32,
    pub full_w: u32,
    pub full_h: u32,
    pub rotate: i32,
    pub dark_mode: bool,
    pub invert_colors: bool,
}

struct CacheEntry {
    key: PageCacheKey,
    bitmap: ID2D1Bitmap,
    bytes: usize,
    last_used_gen: u64,
}

/// Bounded LRU cache holding only Direct2D bitmaps (CPU pixel buffers are freed immediately
/// after upload to halve RAM usage). Never evicts entries used in the current paint frame.
pub struct PageBitmapCache {
    entries: VecDeque<CacheEntry>,
    used_bytes: usize,
    budget_bytes: usize,
    frame_gen: u64,
}

impl PageBitmapCache {
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            used_bytes: 0,
            budget_bytes: budget_bytes.max(512 * 1024).min(CACHE_BUDGET_MAX_BYTES),
            frame_gen: 0,
        }
    }

    pub fn begin_frame(&mut self) {
        self.frame_gen = self.frame_gen.wrapping_add(1);
    }

    pub fn update_budget_for_viewport(&mut self, vw_px: u32, vh_px: u32) {
        let screen_bytes = (vw_px as usize)
            .saturating_mul(vh_px as usize)
            .saturating_mul(4);
        self.budget_bytes = screen_bytes
            .saturating_mul(3)
            .clamp(CACHE_BUDGET_MIN_BYTES, CACHE_BUDGET_MAX_BYTES);
    }

    pub fn get_exact(&mut self, key: PageCacheKey) -> Option<ID2D1Bitmap> {
        let pos = self.entries.iter().position(|e| e.key == key)?;
        let mut entry = self.entries.remove(pos)?;
        entry.last_used_gen = self.frame_gen;
        let bmp = entry.bitmap.clone();
        self.entries.push_front(entry);
        Some(bmp)
    }

    /// Return any cached full-page bitmap for the same page/rotation/theme to avoid white flash while zooming.
    pub fn get_fallback(
        &self,
        page_index: usize,
        rotate: i32,
        dark_mode: bool,
        invert_colors: bool,
    ) -> Option<ID2D1Bitmap> {
        self.entries
            .iter()
            .find(|e| {
                e.key.page_index == page_index
                    && e.key.rotate == rotate
                    && e.key.dark_mode == dark_mode
                    && e.key.invert_colors == invert_colors
                    && e.key.tile_x == 0
                    && e.key.tile_y == 0
                    && e.key.full_w == e.key.width
                    && e.key.full_h == e.key.height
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

        // Evict LRU entries not pinned by the current frame.
        while self.used_bytes.saturating_add(bytes) > self.budget_bytes {
            let Some(evict_idx) = self
                .entries
                .iter()
                .rposition(|e| e.last_used_gen != self.frame_gen)
            else {
                break;
            };
            if let Some(old) = self.entries.remove(evict_idx) {
                self.used_bytes = self.used_bytes.saturating_sub(old.bytes);
            }
        }

        // Always cache the entry if it fits, or if evicting everything non-current still couldn't fit it
        // (prevents immediate thrashing when a single visible page exceeds budget).
        if bytes <= self.budget_bytes
            || self
                .entries
                .iter()
                .all(|e| e.last_used_gen == self.frame_gen)
        {
            self.used_bytes = self.used_bytes.saturating_add(bytes);
            self.entries.push_front(CacheEntry {
                key,
                bitmap,
                bytes,
                last_used_gen: self.frame_gen,
            });
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.used_bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_scales_with_viewport_and_clamps() {
        let mut c = PageBitmapCache::new(CACHE_BUDGET_BYTES);
        // Small window clamps to 16 MB
        c.update_budget_for_viewport(800, 600);
        assert_eq!(c.budget_bytes, CACHE_BUDGET_MIN_BYTES);

        // 1920x1080 -> ~23.7 MB
        c.update_budget_for_viewport(1920, 1080);
        assert_eq!(c.budget_bytes, 1920 * 1080 * 4 * 3);

        // 4K clamps to 64 MB
        c.update_budget_for_viewport(3840, 2160);
        assert_eq!(c.budget_bytes, CACHE_BUDGET_MAX_BYTES);
    }
}
