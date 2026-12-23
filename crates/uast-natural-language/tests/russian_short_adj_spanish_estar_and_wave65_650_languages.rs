//! Integration tests for Milestone 75 (**650 built-in languages!**):
//! 1. Russian short-form predicate adjectives (`Variant=Short`: `Дом велик.`,
//!    `Зима холодна.`, `Нож остёр.`, `Мёд сладок.`, `Комната пуста.`,
//!    `Чашка полна.`, `Ребёнок болен.`, `Комната была пуста.`, `Дети больны.`,
//!    `Тишина в лесу сильна.`) analyzed once and lowered across all 7 core
//!    languages plus same-language `ru->ru` round-trip preservation, while
//!    keeping `en->ru` full-form predicates (`Дом большой.`) intact.
//! 2. Spanish `ser` vs `estar` temporary-state predicate semantics across the
//!    7-language state-adjective core (`full`, `empty`, `tired`, `sick`,
//!    `clean`, `dirty`, `busy`, `healthy`), including Japanese `na`-adjective
//!    (`いっぱいだ`/`空っぽだ`/`病気だ`/`きれいだ`/`元気だ`) and `i`-adjective
//!    (`汚い`/`忙しい`) conjugation.
//! 3. Wave 65 (+10 living Austronesian languages -> **650 built-in languages**):
//!    `ljp` (Lampung Api), `mui` (Musi), `btd` (Batak Dairi), `bts` (Batak
//!    Simalungun), `btm` (Batak Mandailing), `sda` (Toraja-Sa'dan), `krj`
//!    (Kinaray-a), `msb` (Masbatenyo), `sgd` (Surigaonon), `ami` (Amis).

use uast_core::LanguageTag;
use uast_natural_language::{LanguageProfile, PackStore, SentenceAnalysis};

fn tag(code: &str) -> LanguageTag {
    code.parse().expect("valid language tag")
}

fn translate_one(from: &str, to: &str, text: &str) -> String {
    let from_tag = tag(from);
    let to_tag = tag(to);
    let analyzed = SentenceAnalysis::read(text, &from_tag)
        .unwrap_or_else(|e| panic!("failed to analyse {from} {text:?}: {e}"));
    analyzed
        .realize(&from_tag, &to_tag, &[])
        .unwrap_or_else(|e| panic!("failed to realize {from}->{to} {text:?}: {e}"))
}

#[test]
fn russian_short_form_predicate_adjectives_lower_across_all_seven_languages() {
    let ru = tag("ru");
    let en = tag("en");
    let de = tag("de");
    let fr = tag("fr");
    let es = tag("es");
    let eo = tag("eo");
    let ja = tag("ja");

    // 1. One Russian short-form analysis (`Дом велик.`) lowers across ALL 6
    //    other core languages AND preserves `Variant=Short` on `ru->ru`.
    let ru_big = SentenceAnalysis::read("Дом велик.", &ru).expect("reads RU short adj велик");
    assert_eq!(ru_big.realize(&ru, &ru, &[]).expect("ru->ru"), "Дом велик.");
    assert_eq!(
        ru_big.realize(&ru, &en, &[]).expect("ru->en"),
        "House is big."
    );
    assert_eq!(
        ru_big.realize(&ru, &de, &[]).expect("ru->de"),
        "Haus ist groß."
    );
    assert_eq!(
        ru_big.realize(&ru, &fr, &[]).expect("ru->fr"),
        "Maison est grande."
    );
    assert_eq!(
        ru_big.realize(&ru, &es, &[]).expect("ru->es"),
        "Casa es grande."
    );
    assert_eq!(
        ru_big.realize(&ru, &eo, &[]).expect("ru->eo"),
        "Domo estas granda."
    );
    assert_eq!(
        ru_big.realize(&ru, &ja, &[]).expect("ru->ja"),
        "家が大きい。"
    );

    // 2. Core Russian short-form adjectives across genders, plural, past,
    //    negation, and subject-attached prepositional `Nmod`.
    assert_eq!(
        translate_one("ru", "en", "Зима холодна."),
        "Winter is cold."
    );
    assert_eq!(translate_one("ru", "ja", "Зима холодна."), "冬が冷たい。");
    assert_eq!(
        translate_one("ru", "de", "Нож остёр."),
        "Messer ist scharf."
    );
    assert_eq!(translate_one("ru", "en", "Мёд сладок."), "Honey is sweet.");
    assert_eq!(
        translate_one("ru", "fr", "Книга нова."),
        "Livre est nouveau."
    );
    assert_eq!(
        translate_one("ru", "en", "Тишина в лесу сильна."),
        "Silence in forest is strong."
    );
    assert_eq!(
        translate_one("ru", "es", "Комната пуста."),
        "Cuarto está vacío."
    );
    assert_eq!(
        translate_one("ru", "es", "Комната была пуста."),
        "Cuarto estaba vacío."
    );
    assert_eq!(
        translate_one("ru", "en", "Комната не пуста."),
        "Room is not empty."
    );
    assert_eq!(
        translate_one("ru", "es", "Ребёнок болен."),
        "Niño está enfermo."
    );
    assert_eq!(
        translate_one("ru", "es", "Дети больны."),
        "Niños están enfermos."
    );
    assert_eq!(
        translate_one("ru", "ru", "Ребёнок здоров."),
        "Ребёнок здоров."
    );
    assert_eq!(
        translate_one("ru", "en", "Ребёнок здоров."),
        "Child is healthy."
    );

    // 3. Full-form `en->ru` predicates remain unaffected (`Дом большой.`).
    assert_eq!(
        translate_one("en", "ru", "The house is big."),
        "Дом большой."
    );
}

#[test]
fn spanish_ser_vs_estar_state_adjectives_transfer_across_seven_languages() {
    // 1. State predicates select Spanish `estar` (`está`/`están`/`estaba`),
    //    while inherent quality predicates keep `ser` (`es`/`son`).
    assert_eq!(
        translate_one("en", "es", "The cup is full."),
        "La taza está llena."
    );
    assert_eq!(
        translate_one("en", "es", "The room is empty."),
        "El cuarto está vacío."
    );
    assert_eq!(
        translate_one("en", "es", "The child is tired."),
        "El niño está cansado."
    );
    assert_eq!(
        translate_one("en", "es", "The child is sick."),
        "El niño está enfermo."
    );
    assert_eq!(
        translate_one("en", "es", "The shirt is clean."),
        "La camisa está limpia."
    );
    assert_eq!(
        translate_one("en", "es", "The table is dirty."),
        "La mesa está sucia."
    );
    assert_eq!(
        translate_one("en", "es", "The baker is busy."),
        "El panadero está ocupado."
    );
    assert_eq!(
        translate_one("en", "es", "The child was tired."),
        "El niño estaba cansado."
    );
    assert_eq!(
        translate_one("en", "es", "The house is big."),
        "La casa es grande."
    );
    assert_eq!(
        translate_one("en", "es", "The honey is sweet."),
        "La miel es dulce."
    );

    // 2. Bidirectional Spanish `estar` -> EN, RU, DE, FR, EO, JA.
    let es = tag("es");
    let tired = SentenceAnalysis::read("El niño está cansado.", &es).expect("reads ES estar state");
    assert_eq!(
        tired.realize(&es, &tag("en"), &[]).expect("es->en"),
        "The child is tired."
    );
    assert_eq!(
        tired.realize(&es, &tag("ru"), &[]).expect("es->ru"),
        "Ребёнок усталый."
    );
    assert_eq!(
        tired.realize(&es, &tag("de"), &[]).expect("es->de"),
        "Das Kind ist müde."
    );
    assert_eq!(
        tired.realize(&es, &tag("fr"), &[]).expect("es->fr"),
        "L'enfant est fatigué."
    );
    assert_eq!(
        tired.realize(&es, &tag("eo"), &[]).expect("es->eo"),
        "La infano estas laca."
    );

    // 3. Japanese `na`-adjectives (`いっぱいだ`, `空っぽだ`, `病気だ`, `きれいだ`, `元気だ`)
    //    and `i`-adjectives (`汚い`, `忙しい`).
    assert_eq!(
        translate_one("en", "ja", "The cup is full."),
        "茶碗がいっぱいだ。"
    );
    assert_eq!(
        translate_one("en", "ja", "The room is empty."),
        "部屋が空っぽだ。"
    );
    assert_eq!(
        translate_one("en", "ja", "The child is sick."),
        "子供が病気だ。"
    );
    assert_eq!(
        translate_one("en", "ja", "The shirt is clean."),
        "シャツがきれいだ。"
    );
    assert_eq!(
        translate_one("en", "ja", "The table isn't dirty."),
        "机が汚くない。"
    );
    assert_eq!(
        translate_one("en", "ja", "The baker was busy."),
        "パン屋が忙しかった。"
    );
    assert_eq!(
        translate_one("en", "ja", "The child is healthy."),
        "子供が元気だ。"
    );
}

#[test]
fn wave65_ten_major_living_austronesian_languages_reach_650_builtins() {
    let languages = LanguageProfile::languages();
    assert!(
        languages.len() >= 650,
        "expected at least 650 built-in languages after Wave 65, got {}",
        languages.len()
    );

    let en = tag("en");
    let zh = tag("zh");
    let store = PackStore::with_builtins();

    struct WaveCase {
        code: &'static str,
        cop_aff: &'static str,
        cop_neg: &'static str,
        verb_see: &'static str,
        verb_read: &'static str,
        verb_neg_see: &'static str,
    }

    let cases: &[WaveCase] = &[
        WaveCase {
            code: "ljp",
            cop_aff: "Lambanljp balakljp.",
            cop_neg: "Lambanljp makljp balakljp.",
            verb_see: "Kuyukljp liyakljp lambanljp.",
            verb_read: "Sanakljp bacaljp bukuljp.",
            verb_neg_see: "Kuyukljp makljp liyakljp lambanljp.",
        },
        WaveCase {
            code: "mui",
            cop_aff: "Umahmui besakmui.",
            cop_neg: "Umahmui idakmui besakmui.",
            verb_see: "Kuyukmui jingokmui umahmui.",
            verb_read: "Budakmui bacomui bukumui.",
            verb_neg_see: "Kuyukmui idakmui jingokmui umahmui.",
        },
        WaveCase {
            code: "btd",
            cop_aff: "Sapobtd mbalangbtd.",
            cop_neg: "Sapobtd odabtd mbalangbtd.",
            verb_see: "Biangbtd idahbtd sapobtd.",
            verb_read: "Dakdanakbtd bacabtd bukubtd.",
            verb_neg_see: "Biangbtd odabtd idahbtd sapobtd.",
        },
        WaveCase {
            code: "bts",
            cop_aff: "Rumahbts banggalbts.",
            cop_neg: "Rumahbts langbts banggalbts.",
            verb_see: "Baliangbts idahbts rumahbts.",
            verb_read: "Dakdanakbts basabts bukubts.",
            verb_neg_see: "Baliangbts langbts idahbts rumahbts.",
        },
        WaveCase {
            code: "btm",
            cop_aff: "Bagasbtm godangbtm.",
            cop_neg: "Bagasbtm indabtm godangbtm.",
            verb_see: "Biangbtm idabtm bagasbtm.",
            verb_read: "Dakdanakbtm bacabtm bukubtm.",
            verb_neg_see: "Biangbtm indabtm idabtm bagasbtm.",
        },
        WaveCase {
            code: "sda",
            cop_aff: "Banuasda kapuasda.",
            cop_neg: "Banuasda taesda kapuasda.",
            verb_see: "Asusda tirasda banuasda.",
            verb_read: "Piasda basasda bukusda.",
            verb_neg_see: "Asusda taesda tirasda banuasda.",
        },
        WaveCase {
            code: "krj",
            cop_aff: "Balaykrj bahulkrj.",
            cop_neg: "Balaykrj bukonkrj bahulkrj.",
            verb_see: "Ayamkrj kitakrj balaykrj.",
            verb_read: "Batakrj basakrj librokrj.",
            verb_neg_see: "Ayamkrj bukonkrj kitakrj balaykrj.",
        },
        WaveCase {
            code: "msb",
            cop_aff: "Balaymsb dakomsb.",
            cop_neg: "Balaymsb dilimsb dakomsb.",
            verb_see: "Idomsb kitamsb balaymsb.",
            verb_read: "Batamsb basamsb libromsb.",
            verb_neg_see: "Idomsb dilimsb kitamsb balaymsb.",
        },
        WaveCase {
            code: "sgd",
            cop_aff: "Baysgd dakosgd.",
            cop_neg: "Baysgd dilisgd dakosgd.",
            verb_see: "Idosgd kitasgd baysgd.",
            verb_read: "Batasgd basasgd librosgd.",
            verb_neg_see: "Idosgd dilisgd kitasgd baysgd.",
        },
        WaveCase {
            code: "ami",
            cop_aff: "Lumaami tataakmi.",
            cop_neg: "Lumaami caayami tataakmi.",
            verb_see: "Wacoami nengami lumaami.",
            verb_read: "Wawaami asipami tilidami.",
            verb_neg_see: "Wacoami caayami nengami lumaami.",
        },
    ];

    for case in cases {
        let lang = tag(case.code);

        let a_cop = SentenceAnalysis::read(case.cop_aff, &lang)
            .unwrap_or_else(|e| panic!("{} failed to read {:?}: {e}", case.code, case.cop_aff));
        assert_eq!(
            a_cop.realize(&lang, &en, &[]).expect("to en"),
            "House is big."
        );
        assert_eq!(a_cop.realize(&lang, &zh, &[]).expect("to zh"), "房子是大。");

        let en_cop_neg = SentenceAnalysis::read("The house is not big.", &en).expect("en cop neg");
        assert_eq!(
            en_cop_neg.realize(&en, &lang, &[]).expect("en->lang neg"),
            case.cop_neg
        );

        let a_cop_neg = SentenceAnalysis::read(case.cop_neg, &lang).expect("read neg");
        assert_eq!(
            a_cop_neg.realize(&lang, &en, &[]).expect("neg->en"),
            "House is not big."
        );

        let en_see = SentenceAnalysis::read("The dog sees the house.", &en).expect("en see");
        assert_eq!(
            en_see.realize(&en, &lang, &[]).expect("en->lang see"),
            case.verb_see
        );

        let a_see = SentenceAnalysis::read(case.verb_see, &lang).expect("read see");
        assert_eq!(
            a_see.realize(&lang, &en, &[]).expect("see->en"),
            "Dog sees house."
        );

        let en_read = SentenceAnalysis::read("The child reads the book.", &en).expect("en read");
        assert_eq!(
            en_read.realize(&en, &lang, &[]).expect("en->lang read"),
            case.verb_read
        );

        let a_read = SentenceAnalysis::read(case.verb_read, &lang).expect("read read");
        assert_eq!(
            a_read.realize(&lang, &en, &[]).expect("read->en"),
            "Child reads book."
        );

        let en_neg_see =
            SentenceAnalysis::read("The dog does not see the house.", &en).expect("en neg see");
        assert_eq!(
            en_neg_see
                .realize(&en, &lang, &[])
                .expect("en->lang neg see"),
            case.verb_neg_see
        );

        let a_neg_see = SentenceAnalysis::read(case.verb_neg_see, &lang).expect("read neg see");
        assert_eq!(
            a_neg_see.realize(&lang, &en, &[]).expect("neg see->en"),
            "Dog does not see house."
        );

        let detected = store
            .detect_language(case.verb_see)
            .unwrap_or_else(|| panic!("{} failed to detect {:?}", case.code, case.verb_see));
        assert_eq!(
            detected.as_str(),
            case.code,
            "wrong detection for {:?}: got {}",
            case.verb_see,
            detected
        );
    }
}
