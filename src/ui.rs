use crate::theme::{Rgba, Theme};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN, D2D_RECT_F, D2D_SIZE_F,
};
use windows_numerics::Vector2 as D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES,
};

pub const TOOLBAR_HEIGHT: f32 = 44.0;
pub const SIDEBAR_WIDTH: f32 = 256.0;
pub const FIND_BAR_W: f32 = 408.0;
pub const FIND_BAR_H: f32 = 38.0;
pub const PAGE_GAP: f32 = 16.0;
pub const PAGE_PAD: f32 = 20.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolBtn {
    Open,
    Sidebar,
    PrevPage,
    NextPage,
    ZoomOut,
    ZoomIn,
    FitWidth,
    FitPage,
    TwoPage,
    Rotate,
    Find,
    Theme,
    Print,
    // Find bar buttons
    FindCase,
    FindWhole,
    FindPrev,
    FindNext,
    FindClose,
    // Empty state button
    EmptyOpen,
}

#[derive(Clone, Copy)]
pub struct ButtonRect {
    pub id: ToolBtn,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub active: bool,
    pub disabled: bool,
}

impl ButtonRect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

pub struct ToolbarLayout {
    pub buttons: Vec<ButtonRect>,
    pub page_box: D2D_RECT_F,
    pub page_total_x: f32,
    pub zoom_label_rect: D2D_RECT_F,
    pub sep_xs: Vec<f32>,
}

pub fn build_toolbar_layout(
    width: f32,
    top_y: f32,
    has_doc: bool,
    sidebar_open: bool,
    fit_width: bool,
    fit_page: bool,
    two_page: bool,
    find_open: bool,
    dark_mode: bool,
) -> ToolbarLayout {
    let mut buttons = Vec::with_capacity(14);
    let mut sep_xs = Vec::with_capacity(5);
    let bh = 30.0;
    let bw = 32.0;
    let by = top_y + (TOOLBAR_HEIGHT - bh) * 0.5;
    let gap = 3.0;

    // Left cluster: Open, Sidebar
    let mut x = 10.0;
    buttons.push(ButtonRect {
        id: ToolBtn::Open,
        x,
        y: by,
        w: bw,
        h: bh,
        active: false,
        disabled: false,
    });
    x += bw + gap;
    buttons.push(ButtonRect {
        id: ToolBtn::Sidebar,
        x,
        y: by,
        w: bw,
        h: bh,
        active: sidebar_open,
        disabled: !has_doc,
    });
    x += bw + 8.0;
    sep_xs.push(x);
    x += 9.0;

    // Center-left: Page navigation
    let page_box_w = 44.0;
    let mut nx = x;
    buttons.push(ButtonRect {
        id: ToolBtn::PrevPage,
        x: nx,
        y: by,
        w: bw,
        h: bh,
        active: false,
        disabled: !has_doc,
    });
    nx += bw + gap;
    let page_box = D2D_RECT_F {
        left: nx,
        top: by + 2.0,
        right: nx + page_box_w,
        bottom: by + bh - 2.0,
    };
    let page_total_x = nx + page_box_w + 5.0;
    nx += page_box_w + 36.0 + gap;
    buttons.push(ButtonRect {
        id: ToolBtn::NextPage,
        x: nx,
        y: by,
        w: bw,
        h: bh,
        active: false,
        disabled: !has_doc,
    });
    x = nx + bw + 8.0;
    sep_xs.push(x);
    x += 9.0;

    // Right-center: Zoom controls
    let compact = width < 560.0;
    buttons.push(ButtonRect {
        id: ToolBtn::ZoomOut,
        x,
        y: by,
        w: bw,
        h: bh,
        active: false,
        disabled: !has_doc,
    });
    x += bw + 1.0;
    let zoom_label_rect = D2D_RECT_F {
        left: x,
        top: by,
        right: x + 42.0,
        bottom: by + bh,
    };
    x += 43.0;
    buttons.push(ButtonRect {
        id: ToolBtn::ZoomIn,
        x,
        y: by,
        w: bw,
        h: bh,
        active: false,
        disabled: !has_doc,
    });
    x += bw + 5.0;
    if !compact {
        buttons.push(ButtonRect {
            id: ToolBtn::FitWidth,
            x,
            y: by,
            w: bw,
            h: bh,
            active: fit_width,
            disabled: !has_doc,
        });
        x += bw + gap;
        buttons.push(ButtonRect {
            id: ToolBtn::FitPage,
            x,
            y: by,
            w: bw,
            h: bh,
            active: fit_page,
            disabled: !has_doc,
        });
        x += bw + gap;
        buttons.push(ButtonRect {
            id: ToolBtn::TwoPage,
            x,
            y: by,
            w: bw,
            h: bh,
            active: two_page,
            disabled: !has_doc,
        });
        x += bw + gap;
        buttons.push(ButtonRect {
            id: ToolBtn::Rotate,
            x,
            y: by,
            w: bw,
            h: bh,
            active: false,
            disabled: !has_doc,
        });
    }

    // Right cluster: Find, Dark/Light, Print
    let right_count = 3.0;
    let rx_start = (width - 10.0 - (right_count * bw + (right_count - 1.0) * gap)).max(x + 12.0);
    let mut rx = rx_start;
    buttons.push(ButtonRect {
        id: ToolBtn::Find,
        x: rx,
        y: by,
        w: bw,
        h: bh,
        active: find_open,
        disabled: !has_doc,
    });
    rx += bw + gap;
    buttons.push(ButtonRect {
        id: ToolBtn::Theme,
        x: rx,
        y: by,
        w: bw,
        h: bh,
        active: dark_mode,
        disabled: false,
    });
    rx += bw + gap;
    buttons.push(ButtonRect {
        id: ToolBtn::Print,
        x: rx,
        y: by,
        w: bw,
        h: bh,
        active: false,
        disabled: !has_doc,
    });

    ToolbarLayout {
        buttons,
        page_box,
        page_total_x,
        zoom_label_rect,
        sep_xs,
    }
}

pub fn find_bar_rect(win_w: f32, top_offset: f32) -> D2D_RECT_F {
    let right = win_w - 16.0;
    let left = (right - FIND_BAR_W).max(16.0);
    let top = top_offset + 10.0;
    D2D_RECT_F {
        left,
        top,
        right,
        bottom: top + FIND_BAR_H,
    }
}

pub fn find_bar_buttons(bar: D2D_RECT_F, case_active: bool, whole_active: bool) -> [ButtonRect; 5] {
    let bh = 26.0;
    let bw = 26.0;
    let by = bar.top + (FIND_BAR_H - bh) * 0.5;
    let close_x = bar.right - 6.0 - bw;
    let next_x = close_x - 2.0 - bw;
    let prev_x = next_x - 2.0 - bw;
    let whole_x = prev_x - 6.0 - bw;
    let case_x = whole_x - 2.0 - bw;
    [
        ButtonRect {
            id: ToolBtn::FindCase,
            x: case_x,
            y: by,
            w: bw,
            h: bh,
            active: case_active,
            disabled: false,
        },
        ButtonRect {
            id: ToolBtn::FindWhole,
            x: whole_x,
            y: by,
            w: bw,
            h: bh,
            active: whole_active,
            disabled: false,
        },
        ButtonRect {
            id: ToolBtn::FindPrev,
            x: prev_x,
            y: by,
            w: bw,
            h: bh,
            active: false,
            disabled: false,
        },
        ButtonRect {
            id: ToolBtn::FindNext,
            x: next_x,
            y: by,
            w: bw,
            h: bh,
            active: false,
            disabled: false,
        },
        ButtonRect {
            id: ToolBtn::FindClose,
            x: close_x,
            y: by,
            w: bw,
            h: bh,
            active: false,
            disabled: false,
        },
    ]
}

#[inline]
pub fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub fn make_stroke_style(factory: &ID2D1Factory) -> Option<ID2D1StrokeStyle> {
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 2.0,
        ..Default::default()
    };
    unsafe { factory.CreateStrokeStyle(&props, None).ok() }
}

/// Draws crisp vector toolbar icons centered inside `btn` using Direct2D geometry.
pub fn draw_icon(
    rt: &ID2D1HwndRenderTarget,
    factory: &ID2D1Factory,
    stroke_style: Option<&ID2D1StrokeStyle>,
    brush: &ID2D1SolidColorBrush,
    id: ToolBtn,
    btn: &ButtonRect,
    theme: &Theme,
) {
    let cx = btn.x + btn.w * 0.5;
    let cy = btn.y + btn.h * 0.5;
    let sw = 1.5;

    let color = if btn.disabled {
        Rgba {
            r: theme.text_muted.r,
            g: theme.text_muted.g,
            b: theme.text_muted.b,
            a: 0.35,
        }
    } else if btn.active {
        theme.accent
    } else {
        theme.text
    };
    unsafe { brush.SetColor(&d2d_color(color)) };

    let line = |x1: f32, y1: f32, x2: f32, y2: f32| unsafe {
        rt.DrawLine(
            D2D_POINT_2F { x: x1, y: y1 },
            D2D_POINT_2F { x: x2, y: y2 },
            brush,
            sw,
            stroke_style,
        );
    };

    let polyline = |pts: &[(f32, f32)], closed: bool| unsafe {
        let Ok(geo) = factory.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = geo.Open() else {
            return;
        };
        if let Some(&(x0, y0)) = pts.first() {
            sink.BeginFigure(D2D_POINT_2F { x: x0, y: y0 }, D2D1_FIGURE_BEGIN_HOLLOW);
            for &(px, py) in &pts[1..] {
                sink.AddLine(D2D_POINT_2F { x: px, y: py });
            }
            sink.EndFigure(if closed {
                windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
        }
        if sink.Close().is_ok() {
            rt.DrawGeometry(&geo, brush, sw, stroke_style);
        }
    };

    match id {
        ToolBtn::Open | ToolBtn::EmptyOpen => {
            // Minimal folder outline
            polyline(
                &[
                    (cx - 7.0, cy - 5.0),
                    (cx - 2.0, cy - 5.0),
                    (cx - 0.5, cy - 3.0),
                    (cx + 7.0, cy - 3.0),
                    (cx + 7.0, cy + 5.5),
                    (cx - 7.0, cy + 5.5),
                ],
                true,
            );
        }
        ToolBtn::Sidebar => {
            // Window with left pane
            let r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 7.0,
                    top: cy - 5.5,
                    right: cx + 7.0,
                    bottom: cy + 5.5,
                },
                radiusX: 1.5,
                radiusY: 1.5,
            };
            unsafe { rt.DrawRoundedRectangle(&r, brush, sw, stroke_style) };
            line(cx - 2.0, cy - 5.5, cx - 2.0, cy + 5.5);
        }
        ToolBtn::PrevPage => {
            polyline(
                &[
                    (cx + 2.0, cy - 5.0),
                    (cx - 3.0, cy),
                    (cx + 2.0, cy + 5.0),
                ],
                false,
            );
        }
        ToolBtn::NextPage => {
            polyline(
                &[
                    (cx - 2.0, cy - 5.0),
                    (cx + 3.0, cy),
                    (cx - 2.0, cy + 5.0),
                ],
                false,
            );
        }
        ToolBtn::FindPrev => {
            polyline(
                &[
                    (cx - 4.0, cy + 2.0),
                    (cx, cy - 2.5),
                    (cx + 4.0, cy + 2.0),
                ],
                false,
            );
        }
        ToolBtn::FindNext => {
            polyline(
                &[
                    (cx - 4.0, cy - 2.0),
                    (cx, cy + 2.5),
                    (cx + 4.0, cy - 2.0),
                ],
                false,
            );
        }
        ToolBtn::ZoomOut => {
            line(cx - 5.0, cy, cx + 5.0, cy);
        }
        ToolBtn::ZoomIn => {
            line(cx - 5.0, cy, cx + 5.0, cy);
            line(cx, cy - 5.0, cx, cy + 5.0);
        }
        ToolBtn::FitWidth => {
            // Left/right arrows inside subtle frame
            line(cx - 7.0, cy - 5.0, cx - 7.0, cy + 5.0);
            line(cx + 7.0, cy - 5.0, cx + 7.0, cy + 5.0);
            line(cx - 4.0, cy, cx + 4.0, cy);
            polyline(&[(cx - 1.8, cy - 2.5), (cx - 4.3, cy), (cx - 1.8, cy + 2.5)], false);
            polyline(&[(cx + 1.8, cy - 2.5), (cx + 4.3, cy), (cx + 1.8, cy + 2.5)], false);
        }
        ToolBtn::FitPage => {
            // Corner brackets representing full page fit
            polyline(&[(cx - 6.0, cy - 2.5), (cx - 6.0, cy - 6.0), (cx - 2.5, cy - 6.0)], false);
            polyline(&[(cx + 2.5, cy - 6.0), (cx + 6.0, cy - 6.0), (cx + 6.0, cy - 2.5)], false);
            polyline(&[(cx - 6.0, cy + 2.5), (cx - 6.0, cy + 6.0), (cx - 2.5, cy + 6.0)], false);
            polyline(&[(cx + 2.5, cy + 6.0), (cx + 6.0, cy + 6.0), (cx + 6.0, cy + 2.5)], false);
        }
        ToolBtn::TwoPage => {
            // Two side-by-side page outlines
            let left = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 7.5,
                    top: cy - 5.8,
                    right: cx - 1.0,
                    bottom: cy + 5.8,
                },
                radiusX: 1.2,
                radiusY: 1.2,
            };
            let right = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx + 1.0,
                    top: cy - 5.8,
                    right: cx + 7.5,
                    bottom: cy + 5.8,
                },
                radiusX: 1.2,
                radiusY: 1.2,
            };
            unsafe {
                rt.DrawRoundedRectangle(&left, brush, sw, stroke_style);
                rt.DrawRoundedRectangle(&right, brush, sw, stroke_style);
            }
        }
        ToolBtn::Rotate => {
            // Clockwise 270-degree circular arrow centered at (cx, cy)
            let r = 5.0;
            unsafe {
                let Ok(geo) = factory.CreatePathGeometry() else {
                    return;
                };
                let Ok(sink) = geo.Open() else {
                    return;
                };
                sink.BeginFigure(D2D_POINT_2F { x: cx + r, y: cy }, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&windows::Win32::Graphics::Direct2D::D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F { x: cx, y: cy - r },
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: windows::Win32::Graphics::Direct2D::D2D1_ARC_SIZE_LARGE,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geo, brush, sw, stroke_style);
                }
            }
            polyline(
                &[
                    (cx - 1.5, cy - r - 2.6),
                    (cx + 1.4, cy - r),
                    (cx - 1.5, cy - r + 2.6),
                ],
                false,
            );
        }
        ToolBtn::Find => {
            unsafe {
                rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: cx - 1.5,
                            y: cy - 1.5,
                        },
                        radiusX: 4.8,
                        radiusY: 4.8,
                    },
                    brush,
                    sw,
                    stroke_style,
                );
            }
            line(cx + 2.0, cy + 2.0, cx + 6.2, cy + 6.2);
        }
        ToolBtn::Theme => {
            if theme.is_dark {
                // Sun icon
                unsafe {
                    rt.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: 3.3,
                            radiusY: 3.3,
                        },
                        brush,
                        sw,
                        stroke_style,
                    );
                }
                for i in 0..8 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                    line(
                        cx + a.cos() * 5.2,
                        cy + a.sin() * 5.2,
                        cx + a.cos() * 6.8,
                        cy + a.sin() * 6.8,
                    );
                }
            } else {
                // Crescent moon
                unsafe {
                    let Ok(geo) = factory.CreatePathGeometry() else {
                        return;
                    };
                    let Ok(sink) = geo.Open() else {
                        return;
                    };
                    sink.BeginFigure(D2D_POINT_2F { x: cx + 2.0, y: cy - 5.5 }, D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddArc(&windows::Win32::Graphics::Direct2D::D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: cx + 5.5, y: cy + 2.2 },
                        size: D2D_SIZE_F { width: 5.8, height: 5.8 },
                        rotationAngle: 0.0,
                        sweepDirection: windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                        arcSize: windows::Win32::Graphics::Direct2D::D2D1_ARC_SIZE_LARGE,
                    });
                    sink.AddArc(&windows::Win32::Graphics::Direct2D::D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: cx + 2.0, y: cy - 5.5 },
                        size: D2D_SIZE_F { width: 5.2, height: 5.2 },
                        rotationAngle: 0.0,
                        sweepDirection: windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: windows::Win32::Graphics::Direct2D::D2D1_ARC_SIZE_SMALL,
                    });
                    sink.EndFigure(windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_CLOSED);
                    if sink.Close().is_ok() {
                        rt.DrawGeometry(&geo, brush, sw, stroke_style);
                    }
                }
            }
        }
        ToolBtn::Print => {
            // Classic printer outline
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - 6.5,
                    top: cy - 2.0,
                    right: cx + 6.5,
                    bottom: cy + 3.8,
                },
                radiusX: 1.2,
                radiusY: 1.2,
            };
            unsafe { rt.DrawRoundedRectangle(&body, brush, sw, stroke_style) };
            polyline(
                &[
                    (cx - 4.0, cy - 2.0),
                    (cx - 4.0, cy - 6.0),
                    (cx + 4.0, cy - 6.0),
                    (cx + 4.0, cy - 2.0),
                ],
                false,
            );
            polyline(
                &[
                    (cx - 3.8, cy + 1.5),
                    (cx - 3.8, cy + 6.2),
                    (cx + 3.8, cy + 6.2),
                    (cx + 3.8, cy + 1.5),
                ],
                false,
            );
        }
        ToolBtn::FindClose => {
            line(cx - 4.0, cy - 4.0, cx + 4.0, cy + 4.0);
            line(cx + 4.0, cy - 4.0, cx - 4.0, cy + 4.0);
        }
        ToolBtn::FindCase | ToolBtn::FindWhole => {
            // Rendered as crisp DirectWrite text ("Aa" / "ab") in draw_find_bar.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_layout_wide_vs_compact_and_disabled() {
        let wide_no_doc = build_toolbar_layout(960.0, 26.0, false, false, false, false, false, false, false);
        assert!(wide_no_doc.buttons.iter().any(|b| b.id == ToolBtn::FitWidth));
        assert!(wide_no_doc.buttons.iter().any(|b| b.id == ToolBtn::TwoPage));
        assert!(wide_no_doc.buttons.iter().any(|b| b.id == ToolBtn::Rotate));
        // Open and Theme stay enabled without a document; Print/Find/FitWidth are disabled.
        assert!(!wide_no_doc.buttons.iter().find(|b| b.id == ToolBtn::Open).unwrap().disabled);
        assert!(!wide_no_doc.buttons.iter().find(|b| b.id == ToolBtn::Theme).unwrap().disabled);
        assert!(wide_no_doc.buttons.iter().find(|b| b.id == ToolBtn::Print).unwrap().disabled);
        assert!(wide_no_doc.buttons.iter().find(|b| b.id == ToolBtn::Find).unwrap().disabled);
        assert!(wide_no_doc.buttons.iter().find(|b| b.id == ToolBtn::FitWidth).unwrap().disabled);

        let compact = build_toolbar_layout(480.0, 26.0, true, true, true, false, true, true, true);
        assert!(!compact.buttons.iter().any(|b| b.id == ToolBtn::FitWidth));
        assert!(!compact.buttons.iter().any(|b| b.id == ToolBtn::TwoPage));
        assert!(!compact.buttons.iter().any(|b| b.id == ToolBtn::Rotate));
        assert!(compact.buttons.iter().find(|b| b.id == ToolBtn::Sidebar).unwrap().active);
        assert!(compact.buttons.iter().find(|b| b.id == ToolBtn::Find).unwrap().active);
        assert!(!compact.buttons.iter().find(|b| b.id == ToolBtn::Print).unwrap().disabled);
    }
}
