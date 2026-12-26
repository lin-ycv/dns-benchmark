use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Native English strings compiled into the executable so the app works standalone
/// even when no `locales/` folder exists.
const EMBED_EN_US: &str = include_str!("../locales/en-US.json");

#[derive(Debug, Clone)]
pub struct LocaleInfo {
    pub code: String,
    pub display_name: String,
}

#[derive(Debug, Clone)]
pub struct I18n {
    fallback: BTreeMap<String, String>,
    active: BTreeMap<String, String>,
    active_code: String,
    available: Vec<LocaleInfo>,
    locales_dir: PathBuf,
}

impl I18n {
    /// Load built-in `en-US` plus any optional `<lang>.json` files present in `locales_dir`.
    /// Never creates `locales_dir` or writes any files to disk.
    pub fn load(locales_dir: &Path, initial_code: &str) -> Self {
        let fallback = parse_locale_json(EMBED_EN_US);
        let available = discover_locales(locales_dir);
        let code = if available.iter().any(|l| l.code == initial_code) {
            initial_code.to_string()
        } else {
            "en-US".to_string()
        };
        let active = load_locale_map(locales_dir, &code, &fallback);

        Self {
            fallback,
            active,
            active_code: code,
            available,
            locales_dir: locales_dir.to_path_buf(),
        }
    }

    pub fn set_locale(&mut self, code: &str) {
        if self.available.iter().any(|l| l.code == code) {
            self.active_code = code.to_string();
        } else {
            self.active_code = "en-US".to_string();
        }
        self.active = load_locale_map(&self.locales_dir, &self.active_code, &self.fallback);
    }

    pub fn refresh_available(&mut self) {
        self.available = discover_locales(&self.locales_dir);
    }

    pub fn active_code(&self) -> &str {
        &self.active_code
    }

    pub fn available(&self) -> &[LocaleInfo] {
        &self.available
    }

    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.active
            .get(key)
            .or_else(|| self.fallback.get(key))
            .map(String::as_str)
            .unwrap_or(key)
    }

    pub fn tf(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut s = self.t(key).to_string();
        for (k, v) in args {
            let needle = format!("{{{}}}", k);
            s = s.replace(&needle, v);
        }
        s
    }
}

fn parse_locale_json(raw: &str) -> BTreeMap<String, String> {
    let mut strings = BTreeMap::new();
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) {
        for (k, v) in map {
            if let Value::String(s) = v {
                strings.insert(k, s);
            }
        }
    }
    strings
}

fn load_locale_map(
    locales_dir: &Path,
    code: &str,
    fallback: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut merged = fallback.clone();
    let external_path = locales_dir.join(format!("{}.json", code));
    if let Ok(text) = fs::read_to_string(&external_path) {
        for (k, v) in parse_locale_json(&text) {
            merged.insert(k, v);
        }
    }
    merged
}

fn discover_locales(locales_dir: &Path) -> Vec<LocaleInfo> {
    let mut codes = vec!["en-US".to_string()];
    if let Ok(entries) = fs::read_dir(locales_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !codes.iter().any(|c| c == stem) {
                        codes.push(stem.to_string());
                    }
                }
            }
        }
    }
    codes.sort();
    if let Some(pos) = codes.iter().position(|c| c == "en-US") {
        let en = codes.remove(pos);
        codes.insert(0, en);
    }

    codes
        .into_iter()
        .map(|code| {
            let display_name = match code.as_str() {
                "en-US" => "English (en-US)".to_string(),
                "zh-TW" => "繁體中文 (zh-TW)".to_string(),
                other => other.to_string(),
            };
            LocaleInfo { code, display_name }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE_ZH_TW: &str = include_str!("../locales/zh-TW.json");

    #[test]
    fn source_locales_valid_and_key_parity() {
        let en = parse_locale_json(EMBED_EN_US);
        let zh = parse_locale_json(SOURCE_ZH_TW);

        assert!(!en.is_empty());
        let missing_in_zh: Vec<&String> = en.keys().filter(|k| !zh.contains_key(*k)).collect();
        let extra_in_zh: Vec<&String> = zh.keys().filter(|k| !en.contains_key(*k)).collect();
        assert!(
            missing_in_zh.is_empty(),
            "Keys missing in zh-TW.json: {:?}",
            missing_in_zh
        );
        assert!(
            extra_in_zh.is_empty(),
            "Extra keys in zh-TW.json not in en-US.json: {:?}",
            extra_in_zh
        );
    }

    #[test]
    fn missing_locales_dir_uses_builtin_en_us_without_creating_folder() {
        let temp = std::env::temp_dir().join(format!("dns-bench-i18n-test-{}", fastrand::u64(..)));
        let locales_dir = temp.join("locales");
        let _ = fs::remove_dir_all(&temp);

        // Requesting zh-TW when locales/ doesn't exist falls back cleanly to built-in en-US
        // and does NOT recreate the locales/ directory.
        let i18n = I18n::load(&locales_dir, "zh-TW");
        assert!(!locales_dir.exists(), "locales/ must not be created automatically");
        assert_eq!(i18n.active_code(), "en-US");
        assert_eq!(i18n.available().len(), 1);
        assert_eq!(i18n.t("app_title"), "DNS Benchmark");

        // Adding a translation file makes it discoverable and loadable with en-US fallback
        fs::create_dir_all(&locales_dir).unwrap();
        fs::write(locales_dir.join("zh-TW.json"), r#"{"app_title":"自訂標題"}"#).unwrap();

        let i18n_zh = I18n::load(&locales_dir, "zh-TW");
        assert_eq!(i18n_zh.active_code(), "zh-TW");
        assert_eq!(i18n_zh.available().len(), 2);
        assert_eq!(i18n_zh.t("app_title"), "自訂標題");
        assert_eq!(i18n_zh.t("btn_start"), "Start Benchmark"); // falls back to en-US

        let _ = fs::remove_dir_all(&temp);
    }
}
