//! Sistem desain ExtPeak: WinUI 3 / Fluent Design 2 native ala aplikasi
//! bawaan Windows 11 (Kalkulator, Jam, Pengaturan, Media Player).
//!
//! Arsitektur permukaan berlapis (Layered Surfaces):
//!   * Mica base (`bg`): `#F3F3F3` terang / `#202020` gelap (NavigationView, header, status bar);
//!   * Elevated layer (`layer`): `#F9F9F9` terang / `#272727` gelap (kanvas konten utama bersudut bulat kiri-atas);
//!   * Card / Control (`surface`): `#FFFFFF` terang / `#2C2C2C` gelap dengan bevel 1px khas WinUI 3;
//!   * Aksen Windows 11 (`#0067C0` terang, `#4CC2FF` gelap) + mikro-animasi halus di semua interaksi.

use eframe::egui::{
    self, epaint::StrokeKind, pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily,
    FontId, Frame, Id, Layout, Margin, Rect, Response, RichText, Sense, Shadow, Stroke, TextStyle,
    Ui,
};

use crate::settings::ThemeSetting;

// ---------------------------------------------------------------
// Palet WinUI 3 / Fluent 2
// ---------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Palette {
    /// Latar Mica dasar (NavigationView, header tipis, status bar).
    pub bg: Color32,
    /// Kanvas konten utama yang terangkat di atas Mica.
    pub layer: Color32,
    /// Permukaan kartu, kontrol, dan dialog.
    pub surface: Color32,
    /// Latar kartu saat di-hover.
    pub card_hover: Color32,
    /// Latar input dan area cekung.
    pub input: Color32,
    /// Latar tombol/baris halus saat hover (SubtleFillColorSecondary).
    pub subtle_hover: Color32,
    /// Latar tombol/baris halus saat ditekan (SubtleFillColorTertiary).
    pub subtle_pressed: Color32,
    /// Garis tepi halus (CardStrokeColorDefault).
    pub border: Color32,
    /// Garis tepi kontrol yang lebih tegas.
    pub border_strong: Color32,
    /// Sorotan bevel atas (untuk kedalaman kartu/tombol WinUI 3).
    pub bevel_top: Color32,
    /// Bayangan bevel bawah (elevation border bawah tombol WinUI 3).
    pub bevel_bottom: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub hover: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub folder: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let pr = ((r as u16 * a as u16 + 127) / 255) as u8;
    let pg = ((g as u16 * a as u16 + 127) / 255) as u8;
    let pb = ((b as u16 * a as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(pr, pg, pb, a)
}

pub const LIGHT: Palette = Palette {
    bg: rgb(0xF3, 0xF3, 0xF3),
    layer: rgb(0xFB, 0xFB, 0xFB),
    surface: rgb(0xFF, 0xFF, 0xFF),
    card_hover: rgb(0xF6, 0xF6, 0xF6),
    input: rgb(0xFF, 0xFF, 0xFF),
    subtle_hover: rgb(0xE6, 0xE6, 0xE6),
    subtle_pressed: rgb(0xDC, 0xDC, 0xDC),
    border: rgb(0xE5, 0xE5, 0xE5),
    border_strong: rgb(0xD6, 0xD6, 0xD6),
    bevel_top: rgba(0x00, 0x00, 0x00, 12),
    bevel_bottom: rgb(0xC8, 0xC8, 0xC8),
    text: rgb(0x1A, 0x1A, 0x1A),
    muted: rgb(0x5D, 0x5D, 0x5D),
    faint: rgb(0x8A, 0x8A, 0x8A),
    hover: rgb(0xEB, 0xEB, 0xEB),
    accent: rgb(0x00, 0x67, 0xC0),
    accent_hover: rgb(0x19, 0x75, 0xC5),
    accent_pressed: rgb(0x00, 0x54, 0x9E),
    accent_soft: rgb(0xEA, 0xF2, 0xFB),
    on_accent: rgb(0xFF, 0xFF, 0xFF),
    danger: rgb(0xC4, 0x2B, 0x1C),
    danger_soft: rgb(0xFD, 0xEC, 0xEC),
    warn: rgb(0x9D, 0x5D, 0x00),
    warn_soft: rgb(0xFF, 0xF4, 0xCE),
    success: rgb(0x0F, 0x7B, 0x0F),
    success_soft: rgb(0xDF, 0xF6, 0xDD),
    folder: rgb(0xE8, 0xA3, 0x3D),
};

pub const DARK: Palette = Palette {
    bg: rgb(0x20, 0x20, 0x20),
    layer: rgb(0x27, 0x27, 0x27),
    surface: rgb(0x2D, 0x2D, 0x2D),
    card_hover: rgb(0x33, 0x33, 0x33),
    input: rgb(0x2B, 0x2B, 0x2B),
    subtle_hover: rgba(0xFF, 0xFF, 0xFF, 15),
    subtle_pressed: rgba(0xFF, 0xFF, 0xFF, 10),
    border: rgb(0x37, 0x37, 0x37),
    border_strong: rgb(0x47, 0x47, 0x47),
    bevel_top: rgba(0xFF, 0xFF, 0xFF, 24),
    bevel_bottom: rgba(0x00, 0x00, 0x00, 50),
    text: rgb(0xFF, 0xFF, 0xFF),
    muted: rgb(0xB8, 0xB8, 0xB8),
    faint: rgb(0x88, 0x88, 0x88),
    hover: rgb(0x36, 0x36, 0x36),
    accent: rgb(0x4C, 0xC2, 0xFF),
    accent_hover: rgb(0x60, 0xCD, 0xFF),
    accent_pressed: rgb(0x42, 0xB1, 0xEC),
    accent_soft: rgb(0x16, 0x38, 0x4D),
    on_accent: rgb(0x00, 0x00, 0x00),
    danger: rgb(0xFF, 0x99, 0xA4),
    danger_soft: rgb(0x44, 0x27, 0x26),
    warn: rgb(0xFC, 0xE1, 0x00),
    warn_soft: rgb(0x43, 0x35, 0x19),
    success: rgb(0x6C, 0xCB, 0x5F),
    success_soft: rgb(0x39, 0x3D, 0x1B),
    folder: rgb(0xE5, 0xB0, 0x4A),
};

/// Palet sesuai tema yang sedang aktif pada `ui`.
pub fn pal(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode {
        DARK
    } else {
        LIGHT
    }
}

/// Palet sesuai tema yang sedang aktif pada konteks.
pub fn pal_ctx(ctx: &egui::Context) -> Palette {
    if ctx.global_style().visuals.dark_mode {
        DARK
    } else {
        LIGHT
    }
}

// ---------------------------------------------------------------
// Utilitas gerak & animasi halus (WinUI 3 Motion)
// ---------------------------------------------------------------

/// Kurva FastOutSlowIn / Cubic-Out khas transisi Fluent Windows 11.
pub fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// Interpolasi linear warna RGBA yang halus untuk transisi hover/press/fokus.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let k = t.clamp(0.0, 1.0);
    let lerp_u8 = |u: u8, v: u8| -> u8 {
        (u as f32 + (v as f32 - u as f32) * k)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(
        lerp_u8(a.r(), b.r()),
        lerp_u8(a.g(), b.g()),
        lerp_u8(a.b(), b.b()),
        lerp_u8(a.a(), b.a()),
    )
}

/// Skalakan transparansi warna untuk animasi fade-in/fade-out.
pub fn with_alpha(c: Color32, factor: f32) -> Color32 {
    let k = factor.clamp(0.0, 1.0);
    let scale = |v: u8| -> u8 { (v as f32 * k).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_premultiplied(scale(c.r()), scale(c.g()), scale(c.b()), scale(c.a()))
}

/// Animasi boolean halus responsif berbasis egui (untuk hover, press, fokus).
pub fn anim_state(ui: &Ui, id: Id, active: bool) -> f32 {
    ui.ctx().animate_bool_responsive(id, active)
}

// ---------------------------------------------------------------
// Radius dan ukuran
// ---------------------------------------------------------------

/// Nama keluarga font tebal.
pub const BOLD: &str = "bold";

pub const R_CONTROL: u8 = 4;
pub const R_CARD: u8 = 8;
pub const R_SURFACE_CARD: u8 = 6;
pub const R_DIALOG: u8 = 8;
pub const CONTROL_H: f32 = 32.0;
pub const ROW_H: f32 = 42.0;

// ---------------------------------------------------------------
// Pemasangan style global
// ---------------------------------------------------------------

pub fn install(ctx: &egui::Context, theme: ThemeSetting) {
    ctx.set_theme(match theme {
        ThemeSetting::System => egui::ThemePreference::System,
        ThemeSetting::Light => egui::ThemePreference::Light,
        ThemeSetting::Dark => egui::ThemePreference::Dark,
    });

    let mut fonts = egui::FontDefinitions::default();
    // Gunakan Segoe UI untuk semua style teks.
    for (key, path) in [
        ("segoe", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("segoe-semi", "C:\\Windows\\Fonts\\seguisb.ttf"),
        ("segoe-bold", "C:\\Windows\\Fonts\\segoeuib.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(key.into(), egui::FontData::from_owned(bytes).into());
        }
    }
    if fonts.font_data.contains_key("segoe") {
        if let Some(keys) = fonts.families.get_mut(&FontFamily::Proportional) {
            keys.insert(0, "segoe".into());
        }
        if let Some(keys) = fonts.families.get_mut(&FontFamily::Monospace) {
            keys.insert(0, "segoe".into());
        }
    }
    // Keluarga "bold": Segoe UI Semibold/Bold ala Windows 11 bila tersedia.
    let mut bold_keys: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if fonts.font_data.contains_key("segoe-bold") {
        bold_keys.insert(0, "segoe-bold".into());
    }
    if fonts.font_data.contains_key("segoe-semi") {
        bold_keys.insert(0, "segoe-semi".into());
    }
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_keys);
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);

    apply_visuals(ctx);
}

/// Dipanggil ulang saat tema berubah supaya palet ikut berganti.
pub fn apply_visuals(ctx: &egui::Context) {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let p = if theme == egui::Theme::Dark {
            DARK
        } else {
            LIGHT
        };
        ctx.style_mut_of(theme, |style| {
            style.animation_time = 0.14;
            style.text_styles = [
                (TextStyle::Small, FontId::proportional(11.5)),
                (TextStyle::Body, FontId::proportional(13.5)),
                (TextStyle::Button, FontId::proportional(13.5)),
                (TextStyle::Heading, FontId::proportional(20.0)),
                (TextStyle::Monospace, FontId::monospace(12.5)),
            ]
            .into();

            style.interaction.selectable_labels = false;
            let sp = &mut style.spacing;
            sp.item_spacing = vec2(8.0, 8.0);
            sp.button_padding = vec2(12.0, 6.0);
            sp.interact_size = vec2(32.0, CONTROL_H);
            sp.window_margin = Margin::same(0);
            sp.menu_margin = Margin::same(6);
            sp.indent = 16.0;
            sp.scroll.bar_width = 6.0;
            sp.scroll.floating = true;
            sp.scroll.floating_width = 3.0;
            sp.scroll.foreground_color = false;

            let v = &mut style.visuals;
            v.dark_mode = theme == egui::Theme::Dark;
            v.override_text_color = None;
            v.panel_fill = p.layer;
            v.window_fill = p.surface;
            v.extreme_bg_color = p.input;
            v.faint_bg_color = p.bg;
            v.code_bg_color = p.input;
            v.hyperlink_color = p.accent;
            v.warn_fg_color = p.warn;
            v.error_fg_color = p.danger;
            v.window_corner_radius = CornerRadius::same(R_DIALOG);
            v.menu_corner_radius = CornerRadius::same(R_CONTROL + 2);
            v.window_stroke = Stroke::new(1.0, p.border);
            v.window_shadow = Shadow {
                offset: [0, 14],
                blur: 42,
                spread: 0,
                color: Color32::from_black_alpha(if v.dark_mode { 150 } else { 38 }),
            };
            v.popup_shadow = Shadow {
                offset: [0, 6],
                blur: 20,
                spread: 0,
                color: Color32::from_black_alpha(if v.dark_mode { 120 } else { 28 }),
            };
            v.selection.bg_fill = p.accent_soft;
            v.selection.stroke = Stroke::NONE;
            v.text_cursor.stroke = Stroke::new(1.5, p.accent);
            v.striped = false;
            v.slider_trailing_fill = true;

            let r = CornerRadius::same(R_CONTROL);
            let w = &mut v.widgets;

            w.noninteractive.bg_fill = p.surface;
            w.noninteractive.weak_bg_fill = p.surface;
            w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
            w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
            w.noninteractive.corner_radius = r;

            w.inactive.bg_fill = p.input;
            w.inactive.weak_bg_fill = p.surface;
            w.inactive.bg_stroke = Stroke::new(1.0, p.border);
            w.inactive.fg_stroke = Stroke::new(1.0, p.text);
            w.inactive.corner_radius = r;

            w.hovered.bg_fill = p.hover;
            w.hovered.weak_bg_fill = p.hover;
            w.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
            w.hovered.fg_stroke = Stroke::new(1.0, p.text);
            w.hovered.corner_radius = r;
            w.hovered.expansion = 0.0;

            w.active.bg_fill = p.accent_soft;
            w.active.weak_bg_fill = p.accent_soft;
            w.active.bg_stroke = Stroke::new(1.0, p.border_strong);
            w.active.fg_stroke = Stroke::new(1.0, p.text);
            w.active.corner_radius = r;
            w.active.expansion = 0.0;

            w.open.bg_fill = p.hover;
            w.open.weak_bg_fill = p.hover;
            w.open.bg_stroke = Stroke::new(1.0, p.border_strong);
            w.open.fg_stroke = Stroke::new(1.0, p.text);
            w.open.corner_radius = r;
        });
    }
}

// ---------------------------------------------------------------
// Bingkai (frame)
// ---------------------------------------------------------------

pub fn panel_frame(fill: Color32, margin: Margin) -> Frame {
    Frame::new().fill(fill).inner_margin(margin)
}

pub fn card_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(R_SURFACE_CARD))
        .inner_margin(Margin::same(16))
}

pub fn dialog_frame(p: &Palette, dark: bool) -> Frame {
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border_strong))
        .corner_radius(CornerRadius::same(R_DIALOG))
        .inner_margin(Margin::same(24))
        .shadow(Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 180 } else { 52 }),
        })
}

/// Menggambar bevel tipis 1px khas kontrol WinUI 3 (garis atas lebih terang di gelap,
/// garis bawah sedikit lebih tegas di terang).
pub fn paint_win11_bevel(ui: &Ui, rect: Rect, p: &Palette) {
    let dark = ui.visuals().dark_mode;
    let inset = 4.0;
    if rect.width() <= inset * 2.0 {
        return;
    }
    if dark {
        ui.painter().hline(
            (rect.left() + inset)..=(rect.right() - inset),
            rect.top() + 0.75,
            Stroke::new(1.0, p.bevel_top),
        );
    } else {
        ui.painter().hline(
            (rect.left() + inset)..=(rect.right() - inset),
            rect.bottom() - 0.75,
            Stroke::new(1.0, p.bevel_bottom),
        );
    }
}

// ---------------------------------------------------------------
// Teks
// ---------------------------------------------------------------

/// Teks tebal (Segoe UI Semibold/Bold di Windows 11).
pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).family(FontFamily::Name(BOLD.into()))
}

pub fn muted(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(pal(ui).muted)
}

pub fn small_muted(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.0).color(pal(ui).muted)
}

/// Judul halaman besar khas aplikasi bawaan Windows 11 (Jam, Pengaturan).
pub fn page_title(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(bold(text).size(28.0).color(p.text));
}

/// Subjudul seksi bersih ala WinUI 3 Settings (BodyStrong 14px).
pub fn section_title(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(bold(text).size(14.0).color(p.text));
}

/// Label di atas input form.
pub fn field_label(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    ui.label(RichText::new(text).size(12.5).color(p.muted));
}

// ---------------------------------------------------------------
// Tombol WinUI 3 dengan transisi hover/press halus
// ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Primary,
    Secondary,
    Danger,
}

/// Tombol Fluent 2 dengan interpolasi warna hover/press dan bevel 1px.
fn paint_button(ui: &mut Ui, kind: Kind, enabled: bool, label: &str) -> Response {
    let p = pal(ui);
    let font = FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 26.0, CONTROL_H);
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = anim_state(ui, resp.id.with("h"), enabled && resp.hovered());
    let press_t = anim_state(
        ui,
        resp.id.with("p"),
        enabled && resp.is_pointer_button_down_on(),
    );

    let (fill, stroke, text, draw_bevel) = match (kind, enabled) {
        (Kind::Primary, true) => {
            let base = mix(p.accent, p.accent_hover, hover_t);
            let final_fill = mix(base, p.accent_pressed, press_t);
            (final_fill, Stroke::NONE, p.on_accent, true)
        }
        (Kind::Primary, false) => (p.input, Stroke::new(1.0, p.border), p.faint, false),
        (Kind::Secondary, true) => {
            let base = mix(p.surface, p.card_hover, hover_t);
            let final_fill = mix(base, p.hover, press_t);
            let stroke_col = mix(p.border_strong, p.faint, hover_t * 0.5);
            (final_fill, Stroke::new(1.0, stroke_col), p.text, true)
        }
        (Kind::Secondary, false) => (p.surface, Stroke::new(1.0, p.border), p.faint, false),
        (Kind::Danger, true) => {
            let base = mix(p.surface, p.danger_soft, hover_t);
            let final_fill = mix(base, p.danger_soft, press_t);
            let stroke_col = mix(p.border_strong, p.danger, hover_t);
            (final_fill, Stroke::new(1.0, stroke_col), p.danger, true)
        }
        (Kind::Danger, false) => (p.surface, Stroke::new(1.0, p.border), p.faint, false),
    };

    // Efek tekan sangat halus (0.5px ke bawah saat ditekan) khas WinUI 3.
    let paint_rect = rect.translate(vec2(0.0, press_t * 0.5));
    let radius = CornerRadius::same(R_CONTROL);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(paint_rect, radius, fill);
    }
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(paint_rect, radius, stroke, StrokeKind::Inside);
    }
    if draw_bevel && press_t < 0.5 {
        paint_win11_bevel(ui, paint_rect, &p);
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(13.5), text);
    let pos = paint_rect.center() - galley.size() / 2.0;
    ui.painter().galley(pos, galley, text);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Tombol utama (AccentButton WinUI 3).
pub fn primary_button(ui: &mut Ui, label: impl AsRef<str>) -> Response {
    paint_button(ui, Kind::Primary, true, label.as_ref())
}

pub fn primary_button_enabled(ui: &mut Ui, enabled: bool, label: impl AsRef<str>) -> Response {
    paint_button(ui, Kind::Primary, enabled, label.as_ref())
}

/// Tombol sekunder (StandardButton WinUI 3 dengan bevel 1px).
pub fn secondary_button(ui: &mut Ui, label: impl AsRef<str>) -> Response {
    paint_button(ui, Kind::Secondary, true, label.as_ref())
}

pub fn secondary_button_enabled(ui: &mut Ui, enabled: bool, label: impl AsRef<str>) -> Response {
    paint_button(ui, Kind::Secondary, enabled, label.as_ref())
}

/// Tombol bahaya (batalkan antrean).
pub fn danger_button(ui: &mut Ui, label: impl AsRef<str>) -> Response {
    paint_button(ui, Kind::Danger, true, label.as_ref())
}

/// Tombol ikon persegi tanpa bingkai dengan animasi hover halus.
pub fn icon_button(ui: &mut Ui, glyph: &str) -> Response {
    icon_button_active(ui, glyph, false)
}

/// Tombol ikon persegi dengan status aktif opsional (mis. toggle Details pane).
pub fn icon_button_active(ui: &mut Ui, glyph: &str, active: bool) -> Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(CONTROL_H, CONTROL_H), Sense::click());
    let hover_t = anim_state(ui, resp.id.with("ih"), resp.hovered());
    let press_t = anim_state(ui, resp.id.with("ip"), resp.is_pointer_button_down_on());
    let active_t = anim_state(ui, resp.id.with("ia"), active);
    let base = mix(Color32::TRANSPARENT, p.subtle_hover, active_t.max(hover_t));
    let fill = mix(base, p.subtle_pressed, press_t);
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CONTROL), fill);
    }
    let fg = mix(p.muted, if active { p.accent } else { p.text }, active_t.max(hover_t));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(16.0),
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tombol hamburger 3 garis khas NavigationView Windows 11 (Kalkulator, Jam, Media Player).
pub fn hamburger_button(ui: &mut Ui, expanded: bool) -> Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 32.0), Sense::click());
    let hover_t = anim_state(ui, resp.id.with("hh"), resp.hovered());
    let press_t = anim_state(ui, resp.id.with("hp"), resp.is_pointer_button_down_on());
    let _ = expanded;

    let fill = mix(
        mix(Color32::TRANSPARENT, p.subtle_hover, hover_t),
        p.subtle_pressed,
        press_t,
    );
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CONTROL), fill);
    }

    let col = p.text;
    let cx = rect.center().x;
    let cy = rect.center().y;
    let half_w = 6.5 - press_t * 0.5;
    let stroke = Stroke::new(1.25, col);
    ui.painter()
        .line_segment([pos2(cx - half_w, cy - 4.5), pos2(cx + half_w, cy - 4.5)], stroke);
    ui.painter()
        .line_segment([pos2(cx - half_w, cy), pos2(cx + half_w, cy)], stroke);
    ui.painter()
        .line_segment([pos2(cx - half_w, cy + 4.5), pos2(cx + half_w, cy + 4.5)], stroke);

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------
// Kartu & Komponen WinUI 3 (SettingsCard, ActionCard, CardRow)
// ---------------------------------------------------------------

/// Kartu pengaturan khas Windows 11 Settings & Jam:
/// ikon + judul + subjudul di kiri, kontrol (toggle/segmented/tombol) di kanan.
pub fn settings_card<R>(
    ui: &mut Ui,
    glyph: &str,
    title: &str,
    subtitle: Option<&str>,
    right: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = pal(ui);
    let frame = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(R_SURFACE_CARD))
        .inner_margin(Margin::symmetric(18, 15));
    let out = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let row_h = if subtitle.is_some() { 44.0 } else { 32.0 };
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), row_h),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.label(RichText::new(glyph).size(18.0).color(p.text));
                if let Some(sub) = subtitle {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(title).size(14.0).color(p.text));
                        ui.add(
                            egui::Label::new(RichText::new(sub).size(12.0).color(p.muted)).wrap(),
                        );
                    });
                } else {
                    ui.label(RichText::new(title).size(14.0).color(p.text));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| right(ui))
                    .inner
            },
        )
        .inner
    });
    out.inner
}

/// Kartu aksi cepat di Beranda ala Windows 11 (ikon lembut + judul + subjudul + hover halus).
pub fn action_card(
    ui: &mut Ui,
    w: f32,
    enabled: bool,
    glyph: &str,
    title: &str,
    subtitle: &str,
    accent: bool,
) -> Response {
    let p = pal(ui);
    let h = 76.0;
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, h),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = anim_state(ui, resp.id.with("ach"), enabled && resp.hovered());
    let press_t = anim_state(
        ui,
        resp.id.with("acp"),
        enabled && resp.is_pointer_button_down_on(),
    );

    let paint_rect = rect.translate(vec2(0.0, press_t * 0.6));
    let fill = mix(
        mix(p.surface, p.card_hover, hover_t),
        p.hover,
        press_t,
    );
    let stroke_col = mix(
        p.border,
        if accent { p.accent } else { p.border_strong },
        hover_t * 0.7,
    );
    ui.painter().rect(
        paint_rect,
        CornerRadius::same(R_SURFACE_CARD),
        fill,
        Stroke::new(1.0, stroke_col),
        StrokeKind::Inside,
    );

    let tile_rect = Rect::from_min_size(
        pos2(paint_rect.left() + 16.0, paint_rect.center().y - 20.0),
        vec2(40.0, 40.0),
    );
    if accent {
        let tile_bg = mix(p.accent, p.accent_hover, hover_t);
        ui.painter()
            .rect_filled(tile_rect, CornerRadius::same(6), tile_bg);
        ui.painter().text(
            tile_rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(19.0),
            p.on_accent,
        );
    } else {
        ui.painter().text(
            tile_rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(22.0),
            p.accent,
        );
    }

    let text_x = tile_rect.right() + 16.0;
    ui.painter().text(
        pos2(text_x, paint_rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(14.0, FontFamily::Name(BOLD.into())),
        if enabled { p.text } else { p.faint },
    );
    ui.painter().text(
        pos2(text_x, paint_rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(12.0),
        p.muted,
    );

    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Baris kartu arsip terbaru / riwayat dengan hover halus dan indikator kanan.
pub fn interactive_card_row(
    ui: &mut Ui,
    enabled: bool,
    glyph: &str,
    chevron: &str,
    title: &str,
    subtitle: &str,
    meta: &str,
) -> Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), 62.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover_t = anim_state(ui, resp.id.with("crh"), enabled && resp.hovered());
    let press_t = anim_state(
        ui,
        resp.id.with("crp"),
        enabled && resp.is_pointer_button_down_on(),
    );

    let fill = mix(mix(p.surface, p.card_hover, hover_t), p.hover, press_t);
    let stroke_col = mix(p.border, p.border_strong, hover_t);
    ui.painter().rect(
        rect,
        CornerRadius::same(R_SURFACE_CARD),
        fill,
        Stroke::new(1.0, stroke_col),
        StrokeKind::Inside,
    );

    let icon_center = pos2(rect.left() + 30.0, rect.center().y);
    ui.painter().text(
        icon_center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(20.0),
        p.accent,
    );

    // Teks kiri (nama + lokasi) dengan child rect terklip rapi.
    let meta_galley = ui.painter().layout_no_wrap(
        meta.to_string(),
        FontId::proportional(12.0),
        p.muted,
    );
    let right_reserve = meta_galley.size().x + 48.0;
    let text_left = rect.left() + 62.0;
    let text_rect = Rect::from_min_max(
        pos2(text_left, rect.top() + 12.0),
        pos2((rect.right() - right_reserve).max(text_left + 40.0), rect.bottom() - 10.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing.y = 3.0;
    child.add(
        egui::Label::new(
            RichText::new(title)
                .size(13.5)
                .color(if enabled { p.text } else { p.faint }),
        )
        .truncate(),
    );
    child.add(egui::Label::new(RichText::new(subtitle).size(12.0).color(p.muted)).truncate());

    // Ukuran + chevron kecil yang sedikit bergeser saat hover.
    ui.painter().galley(
        pos2(rect.right() - right_reserve + 10.0, rect.center().y - meta_galley.size().y / 2.0),
        meta_galley,
        p.muted,
    );
    ui.painter().text(
        pos2(rect.right() - 18.0 + hover_t * 2.0, rect.center().y),
        Align2::CENTER_CENTER,
        chevron,
        FontId::proportional(12.0),
        mix(p.faint, p.text, hover_t),
    );

    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ---------------------------------------------------------------
// Kontrol form WinUI 3
// ---------------------------------------------------------------

/// Input satu baris dengan tinggi seragam.
pub fn text_input<'t>(text: &'t mut String) -> egui::TextEdit<'t> {
    egui::TextEdit::singleline(text)
        .margin(Margin::symmetric(11, 7))
        .vertical_align(Align::Center)
}

/// Garis aksen bawah 2px khas WinUI 3 TextBox yang melebar halus saat fokus.
pub fn paint_focus_underline(ui: &Ui, rect: Rect, focused: bool, id: Id) {
    let p = pal(ui);
    let t = ease_out_cubic(anim_state(ui, id.with("fu"), focused));
    if t <= 0.01 {
        return;
    }
    let half = (rect.width() * 0.5 - 3.0).max(0.0) * t;
    let cx = rect.center().x;
    let y = rect.bottom() - 1.0;
    ui.painter().line_segment(
        [pos2(cx - half, y), pos2(cx + half, y)],
        Stroke::new(2.0, p.accent),
    );
}

/// Segmented control: satu baris pilihan saling-eksklusif dengan transisi halus.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    enabled: bool,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let p = pal(ui);
    let mut changed = false;
    let track_bg = if ui.visuals().dark_mode {
        p.bg
    } else {
        rgb(0xF0, 0xF0, 0xF0)
    };
    let frame = Frame::new()
        .fill(track_bg)
        .corner_radius(CornerRadius::same(R_CONTROL + 2))
        .inner_margin(Margin::same(3));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
        ui.horizontal(|ui| {
            for (idx, (opt, label)) in options.iter().enumerate() {
                let selected = *value == *opt;
                let font = FontId::proportional(13.0);
                let galley = ui
                    .painter()
                    .layout_no_wrap((*label).to_string(), font.clone(), Color32::PLACEHOLDER);
                let size = vec2(galley.size().x + 22.0, 26.0);
                let (rect, resp) = ui.allocate_exact_size(
                    size,
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                let sel_t = anim_state(ui, resp.id.with(("seg", idx)), selected);
                let hov_t = anim_state(ui, resp.id.with(("segh", idx)), enabled && resp.hovered());
                let fill = mix(
                    mix(Color32::TRANSPARENT, p.subtle_hover, hov_t),
                    p.surface,
                    sel_t,
                );
                if sel_t > 0.05 {
                    let shadow = Shadow {
                        offset: [0, 2],
                        blur: 6,
                        spread: 0,
                        color: Color32::from_black_alpha(
                            ((if ui.visuals().dark_mode { 70.0 } else { 22.0 }) * sel_t) as u8,
                        ),
                    };
                    ui.painter()
                        .add(shadow.as_shape(rect, CornerRadius::same(R_CONTROL)));
                }
                if fill != Color32::TRANSPARENT {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(R_CONTROL), fill);
                }
                let text_col = mix(p.muted, p.text, sel_t.max(hov_t * 0.6));
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    *label,
                    font,
                    text_col,
                );
                let r = if enabled {
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                } else {
                    resp
                };
                if r.clicked() && !selected {
                    *value = *opt;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Saklar on/off WinUI 3 tanpa label (untuk dipakai di dalam SettingsCard).
pub fn toggle_switch(ui: &mut Ui, enabled: bool, value: &mut bool) -> Response {
    let p = pal(ui);
    let size = vec2(40.0, 20.0);
    let (rect, mut r) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && r.clicked() {
        *value = !*value;
        r.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(r.id, *value);
    let hov_t = anim_state(ui, r.id.with("th"), enabled && r.hovered());
    let press_t = anim_state(ui, r.id.with("tp"), enabled && r.is_pointer_button_down_on());

    let off_fill = mix(Color32::TRANSPARENT, p.subtle_hover, hov_t);
    let on_fill = mix(p.accent, p.accent_hover, hov_t);
    let track = if !enabled {
        p.input
    } else {
        mix(off_fill, on_fill, t)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), track);
    if !*value || !enabled {
        let stroke_col = if !enabled {
            p.border
        } else {
            mix(p.border_strong, p.text, hov_t * 0.3)
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.2, with_alpha(stroke_col, 1.0 - t * 0.85)),
            StrokeKind::Inside,
        );
    }
    let knob_x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    let knob_r = 6.0 + hov_t * 0.8 + press_t * 0.4;
    let knob_col = if !enabled {
        p.faint
    } else {
        mix(p.muted, p.on_accent, t)
    };
    ui.painter()
        .circle_filled(pos2(knob_x, rect.center().y), knob_r, knob_col);

    if enabled {
        r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    r
}

/// Saklar on/off dengan label di kanan (WinUI 3 ToggleSwitch).
pub fn toggle(ui: &mut Ui, enabled: bool, value: &mut bool, label: &str) -> Response {
    let p = pal(ui);
    ui.horizontal(|ui| {
        let r = toggle_switch(ui, enabled, value);
        ui.add_space(6.0);
        ui.label(RichText::new(label).color(if enabled { p.text } else { p.faint }));
        r
    })
    .inner
}

/// Kartu pilihan (radio) selebar penuh dengan animasi lingkaran dalam halus.
pub fn choice_row<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, option: T, title: &str) -> bool {
    let p = pal(ui);
    let selected = *value == option;
    let h = 40.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let sel_t = anim_state(ui, resp.id.with("cs"), selected);
    let hov_t = anim_state(ui, resp.id.with("ch"), resp.hovered());

    let fill = mix(
        mix(Color32::TRANSPARENT, p.card_hover, hov_t),
        p.accent_soft,
        sel_t,
    );
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CONTROL), fill);
    }
    let c = pos2(rect.left() + 20.0, rect.center().y);
    if sel_t > 0.02 {
        ui.painter()
            .circle_filled(c, 8.5, mix(Color32::TRANSPARENT, p.accent, sel_t));
        ui.painter()
            .circle_filled(c, 3.5 * ease_out_cubic(sel_t), p.on_accent);
    } else {
        ui.painter()
            .circle_stroke(c, 8.5, Stroke::new(1.3, p.faint));
    }
    ui.painter().text(
        pos2(rect.left() + 42.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.5),
        p.text,
    );
    let clicked = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    if clicked && !selected {
        *value = option;
    }
    clicked && !selected
}

/// Bilah progres tipis khas WinUI 3 (4px dengan animasi pengisian halus).
pub fn progress_bar(ui: &mut Ui, fraction: f32) {
    let p = pal(ui);
    let h = 6.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), p.input);
    let target = fraction.clamp(0.0, 1.0);
    let f = ui.ctx().animate_value_with_time(resp.id, target, 0.12);
    if f > 0.002 {
        let mut fill = rect;
        fill.set_width((rect.width() * f).max(h));
        ui.painter()
            .rect_filled(fill, CornerRadius::same(3), p.accent);
    }
}

// ---------------------------------------------------------------
// Elemen kecil
// ---------------------------------------------------------------

/// Lencana berwarna (status antrean, jumlah).
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(bold(text).size(11.5).color(fg));
        });
}

/// Garis pemisah horizontal 1px.
pub fn divider(ui: &mut Ui) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.border);
}

/// Kotak informasi/peringatan/galat dengan ikon (InfoBar WinUI 3).
pub fn notice(ui: &mut Ui, glyph: &str, text: &str, fg: Color32, bg: Color32) {
    let p = pal(ui);
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, with_alpha(fg, 0.25)))
        .corner_radius(CornerRadius::same(R_CONTROL + 2))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(glyph).size(16.0).color(fg));
                ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
            });
        });
}

/// Baris "kunci — nilai" untuk Details pane dan ringkasan.
pub fn kv_row(ui: &mut Ui, key: &str, value: &str) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(12.5).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.5).color(p.text));
        });
    });
}

// ---------------------------------------------------------------
// Dialog modal (WinUI 3 ContentDialog)
// ---------------------------------------------------------------

/// Dialog modal bergaya WinUI 3 ContentDialog: backdrop redup halus, judul tegas,
/// dan area isi rapi.
pub fn modal<R>(
    ctx: &egui::Context,
    id: &str,
    width: f32,
    title: &str,
    subtitle: Option<&str>,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = pal_ctx(ctx);
    let dark = ctx.global_style().visuals.dark_mode;
    let anim = ease_out_cubic(ctx.animate_bool_responsive(Id::new(id).with("open"), true));
    let backdrop = if dark {
        Color32::from_black_alpha((150.0 * anim) as u8)
    } else {
        Color32::from_rgba_unmultiplied(15, 20, 25, (82.0 * anim) as u8)
    };
    egui::Modal::new(Id::new(id))
        .backdrop_color(backdrop)
        .frame(dialog_frame(&p, dark))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.label(bold(title).size(19.0).color(p.text));
            if let Some(sub) = subtitle {
                ui.add(egui::Label::new(RichText::new(sub).size(13.0).color(p.muted)).wrap());
            }
            ui.add_space(10.0);
            content(ui)
        })
        .inner
}

/// Baris tombol aksi rata kanan di dasar ContentDialog dengan pemisah halus.
pub fn dialog_actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(12.0);
    divider(ui);
    ui.add_space(12.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        add(ui)
    })
    .inner
}

/// Ikon berkotak lembut (logo, ilustrasi kosong).
pub fn icon_tile(ui: &mut Ui, glyph: &str, size: f32, glyph_size: f32, fg: Color32, bg: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same((size * 0.24) as u8), bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(glyph_size),
        fg,
    );
}
