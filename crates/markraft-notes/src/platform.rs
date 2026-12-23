#[cfg(target_os = "macos")]
pub mod locale;

#[cfg(not(target_os = "macos"))]
pub mod locale {
    pub fn preferred_language(supported: &[&str]) -> String {
        let requested = preferred_locale();
        resolve(supported, Some(&[requested.as_str()]))
    }
    pub fn resolve(supported: &[&str], preferences: Option<&[&str]>) -> String {
        for preference in preferences.unwrap_or_default() {
            let normalized = preference.replace('_', "-");
            for candidate in language_candidates(&normalized) {
                if let Some(found) = supported.iter().find(|item| **item == candidate) {
                    return (*found).to_owned();
                }
                let language = candidate.split('-').next().unwrap_or(&candidate);
                let regional: Vec<_> = supported
                    .iter()
                    .copied()
                    .filter(|item| *item == language || item.starts_with(&format!("{language}-")))
                    .collect();
                if regional.len() == 1 {
                    return regional[0].to_owned();
                }
            }
        }
        supported.first().copied().unwrap_or("en").to_owned()
    }

    fn preferred_locale() -> String {
        #[cfg(windows)]
        {
            if let Some(name) = windows_locale() {
                return name;
            }
        }
        std::env::var("LANG").unwrap_or_else(|_| "en".to_owned())
    }

    #[cfg(windows)]
    fn windows_locale() -> Option<String> {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buffer = [0u16; 85];
        let written = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
        if written <= 1 {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..(written as usize - 1)]))
    }

    fn language_candidates(normalized: &str) -> Vec<String> {
        let mut candidates = vec![normalized.to_owned()];
        let lower = normalized.to_ascii_lowercase();
        if lower == "zh-cn" || lower == "zh-sg" || lower.starts_with("zh-hans") {
            candidates.push("zh-Hans".to_owned());
        }
        if lower == "zh-tw" || lower == "zh-hk" || lower == "zh-mo" || lower.starts_with("zh-hant")
        {
            candidates.push("zh-Hant".to_owned());
        }
        if let Some(language) = normalized.split('-').next() {
            candidates.push(language.to_owned());
        }
        candidates
    }
}

/// Seconds this machine's clock stands ahead of UTC, including whatever daylight
/// saving is in force. Timestamps are stored in UTC; a date shown to the user has
/// to be the one on their calendar, so it is read through this.
pub fn local_utc_offset() -> i64 {
    i64::from(chrono::Local::now().offset().local_minus_utc())
}
