use egui::{pos2, vec2, Align2, Color32, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke, Ui};
use std::f32::consts::TAU;

pub const BG: Color32 = Color32::from_rgb(18, 19, 24);
pub const PANEL: Color32 = Color32::from_rgb(29, 30, 38);
pub const LINE: Color32 = Color32::from_rgb(65, 65, 78);
pub const INK: Color32 = Color32::from_rgb(31, 26, 48);
pub const TEXT: Color32 = Color32::from_rgb(244, 241, 250);
pub const MUTED: Color32 = Color32::from_rgb(186, 183, 201);
pub const LILAC: Color32 = Color32::from_rgb(201, 180, 255);
pub const MINT: Color32 = Color32::from_rgb(155, 232, 195);
pub const GAP: f32 = 8.0;
pub const PANEL_GAP: f32 = 16.0;
pub const CONTROL_HEIGHT: f32 = 36.0;
pub const TARGET_MIN: f32 = 24.0;
pub const EDGE: Color32 = Color32::from_rgb(139, 136, 155);
pub const ERROR: Color32 = Color32::from_rgb(255, 184, 163);
const PAD: i8 = 16;
const CARD_RADIUS: u8 = 12;
const CONTROL_RADIUS: u8 = 8;

/// What the library shows for a voice.
#[derive(Clone)]
pub struct Sound {
    pub title: String,
    pub character: String,
    pub description: String,
    pub color: Color32,
    /// Text color with enough contrast on `color`.
    pub ink: Color32,
    shape: u16,
}

const SAVED_CHARACTER: &str = "Saved voice";
const SAVED_DESCRIPTION: &str = "Your saved voice and effect settings.";
const SHAPES: u16 = 24;
const MIN_TEXT_CONTRAST: f32 = 4.5;

/// Relative luminance of an sRGB color, as WCAG defines it.
pub fn luminance(color: Color32) -> f32 {
    let linear = |byte: u8| {
        let x = f32::from(byte) / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn sound(voice: &voxforge_dsp::Preset) -> Sound {
    let color = Color32::from_rgb(voice.color[0], voice.color[1], voice.color[2]);
    // A stable artwork variation per voice, from its identifier.
    let shape = voice.name.bytes().fold(7_u16, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(u16::from(byte))
    }) % SHAPES
        + 1;
    let or = |text: &str, fallback: &str| {
        if text.is_empty() {
            fallback.to_owned()
        } else {
            text.to_owned()
        }
    };
    Sound {
        title: voice.display_title(),
        character: or(&voice.tagline, SAVED_CHARACTER),
        description: or(&voice.description, SAVED_DESCRIPTION),
        color,
        ink: if contrast(INK, color) >= MIN_TEXT_CONTRAST {
            INK
        } else {
            TEXT
        },
        shape,
    }
}

pub fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(GAP, GAP);
        s.spacing.button_padding = vec2(12.0, GAP);
        s.spacing.interact_size.y = CONTROL_HEIGHT;
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = PANEL;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.weak_text_color = Some(MUTED);
        s.visuals.selection.bg_fill = Color32::from_rgb(75, 59, 102);
        s.visuals.selection.stroke = Stroke::new(2.0, LILAC);
        let widgets = &mut s.visuals.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        widgets.inactive.weak_bg_fill = Color32::from_rgb(46, 46, 57);
        widgets.inactive.bg_fill = Color32::from_rgb(50, 48, 63);
        widgets.inactive.bg_stroke = Stroke::new(1.0, EDGE);
        widgets.hovered.weak_bg_fill = Color32::from_rgb(65, 58, 81);
        widgets.hovered.bg_stroke = Stroke::new(1.5, LILAC);
        widgets.active.bg_stroke = Stroke::new(2.0, LILAC);
        for item in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            item.corner_radius = CONTROL_RADIUS.into();
        }
    });
}

pub fn card() -> Frame {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CARD_RADIUS)
        .inner_margin(PAD)
}

pub fn heading(ui: &mut Ui, title: &str) {
    let title = ui.label(RichText::new(title).size(20.0).strong().color(TEXT));
    ui.ctx().accesskit_node_builder(title.id, |n| {
        n.set_role(egui::Role::Heading);
        n.set_level(2);
    });
}

pub fn caption(ui: &mut Ui, label: &str) -> egui::Response {
    ui.label(RichText::new(label).color(MUTED).size(13.0))
}

pub fn brand(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(35.0, 35.0), Sense::hover());
    ui.painter().rect_filled(rect, 9, LILAC);
    let center = rect.center();
    for (i, h) in [5.0, 10.0, 6.0, 11.0, 4.0].into_iter().enumerate() {
        let x = center.x + (f32::from(u16::try_from(i).expect("five bars")) - 2.0) * 4.3;
        ui.painter().line_segment(
            [pos2(x, center.y - h), pos2(x, center.y + h)],
            Stroke::new(2.4, INK),
        );
    }
    ui.label(RichText::new("VoxForge").size(24.0).strong());
}

fn point(rect: Rect, u: f32, v: f32, shape: f32) -> Pos2 {
    let x = 2.0 * u - 1.0;
    let y = 2.0 * v - 1.0;
    let radial = (-2.8 * (x * x + y * y)).exp();
    let ridge = (x * (2.4 + shape * 0.15) + y * 0.58).cos().abs().powf(1.6);
    let detail = ((x * 2.7 - y * 1.4 + shape * 0.09) * TAU).sin();
    let height = radial * (0.16 + 0.72 * ridge + 0.12 * detail);
    pos2(
        rect.left() + rect.width() * (0.50 + 0.36 * x + 0.15 * y),
        rect.top() + rect.height() * (0.72 + 0.16 * y - 0.11 * x - 0.64 * height),
    )
}

// Draw back-to-front cross-sections of a spectral surface. The same geometry
// yields the library thumbnail and the large cover at any window scale.
fn relief(painter: &egui::Painter, rect: Rect, voice: &Sound, small: bool) {
    let rows: u16 = if small { 9 } else { 36 };
    let samples: u16 = if small { 16 } else { 68 };
    let shape = f32::from(voice.shape);
    for row in 0..=rows {
        let v = f32::from(row) / f32::from(rows);
        let points: Vec<_> = (0..=samples)
            .map(|col| point(rect, f32::from(col) / f32::from(samples), v, shape))
            .collect();
        if row < rows {
            let next = f32::from(row + 1) / f32::from(rows);
            let mut mesh = egui::Mesh::default();
            let base = egui::Rgba::from(voice.color);
            for (col, &p) in (0..=samples).zip(&points) {
                let u = f32::from(col) / f32::from(samples);
                let brightness = 0.30 + 0.48 * u + 0.17 * v;
                let tint: Color32 = egui::Rgba::from_rgb(
                    base.r() * brightness,
                    base.g() * brightness,
                    base.b() * brightness,
                )
                .into();
                mesh.colored_vertex(p, tint);
                mesh.colored_vertex(point(rect, u, next, shape), tint);
                if col > 0 {
                    let i = u32::from(col) * 2;
                    mesh.add_triangle(i - 2, i - 1, i);
                    mesh.add_triangle(i, i - 1, i + 1);
                }
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        painter.add(egui::Shape::line(
            points,
            Stroke::new(if small { 0.8 } else { 1.1 }, voice.ink),
        ));
    }
}

pub fn cover(ui: &mut Ui, voice: &Sound) {
    let compact = ui.available_width() < 440.0;
    let height = if compact { 180.0 } else { 188.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, CARD_RADIUS, voice.color);
    let art_width = rect.width() * if compact { 0.40 } else { 0.51 };
    let art = Rect::from_min_max(
        pos2(rect.right() - art_width, rect.top() + 13.0),
        rect.right_bottom() - vec2(10.0, 12.0),
    );
    relief(&paint, art, voice, false);
    let left = rect.left() + 18.0;
    let text_rect = Rect::from_min_max(
        pos2(left, rect.top() + 15.0),
        pos2(art.left() - 3.0, rect.bottom() - 8.0),
    );
    let mut copy = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    copy.spacing_mut().item_spacing.y = 5.0;
    copy.label(
        RichText::new("SELECTED VOICE")
            .monospace()
            .size(11.0)
            .color(voice.ink),
    );
    copy.add_space(if compact { 4.0 } else { 14.0 });
    copy.label(
        RichText::new(&voice.title)
            .size(if compact { 27.0 } else { 38.0 })
            .strong()
            .color(voice.ink),
    );
    copy.label(
        RichText::new(&voice.description)
            .size(14.0)
            .color(voice.ink),
    );
}

pub fn preset_button(ui: &mut Ui, voice: &Sound, selected: bool, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 57.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &voice.title)
    });
    let focused = response.has_focus() || response.hovered();
    let fill = if selected {
        Color32::from_rgb(52, 45, 67)
    } else {
        PANEL
    };
    let edge = if focused {
        TEXT
    } else if selected {
        voice.color
    } else {
        EDGE
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 9, fill);
    painter.rect_stroke(
        rect,
        9,
        Stroke::new(if focused || selected { 1.7 } else { 1.0 }, edge),
        egui::StrokeKind::Inside,
    );
    let tile = Rect::from_center_size(pos2(rect.left() + 27.0, rect.center().y), vec2(35.0, 35.0));
    painter.rect_filled(tile, 7, voice.color);
    relief(&painter, tile.shrink(2.0), voice, true);
    if selected {
        let mark = tile.right_bottom() - vec2(4.0, 4.0);
        painter.circle_filled(mark, 6.0, INK);
        painter.line_segment(
            [mark + vec2(-3.0, 0.0), mark + vec2(-1.0, 2.0)],
            Stroke::new(1.5, TEXT),
        );
        painter.line_segment(
            [mark + vec2(-1.0, 2.0), mark + vec2(3.0, -2.0)],
            Stroke::new(1.5, TEXT),
        );
    }
    let label = rect.left() + 53.0;
    painter.text(
        pos2(label, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        &voice.title,
        FontId::proportional(15.0),
        TEXT,
    );
    painter.text(
        pos2(label, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        &voice.character,
        FontId::proportional(12.0),
        MUTED,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&voice.description)
}

pub fn meter(ui: &mut Ui, title: &str, level: f32) {
    let db = 20.0 * level.max(0.001).log10();
    let value = if level <= 0.001 {
        String::from("Silent")
    } else {
        format!("{db:.0} dBFS")
    };
    ui.horizontal(|ui| {
        caption(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(&value).monospace().size(12.0).color(MUTED));
        });
    });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    let count: u16 = 28;
    let stride = rect.width() / f32::from(count);
    let proportion = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    for i in 0..count {
        let active = f32::from(i) / f32::from(count) < proportion;
        let color = if !active {
            LINE
        } else if i > count - 4 {
            Color32::from_rgb(250, 182, 137)
        } else {
            MINT
        };
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.min + vec2(f32::from(i) * stride, 0.0),
                vec2(stride - 2.0, rect.height()),
            ),
            2,
            color,
        );
    }
}
