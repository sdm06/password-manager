//! Tiny vector icons drawn with the egui painter.
//!
//! The project deliberately ships no icon font: a handful of stroked shapes
//! stay crisp at any DPI, follow the theme colour, and add no dependency.

use super::theme;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2,
};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Search,
    Copy,
    Eye,
    EyeOff,
    Lock,
    Key,
    Shield,
    Trash,
    Import,
    Sparkles,
    Check,
    ChevronRight,
    X,
}

/// A compact square icon button with a tooltip.
pub(super) fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> bool {
    button(ui, icon, tooltip, false)
}

fn button(ui: &mut egui::Ui, icon: Icon, tooltip: &str, accent: bool) -> bool {
    let size = Vec2::splat(30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if hovered {
            let fill = if accent {
                theme::accent_tint()
            } else {
                theme::surface_hi()
            };
            ui.painter().rect_filled(rect, 8, fill);
        }
        let color = if accent {
            theme::amber()
        } else if hovered {
            theme::text()
        } else {
            theme::muted()
        };
        draw(ui.painter(), rect.shrink(8.0), icon, color);
    }
    response.on_hover_text(tooltip).clicked()
}

/// Draw an icon into the current layout, returning the allocated response.
pub(super) fn icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw(ui.painter(), rect.shrink(size * 0.12), icon, color);
    response
}

/// Draw an icon centered in a tinted rounded square.
pub(super) fn badge(ui: &mut egui::Ui, icon: Icon, size: f32, tint: Color32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(rect, (size * 0.28) as u8, tint);
    draw(ui.painter(), rect.shrink(size * 0.27), icon, color);
}

/// Draw an icon inside an existing rectangle. Used by custom-painted rows.
pub(super) fn draw_in(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    draw(painter, rect, icon, color);
}

pub(super) fn draw(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let l = rect.left();
    let r = rect.right();
    let t = rect.top();
    let b = rect.bottom();
    let r0 = w.min(h) * 0.5;

    match icon {
        Icon::Search => {
            let center = pos2(c.x - w * 0.07, c.y - h * 0.07);
            painter.circle_stroke(center, r0 * 0.56, stroke);
            painter.line_segment(
                [
                    pos2(center.x + r0 * 0.42, center.y + r0 * 0.42),
                    pos2(r - w * 0.04, b - h * 0.04),
                ],
                stroke,
            );
        }
        Icon::Copy => {
            let back =
                Rect::from_min_size(pos2(l + w * 0.16, t + h * 0.08), vec2(w * 0.54, h * 0.54));
            let front =
                Rect::from_min_size(pos2(l + w * 0.30, t + h * 0.30), vec2(w * 0.54, h * 0.54));
            painter.rect_stroke(front, 2, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [back.left_top(), pos2(back.left(), back.bottom() - 2.0)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(back.left(), back.top()),
                    pos2(back.right() - 2.0, back.top()),
                ],
                stroke,
            );
        }
        Icon::Eye | Icon::EyeOff => {
            draw_eye(painter, rect, stroke);
            if matches!(icon, Icon::EyeOff) {
                painter.line_segment(
                    [
                        pos2(l + w * 0.12, b - h * 0.12),
                        pos2(r - w * 0.12, t + h * 0.12),
                    ],
                    stroke,
                );
            }
        }
        Icon::Lock => {
            let body = Rect::from_min_max(
                pos2(l + w * 0.20, c.y + h * 0.02),
                pos2(r - w * 0.20, b - h * 0.06),
            );
            painter.rect_stroke(body, 3, stroke, egui::StrokeKind::Inside);
            let shackle_center = pos2(c.x, c.y + h * 0.02);
            let radius = w * 0.20;
            let mut points = Vec::new();
            for i in 0..=12 {
                let angle = std::f32::consts::PI - (std::f32::consts::PI * i as f32 / 12.0);
                points.push(pos2(
                    shackle_center.x + radius * angle.cos(),
                    shackle_center.y - radius * angle.sin(),
                ));
            }
            painter.add(Shape::line(points, stroke));
            painter.circle_filled(pos2(c.x, body.center().y), w * 0.045, color);
        }
        Icon::Key => {
            painter.circle_stroke(pos2(l + w * 0.30, c.y), r0 * 0.30, stroke);
            painter.line_segment([pos2(l + w * 0.46, c.y), pos2(r - w * 0.05, c.y)], stroke);
            painter.line_segment(
                [pos2(r - w * 0.24, c.y), pos2(r - w * 0.24, c.y + h * 0.22)],
                stroke,
            );
            painter.line_segment(
                [pos2(r - w * 0.10, c.y), pos2(r - w * 0.10, c.y + h * 0.16)],
                stroke,
            );
        }
        Icon::Shield => {
            let points = vec![
                pos2(c.x, t + h * 0.06),
                pos2(r - w * 0.14, t + h * 0.22),
                pos2(r - w * 0.14, c.y + h * 0.10),
                pos2(c.x, b - h * 0.06),
                pos2(l + w * 0.14, c.y + h * 0.10),
                pos2(l + w * 0.14, t + h * 0.22),
            ];
            painter.add(Shape::closed_line(points, stroke));
        }
        Icon::Trash => {
            painter.line_segment(
                [
                    pos2(l + w * 0.18, t + h * 0.24),
                    pos2(r - w * 0.18, t + h * 0.24),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - w * 0.10, t + h * 0.24),
                    pos2(c.x - w * 0.08, t + h * 0.13),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + w * 0.10, t + h * 0.24),
                    pos2(c.x + w * 0.08, t + h * 0.13),
                ],
                stroke,
            );
            let body = Rect::from_min_max(
                pos2(l + w * 0.24, t + h * 0.32),
                pos2(r - w * 0.24, b - h * 0.06),
            );
            painter.rect_stroke(body, 3, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(c.x - w * 0.07, t + h * 0.42),
                    pos2(c.x - w * 0.07, b - h * 0.15),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + w * 0.07, t + h * 0.42),
                    pos2(c.x + w * 0.07, b - h * 0.15),
                ],
                stroke,
            );
        }
        Icon::Import => {
            painter.line_segment([pos2(c.x, t + h * 0.10), pos2(c.x, c.y + h * 0.14)], stroke);
            painter.line_segment(
                [
                    pos2(c.x - w * 0.14, c.y + h * 0.02),
                    pos2(c.x, c.y + h * 0.16),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + w * 0.14, c.y + h * 0.02),
                    pos2(c.x, c.y + h * 0.16),
                ],
                stroke,
            );
            painter.add(Shape::line(
                vec![
                    pos2(l + w * 0.16, c.y + h * 0.10),
                    pos2(l + w * 0.16, b - h * 0.10),
                    pos2(r - w * 0.16, b - h * 0.10),
                    pos2(r - w * 0.16, c.y + h * 0.10),
                ],
                stroke,
            ));
        }
        Icon::Sparkles => {
            draw_star(
                painter,
                pos2(c.x + w * 0.08, c.y - h * 0.10),
                w * 0.26,
                color,
            );
            draw_star(painter, pos2(l + w * 0.26, b - h * 0.26), w * 0.14, color);
            draw_star(painter, pos2(r - w * 0.16, b - h * 0.34), w * 0.09, color);
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![
                    pos2(l + w * 0.16, c.y),
                    pos2(c.x - w * 0.04, b - h * 0.18),
                    pos2(r - w * 0.12, t + h * 0.22),
                ],
                Stroke::new(2.0_f32, color),
            ));
        }
        Icon::ChevronRight => {
            painter.add(Shape::line(
                vec![
                    pos2(c.x - w * 0.12, t + h * 0.22),
                    pos2(c.x + w * 0.14, c.y),
                    pos2(c.x - w * 0.12, b - h * 0.22),
                ],
                stroke,
            ));
        }
        Icon::X => {
            painter.line_segment(
                [
                    pos2(l + w * 0.22, t + h * 0.22),
                    pos2(r - w * 0.22, b - h * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(r - w * 0.22, t + h * 0.22),
                    pos2(l + w * 0.22, b - h * 0.22),
                ],
                stroke,
            );
        }
    }
}

fn draw_eye(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let c = rect.center();
    let w = rect.width() * 0.42;
    let h = rect.height() * 0.30;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        let x = c.x - w + 2.0 * w * t;
        let bump = (std::f32::consts::PI * t).sin() * h;
        upper.push(pos2(x, c.y - bump));
        lower.push(pos2(x, c.y + bump));
    }
    painter.add(Shape::line(upper, stroke));
    painter.add(Shape::line(lower, stroke));
    painter.circle_stroke(c, h * 0.62, stroke);
}

fn draw_star(painter: &egui::Painter, center: Pos2, outer: f32, color: Color32) {
    let inner = outer * 0.34;
    let mut points = Vec::with_capacity(8);
    for i in 0..8 {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::FRAC_PI_4;
        let radius = if i % 2 == 0 { outer } else { inner };
        points.push(pos2(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Convenience: the app wordmark used in headers and the lock screen.
pub(super) fn wordmark(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter()
        .rect_filled(rect, (size * 0.28) as u8, theme::accent_tint());
    let font = FontId::monospace(size * 0.42);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "pm",
        font,
        theme::amber(),
    );
}
