#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod defaults;
mod dns;
mod i18n;
mod models;
mod platform;
mod storage;
mod ui;

use app::DnsBenchApp;

const APP_ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");

/// Extract the embedded 256×256 PNG payload from `assets/icon.ico` (single source of truth).
fn load_app_icon() -> Option<egui::IconData> {
    let png = extract_ico_png(APP_ICON_ICO, 256)?;
    eframe::icon_data::from_png_bytes(png).ok()
}

fn extract_ico_png(ico: &[u8], target_size: u16) -> Option<&[u8]> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let target_byte = if target_size >= 256 { 0u8 } else { target_size as u8 };

    let mut fallback_png: Option<&[u8]> = None;
    for i in 0..count {
        let base = 6 + i * 16;
        if base + 16 > ico.len() {
            break;
        }
        let w = ico[base];
        let h = ico[base + 1];
        let size = u32::from_le_bytes([ico[base + 8], ico[base + 9], ico[base + 10], ico[base + 11]]) as usize;
        let offset = u32::from_le_bytes([ico[base + 12], ico[base + 13], ico[base + 14], ico[base + 15]]) as usize;
        if offset.checked_add(size).is_none_or(|end| end > ico.len()) {
            continue;
        }
        let slice = &ico[offset..offset + size];
        if slice.starts_with(b"\x89PNG\r\n\x1a\n") {
            if w == target_byte && h == target_byte {
                return Some(slice);
            }
            fallback_png = Some(slice);
        }
    }
    fallback_png
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DNS Benchmark")
        .with_inner_size([760.0, 920.0])
        .with_min_inner_size([520.0, 620.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };

    eframe::run_native(
        "DNS Benchmark",
        options,
        Box::new(|cc| Ok(Box::new(DnsBenchApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_decodes_256px() {
        let icon = load_app_icon().expect("assets/icon.ico must contain a valid PNG icon");
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
