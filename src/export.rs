//! CPU rasteriser for sketch export (tiny-skia + ab_glyph): deterministic, headless, testable.
use crate::sketch::{self, Kind, NOTE_PAD, Shape, TEXT_SIZES};
use ab_glyph::{Font, FontRef, ScaleFont};
use eframe::egui::{Color32, Pos2, Rect, pos2};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Stroke,
    Transform,
};

pub const BG: Color32 = Color32::from_rgb(10, 10, 11);
pub const MAX_DIM: f32 = 4096.0;

fn paint(c: Color32, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.r(), c.g(), c.b(), (c.a() as f32 * alpha) as u8);
    p.anti_alias = true;
    p
}

fn stroke(w: f32) -> Stroke {
    Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// Returns (png bytes, width, height), or None for an empty sketch.
pub fn render_png(shapes: &[Shape], scale: f32) -> Option<(Vec<u8>, u32, u32)> {
    let pix = render(shapes, scale)?;
    let (w, h) = (pix.width(), pix.height());
    pix.encode_png().ok().map(|b| (b, w, h))
}

pub fn render(shapes: &[Shape], scale: f32) -> Option<Pixmap> {
    if shapes.is_empty() {
        return None;
    }
    let bounds = shapes
        .iter()
        .fold(Rect::NOTHING, |r, s| r.union(s.bounds()))
        .expand(40.0);
    let mut scale = scale;
    let longest = bounds.width().max(bounds.height()) * scale;
    if longest > MAX_DIM {
        scale *= MAX_DIM / longest;
    }
    let (w, h) = (
        (bounds.width() * scale).ceil().max(1.0) as u32,
        (bounds.height() * scale).ceil().max(1.0) as u32,
    );
    let mut pix = Pixmap::new(w, h)?;
    pix.fill(tiny_skia::Color::from_rgba8(BG.r(), BG.g(), BG.b(), 255));
    let tf = Transform::from_translate(-bounds.min.x, -bounds.min.y).post_scale(scale, scale);
    let font = FontRef::try_from_slice(crate::theme::SPACE_GROTESK_BOLD).ok()?;
    let map = |p: Pos2| pos2((p.x - bounds.min.x) * scale, (p.y - bounds.min.y) * scale);

    for s in shapes {
        let col = s.color32();
        let sw = s.width();
        match s.kind {
            Kind::Stroke => {
                let mut pb = PathBuilder::new();
                pb.move_to(s.pts[0][0], s.pts[0][1]);
                if s.pts.len() == 1 {
                    pb.line_to(s.pts[0][0] + 0.01, s.pts[0][1]);
                }
                for p in &s.pts[1..] {
                    pb.line_to(p[0], p[1]);
                }
                if let Some(path) = pb.finish() {
                    pix.stroke_path(&path, &paint(col, 1.0), &stroke(sw), tf, None);
                }
            }
            Kind::Rect | Kind::Ellipse => {
                let b = s.bounds();
                let Some(r) = tiny_skia::Rect::from_ltrb(
                    b.min.x,
                    b.min.y,
                    b.max.x.max(b.min.x + 0.1),
                    b.max.y.max(b.min.y + 0.1),
                ) else {
                    continue;
                };
                let path = if s.kind == Kind::Rect {
                    rounded_rect(r, 4.0)
                } else {
                    PathBuilder::from_oval(r)
                };
                let Some(path) = path else { continue };
                match s.fill {
                    2 => pix.fill_path(&path, &paint(col, 1.0), FillRule::Winding, tf, None),
                    1 => {
                        pix.fill_path(&path, &paint(col, 0.22), FillRule::Winding, tf, None);
                        pix.stroke_path(&path, &paint(col, 1.0), &stroke(sw), tf, None);
                    }
                    _ => pix.stroke_path(&path, &paint(col, 1.0), &stroke(sw), tf, None),
                }
            }
            Kind::Line | Kind::Arrow => {
                let (a, b) = (s.a(), s.b());
                let mut end = b;
                if s.kind == Kind::Arrow {
                    let head = sketch::arrow_head(a, b, sw);
                    end = pos2((head[1].x + head[2].x) / 2.0, (head[1].y + head[2].y) / 2.0);
                    let mut pb = PathBuilder::new();
                    pb.move_to(head[0].x, head[0].y);
                    pb.line_to(head[1].x, head[1].y);
                    pb.line_to(head[2].x, head[2].y);
                    pb.close();
                    if let Some(path) = pb.finish() {
                        pix.fill_path(&path, &paint(col, 1.0), FillRule::Winding, tf, None);
                    }
                }
                let mut pb = PathBuilder::new();
                pb.move_to(a.x, a.y);
                pb.line_to(end.x + 0.01, end.y);
                if let Some(path) = pb.finish() {
                    pix.stroke_path(&path, &paint(col, 1.0), &stroke(sw), tf, None);
                }
            }
            Kind::Text => {
                let px = TEXT_SIZES[s.size as usize] * scale;
                draw_text(&mut pix, &font, &s.text, map(s.a()), px, 600.0 * scale, col);
            }
            Kind::Note => {
                let b = s.bounds();
                if let Some(r) = tiny_skia::Rect::from_ltrb(b.min.x, b.min.y, b.max.x, b.max.y)
                    && let Some(path) = rounded_rect(r, 6.0)
                {
                    pix.fill_path(
                        &path,
                        &paint(sketch::note_fill(s.color), 1.0),
                        FillRule::Winding,
                        tf,
                        None,
                    );
                }
                let px = TEXT_SIZES[s.size as usize] * 0.8 * scale;
                draw_text(
                    &mut pix,
                    &font,
                    &s.text,
                    map(s.a() + eframe::egui::vec2(NOTE_PAD, NOTE_PAD)),
                    px,
                    (b.width() - NOTE_PAD * 2.0) * scale,
                    sketch::note_text(),
                );
            }
        }
    }
    Some(pix)
}

fn rounded_rect(r: tiny_skia::Rect, rad: f32) -> Option<tiny_skia::Path> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0);
    let (l, t, rt, b) = (r.left(), r.top(), r.right(), r.bottom());
    let k = 0.5523 * rad;
    let mut pb = PathBuilder::new();
    pb.move_to(l + rad, t);
    pb.line_to(rt - rad, t);
    pb.cubic_to(rt - rad + k, t, rt, t + rad - k, rt, t + rad);
    pb.line_to(rt, b - rad);
    pb.cubic_to(rt, b - rad + k, rt - rad + k, b, rt - rad, b);
    pb.line_to(l + rad, b);
    pb.cubic_to(l + rad - k, b, l, b - rad + k, l, b - rad);
    pb.line_to(l, t + rad);
    pb.cubic_to(l, t + rad - k, l + rad - k, t, l + rad, t);
    pb.close();
    pb.finish()
}

/// Word-wrapped text with kerning; alpha-blended directly into the pixmap.
fn draw_text(
    pix: &mut Pixmap,
    font: &FontRef,
    text: &str,
    origin: Pos2,
    px: f32,
    max_w: f32,
    col: Color32,
) {
    let sf = font.as_scaled(px);
    let line_h = sf.height() + sf.line_gap();
    let mut lines: Vec<String> = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split(' ') {
            let trial = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if measure(&sf, &trial) > max_w && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = trial;
            }
        }
        lines.push(cur);
    }
    let (pw, ph) = (pix.width() as i32, pix.height() as i32);
    let data = pix.pixels_mut();
    for (li, line) in lines.iter().enumerate() {
        let mut x = origin.x;
        let baseline = origin.y + sf.ascent() + li as f32 * line_h;
        let mut prev = None;
        for ch in line.chars() {
            let gid = font.glyph_id(ch);
            if let Some(p) = prev {
                x += sf.kern(p, gid);
            }
            let g = gid.with_scale_and_position(px, ab_glyph::point(x, baseline));
            if let Some(outline) = font.outline_glyph(g) {
                let bb = outline.px_bounds();
                outline.draw(|gx, gy, cov| {
                    let (ix, iy) = (bb.min.x as i32 + gx as i32, bb.min.y as i32 + gy as i32);
                    if ix < 0 || iy < 0 || ix >= pw || iy >= ph {
                        return;
                    }
                    let i = (iy * pw + ix) as usize;
                    let dst = data[i];
                    let a = cov.clamp(0.0, 1.0) * col.a() as f32 / 255.0;
                    let blend = |s: u8, d: u8| (s as f32 * a + d as f32 * (1.0 - a)).round() as u8;
                    let out_a = (255.0 * a + dst.alpha() as f32 * (1.0 - a)).round() as u8;
                    if let Some(c) = PremultipliedColorU8::from_rgba(
                        blend(col.r(), dst.red()).min(out_a),
                        blend(col.g(), dst.green()).min(out_a),
                        blend(col.b(), dst.blue()).min(out_a),
                        out_a,
                    ) {
                        data[i] = c;
                    }
                });
            }
            x += sf.h_advance(gid);
            prev = Some(gid);
        }
    }
}

fn measure(sf: &ab_glyph::PxScaleFont<&FontRef>, s: &str) -> f32 {
    let mut w = 0.0;
    let mut prev = None;
    for ch in s.chars() {
        let g = sf.glyph_id(ch);
        if let Some(p) = prev {
            w += sf.kern(p, g);
        }
        w += sf.h_advance(g);
        prev = Some(g);
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_all_kinds() {
        let mk = |id, kind, pts: Vec<[f32; 2]>, fill, text: &str| Shape {
            id,
            kind,
            pts,
            color: (id % 9) as u8,
            size: 2,
            fill,
            text: text.into(),
        };
        let shapes = vec![
            mk(
                1,
                Kind::Stroke,
                vec![[0.0, 0.0], [50.0, 30.0], [90.0, 10.0]],
                0,
                "",
            ),
            mk(2, Kind::Rect, vec![[100.0, 0.0], [200.0, 80.0]], 1, ""),
            mk(3, Kind::Ellipse, vec![[0.0, 100.0], [80.0, 160.0]], 2, ""),
            mk(4, Kind::Arrow, vec![[100.0, 120.0], [220.0, 160.0]], 0, ""),
            mk(
                5,
                Kind::Text,
                vec![[0.0, 200.0], [120.0, 240.0]],
                0,
                "Hello",
            ),
            mk(
                6,
                Kind::Note,
                vec![[240.0, 0.0], [440.0, 200.0]],
                2,
                "Sticky note text that wraps",
            ),
        ];
        let pix = render(&shapes, 2.0).unwrap();
        assert!(pix.width() > 800 && pix.height() > 500);
        // Something other than background must have been drawn.
        let drawn = pix
            .pixels()
            .iter()
            .filter(|p| p.red() > 40 || p.green() > 40 || p.blue() > 40)
            .count();
        assert!(drawn > 5000, "{drawn}");
        let (png, _, _) = render_png(&shapes, 1.0).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(render(&[], 1.0).is_none());
    }
    #[test]
    fn huge_sketch_is_capped() {
        let s = Shape {
            id: 1,
            kind: Kind::Line,
            pts: vec![[0.0, 0.0], [50000.0, 10.0]],
            color: 0,
            size: 1,
            fill: 0,
            text: String::new(),
        };
        let pix = render(&[s], 2.0).unwrap();
        assert!(pix.width() <= MAX_DIM as u32 + 1);
    }
}
