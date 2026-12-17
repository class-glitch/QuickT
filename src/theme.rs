use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_gray(0);
pub const SURFACE: Color32 = Color32::from_gray(10);
pub const SURFACE2: Color32 = Color32::from_gray(23);
pub const RAISED: Color32 = Color32::from_gray(38);
pub const LINE: Color32 = Color32::from_gray(39);
pub const LINE_STRONG: Color32 = Color32::from_gray(77);
pub const TEXT: Color32 = Color32::from_gray(248);
pub const MUTED: Color32 = Color32::from_gray(185);
pub const FAINT: Color32 = Color32::from_gray(151);
pub const ACCENT: Color32 = Color32::from_gray(255);
pub const ACCENT_DIM: Color32 = Color32::from_gray(52);
pub const GOOD: Color32 = Color32::from_gray(224);
pub const BAD: Color32 = Color32::from_gray(255);

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub static ADWAITA_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/AdwaitaSans-600.ttf");
pub static ADWAITA_REGULAR: &[u8] = include_bytes!("../assets/fonts/AdwaitaSans-400.ttf");
pub static JETBRAINS_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "adwaita-semibold".into(),
        Arc::new(FontData::from_static(ADWAITA_SEMIBOLD)),
    );
    fonts.font_data.insert(
        "adwaita-regular".into(),
        Arc::new(FontData::from_static(ADWAITA_REGULAR)),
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
        // JetBrains Mono carries arrows and symbols Adwaita lacks.
        let mut v = vec![first.to_string(), "jb-bold".to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    let display_chain = chain("adwaita-semibold");
    let body_chain = chain("adwaita-regular");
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
        v.widgets.open.bg_stroke = egui::Stroke::NONE;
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
        v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        v.widgets.hovered.bg_fill = RAISED;
        v.widgets.hovered.weak_bg_fill = RAISED;
        v.widgets.hovered.bg_stroke = egui::Stroke::NONE;
        v.widgets.active.bg_fill = RAISED;
        v.widgets.active.bg_stroke = egui::Stroke::NONE;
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
    painter.galley(
        egui::pos2(rect.min.x + 5.0, rect.center().y - galley.size().y / 2.0),
        galley,
        MUTED,
    );
    w
}

/// Pip shares the title bar with the wordmark. Draw at integral pixels for sharp edges.
pub fn pip(ui: &mut egui::Ui, center: egui::Pos2) -> bool {
    let r = egui::Rect::from_center_size(center, egui::vec2(32., 32.));
    let response = ui.interact(r, ui.scope_id().with("pip"), egui::Sense::click());
    let hover = response.hovered();
    let start = r.min.round() + egui::vec2(0., if hover { -2. } else { 0. });
    let rows = [
        "   ##      ##   ",
        "   ###    ###   ",
        "   # #    # #   ",
        "   # #    # #   ",
        "   ###    ###   ",
        "    ########    ",
        "   ##########   ",
        "  ############  ",
        "  ####  #### #  ",
        "  ####  #### #  ",
        " ############## ",
        " ############## ",
        "  #######  ###  ",
        "   ##########   ",
        "   ###   ###    ",
    ];
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            if c == b'#' || (hover && y == 8 && (x == 6 || x == 7 || x == 12)) {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        start + egui::vec2(x as f32 * 2., y as f32 * 2.),
                        egui::vec2(2., 2.),
                    ),
                    0,
                    TEXT,
                );
            }
        }
    }
    response.on_hover_text("Pet Pip").clicked()
}

#[cfg(test)]
mod tests {
    use ab_glyph::{Font, FontRef};
    /// Every symbol used in UI strings must exist in the bundled fonts (no tofu boxes).
    #[test]
    fn ui_symbols_have_glyphs() {
        let fonts = [
            super::ADWAITA_SEMIBOLD,
            super::ADWAITA_REGULAR,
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
