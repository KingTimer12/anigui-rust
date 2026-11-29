//! Icones Lucide desenhados como polylines (stroke 2, viewBox 24).
//! Sem fonte de icones: os paths sao os do Lucide e o parser cobre M/L/H/V/C/A/Z.

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2};

#[derive(Clone, Copy)]
pub enum Icon {
    Cloud,
    Folder,
    Search,
    Home,
    Grid,
    List,
    File,
    Heart,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    RefreshCw,
    Star,
    ChevronDown,
    ChevronRight,
    Download,
    Settings,
    Info,
    X,
    Plus,
    Pencil,
    Check,
    Pause,
    Play,
    Maximize,
    Minimize,
    Volume,
    VolumeX,
    Next,
    Back10,
    Fwd10,
}

pub fn draw(p: &Painter, rect: Rect, icon: Icon, color: Color32, stroke: f32) {
    let s = rect.width() / 24.0;
    let map = |x: f32, y: f32| pos2(rect.left() + x * s, rect.top() + y * s);
    let st = Stroke::new(stroke, color);
    let line = |pts: &[Pos2]| {
        if pts.len() < 2 {
            return;
        }
        p.add(eframe::egui::Shape::line(pts.to_vec(), st));
    };

    match icon {
        Icon::Cloud => stroke_path(p, "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z", s, rect, st),
        Icon::Folder => stroke_path(
            p,
            "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
            s,
            rect,
            st,
        ),
        Icon::Search => {
            p.circle_stroke(map(11.0, 11.0), 8.0 * s, st);
            line(&[map(21.0, 21.0), map(16.66, 16.66)]);
        }
        Icon::Home => {
            stroke_path(p, "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8", s, rect, st);
            stroke_path(
                p,
                "M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
                s,
                rect,
                st,
            );
        }
        Icon::Grid => {
            for (x, y) in [(3.0, 3.0), (14.0, 3.0), (14.0, 14.0), (3.0, 14.0)] {
                p.rect_stroke(
                    Rect::from_min_size(map(x, y), eframe::egui::vec2(7.0 * s, 7.0 * s)),
                    CornerRadius::same((1.0 * s).round() as u8),
                    st,
                    StrokeKind::Middle,
                );
            }
        }
        Icon::List => {
            for y in [5.0, 12.0, 19.0] {
                dot(p, map(3.0, y), st);
                line(&[map(8.0, y), map(21.0, y)]);
            }
        }
        Icon::File => {
            stroke_path(
                p,
                "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z",
                s,
                rect,
                st,
            );
            stroke_path(p, "M14 2v5a1 1 0 0 0 1 1h5", s, rect, st);
        }
        Icon::Heart => stroke_path(
            p,
            "M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5",
            s,
            rect,
            st,
        ),
        Icon::ArrowLeft => {
            stroke_path(p, "M19 12H5", s, rect, st);
            stroke_path(p, "m12 19-7-7 7-7", s, rect, st);
        }
        Icon::ArrowRight => {
            stroke_path(p, "M5 12h14", s, rect, st);
            stroke_path(p, "m12 5 7 7-7 7", s, rect, st);
        }
        Icon::ArrowUp => {
            stroke_path(p, "m5 12 7-7 7 7", s, rect, st);
            stroke_path(p, "M12 19V5", s, rect, st);
        }
        Icon::RefreshCw => {
            stroke_path(p, "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8", s, rect, st);
            stroke_path(p, "M21 3v5h-5", s, rect, st);
            stroke_path(p, "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16", s, rect, st);
            stroke_path(p, "M8 16H3v5", s, rect, st);
        }
        Icon::Star => stroke_path(
            p,
            "M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z",
            s,
            rect,
            st,
        ),
        Icon::ChevronDown => stroke_path(p, "m6 9 6 6 6-6", s, rect, st),
        Icon::ChevronRight => stroke_path(p, "m9 18 6-6-6-6", s, rect, st),
        Icon::Download => {
            stroke_path(p, "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4", s, rect, st);
            stroke_path(p, "M7 10l5 5 5-5", s, rect, st);
            stroke_path(p, "M12 15V3", s, rect, st);
        }
        Icon::Settings => {
            stroke_path(
                p,
                "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
                s,
                rect,
                st,
            );
            p.circle_stroke(map(12.0, 12.0), 3.0 * s, st);
        }
        Icon::Info => {
            p.circle_stroke(map(12.0, 12.0), 10.0 * s, st);
            line(&[map(12.0, 16.0), map(12.0, 12.0)]);
            dot(p, map(12.0, 8.0), st);
        }
        Icon::X => {
            line(&[map(18.0, 6.0), map(6.0, 18.0)]);
            line(&[map(6.0, 6.0), map(18.0, 18.0)]);
        }
        Icon::Plus => {
            line(&[map(5.0, 12.0), map(19.0, 12.0)]);
            line(&[map(12.0, 5.0), map(12.0, 19.0)]);
        }
        Icon::Pencil => {
            stroke_path(
                p,
                "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
                s,
                rect,
                st,
            );
            stroke_path(p, "m15 5 4 4", s, rect, st);
        }
        Icon::Check => stroke_path(p, "M20 6 9 17l-5-5", s, rect, st),
        Icon::Pause => {
            line(&[map(9.0, 5.0), map(9.0, 19.0)]);
            line(&[map(15.0, 5.0), map(15.0, 19.0)]);
        }
        Icon::Play => {
            line(&[map(6.0, 3.0), map(20.0, 12.0)]);
            line(&[map(20.0, 12.0), map(6.0, 21.0)]);
            line(&[map(6.0, 21.0), map(6.0, 3.0)]);
        }
        Icon::Maximize => {
            stroke_path(p, "M8 3H5a2 2 0 0 0-2 2v3", s, rect, st);
            stroke_path(p, "M21 8V5a2 2 0 0 0-2-2h-3", s, rect, st);
            stroke_path(p, "M3 16v3a2 2 0 0 0 2 2h3", s, rect, st);
            stroke_path(p, "M16 21h3a2 2 0 0 0 2-2v-3", s, rect, st);
        }
        Icon::Minimize => {
            stroke_path(p, "M8 3v3a2 2 0 0 1-2 2H3", s, rect, st);
            stroke_path(p, "M21 8h-3a2 2 0 0 1-2-2V3", s, rect, st);
            stroke_path(p, "M3 16h3a2 2 0 0 1 2 2v3", s, rect, st);
            stroke_path(p, "M16 21v-3a2 2 0 0 1 2-2h3", s, rect, st);
        }
        Icon::Volume => {
            stroke_path(
                p,
                "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z",
                s,
                rect,
                st,
            );
            stroke_path(p, "M16 9a5 5 0 0 1 0 6", s, rect, st);
            stroke_path(p, "M19.364 18.364a9 9 0 0 0 0-12.728", s, rect, st);
        }
        Icon::VolumeX => {
            stroke_path(
                p,
                "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z",
                s,
                rect,
                st,
            );
            line(&[map(22.0, 9.0), map(16.0, 15.0)]);
            line(&[map(16.0, 9.0), map(22.0, 15.0)]);
        }
        Icon::Next => {
            stroke_path(p, "M6 4l10 8-10 8z", s, rect, st);
            line(&[map(20.0, 4.0), map(20.0, 20.0)]);
        }
        Icon::Back10 => {
            stroke_path(p, "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8", s, rect, st);
            stroke_path(p, "M3 3v5h5", s, rect, st);
        }
        Icon::Fwd10 => {
            stroke_path(p, "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8", s, rect, st);
            stroke_path(p, "M21 3v5h-5", s, rect, st);
        }
    }
}

fn dot(p: &Painter, at: Pos2, st: Stroke) {
    p.circle_filled(at, (st.width * 0.6).max(0.6), st.color);
}

fn stroke_path(p: &Painter, d: &str, scale: f32, rect: Rect, st: Stroke) {
    for sub in path(d) {
        let pts: Vec<Pos2> = sub
            .iter()
            .map(|q| pos2(rect.left() + q.x * scale, rect.top() + q.y * scale))
            .collect();
        if pts.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
            eprintln!("icon path com NaN: {d}");
            continue;
        }
        let mut start = 0;
        for i in 1..pts.len() {
            // Segmento quase nulo e o "ponto" do path (ex.: h.01), nao uma curva.
            if pts[i].distance(pts[i - 1]) < 0.15 {
                if i - start > 1 {
                    p.add(eframe::egui::Shape::line(pts[start..i].to_vec(), st));
                }
                dot(p, pts[i], st);
                start = i;
            }
        }
        if pts.len() - start > 1 {
            p.add(eframe::egui::Shape::line(pts[start..].to_vec(), st));
        }
    }
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Scan<'a> {
    fn skip(&mut self) {
        while self.i < self.b.len() {
            let c = self.b[self.i] as char;
            if c.is_whitespace() || c == ',' {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn at_end(&mut self) -> bool {
        self.skip();
        self.i >= self.b.len()
    }
    fn peek(&mut self) -> Option<char> {
        self.skip();
        self.b.get(self.i).map(|c| *c as char)
    }
    fn cmd(&mut self) -> Option<char> {
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() => {
                self.i += 1;
                Some(c)
            }
            _ => None,
        }
    }
    fn number(&mut self) -> f32 {
        self.skip();
        let start = self.i;
        if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
            self.i += 1;
        }
        while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
            self.i += 1;
        }
        if self.i < self.b.len() && self.b[self.i] == b'.' {
            self.i += 1;
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
                self.i += 1;
            }
        }
        if self.i < self.b.len() && (self.b[self.i] == b'e' || self.b[self.i] == b'E') {
            self.i += 1;
            if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
                self.i += 1;
            }
            while self.i < self.b.len() && (self.b[self.i] as char).is_ascii_digit() {
                self.i += 1;
            }
        }
        std::str::from_utf8(&self.b[start..self.i])
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0)
    }
    fn flag(&mut self) -> bool {
        self.skip();
        match self.b.get(self.i) {
            Some(b'0') => {
                self.i += 1;
                false
            }
            Some(b'1') => {
                self.i += 1;
                true
            }
            _ => self.number() != 0.0,
        }
    }
    fn has_number(&mut self) -> bool {
        matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '-' || c == '+' || c == '.')
    }
}

/// Converte um path SVG (M/L/H/V/C/A/Z) em subpaths de pontos no viewBox 24.
fn path(d: &str) -> Vec<Vec<Pos2>> {
    let mut s = Scan { b: d.as_bytes(), i: 0 };
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut cur: Vec<Pos2> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut cmd: Option<char> = None;

    loop {
        if let Some(c) = s.cmd() {
            cmd = Some(c);
            if c == 'Z' || c == 'z' {
                if cur.len() > 1 {
                    cur.push(pos2(sx, sy));
                    out.push(std::mem::take(&mut cur));
                }
                x = sx;
                y = sy;
                continue;
            }
        }
        let Some(c) = cmd else { break };
        if s.at_end() || !s.has_number() {
            break;
        }

        match c {
            'M' | 'm' => {
                if cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                }
                let mut nx = s.number();
                let mut ny = s.number();
                if c == 'm' {
                    nx += x;
                    ny += y;
                }
                x = nx;
                y = ny;
                sx = x;
                sy = y;
                cur = vec![pos2(x, y)];
                cmd = Some(if c == 'm' { 'l' } else { 'L' });
            }
            'L' | 'l' => {
                let mut nx = s.number();
                let mut ny = s.number();
                if c == 'l' {
                    nx += x;
                    ny += y;
                }
                x = nx;
                y = ny;
                cur.push(pos2(x, y));
            }
            'H' | 'h' => {
                let mut nx = s.number();
                if c == 'h' {
                    nx += x;
                }
                x = nx;
                cur.push(pos2(x, y));
            }
            'V' | 'v' => {
                let mut ny = s.number();
                if c == 'v' {
                    ny += y;
                }
                y = ny;
                cur.push(pos2(x, y));
            }
            'C' | 'c' => {
                let (mut x1, mut y1) = (s.number(), s.number());
                let (mut x2, mut y2) = (s.number(), s.number());
                let (mut nx, mut ny) = (s.number(), s.number());
                if c == 'c' {
                    x1 += x;
                    y1 += y;
                    x2 += x;
                    y2 += y;
                    nx += x;
                    ny += y;
                }
                for k in 1..=16 {
                    let u = k as f32 / 16.0;
                    let a = (1.0 - u) * (1.0 - u) * (1.0 - u);
                    let b = 3.0 * (1.0 - u) * (1.0 - u) * u;
                    let cc = 3.0 * (1.0 - u) * u * u;
                    let e = u * u * u;
                    cur.push(pos2(
                        a * x + b * x1 + cc * x2 + e * nx,
                        a * y + b * y1 + cc * y2 + e * ny,
                    ));
                }
                x = nx;
                y = ny;
            }
            'A' | 'a' => {
                let rx = s.number();
                let ry = s.number();
                let rot = s.number();
                let large = s.flag();
                let sweep = s.flag();
                let mut nx = s.number();
                let mut ny = s.number();
                if c == 'a' {
                    nx += x;
                    ny += y;
                }
                cur.extend(arc(
                    pos2(x, y),
                    rx,
                    ry,
                    rot.to_radians(),
                    large,
                    sweep,
                    pos2(nx, ny),
                ));
                x = nx;
                y = ny;
            }
            _ => break,
        }
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

fn arc(from: Pos2, rx: f32, ry: f32, phi: f32, large: bool, sweep: bool, to: Pos2) -> Vec<Pos2> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 {
        return vec![to];
    }
    let (sin, cos) = phi.sin_cos();
    let dx = (from.x - to.x) / 2.0;
    let dy = (from.y - to.y) / 2.0;
    let x1 = cos * dx + sin * dy;
    let y1 = -sin * dx + cos * dy;
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let coef = if den == 0.0 {
        0.0
    } else {
        (num / den).sqrt() * if large != sweep { 1.0 } else { -1.0 }
    };
    let cx1 = coef * rx * y1 / ry;
    let cy1 = -coef * ry * x1 / rx;
    let cx = cos * cx1 - sin * cy1 + (from.x + to.x) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (from.y + to.y) / 2.0;

    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let mut a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let ux = (x1 - cx1) / rx;
    let uy = (y1 - cy1) / ry;
    let vx = (-x1 - cx1) / rx;
    let vy = (-y1 - cy1) / ry;
    let theta = ang(1.0, 0.0, ux, uy);
    let mut delta = ang(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }

    let mut pts = Vec::with_capacity(25);
    for k in 1..=24 {
        let t = theta + delta * k as f32 / 24.0;
        let (st, ct) = t.sin_cos();
        pts.push(pos2(
            cx + rx * ct * cos - ry * st * sin,
            cy + rx * ct * sin + ry * st * cos,
        ));
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compact_numbers_and_arcs() {
        let p = path("M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z");
        assert_eq!(p.len(), 1);
        assert!(p[0].len() > 20);
        assert!((p[0][0].x - 17.5).abs() < 0.01);
        assert!((p[0][0].y - 19.0).abs() < 0.01);
    }

    #[test]
    fn parses_heart_with_cubic_and_compact_float() {
        let p = path("M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5");
        assert_eq!(p.len(), 1);
        assert!(p[0].len() > 40);
    }

    #[test]
    fn parses_packed_arc_flags() {
        let p = path("M9 9.5a3 2.5 0 016 0c0 2-2 2-3 3.5");
        assert!(p.iter().flatten().all(|q| q.x.is_finite() && q.y.is_finite()));
        assert!(p.iter().flatten().all(|q| q.x > -2.0 && q.x < 26.0));
    }

    #[test]
    fn folder_stays_in_viewbox() {
        let p = path("M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z");
        let pts: Vec<_> = p.iter().flatten().collect();
        let minx = pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
        let maxx = pts.iter().map(|q| q.x).fold(f32::MIN, f32::max);
        let miny = pts.iter().map(|q| q.y).fold(f32::MAX, f32::min);
        let maxy = pts.iter().map(|q| q.y).fold(f32::MIN, f32::max);
        println!("folder bounds: {minx} {maxx} {miny} {maxy}");
        assert!(minx > 1.0 && maxx < 23.0 && miny > 2.0 && maxy < 21.0);
    }
}
