use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0, 0, 0);
pub const SURFACE: Color32 = Color32::from_rgb(12, 12, 13);
pub const SURFACE2: Color32 = Color32::from_rgb(20, 20, 22);
pub const RAISED: Color32 = Color32::from_rgb(28, 28, 31);
pub const LINE: Color32 = Color32::from_rgb(36, 36, 40);
pub const LINE_STRONG: Color32 = Color32::from_rgb(58, 58, 64);
pub const TEXT: Color32 = Color32::from_rgb(242, 242, 240);
pub const MUTED: Color32 = Color32::from_rgb(146, 146, 152);
pub const FAINT: Color32 = Color32::from_rgb(92, 92, 99);
pub const ACCENT: Color32 = Color32::from_rgb(255, 106, 43);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(70, 32, 16);
pub const GOOD: Color32 = Color32::from_rgb(120, 220, 140);
pub const BAD: Color32 = Color32::from_rgb(255, 92, 92);

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub static SPACE_GROTESK_BOLD: &[u8] = include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf");
pub static SPACE_GROTESK_MEDIUM: &[u8] = include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf");
pub static JETBRAINS_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "sg-bold".into(),
        Arc::new(FontData::from_static(SPACE_GROTESK_BOLD)),
    );
    fonts.font_data.insert(
        "sg-medium".into(),
        Arc::new(FontData::from_static(SPACE_GROTESK_MEDIUM)),
    );
    fonts.font_data.insert(
        "jb-bold".into(),
        Arc::new(FontData::from_static(JETBRAINS_BOLD)),
    );
    let fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |first: &str| {
        // JetBrains Mono carries arrows and symbols the grotesk lacks.
        let mut v = vec![first.to_string(), "jb-bold".to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    let display_chain = chain("sg-bold");
    let body_chain = chain("sg-medium");
    let mono_chain = chain("jb-bold");
    fonts
        .families
        .insert(FontFamily::Name("display".into()), display_chain);
    fonts.families.insert(FontFamily::Proportional, body_chain);
    fonts.families.insert(FontFamily::Monospace, mono_chain);
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        use egui::TextStyle::*;
        style.text_styles = [
            (Heading, display(22.0)),
            (Body, body(15.0)),
            (Button, body(14.0)),
            (Small, body(12.0)),
            (Monospace, mono(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.interaction.selectable_labels = false;
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE2;
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT_DIM;
        v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
        v.text_cursor.stroke = egui::Stroke::new(2.0, ACCENT);
        v.window_stroke = egui::Stroke::new(1.0, LINE);
        v.hyperlink_color = ACCENT;
        let r = egui::CornerRadius::same(6);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = r;
        }
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, LINE);
        v.widgets.inactive.bg_fill = SURFACE2;
        v.widgets.inactive.weak_bg_fill = SURFACE2;
        v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, LINE);
        v.widgets.hovered.bg_fill = RAISED;
        v.widgets.hovered.weak_bg_fill = RAISED;
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, LINE_STRONG);
        v.widgets.active.bg_fill = RAISED;
        v.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
    });
}

/// Draw a key-cap chip like Raycast's footer hints. Returns its width.
pub fn keycap(painter: &egui::Painter, right_center: egui::Pos2, label: &str) -> f32 {
    let galley = painter.layout_no_wrap(label.to_string(), mono(11.0), MUTED);
    let w = galley.size().x + 10.0;
    let rect = egui::Rect::from_min_size(
        egui::pos2(right_center.x - w, right_center.y - 10.0),
        egui::vec2(w, 20.0),
    );
    painter.rect_filled(rect, 5, SURFACE2);
    painter.rect_stroke(
        rect,
        5,
        egui::Stroke::new(1.0, LINE),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        egui::pos2(rect.min.x + 5.0, rect.center().y - galley.size().y / 2.0),
        galley,
        MUTED,
    );
    w
}

#[cfg(test)]
mod tests {
    use ab_glyph::{Font, FontRef};
    /// Every symbol used in UI strings must exist in the bundled fonts (no tofu boxes).
    #[test]
    fn ui_symbols_have_glyphs() {
        let fonts = [
            super::SPACE_GROTESK_BOLD,
            super::SPACE_GROTESK_MEDIUM,
            super::JETBRAINS_BOLD,
        ];
        let fonts: Vec<FontRef> = fonts
            .iter()
            .map(|b| FontRef::try_from_slice(b).unwrap())
            .collect();
        let mut missing = String::new();
        for ch in "×…·—–“”’→↗⚠✓↑↓".chars() {
            if !fonts.iter().any(|f| f.glyph_id(ch).0 != 0) {
                missing.push(ch);
            }
        }
        assert!(missing.is_empty(), "no glyph for: {missing}");
    }
}
