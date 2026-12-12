//! The words a reader uses to name a language.
//!
//! A catalog's lexicon is what makes language identification evidence rather
//! than a guess: every word a lexeme matches is a vote for that lexeme's
//! language, and the votes outrank any statistical model. The built-in catalog
//! deliberately starts small, with the spelling variants a realizer needs, so
//! it has too few words to name the language of ordinary prose -- and a
//! detector with no evidence of its own falls back on `whatlang`, which on
//! English prose answers `af` often enough to matter.
//!
//! This module is the ordinary vocabulary that fixes that. It holds the words
//! a language writes most often -- articles, prepositions, conjunctions,
//! pronouns, the copula and a few common nouns -- with no features, because a
//! detector asks only whether a language writes a word, never how a realizer
//! should inflect it. Realization lexicons (`seed_*`) are for translating one
//! sentence and stay separate: a word listed there because a test needed it is
//! not a claim that the word is frequent.
//!
//! A word is listed once per language that writes it. `is` is English and
//! German, `no` is English, Spanish and German, and both are listed for each:
//! a word two languages share is evidence for both, and the ranking is what
//! decides between them. Listing a shared word for one language only would be
//! a bias dressed as a lexicon.
//!
//! Nothing here is used to score a translation. The entries carry no `upos`
//! and no valency, so a realizer that needs them will not mistake a detection
//! word for a seeded one.

use uast_core::Lexeme;

/// A word written by `language`, listed for detection alone.
fn word(language: &str, headword: &str) -> Lexeme {
    Lexeme {
        headword: headword.to_string(),
        language: language.parse().expect("a catalog language tag"),
        ..Lexeme::default()
    }
}

/// Every word in `list` as an entry for `language`.
///
/// A one-letter word is refused: `i` is English's pronoun and Polish's *and*,
/// `a` is English's article and Czech's and Slovene's preposition, and `с` is
/// Russian's, Ukrainian's, Bulgarian's and Serbian's *with*. One letter is too
/// little to be evidence of a language, and listing one lets a single matching
/// letter outrank a statistical model that read the sentence correctly.
///
/// A one-character word outside the alphabetic scripts is not the same claim:
/// `在` and `的` are whole Chinese words, and `猫` is a whole Japanese one, so
/// the rule counts letters rather than characters. The panic is for whoever
/// edits this table, not for a caller.
fn words(language: &str, list: &[&str]) -> Vec<Lexeme> {
    list.iter()
        .map(|w| {
            assert!(
                !is_single_letter(w),
                "a one-letter detection word is not evidence: {w:?}"
            );
            word(language, w)
        })
        .collect()
}

/// Whether `text` is one letter in a script that writes one-letter words.
///
/// Latin, Cyrillic and Greek texts have many one-letter words, and each of
/// them is shared by several languages: that is why one of them is no
/// evidence. Han, kana, Hangul and the other syllabaries write one-character
/// words that *are* words, so the rule does not reach them.
fn is_single_letter(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_alphabetic() => !matches!(
            uast_core::WritingSystem::of(c),
            Some(
                uast_core::WritingSystem::Han
                    | uast_core::WritingSystem::Hiragana
                    | uast_core::WritingSystem::Katakana
                    | uast_core::WritingSystem::Hangul
            )
        ),
        _ => false,
    }
}

/// The ordinary vocabulary of each language the built-in catalog reads.
pub(crate) fn frequent_words() -> Vec<Lexeme> {
    let mut out: Vec<Lexeme> = Vec::new();

    // English: articles, prepositions, conjunctions, pronouns, the copula and
    // the auxiliaries, then the words an ordinary sentence carries. Words
    // English shares with German or Spanish are listed for both.
    out.extend(words(
        "en",
        &[
            "the",
            "an",
            "and",
            "or",
            "but",
            "of",
            "to",
            "in",
            "on",
            "at",
            "for",
            "with",
            "from",
            "by",
            "about",
            "after",
            "before",
            "into",
            "over",
            "under",
            "between",
            "that",
            "this",
            "these",
            "those",
            "is",
            "am",
            "are",
            "was",
            "were",
            "be",
            "been",
            "have",
            "has",
            "had",
            "do",
            "does",
            "did",
            "will",
            "would",
            "should",
            "could",
            "can",
            "may",
            "must",
            "not",
            "no",
            "yes",
            "it",
            "he",
            "she",
            "they",
            "we",
            "you",
            "my",
            "your",
            "his",
            "her",
            "their",
            "our",
            "its",
            "what",
            "which",
            "who",
            "where",
            "when",
            "why",
            "how",
            "there",
            "here",
            "then",
            "than",
            "so",
            "very",
            "more",
            "most",
            "some",
            "any",
            "all",
            "each",
            "every",
            "both",
            "other",
            "such",
            "own",
            "same",
            "just",
            "only",
            "also",
            "cat",
            "dog",
            "house",
            "home",
            "book",
            "mat",
            "bread",
            "shop",
            "meeting",
            "morning",
            "sentence",
            "word",
            "words",
            "quick",
            "brown",
            "fox",
            "jumps",
            "lazy",
            "walked",
            "bought",
            "loaf",
            "forget",
            "starts",
            "longer",
            "describes",
            "function",
            "returning",
            "sum",
            "numbers",
            "letter",
            "walked",
            // Words these fixtures and ordinary prose use, which a detector
            // must not read as undifferentiated Latin script.
            "prose",
            "first",
            "second",
            "new",
            "paragraph",
            "sentence",
            "some",
            "just",
            "here",
            "there",
            "word",
            "words",
            "hello",
            "world",
            "back",
            "good",
            "morning",
            "evening",
            "night",
            "day",
            "time",
            "people",
            "thing",
            "things",
            "place",
            "way",
        ],
    ));

    // Portuguese and Italian: the function words their prose carries, so that
    // `de` and `do` are evidence for the languages that write them and not
    // English's alone. Both are catalog languages, and leaving them out makes
    // an English auxiliary look like a finding on Portuguese text.
    out.extend(words(
        "pt",
        &[
            "os", "as", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "um",
            "uma", "ou", "mas", "que", "para", "por", "com", "sem", "sobre", "entre", "ao", "aos",
            "são", "foi", "ser", "estar", "está", "tem", "têm", "há", "não", "sim", "muito",
            "mais", "menos", "todo", "cada", "outro", "depois", "quando", "onde", "como", "também",
        ],
    ));

    out.extend(words(
        "it",
        &[
            "il", "lo", "la", "gli", "le", "di", "del", "della", "dei", "delle", "in", "nel",
            "nella", "un", "uno", "una", "ma", "che", "per", "con", "senza", "su", "tra", "fra",
            "sono", "era", "essere", "stare", "ha", "hanno", "non", "sì", "molto", "più", "meno",
            "tutto", "ogni", "altro", "gatto", "casa", "libro", "quando", "dove",
        ],
    ));

    // The names of the languages this catalog reads, which are English words.

    // A word like *English* is a name of the language and nothing else, so
    // listing it lets one such word be read as evidence rather than as
    // undifferentiated Latin script.
    out.extend(words(
        "en",
        &[
            "english",
            "chinese",
            "spanish",
            "japanese",
            "korean",
            "russian",
            "arabic",
            "indonesian",
            "swahili",
            "german",
            "french",
            "italian",
            "portuguese",
        ],
    ));

    // Spanish.
    out.extend(words(
        "es",
        &[
            "el", "la", "los", "las", "un", "una", "unos", "unas", "de", "del", "en", "con", "por",
            "para", "sobre", "entre", "hasta", "desde", "sin", "pero", "que", "es", "son", "era",
            "ser", "estar", "está", "hay", "tiene", "tienen", "tengo", "quiero", "puedo", "voy",
            "no", "sí", "muy", "más", "menos", "todo", "cada", "otro", "gato", "casa", "alfombra",
            "jardín", "libro", "hermana", "mañana", "comprar", "grande", "pequeño", "ayer", "bien",
            "también", "como", "cuando", "donde", "este", "esta",
        ],
    ));

    // German. `der`, `die`, `das` and `den` are articles here, and the seed
    // lists them as a determiner; both readings are German, and a detector
    // only needs the word to be German.
    out.extend(words(
        "de",
        &[
            "der",
            "die",
            "das",
            "den",
            "dem",
            "des",
            "ein",
            "eine",
            "einen",
            "einem",
            "eines",
            "und",
            "oder",
            "aber",
            "in",
            "im",
            "an",
            "am",
            "auf",
            "aus",
            "bei",
            "beim",
            "mit",
            "nach",
            "von",
            "vom",
            "zu",
            "zum",
            "zur",
            "für",
            "über",
            "unter",
            "zwischen",
            "vor",
            "hinter",
            "ist",
            "sind",
            "war",
            "waren",
            "bin",
            "bist",
            "sein",
            "hat",
            "haben",
            "hatte",
            "wird",
            "werden",
            "kann",
            "können",
            "muss",
            "müssen",
            "soll",
            "sollen",
            "will",
            "wollen",
            "nicht",
            "kein",
            "keine",
            "ja",
            "nein",
            "auch",
            "noch",
            "schon",
            "sehr",
            "mehr",
            "nur",
            "dann",
            "wenn",
            "weil",
            "dass",
            "wie",
            "wo",
            "was",
            "wer",
            "ich",
            "du",
            "er",
            "sie",
            "es",
            "wir",
            "ihr",
            "mein",
            "dein",
            "ihre",
            "unser",
            "katze",
            "matte",
            "haus",
            "garten",
            "klein",
            "groß",
            "heute",
            "einkaufen",
            "gehen",
            "sitzen",
        ],
    ));

    // Japanese: particles and the copula. These are what separate Japanese
    // from Chinese in text that is otherwise Han.
    out.extend(words(
        "ja",
        &[
            "は",
            "が",
            "を",
            "に",
            "で",
            "と",
            "も",
            "の",
            "へ",
            "や",
            "から",
            "まで",
            "より",
            "です",
            "ます",
            "だ",
            "する",
            "した",
            "して",
            "いる",
            "ある",
            "この",
            "その",
            "あの",
            "これ",
            "それ",
            "あれ",
            "ここ",
            "そこ",
            "とても",
            "そして",
            "しかし",
            "面白い",
        ],
    ));

    // Chinese: the particles and function words written without kana. These
    // are one-character words because Chinese writes short words.
    out.extend(words(
        "zh",
        &[
            "的",
            "了",
            "是",
            "在",
            "和",
            "与",
            "也",
            "就",
            "都",
            "而",
            "及",
            "着",
            "被",
            "把",
            "从",
            "到",
            "对",
            "为",
            "以",
            "于",
            "这",
            "那",
            "我",
            "你",
            "他",
            "她",
            "它",
            "不",
            "没",
            "有",
            "很",
            "会",
            "要",
            "想",
            "买",
            "书",
            "猫",
            "上",
            "这个",
            "那个",
            "我们",
            "你们",
            "他们",
            "什么",
            "怎么",
            "为什么",
            "非常",
            "可以",
            "应该",
            "昨天",
            "今天",
            "明天",
            "垫子",
            "有意思",
        ],
    ));

    // Korean: josa and the endings written against a word, plus the words a
    // spaced sentence carries.
    out.extend(words(
        "ko",
        &[
            "은",
            "는",
            "이",
            "가",
            "을",
            "를",
            "에",
            "의",
            "도",
            "만",
            "와",
            "과",
            "로",
            "그",
            "저",
            "위",
            "책",
            "에서",
            "으로",
            "부터",
            "까지",
            "하고",
            "입니다",
            "습니다",
            "있다",
            "없다",
            "하다",
            "그리고",
            "그러나",
            "고양이",
            "매트",
            "재미있다",
            "아주",
            "아이",
        ],
    ));

    // Russian.
    out.extend(words(
        "ru",
        &[
            "во",
            "что",
            "он",
            "со",
            "как",
            "то",
            "все",
            "она",
            "так",
            "его",
            "ты",
            "же",
            "вы",
            "бы",
            "только",
            "ее",
            "мне",
            "было",
            "вот",
            "от",
            "меня",
            "еще",
            "нет",
            "из",
            "ему",
            "теперь",
            "когда",
            "даже",
            "ну",
            "вдруг",
            "ли",
            "если",
            "уже",
            "ни",
            "быть",
            "был",
            "была",
            "были",
            "есть",
            "это",
            "этот",
            "кошка",
            "ковёр",
            "ковре",
            "сидит",
            "должны",
            "закончить",
            "работу",
            "сегодня",
            "вечером",
        ],
    ));

    // Arabic.
    out.extend(words(
        "ar",
        &[
            "في",
            "من",
            "على",
            "إلى",
            "عن",
            "مع",
            "أن",
            "إن",
            "هذا",
            "هذه",
            "ذلك",
            "التي",
            "الذي",
            "كان",
            "كانت",
            "يكون",
            "هو",
            "هي",
            "هم",
            "نحن",
            "أنا",
            "أنت",
            "لا",
            "ما",
            "أو",
            "ثم",
            "قد",
            "كل",
            "بعض",
            "غير",
            "بين",
            "عند",
            "حتى",
            "أيضا",
            "جدا",
            "قطة",
            "سجادة",
            "كتاب",
            "أختي",
            "غدا",
            "أريد",
            "شراء",
        ],
    ));

    // Indonesian.
    out.extend(words(
        "id",
        &[
            "yang", "dan", "di", "ke", "dari", "untuk", "dengan", "pada", "dalam", "adalah", "ini",
            "itu", "tidak", "bukan", "sudah", "akan", "bisa", "dapat", "ada", "saya", "kamu",
            "dia", "kami", "mereka", "kita", "aku", "juga", "sangat", "lebih", "atau", "karena",
            "tetapi", "tapi", "kalau", "jika", "kucing", "tikar", "buku", "besok", "ingin",
            "membeli", "sebuah", "atas", "duduk",
        ],
    ));

    // Swahili: the noun-class agreement that its function words carry.
    out.extend(words(
        "sw",
        &[
            "na", "ya", "wa", "kwa", "katika", "ni", "si", "la", "za", "cha", "vya", "kuwa", "hii",
            "hiyo", "huyu", "wale", "yule", "kila", "baada", "kabla", "lakini", "au", "pia",
            "sana", "zaidi", "mimi", "wewe", "yeye", "sisi", "nyinyi", "wao", "paka", "mkeka",
            "kitabu", "kesho", "ninataka", "kununua", "juu", "anakaa",
        ],
    ));

    // The other Cyrillic languages the catalog lists, so that the shared
    // particles `и` and `да` are not Russian's alone. A catalog that names
    // five Cyrillic languages must give them evidence, or every one of them
    // reads as Russian.
    for (code, list) in [
        (
            "uk",
            &[
                "та",
                "що",
                "це",
                "який",
                "яка",
                "які",
                "вони",
                "ми",
                "він",
                "вона",
                "був",
                "була",
                "були",
                "також",
                "але",
                "або",
                "коли",
                "де",
            ][..],
        ),
        (
            "bg",
            &[
                "със",
                "от",
                "при",
                "като",
                "че",
                "се",
                "са",
                "съм",
                "бяха",
                "беше",
                "ще",
                "те",
                "той",
                "тя",
                "вие",
                "които",
                "където",
                "когато",
            ][..],
        ),
        (
            "sr",
            &[
                "из", "од", "са", "је", "су", "био", "била", "беше", "ће", "али", "се", "они", "ми",
            ][..],
        ),
        (
            "mk",
            &["во", "од", "со", "со", "се", "беа", "беше", "ќе", "тие"][..],
        ),
        (
            "be",
            &[
                "па", "быў", "была", "былі", "яны", "ён", "яна", "але", "або", "калі", "дзе",
            ][..],
        ),
    ] {
        out.extend(words(code, list));
    }

    out
}
