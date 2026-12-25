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

/// Applies soft eye-friendly dark-mode color inversion to a BGRx buffer in-place.
/// Maps pure white (255) -> #1E1E22 and pure black (0) -> #E2E2E6, preserving hue
/// slightly better than naive 255 - x by inverting luminance with warm soft contrast.
#[inline]
pub fn invert_bgrx_soft(buf: &mut [u8]) {
    // Soft paper range: dark bg ~(30, 30, 34), light fg ~(228, 228, 232)
    // Using integer math for fast SIMD auto-vectorization.
    for px in buf.chunks_exact_mut(4) {
        let b = px[0] as u32;
        let g = px[1] as u32;
        let r = px[2] as u32;
        px[0] = (232 - ((b * 198) >> 8)) as u8;
        px[1] = (228 - ((g * 198) >> 8)) as u8;
        px[2] = (228 - ((r * 198) >> 8)) as u8;
        px[3] = 255;
    }
}
