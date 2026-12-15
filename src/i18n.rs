pub fn init() {
    let requested = requested_locale();
    let available = rust_i18n::available_locales!();
    let available: Vec<&str> = available.iter().map(|locale| &**locale).collect();
    rust_i18n::set_locale(&pick(&requested, &available));
}

pub(crate) fn pick(requested: &str, available: &[&str]) -> String {
    fn normalize(value: &str) -> String {
        value.to_ascii_lowercase().replace('_', "-")
    }

    let base = requested.trim().split(['.', '@']).next().unwrap_or("");
    if base.is_empty() || base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX") {
        return "en".to_owned();
    }
    let normalized = normalize(base);
    if let Some(locale) = available
        .iter()
        .find(|locale| normalize(locale) == normalized)
    {
        return (*locale).to_owned();
    }
    let language = normalized.split('-').next().unwrap_or(&normalized);
    if let Some(locale) = available
        .iter()
        .find(|locale| normalize(locale) == language)
    {
        return (*locale).to_owned();
    }
    "en".to_owned()
}

#[cfg(target_os = "linux")]
fn requested_locale() -> String {
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(name) {
            if !value.trim().is_empty() {
                return value;
            }
        }
    }
    String::new()
}

#[cfg(target_os = "windows")]
fn requested_locale() -> String {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;

    let mut buffer = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    if len <= 0 {
        return String::new();
    }
    let mut text = &buffer[..(len as usize).min(buffer.len())];
    if text.last() == Some(&0) {
        text = &text[..text.len() - 1];
    }
    String::from_utf16_lossy(text)
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn requested_locale() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    #[test]
    fn pick_prefers_exact_match_over_language() {
        let available = ["en", "pt", "pt-BR", "fr"];
        assert_eq!(pick("pt_BR.UTF-8", &available), "pt-BR");
        assert_eq!(pick("pt_BR@euro", &available), "pt-BR");
        assert_eq!(pick("fr_FR.UTF-8", &available), "fr");
    }

    #[test]
    fn pick_falls_back_to_language_alone() {
        assert_eq!(pick("pt_BR.UTF-8", &["en", "pt"]), "pt");
        assert_eq!(pick("en_US.UTF-8", &["en", "fr"]), "en");
    }

    #[test]
    fn pick_returns_available_spelling() {
        assert_eq!(pick("PT_br", &["en", "pt_BR"]), "pt_BR");
    }

    #[test]
    fn pick_defaults_to_english() {
        let available = ["en", "fr"];
        assert_eq!(pick("de_DE.UTF-8", &available), "en");
        assert_eq!(pick("", &available), "en");
        assert_eq!(pick("C", &available), "en");
        assert_eq!(pick("C.UTF-8", &available), "en");
        assert_eq!(pick("POSIX", &available), "en");
    }

    fn manifest_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn locale_keys(text: &str) -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        let mut stack: Vec<String> = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let level = (line.len() - line.trim_start().len()) / 2;
            let Some(key) = trimmed.split(':').next() else {
                continue;
            };
            let key = key.trim();
            if level == 0 && key == "_version" {
                continue;
            }
            stack.truncate(level);
            stack.push(key.to_owned());
            keys.insert(stack.join("."));
        }
        keys
    }

    fn english_keys() -> BTreeSet<String> {
        let text = std::fs::read_to_string(manifest_dir().join("locales").join("en.yml"))
            .expect("read locales/en.yml");
        locale_keys(&text)
    }

    #[test]
    fn locale_files_have_exactly_the_english_keys() {
        let english = english_keys();
        assert!(!english.is_empty(), "locales/en.yml has no keys");
        let locales = manifest_dir().join("locales");
        for entry in std::fs::read_dir(&locales).expect("read locales directory") {
            let path = entry.expect("read locales entry").path();
            let is_locale = path
                .extension()
                .is_some_and(|ext| ext == "yml" || ext == "yaml");
            if !is_locale || path.file_name().is_some_and(|name| name == "en.yml") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
            assert_eq!(
                locale_keys(&text),
                english,
                "keys in {} differ from locales/en.yml",
                path.display()
            );
        }
    }

    fn translated_keys(text: &str) -> Vec<String> {
        let needle = format!("t{}(", '!');
        let bytes = text.as_bytes();
        let mut keys = Vec::new();
        let mut from = 0;
        while let Some(relative) = text[from..].find(&needle) {
            let start = from + relative;
            let mut index = start + needle.len();
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            let boundary = start == 0
                || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
            if boundary && index < bytes.len() && bytes[index] == b'"' {
                index += 1;
                let key_start = index;
                while index < bytes.len() {
                    match bytes[index] {
                        b'\\' => index += 1,
                        b'"' => break,
                        _ => {}
                    }
                    index += 1;
                }
                if index < bytes.len() {
                    keys.push(text[key_start..index].to_owned());
                }
            }
            from = start + needle.len();
        }
        keys
    }

    #[test]
    fn translated_keys_exist_in_english() {
        let english = english_keys();
        let mut used = BTreeSet::new();
        let mut stack = vec![manifest_dir().join("src")];
        while let Some(directory) = stack.pop() {
            for entry in std::fs::read_dir(&directory)
                .unwrap_or_else(|err| panic!("read {}: {err}", directory.display()))
            {
                let path = entry.expect("read src entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = std::fs::read_to_string(&path)
                        .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
                    used.extend(translated_keys(&text));
                }
            }
        }
        let missing: Vec<&String> = used.difference(&english).collect();
        assert!(
            missing.is_empty(),
            "translation keys missing from locales/en.yml: {missing:?}"
        );
    }

    #[test]
    fn translated_keys_handles_whitespace_before_the_quote() {
        let text = "t!(\n    \"hud.pin\"\n)";
        assert_eq!(translated_keys(text), ["hud.pin"]);
        assert!(translated_keys("format!(\"hud.pin\")").is_empty());
    }

    #[test]
    fn locale_keys_flattens_nested_yaml() {
        let keys = locale_keys("_version: 1\n\nhud:\n  pin: Pin Open\n");
        assert!(keys.contains("hud"));
        assert!(keys.contains("hud.pin"));
        assert!(!keys.iter().any(|key| key.contains("_version")));
    }
}
