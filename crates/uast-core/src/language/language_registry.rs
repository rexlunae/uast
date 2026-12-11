use super::language_registry_data::{LANGUAGES, SCRIPTS};
use super::writing::{ScriptCode, ScriptRecord};
use super::{LanguageRecord, LanguageTag};

/// Static registry of all human languages and scripts in the IANA Language
/// Subtag Registry (ISO 639-1, ISO 639-2, ISO 639-3, and ISO 15924), enriched
/// with CLDR likely default scripts.
///
/// The registry provides accurate identity, scope, macrolanguage membership,
/// deprecation redirects, and writing-system metadata for every registered
/// human language without claiming grammar or lexicon translation coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageRegistry;

impl LanguageRegistry {
    /// Looks up a language record by BCP 47 tag or primary language subtag
    /// (`"ru"`, `"ru-RU"`, `"zh-Hans-CN"`, `"zh-yue"`, `"tok"`, `"nv"`),
    /// case-insensitively.
    ///
    /// When a tag carries a BCP 47 extended language subtag whose registered
    /// macrolanguage matches the primary subtag (such as `"zh-yue"` for
    /// Cantonese or `"zh-cmn-Hans-CN"` for Mandarin), the extlang's record is
    /// returned rather than the enclosing macrolanguage.
    pub fn lookup(tag_or_code: &str) -> Option<&'static LanguageRecord> {
        let mut parts = tag_or_code.trim().split('-');
        let primary = parts.next()?.trim();
        if primary.is_empty() {
            return None;
        }
        let primary_lower = primary.to_ascii_lowercase();
        if let Some(second) = parts.next().map(str::trim)
            && second.len() == 3
            && second.bytes().all(|b| b.is_ascii_alphabetic())
        {
            let extlang = second.to_ascii_lowercase();
            if let Ok(index) =
                LANGUAGES.binary_search_by_key(&extlang.as_str(), |record| record.code)
                && LANGUAGES[index].macrolanguage == Some(primary_lower.as_str())
            {
                return Some(&LANGUAGES[index]);
            }
        }
        LANGUAGES
            .binary_search_by_key(&primary_lower.as_str(), |record| record.code)
            .ok()
            .map(|index| &LANGUAGES[index])
    }

    /// Looks up the registry record for a validated [`LanguageTag`].
    pub fn lookup_tag(tag: &LanguageTag) -> Option<&'static LanguageRecord> {
        Self::lookup(tag.as_str())
    }

    /// Resolves a deprecated subtag to its canonical preferred record when one
    /// exists (for example, `iw` -> `he`, `in` -> `id`, `mo` -> `ro`).
    pub fn canonical(tag_or_code: &str) -> Option<&'static LanguageRecord> {
        let record = Self::lookup(tag_or_code)?;
        match record.preferred_value {
            Some(preferred) => Self::lookup(preferred).or(Some(record)),
            None => Some(record),
        }
    }

    /// All registered language records, sorted by primary subtag.
    pub const fn all() -> &'static [LanguageRecord] {
        LANGUAGES
    }

    /// Number of registered language records.
    pub const fn len() -> usize {
        LANGUAGES.len()
    }

    /// Always `false`; provided alongside [`Self::len`].
    pub const fn is_empty() -> bool {
        LANGUAGES.is_empty()
    }

    /// Every language whose default or likely script is `script`.
    pub fn by_script(script: ScriptCode) -> impl Iterator<Item = &'static LanguageRecord> {
        LANGUAGES
            .iter()
            .filter(move |record| record.default_script == Some(script))
    }

    /// Every individual language belonging to `macrolanguage` (such as `"zh"`
    /// or `"ar"`).
    pub fn by_macrolanguage(
        macrolanguage: &str,
    ) -> impl Iterator<Item = &'static LanguageRecord> + '_ {
        let target = macrolanguage.to_ascii_lowercase();
        LANGUAGES
            .iter()
            .filter(move |record| record.macrolanguage == Some(target.as_str()))
    }

    /// Case-insensitive substring search over official IANA language names.
    pub fn search_by_name(query: &str) -> impl Iterator<Item = &'static LanguageRecord> {
        let needle = query.to_lowercase();
        LANGUAGES
            .iter()
            .filter(move |record| record.name.to_lowercase().contains(&needle))
    }

    /// Looks up an ISO 15924 script record by code.
    pub fn script(code: ScriptCode) -> Option<&'static ScriptRecord> {
        SCRIPTS
            .binary_search_by_key(&code, |record| record.code)
            .ok()
            .map(|index| &SCRIPTS[index])
    }

    /// All registered ISO 15924 script records, sorted by code.
    pub const fn scripts() -> &'static [ScriptRecord] {
        SCRIPTS
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageRegistry;
    use crate::{LanguageScope, LanguageTag, ScriptCode, ScriptKind, WritingSystem};

    #[test]
    fn registry_tables_are_strictly_sorted_and_comprehensive() {
        let all = LanguageRegistry::all();
        assert!(all.len() > 8000, "expected full IANA language registry");
        assert!(all.windows(2).all(|pair| pair[0].code < pair[1].code));

        let scripts = LanguageRegistry::scripts();
        assert!(scripts.len() > 200, "expected full ISO 15924 script table");
        assert!(scripts.windows(2).all(|pair| pair[0].code < pair[1].code));
    }

    #[test]
    fn every_registered_language_validates_as_a_language_tag() {
        let mut invalid = Vec::new();
        for record in LanguageRegistry::all() {
            if record.code.parse::<LanguageTag>().is_err() {
                invalid.push(record.code);
            }
        }
        assert!(
            invalid.is_empty(),
            "registry codes rejected by LanguageTag ({} total): {:?}",
            invalid.len(),
            &invalid[..invalid.len().min(20)]
        );
    }

    #[test]
    fn lookups_cover_diverse_languages_scripts_macrolanguages_and_canonicalization() {
        let ru = LanguageRegistry::lookup("ru-RU").expect("Russian");
        assert_eq!(ru.code, "ru");
        assert_eq!(ru.name, "Russian");
        assert_eq!(ru.scope, LanguageScope::Individual);
        assert_eq!(ru.writing_system(), Some(WritingSystem::Cyrillic));

        let nv = LanguageRegistry::lookup("nv").expect("Navajo");
        assert_eq!(nv.name, "Navajo");
        assert_eq!(nv.writing_system(), Some(WritingSystem::Latin));

        let tok = LanguageRegistry::lookup("tok").expect("Toki Pona");
        assert_eq!(tok.name, "Toki Pona");
        assert_eq!(tok.writing_system(), Some(WritingSystem::Latin));

        let zh_members: Vec<&str> = LanguageRegistry::by_macrolanguage("zh")
            .map(|r| r.code)
            .collect();
        assert!(zh_members.contains(&"cmn"), "{zh_members:?}");
        assert!(zh_members.contains(&"yue"), "{zh_members:?}");

        let cyrl: ScriptCode = "Cyrl".parse().unwrap();
        let cyrillic_langs: Vec<&str> = LanguageRegistry::by_script(cyrl).map(|r| r.code).collect();
        assert!(cyrillic_langs.contains(&"ru"));
        assert!(cyrillic_langs.contains(&"uk"));
        assert!(cyrillic_langs.contains(&"kk"));
        assert!(cyrillic_langs.len() > 40);

        let he = LanguageRegistry::canonical("iw").expect("deprecated iw -> he");
        assert_eq!(he.code, "he");

        let kawi = LanguageRegistry::script("Kawi".parse().unwrap()).expect("Kawi script");
        assert_eq!(kawi.name, "Kawi");
        let cyrl_rec = LanguageRegistry::script(cyrl).expect("Cyrillic script");
        assert_eq!(cyrl_rec.kind(), Some(ScriptKind::Alphabet));

        assert!(
            LanguageRegistry::search_by_name("cherokee").any(|r| r.code == "chr"),
            "name search finds Cherokee"
        );

        // BCP 47 extlang tags resolve to the enclosed individual language.
        let yue = LanguageRegistry::lookup("zh-yue").expect("Cantonese via extlang");
        assert_eq!(yue.code, "yue");
        assert_eq!(yue.macrolanguage, Some("zh"));
        let cmn = LanguageRegistry::lookup("zh-cmn-Hans-CN").expect("Mandarin via extlang");
        assert_eq!(cmn.code, "cmn");
        let zh = LanguageRegistry::lookup("zh-Hans-CN").expect("Chinese script+region");
        assert_eq!(zh.code, "zh");
    }
}
