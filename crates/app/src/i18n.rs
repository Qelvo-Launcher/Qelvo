//! Language catalog helpers. All user-facing strings live in
//! `locales/{en,zh-CN}.json` at the workspace root and are translated at compile time by
//! `rust-i18n` through the `t!` macro below.

/// Translate a catalog key into the active interface language, returning an
/// owned `String` so callers can freely store it in UI models, errors and
/// formatted messages.
#[macro_export]
macro_rules! t {
    ($($arg:tt)*) => {
        ::std::borrow::Cow::into_owned(rust_i18n::t!($($arg)*))
    };
}

/// Supported interface languages in display order. The tag is the locale ID
/// used by `rust_i18n::set_locale` and the file stem in `locales/`.
pub const LANGUAGES: &[&str] = &["en", "zh-CN"];

/// Normalize any persisted language tag (for example legacy `zh_CN` or
/// `zh`) to a supported locale ID, falling back to English.
pub fn normalize_language(tag: &str) -> &'static str {
    let norm = tag.trim().to_ascii_lowercase().replace('_', "-");
    if norm.starts_with("zh") {
        "zh-CN"
    } else {
        "en"
    }
}

/// Switch the active locale. Returns the normalized locale ID.
pub fn set_language(tag: &str) -> &'static str {
    let normalized = normalize_language(tag);
    rust_i18n::set_locale(normalized);
    normalized
}

/// Native display name for a supported locale tag, always shown in that
/// language so users can find their way back regardless of the active locale.
pub fn language_native_name(tag: &str) -> String {
    match normalize_language(tag) {
        "zh-CN" => crate::t!("language.native_zh_cn"),
        _ => crate::t!("language.native_en"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use std::collections::BTreeMap;

    static LOCALE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn flatten(prefix: &str, value: &Value, out: &mut BTreeMap<String, String>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    let path = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };
                    flatten(&path, child, out);
                }
            }
            Value::String(text) => {
                out.insert(prefix.to_string(), text.clone());
            }
            other => panic!("catalog values must be strings, got {other:?} at {prefix}"),
        }
    }

    fn catalog(source: &str) -> BTreeMap<String, String> {
        let value: Value = serde_json::from_str(source).expect("valid catalog JSON");
        let mut out = BTreeMap::new();
        flatten("", &value, &mut out);
        out
    }

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find("%{") {
            let after = &rest[start + 2..];
            let Some(end) = after.find('}') else { break };
            found.push(&after[..end]);
            rest = &after[end + 1..];
        }
        found.sort_unstable();
        found
    }

    #[test]
    fn catalogs_have_matching_keys_and_placeholders() {
        let en = catalog(include_str!("../../../locales/en.json"));
        let zh = catalog(include_str!("../../../locales/zh-CN.json"));
        assert!(!en.is_empty());
        let en_keys: Vec<_> = en.keys().collect();
        let zh_keys: Vec<_> = zh.keys().collect();
        assert_eq!(en_keys, zh_keys, "catalog keys must match");
        for (key, en_text) in &en {
            let zh_text = &zh[key];
            assert_eq!(
                placeholders(en_text),
                placeholders(zh_text),
                "placeholder mismatch for {key}"
            );
            assert!(!en_text.trim().is_empty(), "empty English text for {key}");
            assert!(!zh_text.trim().is_empty(), "empty Chinese text for {key}");
        }
    }

    #[test]
    fn language_switches_at_runtime_with_english_default() {
        let _guard = LOCALE_LOCK.lock().unwrap();
        super::set_language("en");
        assert_eq!(super::normalize_language("en"), "en");
        assert_eq!(super::normalize_language("zh_CN"), "zh-CN");
        assert_eq!(super::normalize_language("fr"), "en");
        assert_eq!(super::normalize_language(""), "en");
        assert_eq!(t!("common.save"), "Save");
        super::set_language("zh-CN");
        assert_eq!(t!("common.save"), "保存");
        assert_eq!(
            t!("settings.current_theme_color", arg0 = ("#112233")),
            "当前主题色：#112233"
        );
        super::set_language("en");
        assert_eq!(
            t!("settings.current_theme_color", arg0 = ("#112233")),
            "Current theme color: #112233"
        );
    }

    fn source_files(root: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                source_files(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    fn referenced_keys() -> std::collections::BTreeSet<String> {
        let app_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace = app_root.parent().unwrap().parent().unwrap();
        let mut files = Vec::new();
        source_files(&app_root.join("src"), &mut files);
        source_files(&workspace.join("crates/core/src"), &mut files);
        let mut keys = std::collections::BTreeSet::new();
        for file in files {
            let source = std::fs::read_to_string(&file).unwrap();
            let bytes = source.as_bytes();
            let mut i = 0;
            while let Some(pos) = source[i..].find("t!(") {
                let abs = i + pos;
                if abs > 0
                    && source[..abs]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    i = abs + 3;
                    continue;
                }
                let mut j = abs + 3;
                // Skip whitespace after `t!(`.
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    let start = j + 1;
                    let mut end = start;
                    while end < bytes.len() && bytes[end] != b'"' {
                        end += 1;
                    }
                    if end < bytes.len() {
                        let key = &source[start..end];
                        if !key.is_empty() && !key.contains('{') {
                            keys.insert(key.to_string());
                        }
                    }
                    i = end;
                } else {
                    i = j;
                }
            }
        }
        keys
    }

    #[test]
    fn all_referenced_keys_exist_and_no_key_is_stale() {
        let en = catalog(include_str!("../../../locales/en.json"));
        let referenced = referenced_keys();
        let missing: Vec<_> = referenced
            .difference(&en.keys().cloned().collect())
            .cloned()
            .collect();
        assert!(missing.is_empty(), "missing catalog keys: {missing:?}");
        let stale: Vec<_> = en
            .keys()
            .filter(|k| !referenced.contains(*k))
            .cloned()
            .collect();
        assert!(stale.is_empty(), "unused catalog keys: {stale:?}");
    }

    #[test]
    fn no_cjk_or_fullwidth_literals_outside_tests() {
        let app_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace = app_root.parent().unwrap().parent().unwrap();
        let mut files = Vec::new();
        source_files(&app_root.join("src"), &mut files);
        source_files(&workspace.join("crates/core/src"), &mut files);
        let mut violations = Vec::new();
        for file in files {
            if file.ends_with("i18n.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&file).unwrap();
            for (index, line) in source.lines().enumerate() {
                if line.trim_start().starts_with("#[cfg(test)]") {
                    break;
                }
                let trimmed = line.trim_start();
                if trimmed.starts_with("//") {
                    continue;
                }
                if line.chars().any(
                    |c| matches!(c as u32, 0x3000..=0x303f | 0x4e00..=0x9fff | 0xff00..=0xffef),
                ) {
                    violations.push(format!("{}:{}", file.display(), index + 1));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "non-test CJK/fullwidth literals: {violations:?}"
        );
    }

    #[test]
    fn current_percentage_format_interpolates() {
        let _guard = LOCALE_LOCK.lock().unwrap();
        super::set_language("en");
        let en = t!("settings.current", arg0 = (50.0) : {:.0});
        super::set_language("zh-CN");
        let zh = t!("settings.current", arg0 = (50.0) : {:.0});
        super::set_language("en");
        assert_eq!(en, "Current 50%");
        assert_eq!(zh, "当前 50%");
    }
}
