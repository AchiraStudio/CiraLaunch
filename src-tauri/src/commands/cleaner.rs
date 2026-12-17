use lazy_static::lazy_static;
use regex::Regex;

lazy_static! {
    static ref VERSION_REGEX: Regex = Regex::new(r"(?i)v?\d+(\.\d+)+").unwrap();
    static ref NOISE_REGEX: Regex = Regex::new(r"(?i)[-\[\(]?(\b|_)(CODEX|SKIDROW|EMPRESS|FLT|RELOADED|CPY|DODI|FITGIRL|GOG|RUNE|TENOKE|PLAZA)(\b|_)[-\]\)]?").unwrap();
}

#[tauri::command]
pub fn clean_title(filename: &str) -> String {
    // 1. Remove extension
    let name = if let Some(dot_idx) = filename.rfind('.') {
        &filename[..dot_idx]
    } else {
        filename
    };

    // 2. Remove version patterns
    let mut cleaned = VERSION_REGEX.replace_all(name, "").into_owned();

    // 3. Remove crack/scene tags
    cleaned = NOISE_REGEX.replace_all(&cleaned, "").into_owned();

    // 4. Replace separators
    cleaned = cleaned.replace('_', " ").replace('.', " ");

    // 5. Trim extra spaces and normalize
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_title() {
        assert_eq!(clean_title("Hades.v1.382-SKIDROW.exe"), "Hades");
        assert_eq!(clean_title("GTA_V_v1.0.2845-CODEX.exe"), "GTA V");
        assert_eq!(clean_title("ELDEN.RING-EMPRESS.exe"), "ELDEN RING");
        assert_eq!(
            clean_title("The_Witcher_3_Wild_Hunt_v1.32_GOG.exe"),
            "The Witcher 3 Wild Hunt"
        );
        assert_eq!(clean_title("Old School RuneScape.exe"), "Old School RuneScape");
        assert_eq!(clean_title("Fallout 76.exe"), "Fallout 76");
    }
}
