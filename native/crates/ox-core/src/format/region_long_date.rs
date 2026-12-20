// SPDX-License-Identifier: AGPL-3.0-only
//! The long date of a regional format, in Windows' pattern syntax: Windows
//! 11's default for that region where known (Settings › Time & language ›
//! Language & region › Regional format › "Long date"), otherwise CLDR's
//! long date format with the year written in full.
//!
//! The C library has no long date: `%x` is the numeric date, and there is
//! no conversion for "Thursday, 26 November 2026". So the region's
//! language and country choose one here. A region not listed takes its
//! language's; a language not listed has none, and its long date follows
//! the interface's language instead.

/// The long date of the locale named `locale`, such as `de_CH.UTF-8`, in
/// Windows' syntax; `None` for a language not listed.
pub(super) fn long_date_pattern(locale: &str) -> Option<&'static str> {
    let name = locale.split(['.', '@']).next().unwrap_or_default();
    let (language, region) = name.split_once('_').unwrap_or((name, ""));
    Some(match (language, region) {
        ("en", "US" | "PH") => "dddd, MMMM d, yyyy",
        ("en", "CA") => "MMMM d, yyyy",
        ("en", "GB" | "IE" | "IN" | "ZA") => "dd MMMM yyyy",
        ("fr", "CA") => "d MMMM yyyy",
        ("en" | "rm" | "pl" | "ro" | "el", _) | ("fr" | "it", "CH") => "dddd, d MMMM yyyy",
        ("de" | "is" | "sl" | "bs" | "et", _) => "dddd, d. MMMM yyyy",
        ("hr" | "sr", _) => "dddd, d. MMMM yyyy.",
        ("fr" | "it" | "nl", _) => "dddd d MMMM yyyy",
        ("es" | "pt" | "gl" | "ca", _) => "dddd, d' de 'MMMM' de 'yyyy",
        ("sv", _) => "'den 'd MMMM yyyy",
        ("da", _) => "dddd 'den' d. MMMM yyyy",
        ("nb" | "nn" | "no" | "fi" | "cs" | "sk", _) => "dddd d. MMMM yyyy",
        ("hu", _) => "yyyy. MMMM d., dddd",
        ("tr", _) => "d MMMM yyyy dddd",
        ("ru" | "be", _) => "d MMMM yyyy 'г.'",
        ("uk", _) => "d MMMM yyyy 'р.'",
        ("lt", _) => "yyyy 'm'. MMMM d 'd'., dddd",
        ("lv", _) => "dddd, yyyy. 'gada' d. MMMM",
        ("ja" | "zh", _) => "yyyy'年'M'月'd'日'",
        ("ko", _) => "yyyy'년' M'월' d'일' dddd",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::windows_pattern::{parse, PatternKind};
    use super::*;

    /// Every listed long date is a date pattern this app reads.
    #[test]
    fn every_long_date_is_a_date_pattern() {
        let languages = [
            "en_US", "en_CA", "en_GB", "en_AU", "de_CH", "fr_CH", "fr_CA", "fr_FR", "rm_CH", "es_ES",
            "ca_ES", "sv_SE", "da_DK", "nb_NO", "fi_FI", "is_IS", "pl_PL", "cs_CZ", "sl_SI", "hu_HU",
            "ro_RO", "el_GR", "tr_TR", "ru_RU", "uk_UA", "lt_LT", "lv_LV", "et_EE", "ja_JP", "zh_CN",
            "ko_KR", "hr_HR", "sr_RS",
        ];
        for locale in languages {
            let pattern = long_date_pattern(locale).unwrap_or_else(|| panic!("{locale} has one"));
            assert!(parse(pattern, PatternKind::Date).is_ok(), "{locale}: {pattern}");
        }
    }

    /// The region chooses within a language; a language not listed has
    /// none.
    ///
    /// parity: LOOK-026
    #[test]
    fn the_region_chooses_the_long_date() {
        assert_eq!(long_date_pattern("de_CH.UTF-8"), Some("dddd, d. MMMM yyyy"));
        assert_eq!(long_date_pattern("en_US.UTF-8"), Some("dddd, MMMM d, yyyy"));
        assert_eq!(long_date_pattern("en_GB.UTF-8"), Some("dd MMMM yyyy"));
        assert_eq!(long_date_pattern("en_AU"), Some("dddd, d MMMM yyyy"));
        assert_eq!(long_date_pattern("fr_FR.UTF-8@euro"), Some("dddd d MMMM yyyy"));
        assert_eq!(long_date_pattern("fr_CH.UTF-8"), Some("dddd, d MMMM yyyy"));
        assert_eq!(long_date_pattern("ru_RU.UTF-8"), Some("d MMMM yyyy 'г.'"));
        assert_eq!(long_date_pattern("ja_JP.UTF-8"), Some("yyyy'年'M'月'd'日'"));
        assert_eq!(long_date_pattern("hr_HR.UTF-8"), Some("dddd, d. MMMM yyyy."));
        assert_eq!(long_date_pattern("C.UTF-8"), None);
        assert_eq!(long_date_pattern(""), None);
        assert_eq!(long_date_pattern("xx_YY"), None);
    }
}
