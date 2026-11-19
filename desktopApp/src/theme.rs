//! Tokens medidos em DESIGN.md (verificação ao vivo 19/11/2026).
//! Paleta trocável em runtime: os nomes viram funções porque o tema muda com a sessão.

#![allow(non_snake_case)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{self, Color32, FontFamily, FontId};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        if s.eq_ignore_ascii_case("light") { Mode::Light } else { Mode::Dark }
    }
}

static MODE: AtomicU8 = AtomicU8::new(0);

pub fn set_mode(mode: Mode) {
    MODE.store(match mode {
        Mode::Dark => 0,
        Mode::Light => 1,
    }, Ordering::Relaxed);
}

pub fn mode() -> Mode {
    if MODE.load(Ordering::Relaxed) == 1 { Mode::Light } else { Mode::Dark }
}

/// Cor por tema: `pick(escuro, claro)`.
fn pick(dark: Color32, light: Color32) -> Color32 {
    match mode() {
        Mode::Dark => dark,
        Mode::Light => light,
    }
}

pub fn PRIMARY() -> Color32 { Color32::from_rgb(0xc4, 0x1e, 0x3a) }
pub fn PRIMARY_70() -> Color32 { pick(Color32::from_rgba_premultiplied(137, 21, 41, 255), Color32::from_rgba_premultiplied(137, 21, 41, 255)) }
pub fn BACKGROUND() -> Color32 { pick(Color32::from_rgb(0x0a, 0x0a, 0x0c), Color32::from_rgb(0xf6, 0xf6, 0xf7)) }
pub fn SURFACE() -> Color32 { pick(Color32::from_rgb(0x12, 0x12, 0x15), Color32::from_rgb(0xff, 0xff, 0xff)) }
pub fn SURFACE_ELEVATED() -> Color32 { pick(Color32::from_rgb(0x1f, 0x1f, 0x24), Color32::from_rgb(0xec, 0xec, 0xef)) }
pub fn FOREGROUND() -> Color32 { pick(Color32::from_rgb(0xdb, 0xdc, 0xdd), Color32::from_rgb(0x18, 0x18, 0x1b)) }
pub fn WHITE() -> Color32 { Color32::WHITE }
pub fn MUTED() -> Color32 { pick(Color32::from_rgb(0x71, 0x71, 0x7a), Color32::from_rgb(0x6b, 0x6b, 0x74)) }
pub fn BORDER() -> Color32 { pick(Color32::from_rgb(0x27, 0x27, 0x2a), Color32::from_rgb(0xd4, 0xd4, 0xd8)) }

pub fn BORDER_HALF() -> Color32 { pick(Color32::from_rgba_premultiplied(19, 19, 21, 128), Color32::from_rgba_premultiplied(0, 0, 0, 26)) }
pub fn BORDER_THIRD() -> Color32 { pick(Color32::from_rgba_premultiplied(12, 12, 13, 77), Color32::from_rgba_premultiplied(0, 0, 0, 16)) }
pub fn SECONDARY_HALF() -> Color32 { pick(Color32::from_rgba_premultiplied(15, 15, 18, 128), Color32::from_rgba_premultiplied(0, 0, 0, 12)) }
pub fn PRIMARY_TEN() -> Color32 { pick(Color32::from_rgba_premultiplied(20, 3, 6, 26), Color32::from_rgba_premultiplied(196, 30, 58, 20)) }
pub fn PRIMARY_THIRTY() -> Color32 { pick(Color32::from_rgba_premultiplied(58, 9, 17, 77), Color32::from_rgba_premultiplied(196, 30, 58, 64)) }
pub fn PRIMARY_HALF() -> Color32 { pick(Color32::from_rgba_premultiplied(98, 15, 29, 128), Color32::from_rgba_premultiplied(98, 15, 29, 128)) }
pub fn PRIMARY_HOVER() -> Color32 { pick(Color32::from_rgba_premultiplied(176, 27, 52, 230), Color32::from_rgba_premultiplied(176, 27, 52, 230)) }
pub fn DESTRUCTIVE() -> Color32 { pick(Color32::from_rgb(0xdc, 0x26, 0x26), Color32::from_rgb(0xc8, 0x1e, 0x1e)) }
pub fn SUCCESS() -> Color32 { pick(Color32::from_rgb(0x22, 0xc5, 0x5e), Color32::from_rgb(0x16, 0x8a, 0x43)) }
pub fn WARNING() -> Color32 { pick(Color32::from_rgb(0xea, 0xb3, 0x08), Color32::from_rgb(0xb4, 0x86, 0x09)) }
pub fn OVERLAY() -> Color32 { pick(Color32::from_rgba_premultiplied(0, 0, 0, 180), Color32::from_rgba_premultiplied(0, 0, 0, 110)) }
pub fn SHADOW() -> Color32 { pick(Color32::from_rgba_premultiplied(0, 0, 0, 26), Color32::from_rgba_premultiplied(0, 0, 0, 14)) }

pub const RADIUS_CARD: u8 = 14;
pub const RADIUS_TABLE: u8 = 10;
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_CHECKBOX: u8 = 4;
pub const RADIUS_TILE: u8 = 14;

pub const SIDEBAR_WIDTH: f32 = 240.0;
pub const TRANSFER_PANEL_WIDTH: f32 = 320.0;

pub fn font(size: f32, weight: u16) -> FontId {
    let name = match weight {
        500 => "inter-500",
        600 => "inter-600",
        700 => "inter-700",
        _ => "inter-400",
    };
    FontId::new(size, FontFamily::Name(name.into()))
}

/// Visuais do egui que acompanham os tokens (só widgets nativos: TextEdit e Slider).
pub fn visuals() -> egui::Visuals {
    let mut v = match mode() {
        Mode::Dark => egui::Visuals::dark(),
        Mode::Light => egui::Visuals::light(),
    };
    v.override_text_color = Some(FOREGROUND());
    v.panel_fill = BACKGROUND();
    v.window_fill = SURFACE();
    v.extreme_bg_color = SURFACE_ELEVATED();
    v.faint_bg_color = SECONDARY_HALF();
    v.selection.bg_fill = PRIMARY();
    v.selection.stroke = egui::Stroke::new(1.0, WHITE());
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER_HALF());
    v.widgets.inactive.bg_fill = SURFACE_ELEVATED();
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, FOREGROUND());
    v.widgets.hovered.bg_fill = SURFACE_ELEVATED();
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, PRIMARY());
    v.widgets.active.bg_fill = SURFACE_ELEVATED();
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, PRIMARY());
    v
}

pub fn install(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("inter-400", include_bytes!("../assets/fonts/Inter-400.ttf").as_slice()),
        ("inter-500", include_bytes!("../assets/fonts/Inter-500.ttf").as_slice()),
        ("inter-600", include_bytes!("../assets/fonts/Inter-600.ttf").as_slice()),
        ("inter-700", include_bytes!("../assets/fonts/Inter-700.ttf").as_slice()),
    ] {
        defs.font_data
            .insert(name.to_owned(), Arc::new(egui::FontData::from_static(bytes)));
    }

    let base = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut prop = vec!["inter-400".to_owned()];
    prop.extend(base.clone());
    defs.families.insert(FontFamily::Proportional, prop);

    for weight in ["500", "600", "700"] {
        let mut list = vec![format!("inter-{weight}")];
        list.extend(base.clone());
        defs.families
            .insert(FontFamily::Name(format!("inter-{weight}").into()), list);
    }

    ctx.set_fonts(defs);
    ctx.set_visuals(visuals());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_differ_but_keep_primary() {
        set_mode(Mode::Dark);
        assert_ne!(BACKGROUND(), SURFACE());
        set_mode(Mode::Light);
        assert_ne!(BACKGROUND(), SURFACE());
        assert_eq!(PRIMARY(), Color32::from_rgb(0xc4, 0x1e, 0x3a));
        set_mode(Mode::Dark);
    }
}
