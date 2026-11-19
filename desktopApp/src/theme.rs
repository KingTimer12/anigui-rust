//! Tokens medidos em DESIGN.md (verificação ao vivo 19/11/2026).

use std::sync::Arc;

use eframe::egui::{self, Color32, FontFamily, FontId};

pub const PRIMARY: Color32 = Color32::from_rgb(0xc4, 0x1e, 0x3a);
pub const PRIMARY_70: Color32 = Color32::from_rgba_premultiplied(137, 21, 41, 255);
pub const BACKGROUND: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0c);
pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x12, 0x15);
pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x24);
pub const FOREGROUND: Color32 = Color32::from_rgb(0xdb, 0xdc, 0xdd);
pub const WHITE: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
pub const MUTED: Color32 = Color32::from_rgb(0x71, 0x71, 0x7a);
pub const BORDER: Color32 = Color32::from_rgb(0x27, 0x27, 0x2a);

pub const BORDER_HALF: Color32 = Color32::from_rgba_premultiplied(19, 19, 21, 128);
pub const BORDER_THIRD: Color32 = Color32::from_rgba_premultiplied(12, 12, 13, 77);
pub const SECONDARY_HALF: Color32 = Color32::from_rgba_premultiplied(15, 15, 18, 128);
pub const PRIMARY_TEN: Color32 = Color32::from_rgba_premultiplied(20, 3, 6, 26);
pub const PRIMARY_THIRTY: Color32 = Color32::from_rgba_premultiplied(58, 9, 17, 77);
pub const PRIMARY_HALF: Color32 = Color32::from_rgba_premultiplied(98, 15, 29, 128);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgba_premultiplied(176, 27, 52, 230);
pub const DESTRUCTIVE: Color32 = Color32::from_rgb(0xdc, 0x26, 0x26);
pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
pub const WARNING: Color32 = Color32::from_rgb(0xea, 0xb3, 0x08);
pub const OVERLAY: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 180);
pub const SHADOW: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 26);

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
}
