/// Windows 11 Light and Dark color palettes (RGBA floats for Direct2D).
#[derive(Clone, Copy)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn hexa(rgb: u32, a: f32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub is_dark: bool,
    pub canvas_bg: Rgba,
    pub menubar_bg: Rgba,
    pub toolbar_bg: Rgba,
    pub sidebar_bg: Rgba,
    pub find_bg: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_text: Rgba,
    pub btn_hover: Rgba,
    pub btn_active: Rgba,
    pub input_bg: Rgba,
    pub input_bg_hex: u32,
    pub input_text_hex: u32,
    pub menu_bg_hex: u32,
    pub menu_hover_hex: u32,
    pub menu_text_hex: u32,
    pub menu_muted_hex: u32,
    pub menu_disabled_hex: u32,
    pub menu_border_hex: u32,
    pub menu_accent_hex: u32,
    pub page_shadow: Rgba,
    pub page_border: Rgba,
    pub select_fill: Rgba,
    pub match_fill: Rgba,
    pub match_active_fill: Rgba,
    pub match_active_stroke: Rgba,
    pub toast_bg: Rgba,
    pub toast_text: Rgba,
}

impl Theme {
    pub const fn light() -> Self {
        Self {
            is_dark: false,
            canvas_bg: Rgba::hex(0xE8EAEE),
            menubar_bg: Rgba::hex(0xF7F8FA),
            toolbar_bg: Rgba::hex(0xF7F8FA),
            sidebar_bg: Rgba::hex(0xF3F4F6),
            find_bg: Rgba::hex(0xFFFFFF),
            border: Rgba::hex(0xD8DCE2),
            text: Rgba::hex(0x181A1F),
            text_muted: Rgba::hex(0x5C6470),
            accent: Rgba::hex(0xB45309),       // Warm rust accent for RustyPDF
            accent_hover: Rgba::hex(0x92400E),
            accent_text: Rgba::hex(0xFFFFFF),
            btn_hover: Rgba::hexa(0x000000, 0.06),
            btn_active: Rgba::hexa(0xB45309, 0.14),
            input_bg: Rgba::hex(0xFFFFFF),
            input_bg_hex: 0xFFFFFF,
            input_text_hex: 0x181A1F,
            menu_bg_hex: 0xFFFFFF,
            menu_hover_hex: 0xEEF0F4,
            menu_text_hex: 0x181A1F,
            menu_muted_hex: 0x6B7280,
            menu_disabled_hex: 0x9CA3AF,
            menu_border_hex: 0xD8DCE2,
            menu_accent_hex: 0xB45309,
            page_shadow: Rgba::hexa(0x000000, 0.14),
            page_border: Rgba::hexa(0x000000, 0.08),
            select_fill: Rgba::hexa(0x2563EB, 0.28),
            match_fill: Rgba::hexa(0xFACC15, 0.42),
            match_active_fill: Rgba::hexa(0xF97316, 0.55),
            match_active_stroke: Rgba::hex(0xC2410C),
            toast_bg: Rgba::hexa(0x181A1F, 0.90),
            toast_text: Rgba::hex(0xFFFFFF),
        }
    }

    pub const fn dark() -> Self {
        Self {
            is_dark: true,
            canvas_bg: Rgba::hex(0x141518),
            menubar_bg: Rgba::hex(0x1F2025),
            toolbar_bg: Rgba::hex(0x1F2025),
            sidebar_bg: Rgba::hex(0x1B1C21),
            find_bg: Rgba::hex(0x27282F),
            border: Rgba::hex(0x32343D),
            text: Rgba::hex(0xECEEF2),
            text_muted: Rgba::hex(0x9CA3AF),
            accent: Rgba::hex(0xEA7A2E),       // Warm rust accent for dark mode
            accent_hover: Rgba::hex(0xF59249),
            accent_text: Rgba::hex(0xFFFFFF),
            btn_hover: Rgba::hexa(0xFFFFFF, 0.08),
            btn_active: Rgba::hexa(0xEA7A2E, 0.22),
            input_bg: Rgba::hex(0x2A2C34),
            input_bg_hex: 0x2A2C34,
            input_text_hex: 0xECEEF2,
            menu_bg_hex: 0x24252C,
            menu_hover_hex: 0x353742,
            menu_text_hex: 0xECEEF2,
            menu_muted_hex: 0x9CA3AF,
            menu_disabled_hex: 0x5C606D,
            menu_border_hex: 0x3B3E49,
            menu_accent_hex: 0xEA7A2E,
            page_shadow: Rgba::hexa(0x000000, 0.45),
            page_border: Rgba::hexa(0xFFFFFF, 0.06),
            select_fill: Rgba::hexa(0x60A5FA, 0.34),
            match_fill: Rgba::hexa(0xFACC15, 0.35),
            match_active_fill: Rgba::hexa(0xFB923C, 0.55),
            match_active_stroke: Rgba::hex(0xFDBA74),
            toast_bg: Rgba::hexa(0xECEEF2, 0.94),
            toast_text: Rgba::hex(0x141518),
        }
    }

    pub const fn for_mode(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

/// Applies soft eye-friendly dark-mode lightness inversion to a BGRx buffer in-place.
/// Maps pure white (255) -> #1E1E22 and pure black (0) -> #E2E2E6 while preserving hues
/// (so red stays red, blue links stay blue, and photos/charts don't turn into negatives).
#[inline]
pub fn invert_bgrx_soft(buf: &mut [u8]) {
    // Fast integer luminance shift: avoids floats, branches, and per-channel hue inversion.
    for px in buf.chunks_exact_mut(4) {
        let b = px[0] as i32;
        let g = px[1] as i32;
        let r = px[2] as i32;
        // Rec.601 luminance in 0..=255
        let lum = (r * 77 + g * 150 + b * 29) >> 8;
        // Invert luminance into soft paper range [30, 228]
        let target = 228 - ((lum * 198) >> 8);
        let delta = target - lum;
        // Keep a tiny cool tint on very dark paper pixels (#1E1E22) only when near-neutral.
        let spread = r.max(g).max(b) - r.min(g).min(b);
        let cool = if spread < 12 && target < 64 { 4 } else { 0 };
        px[0] = (b + delta + cool).clamp(0, 255) as u8;
        px[1] = (g + delta).clamp(0, 255) as u8;
        px[2] = (r + delta).clamp(0, 255) as u8;
        px[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_invert_maps_white_black_and_preserves_hue() {
        // White -> dark soft paper
        let mut white = [255, 255, 255, 255];
        invert_bgrx_soft(&mut white);
        assert!(white[2] <= 34 && white[1] <= 34 && white[0] <= 38);

        // Black -> light soft ink
        let mut black = [0, 0, 0, 255];
        invert_bgrx_soft(&mut black);
        assert!(black[2] >= 220 && black[1] >= 220 && black[0] >= 220);

        // Pure red stays dominantly red (not cyan!)
        let mut red = [0, 0, 255, 255];
        invert_bgrx_soft(&mut red);
        assert!(red[2] > red[1] && red[2] > red[0]);

        // Pure blue stays dominantly blue (not yellow!)
        let mut blue = [255, 0, 0, 255];
        invert_bgrx_soft(&mut blue);
        assert!(blue[0] > blue[1] && blue[0] > blue[2]);
    }
}
