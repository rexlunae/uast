//! Subtags the IANA Language Subtag Registry gained after the snapshot the
//! `language-tags` crate embeds (0.3.2, 2021), up to the registry of
//! 2023-10-16. Toki Pona (`tok`) is one of them.
//!
//! Generated from the registry as liblangtag ships it, by listing every
//! language, script and region subtag that the crate's tables lack, leaving
//! out the private-use ranges the crate already accepts. Sorted, so lookups
//! can binary-search.

/// Primary language subtags.
pub(super) const LANGUAGES: [&str; 46] = [
    "ajs", // Algerian Jewish Sign Language
    "bpc", // Mbuk
    "cnq", // Chung
    "cxh", // Cha'ari
    "dsk", // Dokshi
    "dsz", // Mardin Sign Language
    "dyr", // Dyarim
    "egm", // Benamanga
    "eud", // Eudeve
    "gov", // Goo
    "ikh", // Ikhin-Arokho
    "imt", // Imotong
    "izm", // Kizamani
    "lgo", // Lango (South Sudan)
    "lgs", // Guinea-Bissau Sign Language
    "lqr", // Logir
    "lsc", // Albarradas Sign Language
    "lsw", // Seychelles Sign Language
    "lvl", // Lwel
    "nww", // Ndwewe
    "nzr", // Dir-Nyamzak-Mbarimi
    "oie", // Okolie
    "phj", // Pahari
    "pze", // Pesse
    "pzh", // Pazeh
    "rib", // Bribri Sign Language
    "rnb", // Brunca Sign Language
    "rsk", // Ruthenian
    "rsn", // Rwandan Sign Language
    "rsw", // Rishiwa
    "tok", // Toki Pona
    "tvi", // Tulai
    "ugh", // Kubachi
    "uly", // Buli
    "uon", // Kulon
    "vjk", // Bajjika
    "wdt", // Wendat
    "wtb", // Matambwe
    "wyn", // Wyandot
    "xdq", // Kaitag
    "xhm", // Middle Khmer (1400 to 1850 CE)
    "ycr", // Yilan Creole
    "ykh", // Khamnigan Mongol
    "zcd", // Las Delicias Zapotec
    "zem", // Zeem
    "zlu", // Zul
];

/// Script subtags.
pub(super) const SCRIPTS: [&str; 13] = [
    "Chis", // Chisoi
    "Gara", // Garay
    "Gukh", // Gurung Khema
    "Kawi", // Kawi
    "Krai", // Kirat Rai
    "Nagm", // Nag Mundari
    "Onao", // Ol Onal
    "Sidt", // Sidetic
    "Sunu", // Sunuwar
    "Tayo", // Tai Yo
    "Todr", // Todhri
    "Tols", // Tolong Siki
    "Tutg", // Tulu-Tigalari
];

/// Region subtags.
pub(super) const REGIONS: [&str; 1] = [
    "CQ", // Sark
];
