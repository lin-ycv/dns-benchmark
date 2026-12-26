use egui::{FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

pub struct FontManager {
    segoe_bytes: Option<Vec<u8>>,
    cjk_bytes: Option<Vec<u8>>,
}

impl FontManager {
    pub fn new() -> Self {
        let segoe_bytes = load_system_font(&["segoeui.ttf"]);
        // Load Windows CJK fallback at startup so "繁體中文 (zh-TW)" in the language selector
        // and any CJK adapter/server names render cleanly right from launch (no tofu boxes).
        let cjk_bytes = load_system_font(&["msjh.ttc", "msyh.ttc", "mingliu.ttc"]);
        Self {
            segoe_bytes,
            cjk_bytes,
        }
    }

    /// Install base UI fonts with Windows CJK fallback.
    pub fn apply(&self, ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();

        if let Some(bytes) = &self.segoe_bytes {
            fonts.font_data.insert(
                "segoe_ui".to_string(),
                Arc::new(FontData::from_owned(bytes.clone())),
            );
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "segoe_ui".to_string());
        }

        if let Some(bytes) = &self.cjk_bytes {
            let mut data = FontData::from_owned(bytes.clone());
            data.index = 0;
            fonts
                .font_data
                .insert("win_cjk".to_string(), Arc::new(data));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push("win_cjk".to_string());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("win_cjk".to_string());
        }

        ctx.set_fonts(fonts);
    }
}

fn fonts_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(root) = std::env::var("SystemRoot") {
            return PathBuf::from(root).join("Fonts");
        }
        PathBuf::from(r"C:\Windows\Fonts")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/usr/share/fonts")
    }
}

fn load_system_font(candidates: &[&str]) -> Option<Vec<u8>> {
    let dir = fonts_dir();
    for file in candidates {
        let path = dir.join(file);
        if let Ok(bytes) = std::fs::read(&path) {
            return Some(bytes);
        }
    }
    None
}
