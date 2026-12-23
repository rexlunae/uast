use serde::{Deserialize, Serialize};
use uast_core::{
    Agreement, Feature, FeatureName, Linearization, Rule, Side, SuffixRule, UPos, UniversalRelation,
};

use crate::{
    ArticleSystem, CaseMarking, ClauseOrder, Fusion, NullSubject, NumberFormat, Orthography,
    Predicate, Spacing,
};

/// What realizing a language needs beyond its lexicon: where its words stand
/// beside their heads, what agrees with what, how an unlisted word is written,
/// what fuses, how a relative clause opens, which relations decide case,
/// whether a clause can go without a subject, and how the text it writes is
/// shaped -- spaced or not, capitalized or not, a number written one way or
/// another.
///
/// Everything a language shares with another lives in a type here; what is left
/// is data. German and Spanish differ by one order rule (where the adjective
/// stands), one agreement feature (gender), and whether the finite verb must be
/// second -- not by a different mechanism. Japanese differs in more: dependents
/// precede their head rather than following it, roles are marked by particles
/// rather than by position, and its orthography has no spaces and no case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageProfile {
    pub order: Linearization,
    pub agreement: Agreement,
    /// Productive inflections for words the lexicon does not list.
    pub suffixes: Vec<SuffixRule>,
    /// Runs of words the language writes as one token.
    pub fusions: Vec<Fusion>,
    /// The lemmas a language relativizes with: *that*, *which*, *que*.
    pub relatives: Vec<String>,
    /// Relations that decide a word's case, for words whose paradigm has one.
    pub case: Vec<(UniversalRelation, Feature)>,
    /// When a clause may stand without its subject.
    pub null_subject: NullSubject,
    /// The shape a clause has, which decides how a reader finds its roles.
    ///
    /// It is stated rather than inferred. A language is verb-final *and*
    /// particle-marked in Japanese, but the two are separate facts: Chinese is
    /// SVO with no markers at all, and a language can mark its phrases with
    /// particles and still order them subject-first. Deriving one from the other
    /// would read the coincidence as a rule.
    pub clause_order: ClauseOrder,
    /// What the clause's words stand on: particles after their phrase, or
    /// nothing at all.
    pub case_marking: CaseMarking,
    /// How separate words are written and cased.
    pub orthography: Orthography,
    /// How a number is written.
    pub numbers: NumberFormat,
    /// The features this language inflects a word for. A feature here that a
    /// word's paradigm cannot write is a missing form, and the realizer names
    /// it; a feature absent from here is one the language does not write at
    /// all -- Japanese has no `Number` on any word -- and a word asked for it
    /// is written as its headword.
    pub inflects: Vec<uast_core::FeatureName>,
    /// What a clause needs to be a clause: a verb, or a nominal predicate that
    /// stands alone. Russian writes «Книга большая» with no verb in it, and
    /// English's reader is what would reject it.
    pub predicate: Predicate,
    /// Whether the language uses grammatical articles or omits them (as Russian
    /// and most Slavic/East-Asian languages do).
    #[serde(default)]
    pub articles: ArticleSystem,
}

impl LanguageProfile {
    /// Built-in profile for a language, using its primary BCP 47 subtag.
    pub fn for_language(language: &uast_core::LanguageTag) -> Option<Self> {
        Some(match language.as_str().split('-').next()? {
            "en" => Self::english(),
            "fr" => Self::french(),
            "es" => Self::spanish(),
            "ca" => Self::catalan(),
            "pt" => Self::portuguese(),
            "de" => Self::german(),
            "nl" => Self::dutch(),
            "af" => Self::afrikaans(),
            "sv" => Self::swedish(),
            "nb" => Self::norwegian(),
            "da" => Self::danish(),
            "is" => Self::icelandic(),
            "ro" => Self::romanian(),
            "pl" => Self::polish(),
            "cs" => Self::czech(),
            "sk" => Self::slovak(),
            "sl" => Self::slovenian(),
            "hr" => Self::croatian(),
            "bg" => Self::bulgarian(),
            "mk" => Self::macedonian(),
            "sr" => Self::serbian(),
            "uk" => Self::ukrainian(),
            "be" => Self::belarusian(),
            "ru" => Self::russian(),
            "lt" => Self::lithuanian(),
            "lv" => Self::latvian(),
            "sq" => Self::albanian(),
            "cy" => Self::welsh(),
            "ga" => Self::irish(),
            "eu" => Self::basque(),
            "el" => Self::greek(),
            "hy" => Self::armenian(),
            "ka" => Self::georgian(),
            "fi" => Self::finnish(),
            "et" => Self::estonian(),
            "hu" => Self::hungarian(),
            "tr" => Self::turkish(),
            "az" => Self::azerbaijani(),
            "kk" => Self::kazakh(),
            "ky" => Self::kyrgyz(),
            "uz" => Self::uzbek(),
            "tk" => Self::turkmen(),
            "tt" => Self::tatar(),
            "mn" => Self::mongolian(),
            "hi" => Self::hindi(),
            "mr" => Self::marathi(),
            "gu" => Self::gujarati(),
            "pa" => Self::punjabi(),
            "ne" => Self::nepali(),
            "or" => Self::odia(),
            "ur" => Self::urdu(),
            "bn" => Self::bengali(),
            "si" => Self::sinhala(),
            "ta" => Self::tamil(),
            "te" => Self::telugu(),
            "ml" => Self::malayalam(),
            "kn" => Self::kannada(),
            "fa" => Self::persian(),
            "tg" => Self::tajik(),
            "ps" => Self::pashto(),
            "ku" => Self::kurdish(),
            "ar" => Self::arabic(),
            "mt" => Self::maltese(),
            "he" => Self::hebrew(),
            "am" => Self::amharic(),
            "so" => Self::somali(),
            "om" => Self::oromo(),
            "ja" => Self::japanese(),
            "zh" => Self::chinese(),
            "ko" => Self::korean(),
            "my" => Self::burmese(),
            "th" => Self::thai(),
            "lo" => Self::lao(),
            "km" => Self::khmer(),
            "vi" => Self::vietnamese(),
            "id" => Self::indonesian(),
            "ms" => Self::malay(),
            "tl" => Self::tagalog(),
            "ceb" => Self::cebuano(),
            "jv" => Self::javanese(),
            "su" => Self::sundanese(),
            "mg" => Self::malagasy(),
            "mi" => Self::maori(),
            "sm" => Self::samoan(),
            "to" => Self::tongan(),
            "fj" => Self::fijian(),
            "qu" => Self::quechua(),
            "gn" => Self::guarani(),
            "ht" => Self::haitian_creole(),
            "sw" => Self::swahili(),
            "zu" => Self::zulu(),
            "rw" => Self::kinyarwanda(),
            "sn" => Self::shona(),
            "ny" => Self::chichewa(),
            "ln" => Self::lingala(),
            "yo" => Self::yoruba(),
            "ig" => Self::igbo(),
            "wo" => Self::wolof(),
            "sc" => Self::sardinian(),
            "fy" => Self::west_frisian(),
            "fo" => Self::faroese(),
            "oc" => Self::occitan(),
            "br" => Self::breton(),
            "ba" => Self::bashkir(),
            "cv" => Self::chuvash(),
            "lg" => Self::luganda(),
            "kl" => Self::kalaallisut(),
            "ay" => Self::aymara(),
            "gd" => Self::scottish_gaelic(),
            "gl" => Self::galician(),
            "se" => Self::northern_sami(),
            "kab" => Self::kabyle(),
            "ki" => Self::kikuyu(),
            "ak" => Self::akan(),
            "ee" => Self::ewe(),
            "sah" => Self::yakut(),
            "os" => Self::ossetian(),
            "yi" => Self::yiddish(),
            "rm" => Self::romansh(),
            "co" => Self::corsican(),
            "gv" => Self::manx(),
            "kw" => Self::cornish(),
            "chm" => Self::mari(),
            "udm" => Self::udmurt(),
            "kv" => Self::komi(),
            "bua" => Self::buryat(),
            "ff" => Self::fula(),
            "nah" => Self::nahuatl(),
            "ast" => Self::asturian(),
            "hsb" => Self::upper_sorbian(),
            "tet" => Self::tetum(),
            "bem" => Self::bemba(),
            "tum" => Self::tumbuka(),
            "ug" => Self::uyghur(),
            "ce" => Self::chechen(),
            "ab" => Self::abkhaz(),
            "tyv" => Self::tuvan(),
            "myv" => Self::erzya(),
            "an" => Self::aragonese(),
            "scn" => Self::sicilian(),
            "dsb" => Self::lower_sorbian(),
            "csb" => Self::kashubian(),
            "krl" => Self::karelian(),
            "mdf" => Self::moksha(),
            "xal" => Self::kalmyk(),
            "alt" => Self::southern_altai(),
            "sg" => Self::sango(),
            "war" => Self::waray(),
            "vec" => Self::venetian(),
            "wa" => Self::walloon(),
            "szl" => Self::silesian(),
            "rue" => Self::rusyn(),
            "av" => Self::avar(),
            "lez" => Self::lezghian(),
            "inh" => Self::ingush(),
            "kaa" => Self::karakalpak(),
            "gag" => Self::gagauz(),
            "dv" => Self::dhivehi(),
            "iu" => Self::inuktitut(),
            "syr" => Self::syriac(),
            "nap" => Self::neapolitan(),
            "srn" => Self::sranan_tongo(),
            "kri" => Self::krio(),
            "min" => Self::minangkabau(),
            "ace" => Self::achinese(),
            "ban" => Self::balinese(),
            "hil" => Self::hiligaynon(),
            "pam" => Self::kapampangan(),
            "bo" => Self::tibetan(),
            "ilo" => Self::iloko(),
            "bik" => Self::bikol(),
            "pag" => Self::pangasinan(),
            "mad" => Self::madurese(),
            "fur" => Self::friulian(),
            "pms" => Self::piedmontese(),
            "lmo" => Self::lombard(),
            "bm" => Self::bambara(),
            "ts" => Self::tsonga(),
            "sat" => Self::santali(),
            "zgh" => Self::tamazight(),
            "tn" => Self::tswana(),
            "st" => Self::southern_sotho(),
            "ve" => Self::venda(),
            "efi" => Self::efik(),
            "mos" => Self::mossi(),
            "fon" => Self::fon(),
            "bug" => Self::buginese(),
            "lij" => Self::ligurian(),
            "nqo" => Self::nko(),
            "ii" => Self::sichuan_yi(),
            "dz" => Self::dzongkha(),
            "ext" => Self::extremaduran(),
            "pap" => Self::papiamento(),
            "luo" => Self::luo(),
            "din" => Self::dinka(),
            "kmb" => Self::kimbundu(),
            "umb" => Self::umbundu(),
            "tiv" => Self::tiv(),
            "cop" => Self::coptic(),
            "vai" => Self::vai(),
            "arn" => Self::mapudungun(),
            "nds" => Self::low_german(),
            "gsw" => Self::swiss_german(),
            "pcd" => Self::picard(),
            "frp" => Self::arpitan(),
            "krc" => Self::karachay_balkar(),
            "kum" => Self::kumyk(),
            "nog" => Self::nogai(),
            "lis" => Self::lisu(),
            "bax" => Self::bamum(),
            "dyu" => Self::dyula(),
            "sus" => Self::susu(),
            "snk" => Self::soninke(),
            "vls" => Self::west_flemish(),
            "li" => Self::limburgish(),
            "ch" => Self::chamorro(),
            "bbc" => Self::toba_batak(),
            "bi" => Self::bislama(),
            "got" => Self::gothic(),
            "lep" => Self::lepcha(),
            "sd" => Self::sindhi(),
            "ks" => Self::kashmiri(),
            "mai" => Self::maithili(),
            "bho" => Self::bhojpuri(),
            "kok" => Self::konkani(),
            "new" => Self::newari(),
            "kha" => Self::khasi(),
            "lus" => Self::mizo(),
            "lif" => Self::limbu(),
            "tdd" => Self::tai_nua(),
            "ty" => Self::tahitian(),
            "ss" => Self::swati(),
            "nd" => Self::north_ndebele(),
            "kg" => Self::kongo(),
            "kr" => Self::kanuri(),
            "hz" => Self::herero(),
            "mh" => Self::marshallese(),
            "oj" => Self::ojibwa(),
            "blt" => Self::tai_dam(),
            "cjm" => Self::eastern_cham(),
            "rn" => Self::rundi(),
            "lu" => Self::luba_katanga(),
            "ng" => Self::ndonga(),
            "kj" => Self::kuanyama(),
            "ik" => Self::inupiaq(),
            "gil" => Self::gilbertese(),
            "ho" => Self::hiri_motu(),
            "nr" => Self::south_ndebele(),
            "nod" => Self::northern_thai(),
            "mid" => Self::mandaic(),
            "bal" => Self::baluchi(),
            "brh" => Self::brahui(),
            "zza" => Self::zaza(),
            "ady" => Self::adyghe(),
            "kjh" => Self::khakas(),
            "vep" => Self::veps(),
            "smn" => Self::inari_sami(),
            "lzz" => Self::laz(),
            "smp" => Self::samaritan(),
            "sjo" => Self::xibe(),
            "crh" => Self::crimean_tatar(),
            "cjs" => Self::shor(),
            "kca" => Self::khanty(),
            "mns" => Self::mansi(),
            "sma" => Self::southern_sami(),
            "smj" => Self::lule_sami(),
            "sms" => Self::skolt_sami(),
            "liv" => Self::livonian(),
            "phn" => Self::phoenician(),
            "otk" => Self::old_turkic(),
            "izh" => Self::ingrian(),
            "vot" => Self::votic(),
            "olo" => Self::livvi(),
            "ket" => Self::ket(),
            "esu" => Self::central_yupik(),
            "ale" => Self::aleut(),
            "ckt" => Self::chukchi(),
            "niv" => Self::nivkh(),
            "non" => Self::old_norse(),
            "cu" => Self::old_church_slavonic(),
            "yrk" => Self::tundra_nenets(),
            "sel" => Self::selkup(),
            "evn" => Self::evenki(),
            "lud" => Self::ludian(),
            "kpy" => Self::koryak(),
            "jam" => Self::jamaican_patois(),
            "mfe" => Self::mauritian_creole(),
            "crs" => Self::seychellois_creole(),
            "sga" => Self::old_irish(),
            "peo" => Self::old_persian(),
            "nso" => Self::northern_sotho(),
            "hmn" => Self::hmong(),
            "guc" => Self::wayuu(),
            "shp" => Self::shipibo_konibo(),
            "mzn" => Self::mazanderani(),
            "glk" => Self::gilaki(),
            "nio" => Self::nganasan(),
            "eve" => Self::even_lamut(),
            "akk" => Self::akkadian(),
            "egy" => Self::ancient_egyptian(),
            "la" => Self::latin(),
            "sa" => Self::sanskrit(),
            "ang" => Self::old_english(),
            "yua" => Self::yucatec_maya(),
            "lkt" => Self::lakota(),
            "iba" => Self::iban(),
            "sco" => Self::scots(),
            "dar" => Self::dargwa(),
            "xpr" => Self::parthian(),
            "xng" => Self::middle_mongolian(),
            "sux" => Self::sumerian(),
            "fro" => Self::old_french(),
            "goh" => Self::old_high_german(),
            "quc" => Self::kiche(),
            "cho" => Self::choctaw(),
            "mic" => Self::mikmaq(),
            "lbe" => Self::lak(),
            "rup" => Self::aromanian(),
            "kaw" => Self::kawi(),
            "sas" => Self::sasak(),
            "mak" => Self::makasar(),
            "btx" => Self::batak_karo(),
            "osn" => Self::old_sundanese(),
            "mag" => Self::magahi(),
            "omr" => Self::old_marathi(),
            "chk" => Self::chuukese(),
            "lld" => Self::ladin(),
            "tab" => Self::tabasaran(),
            "ae" => Self::avestan(),
            "arc" => Self::official_aramaic(),
            "fuf" => Self::pular(),
            "osa" => Self::osage(),
            "mni" => Self::manipuri(),
            "bjn" => Self::banjar(),
            "pon" => Self::pohnpeian(),
            "pau" => Self::palauan(),
            "sid" => Self::sidamo(),
            "nus" => Self::nuer(),
            "rhg" => Self::rohingya(),
            "ccp" => Self::chakma(),
            "mro" => Self::mru(),
            "uga" => Self::ugaritic(),
            "ett" => Self::etruscan(),
            "xsa" => Self::sabaean(),
            "srr" => Self::serer(),
            "wal" => Self::wolaytta(),
            "kos" => Self::kosraean(),
            "yap" => Self::yapese(),
            "srb" => Self::sora(),
            "bsq" => Self::bassa(),
            "syl" => Self::sylheti(),
            "kyu" => Self::western_kayah(),
            "pal" => Self::pahlavi(),
            "sog" => Self::sogdian(),
            "hoc" => Self::ho(),
            "men" => Self::mende(),
            "xlc" => Self::lycian(),
            "naq" => Self::khoekhoe(),
            "pi" => Self::pali(),
            "pgd" => Self::gandhari(),
            "saz" => Self::saurashtra(),
            "dgo" => Self::dogri(),
            "esg" => Self::aheri_gondi(),
            "nnp" => Self::wancho(),
            "txg" => Self::tangut(),
            "bku" => Self::buhid(),
            "hnn" => Self::hanunoo(),
            "tbw" => Self::tagbanwa(),
            "xcr" => Self::carian(),
            "xld" => Self::lydian(),
            "hlu" => Self::hieroglyphic_luwian(),
            "xmr" => Self::meroitic(),
            "xna" => Self::ancient_north_arabian(),
            "xmn" => Self::manichaean_middle_persian(),
            "wsg" => Self::adilabad_gondi(),
            "rej" => Self::rejang(),
            "khb" => Self::tai_lue(),
            "aho" => Self::ahom(),
            "xco" => Self::chorasmian(),
            "xzh" => Self::zhang_zhung(),
            "zkt" => Self::kitan(),
            "mww" => Self::hmong_daw(),
            "hnj" => Self::hmong_njua(),
            "ctd" => Self::tedim_chin(),
            "hmd" => Self::large_flowery_miao(),
            "oui" => Self::old_uighur(),
            "txo" => Self::toto(),
            "nst" => Self::tase_naga(),
            "udi" => Self::udi(),
            "grc" => Self::ancient_greek(),
            "lab" => Self::linear_a(),
            "gmy" => Self::mycenaean_greek(),
            "dmf" => Self::medefaidrin(),
            "cmg" => Self::classical_mongolian(),
            "unr" => Self::mundari(),
            "skr" => Self::saraiki(),
            "mjl" => Self::mandeali(),
            "kfr" => Self::kachhi(),
            "kmr" => Self::northern_kurdish(),
            "nwc" => Self::classical_newari(),
            "als" => Self::tosk_albanian(),
            "hsn" => Self::xiang_chinese(),
            "khk" => Self::halh_mongolian(),
            "elx" => Self::elamite(),
            "mwr" => Self::marwari(),
            "koi" => Self::komi_permyak(),
            "ohu" => Self::old_hungarian(),
            "pmh" => Self::maharastri_prakrit(),
            "psu" => Self::sauraseni_prakrit(),
            "xnr" => Self::kangri(),
            "anp" => Self::angika(),
            "syc" => Self::classical_syriac(),
            "oar" => Self::old_aramaic(),
            "tmr" => Self::jewish_babylonian_aramaic(),
            "sbn" => Self::sindhi_bhil(),
            "ecy" => Self::eteocypriot(),
            "aae" => Self::arbereshe_albanian(),
            "tcy" => Self::tulu(),
            "mdr" => Self::mandar(),
            "omy" => Self::old_malay(),
            "xbc" => Self::bactrian(),
            "xme" => Self::median(),
            "onw" => Self::old_nubian(),
            "lzh" => Self::literary_chinese(),
            "ved" => Self::veddah(),
            "bfq" => Self::badaga(),
            "enm" => Self::middle_english(),
            "yol" => Self::yola(),
            "aln" => Self::gheg_albanian(),
            "bap" => Self::bantawa(),
            "gvr" => Self::gurung(),
            "suz" => Self::sunwar(),
            "wof" => Self::gambian_wolof(),
            "kfq" => Self::korku(),
            "kfa" => Self::kodava(),
            "frm" => Self::middle_french(),
            "fil" => Self::filipino(),
            "xh" => Self::xhosa(),
            "lb" => Self::luxembourgish(),
            "nn" => Self::norwegian_nynorsk(),
            "tpi" => Self::tok_pisin(),
            "ckb" => Self::central_kurdish(),
            "awa" => Self::awadhi(),
            "hne" => Self::chhattisgarhi(),
            "bgc" => Self::haryanvi(),
            "shn" => Self::shan(),
            "mnw" => Self::mon(),
            "aa" => Self::afar(),
            "yue" => Self::cantonese(),
            "nan" => Self::min_nan_chinese(),
            "bar" => Self::bavarian(),
            "luy" => Self::luyia(),
            "kam" => Self::kamba(),
            "nyn" => Self::nyankole(),
            "ach" => Self::acoli(),
            "kfy" => Self::kumaoni(),
            "gbm" => Self::garhwali(),
            "sdh" => Self::southern_kurdish(),
            "wuu" => Self::wu_chinese(),
            "hak" => Self::hakka_chinese(),
            "tzm" => Self::central_atlas_tamazight(),
            "quz" => Self::cusco_quechua(),
            "frr" => Self::northern_frisian(),
            "ewo" => Self::ewondo(),
            "cgg" => Self::chiga(),
            "mer" => Self::meru(),
            "teo" => Self::teso(),
            "gcf" => Self::guadeloupean_creole(),
            "shi" => Self::tachelhit(),
            "rif" => Self::tarifit(),
            "gan" => Self::gan_chinese(),
            "cdo" => Self::min_dong_chinese(),
            "cjy" => Self::jinyu_chinese(),
            "mnp" => Self::min_bei_chinese(),
            "dhd" => Self::dhundari(),
            "mtr" => Self::mewari(),
            "bfy" => Self::bagheli(),
            "bns" => Self::bundeli(),
            "tw" => Self::twi(),
            "fuv" => Self::nigerian_fulfulde(),
            "bci" => Self::baoule(),
            "lua" => Self::luba_lulua(),
            "vmw" => Self::makhuwa(),
            "yao" => Self::yao(),
            "kln" => Self::kalenjin(),
            "bgq" => Self::bagri(),
            "mup" => Self::malvi(),
            "bhb" => Self::bhili(),
            "bs" => Self::bosnian(),
            "pnb" => Self::western_punjabi(),
            "rwr" => Self::marwari_india(),
            "kru" => Self::kurukh(),
            "gon" => Self::gondi(),
            "dag" => Self::dagbani(),
            "bin" => Self::edo(),
            "xog" => Self::soga(),
            "loz" => Self::lozi(),
            "ksw" => Self::sgaw_karen(),
            "toi" => Self::tonga_zambia(),
            "nyo" => Self::nyoro(),
            "mas" => Self::maasai(),
            "gaa" => Self::ga(),
            "kac" => Self::kachin(),
            "brx" => Self::bodo(),
            "grt" => Self::garo(),
            "trp" => Self::kok_borok(),
            "cnh" => Self::hakha_chin(),
            "ndc" => Self::ndau(),
            "nzi" => Self::nzima(),
            "ttj" => Self::tooro(),
            "guz" => Self::gusii(),
            "dav" => Self::taita(),
            "gur" => Self::farefare(),
            "kcg" => Self::tyap(),
            "ann" => Self::obolo(),
            "pwo" => Self::pwo_western_karen(),
            "ibb" => Self::ibibio(),
            "kqn" => Self::kaonde(),
            "mdh" => Self::maguindanaon(),
            "mrw" => Self::maranao(),
            "tsg" => Self::tausug(),
            "gor" => Self::gorontalo(),
            "nia" => Self::nias(),
            "tzo" => Self::tzotzil(),
            "tzh" => Self::tzeltal(),
            "mam" => Self::mam(),
            "kek" => Self::kekchi(),
            "cak" => Self::kaqchikel(),
            "lhu" => Self::lahu(),
            "ahk" => Self::akha(),
            "miq" => Self::miskito(),
            "cni" => Self::ashaninka(),
            "agr" => Self::aguaruna(),
            "gym" => Self::ngabere(),
            "yrl" => Self::nheengatu(),
            "quh" => Self::south_bolivian_quechua(),
            "ayr" => Self::central_aymara(),
            "gug" => Self::paraguayan_guarani(),
            "akl" => Self::aklanon(),
            "kjb" => Self::qanjobal(),
            "ixl" => Self::ixil(),
            "poh" => Self::poqomchi(),
            "jac" => Self::popti(),
            "bew" => Self::betawi(),
            "quy" => Self::ayacucho_quechua(),
            "qvi" => Self::imbabura_highland_quichua(),
            "bzd" => Self::bribri(),
            "jiv" => Self::shuar(),
            "zap" => Self::zapotec(),
            "mix" => Self::mixtec(),
            "ote" => Self::mezquital_otomi(),
            "maz" => Self::central_mazahua(),
            "nhe" => Self::eastern_huasteca_nahuatl(),
            "nhw" => Self::western_huasteca_nahuatl(),
            "kwi" => Self::awa_cuaiquer(),
            "cof" => Self::tsafiki(),
            "cbi" => Self::chapalaa(),
            "gnw" => Self::western_bolivian_guarani(),
            "tvl" => Self::tuvaluan(),
            "niu" => Self::niuean(),
            "rar" => Self::rarotongan(),
            "wls" => Self::wallisian(),
            "fud" => Self::east_futunan(),
            "hif" => Self::fiji_hindi(),
            "pis" => Self::pijin(),
            "meu" => Self::motu(),
            "mcf" => Self::matses(),
            "cub" => Self::cubeo(),
            "wbp" => Self::warlpiri(),
            "pjt" => Self::pitjantjatjara(),
            "aer" => Self::eastern_arrernte(),
            "tiw" => Self::tiwi(),
            "kjs" => Self::east_kewa(),
            "enq" => Self::enga(),
            "mel" => Self::central_melanau(),
            "tue" => Self::tuyuca(),
            "sja" => Self::epena(),
            "des" => Self::desano(),
            "kue" => Self::kuman(),
            "gup" => Self::gunwinggu(),
            "mwp" => Self::kala_lagaw_ya(),
            "djr" => Self::djambarrpuyngu(),
            "rop" => Self::kriol(),
            "gcr" => Self::guianese_creole_french(),
            "acf" => Self::saint_lucian_creole_french(),
            "ktu" => Self::kituba(),
            "gvf" => Self::golin(),
            "awb" => Self::awa_png(),
            "kpe" => Self::kpelle(),
            "tem" => Self::temne(),
            "dua" => Self::duala(),
            "bas" => Self::basaa(),
            "bum" => Self::bulu(),
            "fan" => Self::fang(),
            "ebu" => Self::embu(),
            "ksb" => Self::shambala(),
            "seh" => Self::sena(),
            "zdj" => Self::ngazidja_comorian(),
            "mgh" => Self::makhuwa_meetto(),
            "sbp" => Self::sangu(),
            "bez" => Self::bena(),
            "asa" => Self::asu(),
            "rof" => Self::rombo(),
            "jmc" => Self::machame(),
            "lag" => Self::langi(),
            "lgg" => Self::lugbara(),
            "lun" => Self::lunda(),
            "tuv" => Self::turkana(),
            "adh" => Self::adhola(),
            "alz" => Self::alur(),
            "kdi" => Self::kumam(),
            "lue" => Self::luvale(),
            "yav" => Self::yangben(),
            "bss" => Self::akoose(),
            "bfd" => Self::bafut(),
            "bkm" => Self::kom_cameroon(),
            "swb" => Self::maore_comorian(),
            "wni" => Self::ndzwani_comorian(),
            "wlc" => Self::mwali_comorian(),
            "saq" => Self::samburu(),
            "vun" => Self::vunjo(),
            "rwk" => Self::rwa(),
            "mgo" => Self::meta_cameroon(),
            "agq" => Self::aghem(),
            "nnh" => Self::ngiemboon(),
            "jgo" => Self::ngomba(),
            "ybb" => Self::yemba(),
            "bbj" => Self::ghomala(),
            "kjp" => Self::pwo_eastern_karen(),
            "blk" => Self::pao_karen(),
            "rki" => Self::rakhine(),
            "cfm" => Self::falam_chin(),
            "tcz" => Self::thado_chin(),
            "njm" => Self::angami_naga(),
            "njo" => Self::ao_naga(),
            "nsm" => Self::sumi_naga(),
            "nmf" => Self::tangkhul_naga(),
            "njh" => Self::lotha_naga(),
            "ljp" => Self::lampung_api(),
            "mui" => Self::musi(),
            "btd" => Self::batak_dairi(),
            "bts" => Self::batak_simalungun(),
            "btm" => Self::batak_mandailing(),
            "sda" => Self::toraja_sadan(),
            "krj" => Self::kinaraya(),
            "msb" => Self::masbatenyo(),
            "sgd" => Self::surigaonon(),
            "ami" => Self::amis(),
            "bra" => Self::braj(),
            "bjj" => Self::kanauji(),
            "wbr" => Self::wagdi(),
            "lmn" => Self::lambadi(),
            "sjp" => Self::surjapuri(),
            "rkt" => Self::rangpuri(),
            "ctg" => Self::chittagonian(),
            "gju" => Self::gujari(),
            "hno" => Self::northern_hindko(),
            "dty" => Self::dotyali(),
            "kxu" => Self::kui(),
            "kxv" => Self::kuvi(),
            "mjt" => Self::sauria_paharia(),
            "yeu" => Self::yerukula(),
            "khr" => Self::kharia(),
            "mtq" => Self::muong(),
            "kjg" => Self::khmu(),
            "kdt" => Self::kuy(),
            "bdq" => Self::bahnar(),
            "pbv" => Self::pnar(),
            "tts" => Self::northeastern_thai(),
            "sou" => Self::southern_thai(),
            "za" => Self::zhuang(),
            "pcc" => Self::bouyei(),
            "kmc" => Self::southern_dong(),
            "swi" => Self::sui(),
            "nut" => Self::nung(),
            "tyz" => Self::tay(),
            "lic" => Self::hlai(),
            "twh" => Self::tai_don(),
            "lrc" => Self::northern_luri(),
            "bqi" => Self::bakhtiari(),
            "luz" => Self::southern_luri(),
            "tly" => Self::talysh(),
            "haz" => Self::hazaragi(),
            "qxq" => Self::qashqai(),
            "slr" => Self::salar(),
            "sce" => Self::dongxiang(),
            "mjg" => Self::tu_monguor(),
            "dta" => Self::daur(),
            "kbd" => Self::kabardian(),
            "rut" => Self::rutul(),
            "tkr" => Self::tsakhur(),
            "vro" => Self::voro(),
            "sjd" => Self::kildin_sami(),
            "sje" => Self::pite_sami(),
            "kpv" => Self::komi_zyrian(),
            "itl" => Self::itelmen(),
            "gld" => Self::nanai(),
            "ulc" => Self::ulch(),
            "taq" => Self::tamasheq(),
            "thv" => Self::tahaggart_tamahaq(),
            "ttq" => Self::tawallammat_tamajaq(),
            "jbn" => Self::nafusi(),
            "yaq" => Self::yaqui(),
            "tar" => Self::central_tarahumara(),
            "ood" => Self::tohono_oodham(),
            "hop" => Self::hopi(),
            "tzj" => Self::tzutujil(),
            "apu" => Self::apurina(),
            "bba" => Self::baatonum(),
            "kbp" => Self::kabiye(),
            "dga" => Self::southern_dagaare(),
            "kss" => Self::southern_kisi(),
            "gba" => Self::gbaya(),
            "sba" => Self::ngambay(),
            "cpu" => Self::pichis_asheninka(),
            "pib" => Self::yine(),
            "com" => Self::comanche(),
            "shh" => Self::shoshoni(),
            "kpc" => Self::curripaco(),
            "bwi" => Self::baniwa(),
            "cot" => Self::caquinte(),
            "kaq" => Self::capanahua(),
            "cbr" => Self::cashibo_cacataibo(),
            "guq" => Self::ache(),
            "quv" => Self::sacapulteco(),
            "mhc" => Self::mocho(),
            "bqm" => Self::wumboko(),
            "mxh" => Self::mvuba(),
            "cko" => Self::anufo(),
            "kpo" => Self::ikposo(),
            "mbu" => Self::mbula_bwazza(),
            "ksf" => Self::bafia(),
            "baf" => Self::nubaca(),
            "ngn" => Self::ngwo(),
            "nwe" => Self::ngwe(),
            "eko" => Self::koti(),
            "nnb" => Self::nande(),
            "nym" => Self::nyamwezi(),
            "pbb" => Self::paez(),
            "kbc" => Self::kadiweu(),
            "xav" => Self::xavante(),
            "bor" => Self::bororo(),
            "cax" => Self::chiquitano(),
            "suk" => Self::sukuma(),
            "nyk" => Self::nyaneka(),
            "kiz" => Self::kisi(),
            "sbs" => Self::subiya(),
            "kde" => Self::makonde(),
            "mwn" => Self::nyamwanga(),
            "nyy" => Self::nyakyusa(),
            "cjk" => Self::chokwe(),
            "kng" => Self::koongo(),
            "yey" => Self::yeyi(),
            "rim" => Self::nyaturu(),
            "gog" => Self::gogo(),
            "cwe" => Self::kwere(),
            "kdc" => Self::kutu(),
            "vid" => Self::vidunda(),
            "gay" => Self::gayo(),
            "kvr" => Self::kerinci(),
            "mkn" => Self::kupang_malay(),
            "abs" => Self::ambonese_malay(),
            "xmm" => Self::manado_malay(),
            "nij" => Self::ngaju(),
            "kxd" => Self::brunei_malay(),
            "mhy" => Self::maanyan(),
            "tay" => Self::atayal(),
            "pwn" => Self::paiwan(),
            "trv" => Self::taroko(),
            "pyu" => Self::puyuma(),
            "bnn" => Self::bunun(),
            "szy" => Self::sakizaya(),
            "tao" => Self::yami(),
            "bcl" => Self::central_bikol(),
            "mrn" => Self::cheke_holo(),
            "ivb" => Self::ibatan(),
            "kqe" => Self::kalagan(),
            "dob" => Self::dobu(),
            "mjw" => Self::karbi(),
            "njz" => Self::nyishi(),
            "adi" => Self::adi(),
            "apt" => Self::apatani(),
            "taj" => Self::eastern_tamang(),
            "tdg" => Self::western_tamang(),
            "sip" => Self::sikkimese(),
            "bft" => Self::balti(),
            "lbj" => Self::ladakhi(),
            "tsj" => Self::tshangla(),
            "bru" => Self::eastern_bru(),
            "brv" => Self::western_bru(),
            "pac" => Self::pacoh(),
            "sed" => Self::sedang(),
            "cma" => Self::maa(),
            "kew" => Self::west_kewa(),
            "yss" => Self::yessan_mayo(),
            "kpr" => Self::korafe(),
            "nco" => Self::sibe(),
            "kcb" => Self::kawacha(),
            "sck" => Self::sadri(),
            "hoj" => Self::hadothi(),
            "gbl" => Self::gamit(),
            "vas" => Self::vasavi(),
            "dub" => Self::dubli(),
            "bfz" => Self::mahasu_pahari(),
            "kfc" => Self::konda_dora(),
            "kfb" => Self::northwestern_kolami(),
            "pci" => Self::duruwa(),
            "pcj" => Self::parenga(),
            "fub" => Self::adamawa_fulfulde(),
            "ffm" => Self::maasina_fulfulde(),
            "fuc" => Self::pulaar(),
            "fue" => Self::borgu_fulfulde(),
            "fuq" => Self::central_eastern_niger_fulfulde(),
            "fuh" => Self::western_niger_fulfulde(),
            "knc" => Self::central_kanuri(),
            "kby" => Self::manga_kanuri(),
            "bwr" => Self::bura_pabir(),
            "bol" => Self::bole(),
            "ngi" => Self::ngizim(),
            "anc" => Self::ngas(),
            "mfi" => Self::wandala(),
            "moz" => Self::mukulu(),
            "maf" => Self::mafa(),
            "xsm" => Self::kasem(),
            "kus" => Self::kusaal(),
            "bim" => Self::bimoba(),
            "bud" => Self::ntcham(),
            "bqc" => Self::boko(),
            "djm" => Self::jamsay_dogon(),
            "dts" => Self::toro_so_dogon(),
            "mdd" => Self::mbum(),
            "tui" => Self::tupuri(),
            "mua" => Self::mundang(),
            "krs" => Self::gbaya_sudan(),
            "gbg" => Self::gbanziri(),
            "bjo" => Self::mid_southern_banda(),
            "krw" => Self::western_krahn(),
            "bta" => Self::bata(),
            "rel" => Self::rendille(),
            "dsh" => Self::daasanach(),
            "bsw" => Self::baiso(),
            "kxc" => Self::konso(),
            "gdl" => Self::dirasha(),
            "ssy" => Self::saho(),
            "awn" => Self::awngi(),
            "byn" => Self::bilin(),
            "gof" => Self::gofa(),
            "gmv" => Self::gamo(),
            "ha" => Self::hausa(),
            "eo" => Self::esperanto(),
            _ => return None,
        })
    }

    /// Languages with built-in profiles and seed catalogs.
    pub fn languages() -> Vec<uast_core::LanguageTag> {
        [
            "en", "fr", "es", "ca", "pt", "ro", "de", "nl", "af", "sv", "nb", "da", "is", "pl",
            "cs", "sk", "sl", "hr", "sr", "bg", "mk", "uk", "be", "ru", "lt", "lv", "sq", "cy",
            "ga", "eu", "el", "hy", "ka", "fi", "et", "hu", "tr", "az", "kk", "ky", "uz", "tk",
            "tt", "mn", "hi", "mr", "gu", "pa", "ne", "or", "ur", "bn", "si", "ta", "te", "ml",
            "kn", "fa", "tg", "ps", "ku", "ar", "mt", "he", "am", "so", "om", "ja", "zh", "ko",
            "my", "th", "lo", "km", "vi", "id", "ms", "tl", "ceb", "jv", "su", "mg", "mi", "sm",
            "to", "fj", "qu", "gn", "ht", "sw", "zu", "rw", "sn", "ny", "ln", "yo", "ig", "wo",
            "sc", "fy", "fo", "oc", "br", "ba", "cv", "lg", "kl", "ay", "gd", "gl", "se", "kab",
            "ki", "ak", "ee", "sah", "os", "yi", "rm", "co", "gv", "kw", "chm", "udm", "kv", "bua",
            "ff", "nah", "ast", "hsb", "tet", "bem", "tum", "ug", "ce", "ab", "tyv", "myv", "an",
            "scn", "dsb", "csb", "krl", "mdf", "xal", "alt", "sg", "war", "vec", "wa", "szl",
            "rue", "av", "lez", "inh", "kaa", "gag", "dv", "iu", "syr", "nap", "srn", "kri", "min",
            "ace", "ban", "hil", "pam", "bo", "ilo", "bik", "pag", "mad", "fur", "pms", "lmo",
            "bm", "ts", "sat", "zgh", "tn", "st", "ve", "efi", "mos", "fon", "bug", "lij", "nqo",
            "ii", "dz", "ext", "pap", "luo", "din", "kmb", "umb", "tiv", "cop", "vai", "arn",
            "nds", "gsw", "pcd", "frp", "krc", "kum", "nog", "lis", "bax", "dyu", "sus", "snk",
            "vls", "li", "ch", "bbc", "bi", "got", "lep", "sd", "ks", "mai", "bho", "kok", "new",
            "kha", "lus", "lif", "tdd", "ty", "ss", "nd", "kg", "kr", "hz", "mh", "oj", "blt",
            "cjm", "rn", "lu", "ng", "kj", "ik", "gil", "ho", "nr", "nod", "mid", "bal", "brh",
            "zza", "ady", "kjh", "vep", "smn", "lzz", "smp", "sjo", "crh", "cjs", "kca", "mns",
            "sma", "smj", "sms", "liv", "phn", "otk", "izh", "vot", "olo", "ket", "esu", "ale",
            "ckt", "niv", "non", "cu", "yrk", "sel", "evn", "lud", "kpy", "jam", "mfe", "crs",
            "sga", "peo", "nso", "hmn", "guc", "shp", "mzn", "glk", "nio", "eve", "akk", "egy",
            "la", "sa", "ang", "yua", "lkt", "iba", "sco", "dar", "xpr", "xng", "sux", "fro",
            "goh", "quc", "cho", "mic", "lbe", "rup", "kaw", "sas", "mak", "btx", "osn", "mag",
            "omr", "chk", "lld", "tab", "ae", "arc", "fuf", "osa", "mni", "bjn", "pon", "pau",
            "sid", "nus", "rhg", "ccp", "mro", "uga", "ett", "xsa", "srr", "wal", "kos", "yap",
            "srb", "bsq", "syl", "kyu", "pal", "sog", "hoc", "men", "xlc", "naq", "pi", "pgd",
            "saz", "dgo", "esg", "nnp", "txg", "bku", "hnn", "tbw", "xcr", "xld", "hlu", "xmr",
            "xna", "xmn", "wsg", "rej", "khb", "aho", "xco", "xzh", "zkt", "mww", "hnj", "ctd",
            "hmd", "oui", "txo", "nst", "udi", "grc", "lab", "gmy", "dmf", "cmg", "unr", "skr",
            "mjl", "kfr", "kmr", "nwc", "als", "hsn", "khk", "elx", "mwr", "koi", "ohu", "pmh",
            "psu", "xnr", "anp", "syc", "oar", "tmr", "sbn", "ecy", "aae", "tcy", "mdr", "omy",
            "xbc", "xme", "onw", "lzh", "ved", "bfq", "enm", "yol", "aln", "bap", "gvr", "suz",
            "wof", "kfq", "kfa", "frm", "fil", "xh", "lb", "nn", "tpi", "ckb", "awa", "hne", "bgc",
            "shn", "mnw", "aa", "yue", "nan", "bar", "luy", "kam", "nyn", "ach", "kfy", "gbm",
            "sdh", "wuu", "hak", "tzm", "quz", "frr", "ewo", "cgg", "mer", "teo", "gcf", "shi",
            "rif", "gan", "cdo", "cjy", "mnp", "dhd", "mtr", "bfy", "bns", "tw", "fuv", "bci",
            "lua", "vmw", "yao", "kln", "bgq", "mup", "bhb", "bs", "pnb", "rwr", "kru", "gon",
            "dag", "bin", "xog", "loz", "ksw", "toi", "nyo", "mas", "gaa", "kac", "brx", "grt",
            "trp", "cnh", "ndc", "nzi", "ttj", "guz", "dav", "gur", "kcg", "ann", "pwo", "ibb",
            "kqn", "mdh", "mrw", "tsg", "gor", "nia", "tzo", "tzh", "mam", "kek", "cak", "lhu",
            "ahk", "miq", "cni", "agr", "gym", "yrl", "quh", "ayr", "gug", "akl", "kjb", "ixl",
            "poh", "jac", "bew", "quy", "qvi", "bzd", "jiv", "zap", "mix", "ote", "maz", "nhe",
            "nhw", "kwi", "cof", "cbi", "gnw", "tvl", "niu", "rar", "wls", "fud", "hif", "pis",
            "meu", "mcf", "cub", "wbp", "pjt", "aer", "tiw", "kjs", "enq", "mel", "tue", "sja",
            "des", "kue", "gup", "mwp", "djr", "rop", "gcr", "acf", "ktu", "gvf", "awb", "kpe",
            "tem", "dua", "bas", "bum", "fan", "ebu", "ksb", "seh", "zdj", "mgh", "sbp", "bez",
            "asa", "rof", "jmc", "lag", "lgg", "lun", "tuv", "adh", "alz", "kdi", "lue", "yav",
            "bss", "bfd", "bkm", "swb", "wni", "wlc", "saq", "vun", "rwk", "mgo", "agq", "nnh",
            "jgo", "ybb", "bbj", "kjp", "blk", "rki", "cfm", "tcz", "njm", "njo", "nsm", "nmf",
            "njh", "ljp", "mui", "btd", "bts", "btm", "sda", "krj", "msb", "sgd", "ami", "bra",
            "bjj", "wbr", "lmn", "sjp", "rkt", "ctg", "gju", "hno", "dty", "kxu", "kxv", "mjt",
            "yeu", "khr", "mtq", "kjg", "kdt", "bdq", "pbv", "tts", "sou", "za", "pcc", "kmc",
            "swi", "nut", "tyz", "lic", "twh", "lrc", "bqi", "luz", "tly", "haz", "qxq", "slr",
            "sce", "mjg", "dta", "kbd", "rut", "tkr", "vro", "sjd", "sje", "kpv", "itl", "gld",
            "ulc", "taq", "thv", "ttq", "jbn", "yaq", "tar", "ood", "hop", "tzj", "apu", "bba",
            "kbp", "dga", "kss", "gba", "sba", "cpu", "pib", "com", "shh", "kpc", "bwi", "cot",
            "kaq", "cbr", "guq", "quv", "mhc", "bqm", "mxh", "cko", "kpo", "mbu", "ksf", "baf",
            "ngn", "nwe", "eko", "nnb", "nym", "pbb", "kbc", "xav", "bor", "cax", "suk", "nyk",
            "kiz", "sbs", "kde", "mwn", "nyy", "cjk", "kng", "yey", "rim", "gog", "cwe", "kdc",
            "vid", "gay", "kvr", "mkn", "abs", "xmm", "nij", "kxd", "mhy", "tay", "pwn", "trv",
            "pyu", "bnn", "szy", "tao", "bcl", "mrn", "ivb", "kqe", "dob", "mjw", "njz", "adi",
            "apt", "taj", "tdg", "sip", "bft", "lbj", "tsj", "bru", "brv", "pac", "sed", "cma",
            "kew", "yss", "kpr", "nco", "kcb", "sck", "hoj", "gbl", "vas", "dub", "bfz", "kfc",
            "kfb", "pci", "pcj", "fub", "ffm", "fuc", "fue", "fuq", "fuh", "knc", "kby", "bwr",
            "bol", "ngi", "anc", "mfi", "moz", "maf", "xsm", "kus", "bim", "bud", "bqc", "djm",
            "dts", "mdd", "tui", "mua", "krs", "gbg", "bjo", "krw", "bta", "rel", "dsh", "bsw",
            "kxc", "gdl", "ssy", "awn", "byn", "gof", "gmv", "ha", "eo",
        ]
        .iter()
        .map(|code| code.parse().expect("a built-in language tag"))
        .collect()
    }
}

/// The rules every profile here agrees on: the thirty-odd relations that place
/// a word the same way in English, Spanish and German. A profile puts its own
/// exceptions first -- the table is read top to bottom -- and then these.
fn shared() -> Vec<Rule> {
    vec![
        Rule::before(UniversalRelation::Punct, 0).only(&["PunctSide=Ini"]),
        Rule::after(UniversalRelation::Punct, 11).only(&["PunctSide=Fin"]),
        Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
        Rule::before(UniversalRelation::Advmod, 9).when_head_upos(&[UPos::Adj, UPos::Adv]),
        Rule::before(UniversalRelation::Case, 0),
        Rule::before(UniversalRelation::Det, 1).only(&["PronType=Tot"]),
        Rule::before(UniversalRelation::Det, 2),
        Rule::before(UniversalRelation::Clf, 2),
        Rule::before(UniversalRelation::Nummod, 3),
        Rule::before(UniversalRelation::Nsubj, 4),
        Rule::before(UniversalRelation::Aux, 6),
        Rule::before(UniversalRelation::Cop, 7),
        Rule::before(UniversalRelation::Mark, 0),
        Rule::before(UniversalRelation::Cc, 0),
        Rule::before(UniversalRelation::Fixed, 1),
        Rule::before(UniversalRelation::Flat, 1),
        Rule::before(UniversalRelation::List, 1),
        Rule::before(UniversalRelation::Vocative, 1),
        Rule::before(UniversalRelation::Discourse, 1),
        Rule::after(UniversalRelation::Iobj, 0),
        Rule::after(UniversalRelation::Obj, 1),
        Rule::after(UniversalRelation::Ccomp, 1)
            .when_dependent(UniversalRelation::Punct, &["PunctSide=Ini"]),
        Rule::after(UniversalRelation::Obl, 2),
        Rule::after(UniversalRelation::Advmod, 3),
        Rule::after(UniversalRelation::Acl, 4),
        Rule::after(UniversalRelation::Ccomp, 4),
        Rule::after(UniversalRelation::Conj, 4),
        Rule::after(UniversalRelation::Expl, 4),
        Rule::after(UniversalRelation::Xcomp, 4),
        Rule::after(UniversalRelation::Advcl, 5),
        Rule::after(UniversalRelation::Appos, 5),
        Rule::after(UniversalRelation::Compound, 5),
        Rule::after(UniversalRelation::Csubj, 5),
        Rule::after(UniversalRelation::Dep, 5),
        Rule::after(UniversalRelation::Dislocated, 5),
        Rule::after(UniversalRelation::Goeswith, 5),
        Rule::after(UniversalRelation::Nmod, 5),
        Rule::after(UniversalRelation::Orphan, 5),
        Rule::after(UniversalRelation::Parataxis, 5),
        Rule::after(UniversalRelation::Reparandum, 5),
        Rule::after(UniversalRelation::Punct, 10),
    ]
}

/// A UD feature written out, for the tables below.
fn feature(text: &str) -> Feature {
    text.parse().expect("a UD feature")
}

impl LanguageProfile {
    /// English: adjectives before their noun, both objects after the verb, an
    /// imperative may stand without a subject, and pronouns show case.
    pub fn english() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Expl, 1),
            Rule::before(UniversalRelation::Nsubj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Aux, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Cop, 2).when_head(&["Mood=Int"]),
            Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
            // Heavy comparative adjective phrases with an explicit standard
            // follow their head noun.
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 0)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Aux]),
            Rule::before(UniversalRelation::Advmod, 6).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            // An English verb agrees with its subject in number: *the dog is*,
            // *the dogs are*. Without this the verb keeps whatever number the
            // lexicon's default form carries, and a plural subject reads with a
            // singular verb.
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            // English's plural is a noun's and its third person singular a
            // verb's. The two are spelled alike and inflect different words:
            // written language-wide, the plural rule answered a verb asked for
            // a plural and a copula came out *bes*.
            suffixes: vec![
                SuffixRule::of(&[UPos::Noun], &["Number=Plur"], &["child"], "ren"),
                SuffixRule::replacing_within(&[UPos::Noun], &["Number=Plur"], &["fe"], "ves"),
                SuffixRule::replacing_within(&[UPos::Noun], &["Number=Plur"], &["y"], "ies"),
                SuffixRule::of(
                    &[UPos::Noun],
                    &["Number=Plur"],
                    &["s", "x", "z", "ch", "sh"],
                    "es",
                ),
                // A sibilant *-es* plural, which a name takes as readily as a
                // common noun: *Jones*, *the Joneses*. It is stated for names
                // as well as nouns and placed before the plain `-s` rule, or a
                // surname would be written *Joness*.
                SuffixRule::of(
                    &[UPos::Noun, UPos::Propn],
                    &["Number=Plur"],
                    &["s", "x", "z", "ch", "sh"],
                    "es",
                ),
                // A proper name takes the same regular plural as any other
                // noun -- *Smith*, *the Smiths* -- and a treebank that has seen
                // a name only in the singular still needs to write its plural.
                // The stem-changing rules above stay common-noun only: a name
                // ending in *y* is *Kennedys*, not *Kennedies*.
                SuffixRule::of(&[UPos::Noun, UPos::Propn], &["Number=Plur"], &[], "s"),
                SuffixRule::of(
                    &[UPos::Verb],
                    &["Number=Sing", "Person=3", "Tense=Pres"],
                    &[],
                    "s",
                ),
            ],
            fusions: Vec::new(),
            relatives: vec![
                "that".to_string(),
                "which".to_string(),
                "who".to_string(),
                "whom".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::english(),
            // English inflects for number, case (in pronouns), tense, mood,
            // person and verb form. It has no grammatical gender: *he* and
            // *she* differ in what they refer to, not by a feature its nouns
            // and adjectives agree in.
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VOICE,
                FeatureName::VERB_FORM,
                FeatureName::DEGREE,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// French: subject-first clauses, a post-nominal modifier default, gender
    /// and number agreement, and no omitted subject. The current rules and seed
    /// cover only a simple copular clause; adjective placement and verb
    /// morphology remain incomplete.
    pub fn french() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Expl, 7).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Expl, 0),
            Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::after(UniversalRelation::Amod, 1),
            // French bipartite negation: clitic `ne` precedes the finite
            // verb/copula/auxiliary, while `pas` follows it (standing before
            // predicate adjectives/nominals and modal infinitives, and
            // immediately after finite lexical verbs before their objects).
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg", "Clitic=Yes"]),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Aux, 6),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["PronType=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["PronType=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["PronType=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Cmp"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
            Rule::before(UniversalRelation::Iobj, 8).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Obj, 9).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["PronType=Neg"]),
            Rule::after(UniversalRelation::Xcomp, 1).when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Iobj, 3),
            Rule::after(UniversalRelation::Obl, 4),
            Rule::after(UniversalRelation::Advmod, 5).when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Verb),
            ]),
            suffixes: vec![SuffixRule::of(
                &[UPos::Noun, UPos::Adj],
                &["Number=Plur"],
                &[],
                "s",
            )],
            fusions: vec![
                Fusion::new(&["le", "homme"], "l'homme"),
                Fusion::new(&["de", "le"], "du"),
                Fusion::new(&["de", "les"], "des"),
                Fusion::new(&["à", "le"], "au"),
                Fusion::new(&["à", "les"], "aux"),
                Fusion::new(&["ne", "est"], "n'est"),
                Fusion::new(&["ne", "était"], "n'était"),
                Fusion::new(&["ne", "étaient"], "n'étaient"),
            ],
            relatives: ["qui", "que", "dont", "où"]
                .iter()
                .map(|word| word.to_string())
                .collect(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat {
                decimal_separator: ',',
                grouping_separator: Some('\u{202f}'),
                grouping_digits: 3,
            },
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VOICE,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Spanish: adjectives after their noun, clitics before a finite verb and
    /// fused after an imperative, gender and number agreeing both ways, a
    /// subject that may be dropped, and two contractions.
    pub fn spanish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Case, 0),
            Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Cmp"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::after(UniversalRelation::Nsubj, 0).only(&["Prominence=Foc"]),
            Rule::after(UniversalRelation::Iobj, 0).when_head(&["Mood=Imp"]),
            Rule::after(UniversalRelation::Obj, 1).when_head(&["Mood=Imp"]),
            Rule::after(UniversalRelation::Iobj, 0).when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Obj, 1).when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Iobj, 0).when_head(&["VerbForm=Ger"]),
            Rule::after(UniversalRelation::Obj, 1).when_head(&["VerbForm=Ger"]),
            // A clitic whose verb is finite stays a word, after the subject
            // (rank 2) and negation `no` (rank 5) and directly before the verb.
            Rule::before(UniversalRelation::Nsubj, 6).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Expl, 6).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Iobj, 6).only(&["Clitic=Yes"]),
            Rule::before(UniversalRelation::Obj, 7).only(&["Clitic=Yes"]),
            Rule::after(UniversalRelation::Xcomp, 0).when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Iobj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
            ]),
            // Spanish's plural is the noun's and the adjective's: *casa* is
            // *casas* and the *verde* agreeing with it is *verdes*, one rule
            // writing both. The gender is named by the plural too, because a
            // noun and its adjective agree in it.
            suffixes: vec![
                SuffixRule::of(
                    &[UPos::Noun, UPos::Adj],
                    &["Gender=Fem", "Number=Plur"],
                    &["a", "e", "i", "o", "u"],
                    "s",
                ),
                SuffixRule::of(
                    &[UPos::Noun, UPos::Adj],
                    &["Gender=Fem", "Number=Plur"],
                    &[],
                    "es",
                ),
                SuffixRule::of(
                    &[UPos::Noun, UPos::Adj],
                    &["Gender=Masc", "Number=Plur"],
                    &["a", "e", "i", "o", "u"],
                    "s",
                ),
                SuffixRule::of(
                    &[UPos::Noun, UPos::Adj],
                    &["Gender=Masc", "Number=Plur"],
                    &[],
                    "es",
                ),
                SuffixRule::of(
                    &[UPos::Noun, UPos::Adj],
                    &["Number=Plur"],
                    &["a", "e", "i", "o", "u"],
                    "s",
                ),
                SuffixRule::of(&[UPos::Noun, UPos::Adj], &["Number=Plur"], &[], "es"),
                SuffixRule::replacing_within(
                    &[UPos::Noun, UPos::Adj],
                    &["Gender=Fem", "Number=Plur"],
                    &["z"],
                    "ces",
                ),
                SuffixRule::replacing_within(
                    &[UPos::Noun, UPos::Adj],
                    &["Number=Plur"],
                    &["z"],
                    "ces",
                ),
            ],
            fusions: vec![
                Fusion::new(&["de", "la", "agua"], "del agua"),
                Fusion::new(&["a", "la", "agua"], "al agua"),
                Fusion::new(&["la", "agua"], "el agua"),
                Fusion::new(&["de", "el"], "del"),
                Fusion::new(&["a", "el"], "al"),
                Fusion::new(&["da", "me", "lo"], "dámelo"),
            ],
            relatives: vec![
                "que".to_string(),
                "quien".to_string(),
                "quienes".to_string(),
                "cual".to_string(),
            ],
            case: vec![
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VOICE,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// German: adjectives before their noun, the finite verb second in a main
    /// clause, a separable particle at the end of it, three genders and four
    /// cases.
    pub fn german() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Expl, 1).only(&["Case=Nom"]),
            Rule::before(UniversalRelation::Nsubj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Iobj, 4).when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Obj, 5).when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Obl, 5).when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Cop, 2).when_head(&["Mood=Int"]),
            Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
            // Heavy comparative adjective phrases with an explicit standard
            // follow their head noun.
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::after(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["PronType=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["PronType=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["PronType=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::after(UniversalRelation::Advmod, 2).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Equ"]),
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Advmod, 7).when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 7).when_head(&["VerbForm=Part"]),
            Rule::after(UniversalRelation::Advmod, 2).only(&["AdvType=Loc"]),
            Rule::before(UniversalRelation::Advmod, 1),
            Rule::after(UniversalRelation::Compound, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After).verb_second(),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Verb),
                (UniversalRelation::Nsubj, UPos::Aux),
            ]),
            // German's plural in `e` / `er` is the noun's and the adjective's:
            // *Haus* is *Häuser* and *rot* is *Rote* before one.
            suffixes: vec![
                SuffixRule::of(&[UPos::Noun, UPos::Adj], &["Number=Plur"], &[], "e"),
                SuffixRule::replacing_within(
                    &[UPos::Noun, UPos::Adj],
                    &["Number=Plur"],
                    &["er"],
                    "er",
                ),
            ],
            fusions: vec![Fusion::new(&["in", "dem"], "im")],
            relatives: vec![
                "der".to_string(),
                "die".to_string(),
                "das".to_string(),
                "den".to_string(),
                "welcher".to_string(),
                "welche".to_string(),
                "welches".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VOICE,
                FeatureName::VERB_FORM,
                FeatureName::DEGREE,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Russian: a subject-first clause with its verb in the middle, no
    /// articles, and a noun's role shown by its case ending rather than by
    /// where the phrase stands. A determiner and an adjective agree with their
    /// noun in gender, number and case; three genders, two numbers, six cases.
    ///
    /// Two of Russian's facts are stated as their absence, because only the
    /// lexicon can write them. Its plural ending depends on the noun's gender
    /// and on its stem (*книга* → *книги*, *дом* → *дома*, *стол* → *столы*),
    /// so nothing here is a suffix rule and a noun the lexicon lists only in
    /// the singular is written in the singular; its case endings change the
    /// stem as well as the ending (*книга* → *книгу*), so a case is written
    /// only where a paradigm lists the form, as German's is.
    ///
    /// ```no_run
    /// use uast_natural_language::{LanguageProfile, NumberFormat};
    ///
    /// let russian = LanguageProfile::russian();
    /// assert!(russian.suffixes.is_empty());
    /// ```
    pub fn russian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 4).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 7)
                .only(&["Mood=Cnd"])
                .when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Aux, 0)
                .only(&["Mood=Cnd"])
                .when_head_upos(&[UPos::Verb]),
            Rule::before(UniversalRelation::Aux, 8).only(&["Mood=Cnd"]),
            Rule::before(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Cmp"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Equ"]),
            Rule::after(UniversalRelation::Discourse, 0).when_head_upos(&[UPos::Adv]),
            Rule::before(UniversalRelation::Advmod, 3),
        ];
        rules.extend(shared());
        Self {
            // Russian is not a verb-second language: the finite verb follows
            // the subject, so nothing moves it out of the place the relation
            // gives it.
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            // Russian marks predicate adjectives and past/present verbs for
            // their subject: «Книга большая» (fem sg), «Дом большой» (masc sg),
            // «Собака видит дом» (3sg).
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Verb),
            ]),
            // No suffix rule writes a Russian plural or case: see the doc
            // comment. A form a paradigm does not list is one this language
            // does not write here, and the realizer says so instead of writing
            // a different form of the word.
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec![
                "который".to_string(),
                "которая".to_string(),
                "которое".to_string(),
                "которые".to_string(),
                "которого".to_string(),
                "которую".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            // Russian writes a comma for the fraction, as German does.
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VOICE,
                FeatureName::ASPECT,
                FeatureName::VERB_FORM,
                FeatureName::DEGREE,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Japanese: every dependent before its head, so the verb lands last; no
    /// agreement and no articles; a clause's roles marked by particles after
    /// the phrase rather than by the phrase's place; a subject may always be
    /// left out because the topic is the subject; written without spaces, in
    /// a script that has no case.
    ///
    /// Two things a relation table cannot say are recorded where they belong.
    /// Topic and focus are not a place a word stands: は marks a topic that a
    /// sentence may carry without its being the subject, and is read and
    /// written as the particle it is. And constituent order is *licensed* by
    /// the particles rather than ranked: 富士山が日本にある and 日本に富士山がある
    /// are the same predication, so the order given here is the unmarked one a
    /// realizer writes and the one a reader takes a marker-less phrase to have,
    /// not a constraint on what a Japanese sentence may say.
    ///
    /// ```no_run
    /// use uast_natural_language::LanguageProfile;
    ///
    /// let japanese = LanguageProfile::japanese();
    /// assert!(japanese.relatives.is_empty());
    /// ```
    pub fn japanese() -> Self {
        // Dependents before their head, root last, and the verb the predicate
        // itself. A language whose default is "before" puts a dependent the
        // table does not name before its head too -- which is why the root's
        // own parts, a copula (だ) and punctuation, are named here as *after*
        // it: they are what follows a Japanese predicate. The particles are
        // not named: a phrase and its は, の, と or に are written together by
        // the realizer, which is the one place that can say "right after this
        // very word".
        let rules = vec![
            // Opening quotation marks (`「`, `『`) stand before their quoted
            // clause; sentence-final discourse particles (`よ`, `ね`, `の`, `か`)
            // follow the predicate, punctuation (`。`, `！`, `？`) follows them,
            // closing quotes (`」`, `』`) wrap inner punctuation, and quotative
            // `Mark` (`と`) follows the closing quote.
            Rule::before(UniversalRelation::Punct, 0).only(&["PunctSide=Ini"]),
            Rule::after(UniversalRelation::Discourse, 1),
            Rule::after(UniversalRelation::Punct, 3).only(&["PunctSide=Fin"]),
            Rule::after(UniversalRelation::Punct, 2),
            Rule::after(UniversalRelation::Mark, 4),
            Rule::before(UniversalRelation::Advcl, 0),
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 2)
                .when_dependent(UniversalRelation::Discourse, &["Prominence=Top"]),
            Rule::before(UniversalRelation::Obj, 2)
                .when_dependent(UniversalRelation::Discourse, &["Prominence=Top"]),
            Rule::before(UniversalRelation::Iobj, 2)
                .when_dependent(UniversalRelation::Discourse, &["Prominence=Top"]),
            Rule::before(UniversalRelation::Obl, 2)
                .when_dependent(UniversalRelation::Discourse, &["Prominence=Top"]),
            Rule::before(UniversalRelation::Det, 2),
            Rule::before(UniversalRelation::Nsubj, 3),
            Rule::before(UniversalRelation::Nummod, 3),
            Rule::before(UniversalRelation::Iobj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Amod, 6),
            Rule::before(UniversalRelation::Nmod, 7).only(&["Case=Dat"]),
            Rule::before(UniversalRelation::Nmod, 8),
            Rule::after(UniversalRelation::Advmod, 0).when_head_upos(&[
                UPos::Noun,
                UPos::Propn,
                UPos::Pron,
            ]),
            Rule::before(UniversalRelation::Advmod, 9),
            Rule::before(UniversalRelation::Obl, 9),
            Rule::before(UniversalRelation::Xcomp, 9),
            Rule::before(UniversalRelation::Ccomp, 9),
            // What a predicate carries on -- である's で -- and what a copula
            // says of the subject -- 活火山 -- come last of all the root's
            // parts, with the auxiliary that closes them after: 活火山 + で +
            // ある. A tensed copula dependent (`だ` on a nominal predicate `家`)
            // follows its nominal head (`家だ`).
            Rule::before(UniversalRelation::Aux, 11),
            Rule::before(UniversalRelation::Compound, 10),
            Rule::after(UniversalRelation::Cop, 0).when_head_upos(&[
                UPos::Noun,
                UPos::Propn,
                UPos::Adj,
            ]),
            Rule::before(UniversalRelation::Cop, 10),
            // The linkers a phrase is marked with stand after it, and a
            // relation the table does not name stands before its head -- which
            // is why these three are named here and nowhere else.
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Conj, 0),
            // The coordinating と is written before the noun it introduces --
            // 山梨県 + と + 静岡県 -- where every other particle follows the
            // word it marks: 日本 + に.
            Rule::before(UniversalRelation::Cc, 0),
        ];
        Self {
            // A word the table does not name stands after its head, as the
            // particle that marks it does. The predicate is last because the
            // table says so: every phrase's relation stands before it.
            order: Linearization::new(rules, Side::After).phrase_final(&[
                UniversalRelation::Case,
                UniversalRelation::Mark,
                UniversalRelation::Discourse,
                UniversalRelation::Punct,
            ]),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::particles(),
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: [
                "Tense", "Polarity", "Polite", "Mood", "Aspect", "Voice", "VerbForm",
            ]
            .into_iter()
            .map(|name| name.parse().expect("a UD feature name"))
            .collect(),
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Mandarin Chinese: a subject, then a verb, then its object; no articles;
    /// every modifier before the noun it modifies, a relative clause along with
    /// the rest; adverbs before the verb they qualify; nothing agreeing with
    /// anything; no case at all, written or marked; a subject a clause may
    /// always leave out; written without spaces, in a script that has no case.
    ///
    /// Chinese is close to Japanese in what it writes and far from it in how a
    /// clause is shaped. It has no spaces and no case, and it marks no role
    /// with a particle the way Japanese marks は and が -- a phrase's place
    /// alone says what it does, which is why the clause reads as English's
    /// does: subject, then the verb, then what the verb asks for. What it
    /// shares with Japanese is what it leaves out: its verbs do not inflect,
    /// so nothing agrees and nothing narrows on tense or number, and its
    /// subjects are dropped whenever the context already says them, so no
    /// clause needs one.
    ///
    /// Three facts have nowhere in an order table to be stated, and each of
    /// them is stated by leaving a field empty:
    ///
    /// - **no relative pronoun.** Chinese introduces a relative clause with
    ///   的, the same word that turns a phrase into a modifier (*他写的书*, the
    ///   book he wrote). 的 is a nominaliser, not a pronoun: it names the
    ///   relativized phrase's role by nothing at all, and a reader that took it
    ///   for a marker would have to invent the role. So `relatives` is empty
    ///   and a relative clause is read the way Japanese reads one -- as a
    ///   modifier the clause reader does not cut into;
    /// - **no case.** Chinese has no case on its words and no particle that
    ///   marks one, so `case` is empty and `case_marking` is `None`; a reader
    ///   gets the roles from place alone;
    /// - **no inflection.** Not a verb's tense, not a noun's number, not an
    ///   adjective's degree: `inflects` is empty and every entry in the lexicon
    ///   is written as it stands. 猫 is *cat* or *cats*, and only the context
    ///   says which.
    ///
    /// Numbers are the one place Chinese takes on a Western convention: the
    /// text is written in Western digits, a point before the fraction and no
    /// grouping between digits, so `NumberFormat::ungrouped`, and a value read
    /// from another language crosses into Chinese unchanged.
    ///
    /// ```no_run
    /// use uast_natural_language::LanguageProfile;
    ///
    /// let chinese = LanguageProfile::chinese();
    /// assert!(chinese.relatives.is_empty());
    /// assert!(chinese.case.is_empty());
    /// assert!(!chinese.orthography.separates());
    /// ```
    pub fn chinese() -> Self {
        // The same table English has, with the three places a noun's modifiers
        // stand changed to the order Chinese writes them in: everything that
        // modifies a noun comes before it, and an adverb comes before the verb
        // it qualifies rather than after. A dependent the table does not name
        // stands after its head, as it does in English -- which is why the
        // modifiers are named here: the default would put a whole clause after
        // the noun it narrows, and Chinese writes it before.
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Nummod, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 4).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 3),
            Rule::before(UniversalRelation::Acl, 4),
            Rule::before(UniversalRelation::Nmod, 5),
            Rule::before(UniversalRelation::Compound, 5),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Discourse, 9),
        ];
        rules.extend(shared());
        Self {
            // A dependent the table does not name takes the side a dependent
            // takes in a language whose clause runs subject, verb, object: the
            // verb is not last, and what follows it is what it asks for.
            order: Linearization::new(rules, Side::After),
            // Nothing agrees with anything, because nothing inflects.
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            // 的 is a nominaliser, not a relative pronoun: see the doc comment.
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::ungrouped(),
            inflects: Vec::new(),
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Indonesian: a clause read subject first, as an English one is, with
    /// adjectives after their noun and nothing inflected at all -- no tense, no
    /// case, no gender, no number on the verb and no plural on the noun; no
    /// article and no copula in an adjectival predicate; written with spaces, in
    /// a script with letter case.
    ///
    /// Indonesian is the least the crate is asked to state. Its clause is the
    /// same shape as English's -- the phrase before the verb is the subject, the
    /// phrase after it the object -- and no word carries anything that says
    /// otherwise, so the English reader and the English table serve it without a
    /// second mechanism. What it shares with Chinese and Korean is what it does
    /// not write, and each of those facts is a field left empty:
    ///
    /// - **no inflection.** A verb does not agree with its subject (*saya tidur*
    ///   I sleep, *dia tidur* he sleeps), a noun does not mark its plural, an
    ///   adjective does not agree with its noun, and no word has case. So
    ///   `agreement`, `suffixes`, `case` and `inflects` are all empty and a word
    ///   is written as its headword. Plurality is reduplication -- *buku* a book,
    ///   *buku-buku* books -- which is not a suffix: it repeats the whole word
    ///   rather than adding letters to it, and a `SuffixRule` can neither write
    ///   the hyphen nor know where the base ends. That belongs in the morphology
    ///   layer, and until it is there a plural noun is a second entry;
    /// - **no article and no copula.** Indonesian writes neither *the* nor *is*
    ///   for a predicate that is an adjective or a noun: *Rumah itu besar*, that
    ///   house is big, has two words where English has four. So there is nothing
    ///   to list as a determiner and no entry of the relation `cop` to place;
    ///   the demonstrative *itu* is a determiner in a UD tree and stands after
    ///   its noun, which the crate's reader does not look for -- it reads what
    ///   precedes a noun and then stops at the noun -- so a clause that opens
    ///   *kucing itu* is not read yet, and the seed writes *kucing* alone;
    /// - **no relative pronoun.** A relative clause is introduced by *yang*,
    ///   which is the same word the dictionary gives for *that* -- but it is not
    ///   a pronoun the way English's *that* is, and a reader that took it for
    ///   one would have to invent the role it stands for. `relatives` is
    ///   therefore empty, as it is in Chinese.
    ///
    /// A subject is stated. Indonesian drops one in conversation -- *sudah makan*
    /// is *has eaten* with nothing before it -- but it marks nothing on the verb
    /// the dropped subject could be recovered from, so nothing in the text tells
    /// a reader that the clause was meant to have one. `null_subject` is
    /// `Never`, which is what the crate's reader needs: a clause it cannot find a
    /// subject for is refused and named, rather than read as a clause that meant
    /// to have none.
    ///
    /// Numbers are written the way Indonesian writes them and the way Spanish and
    /// German write them: a comma before the fraction, a point between groups of
    /// three (*1.000,50* for one thousand and a half).
    ///
    /// ```no_run
    /// use uast_natural_language::{ClauseOrder, LanguageProfile, NullSubject};
    ///
    /// let indonesian = LanguageProfile::indonesian();
    /// assert_eq!(indonesian.clause_order, ClauseOrder::SubjectFirst);
    /// assert!(indonesian.inflects.is_empty());
    /// assert_eq!(indonesian.null_subject, NullSubject::Never);
    /// ```
    pub fn indonesian() -> Self {
        // English's table, except for the adjective, which Indonesian writes
        // after its noun as Spanish does -- *rumah besar*, a big house -- and
        // the determiner, which it also writes after: *kucing itu*, that cat.
        // A determiner here is a demonstrative, not an article, because
        // Indonesian has no articles.
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nummod, 1).only(&["NumType=Ord"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Det, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            // Nothing agrees with anything, because nothing inflects.
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            // *yang* is not a relative pronoun: see the doc comment.
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: Vec::new(),
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Korean: every dependent before its head, so the verb lands last; no
    /// agreement and no articles; a clause's roles marked by particles after
    /// the phrase rather than by the phrase's place; a subject a clause may
    /// always leave out; written with spaces between words, in a script that
    /// has no letter case.
    ///
    /// Korean stands between Japanese and Chinese in what it shares. With
    /// Japanese it shares the particle -- 이/가 the subject, 을/를 the object, 에
    /// the dative, the phrase before the verb it belongs to -- and the shape of
    /// its clause, so `clause_order` is `VerbLast` and the table is Japanese's:
    /// what a reader needs is where each phrase ends, and both languages say so
    /// with a word after the phrase. With Chinese it shares what it does not
    /// write: no articles, no agreement, no case on a noun or a verb, and a
    /// subject no clause needs. It is not Japanese in what the text looks like:
    /// Korean writes a space between words, so a piece of Korean text is a
    /// word where a piece of Japanese text is not.
    ///
    /// Three facts have nowhere in an order table to be stated, and each of
    /// them is stated by leaving a field empty:
    ///
    /// - **no relative pronoun.** Korean's relative clauses come before the
    ///   noun they narrow and carry no word that introduces them: 아이가 읽는
    ///   책, *the book the child reads*, is a clause the reader takes as the
    ///   noun's modifier whole. There is no counterpart of *that* or *which*, so
    ///   `relatives` is empty;
    /// - **no case on a word.** Korean's nouns take no case ending; the case
    ///   is the particle, which Korean writes as a word of its own after the
    ///   noun. So `case` is empty -- the realizer asks a noun for no case it
    ///   cannot write -- and `case_marking` holds the particles that say it;
    /// - **no inflection, here.** Korean verbs inflect, but the seed's entries
    ///   are written in the one form its sentence uses, and a verb's endings
    ///   -- 읽는다, 읽어요, 읽었다 -- are formed across a stem and a word-final
    ///   ending with the stem's shape deciding the ending's. That is not a
    ///   suffix rule this crate can apply to an arbitrary headword, and a wrong
    ///   rule would write a wrong word, so `inflects` is empty and every entry
    ///   is written as its lexicon lists it. A language whose verb paradigms are
    ///   written out inflects, and this profile still says so: a feature absent
    ///   from `inflects` writes the headword, and a paradigm entry writes the
    ///   form it lists.
    ///
    /// Numbers are written as they are in English and in Japanese: a point
    /// before the fraction, a comma between groups of three. Korean writes
    /// neither when it writes a number in a maths text, and this record follows
    /// the shape the crate already has for a script it shares, as Japanese's
    /// does.
    ///
    /// ```no_run
    /// use uast_natural_language::{ClauseOrder, LanguageProfile};
    ///
    /// let korean = LanguageProfile::korean();
    /// assert_eq!(korean.clause_order, ClauseOrder::VerbLast);
    /// assert!(korean.relatives.is_empty());
    /// assert!(korean.orthography.separates());
    /// ```
    pub fn korean() -> Self {
        // Japanese's table, because the clause is read the same way: the last
        // verb or copula is the predicate, and each phrase before it is
        // followed by the particle that says what it is. A dependent the table
        // does not name stands after its head here, as a particle stands after
        // the phrase it marks -- the table is read top to bottom and names the
        // phrases that go before the predicate.
        let rules = vec![
            // Sentence-final discourse particles (`よ`, `ね`, `の`) attach to
            // the predicate after its own auxiliaries/copulas, and terminal
            // punctuation (`。`, `！`, `？`) comes at the very end after them.
            Rule::after(UniversalRelation::Discourse, 1),
            Rule::after(UniversalRelation::Punct, 2),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Nummod, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Iobj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Nmod, 5).only(&["Case=Dat"]),
            Rule::before(UniversalRelation::Nmod, 6),
            Rule::before(UniversalRelation::Advmod, 7),
            Rule::before(UniversalRelation::Obl, 7),
            Rule::before(UniversalRelation::Advcl, 8),
            Rule::before(UniversalRelation::Aux, 9),
            Rule::before(UniversalRelation::Compound, 8),
            Rule::before(UniversalRelation::Cop, 8),
            // The particle a phrase is marked with stands after it.
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Conj, 0),
            // A coordinator's particle -- 와, 과 -- follows the noun it joins
            // rather than preceding it, which is where a word the table does
            // not name would stand here and the opposite of where Japanese's
            // coordinating と stands.
            Rule::after(UniversalRelation::Cc, 0),
        ];
        Self {
            // A word the table does not name stands after its head, as the
            // particle that marks it does.
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            // No relative pronoun: see the doc comment.
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::korean(),
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::MOOD],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Swahili: a clause read subject first, as an English one is, with
    /// adjectives after their noun and a verb that is one word carrying what
    /// agrees with it; no case, no particles, no relative pronoun; written with
    /// spaces, in a script with letter case.
    ///
    /// Swahili is the case where the crate's two shapes of morphology both fall
    /// short, and the profile says so rather than pretending one of them fits.
    /// A Swahili verb carries its subject as a prefix and its object, when it
    /// names one, as a second: *ni-na-soma kitabu* is *I read a book*, *a-na-soma
    /// kitabu* is *he reads a book*, and *a-li-ki-soma* is *he read it*. The
    /// agreement runs across a prefix, the tense, and the stem, and which prefix
    /// a noun takes is decided by the noun class it belongs to -- ki- for
    /// *kitabu*, vi- for *vitabu*, wa- for people. So:
    ///
    /// - **no agreement is stated.** `Agreement` copies a feature from a word to
    ///   a head and a `SuffixRule` adds letters at the end; neither can write a
    ///   prefix, and neither can look up a noun class. `agreement`, `suffixes`
    ///   and `inflects` are empty, and a verb is written as its headword -- the
    ///   one form the sentence needs, which is what the seed lists. A language
    ///   whose paradigms are written out is still written correctly by a
    ///   lexicon: a feature absent from `inflects` writes the headword, and an
    ///   inflection entry writes the form it lists. Prefix agreement and noun
    ///   classes have no place in this record yet, and this is the profile that
    ///   needs one;
    /// - **no subject is required.** Because the verb carries the subject, a
    ///   clause can write it or leave it out: *ni-na-soma kitabu* and
    ///   *mi-mi ni-na-soma kitabu* say the same thing. Only the second can be
    ///   read, since this crate takes a prefix off no verb and so cannot know
    ///   which subject a bare verb names; `null_subject` is `Always`, which is
    ///   what the reader uses to accept a clause whose first word is its verb.
    ///   The agreement itself is inside the verb's one word, where the ledger of
    ///   words does not see it;
    /// - **no relative pronoun.** A relative clause is built with *amba-* and a
    ///   relative marker that agrees with the noun -- *kitabu amba-cho ni-ki-soma*,
    ///   the book that I read -- which is a prefix on a word, with the marker's
    ///   shape decided by the noun's class. There is no word to list in
    ///   `relatives`;
    /// - **no case and no particle.** Swahili marks no case on a noun and uses
    ///   no postposition of the kind Japanese and Korean write; the object's
    ///   place after the verb and the object prefix on it say what it is. So
    ///   `case` is empty and `case_marking` is `None`.
    ///
    /// Numbers are written as they are in English: a point before the fraction,
    /// a comma between groups of three.
    ///
    /// ```no_run
    /// use uast_natural_language::{ClauseOrder, LanguageProfile, NullSubject};
    ///
    /// let swahili = LanguageProfile::swahili();
    /// assert_eq!(swahili.clause_order, ClauseOrder::SubjectFirst);
    /// assert_eq!(swahili.null_subject, NullSubject::Always);
    /// assert!(swahili.agreement.marked.is_empty());
    /// ```
    pub fn swahili() -> Self {
        // English's table, except for the adjective, which Swahili writes after
        // its noun: *kitabu kizuri*, a good book.
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            // Noun-class and subject-prefix agreement: see the doc comment.
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            // *amba-* plus a relative marker: see the doc comment.
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Modern Standard Arabic: a verbal clause opens with its verb, so the
    /// subject follows it and the object follows that; a verb agrees with its
    /// subject in gender and number, and an adjective follows its noun and
    /// agrees with it; the definite article is a prefix on the noun rather than
    /// a word of its own; a subject a clause may leave out; written with spaces
    /// between words, right to left, in a script that has no letter case.
    ///
    /// **The clause's shape has no name in this crate.** `ClauseOrder` holds two
    /// variants, `SubjectFirst` and `VerbLast`, and Arabic's verbal clause is
    /// neither: it is verb-initial, *يقرأ الطفل الكتاب*, *reads the child the
    /// book*. A third shape is a genuine missing capability, and until it exists
    /// this profile states `SubjectFirst`, which is the choice that *reads*.
    /// With `VerbLast` the reader looks for a particle after each phrase and a
    /// predicate after all of them, and an Arabic clause has no particles and
    /// its verb first, so it would be refused. With `SubjectFirst` the reader
    /// goes into its clause with no subject found -- which `null_subject`
    /// permits, Arabic's verb agreeing with a subject it may drop -- reads the
    /// first noun phrase after the verb as its object, and stops. So this
    /// profile reads a verb-initial clause of a verb and *one* phrase, as
    /// *يقرأ الكتاب*, and of a verb and two it cannot yet read the third word.
    /// Neither the shape nor the reader's one-object limit can be fixed from a
    /// profile, and both are recorded here rather than worked around.
    ///
    /// **Writing direction is not modelled anywhere.** No type in
    /// `uast-natural-language` or `uast-core` holds a direction, and none is
    /// invented here: `Orthography` says that Arabic sets its words apart and
    /// has no case, and says nothing of which way the text runs. A sentence is
    /// therefore held and written in logical order -- the order it is read and
    /// spoken in, which is the convention for every script -- and a display
    /// layer that meets a right-to-left script lays it out. Reversing the
    /// characters here would be wrong: Arabic has no distinct right-to-left
    /// character forms to reverse, its letters join into shaped contextual
    /// forms, and its digits run left to right inside a right-to-left line.
    ///
    /// Four facts an order table cannot state are stated by leaving a field
    /// empty or unlisted:
    ///
    /// - **no determiner.** ال is written against its noun -- الكتاب, *the book*
    ///   -- so *the book* is one word and the lexicon lists it as one. A `det`
    ///   entry would be a word Arabic does not write, and the reader would look
    ///   for a separate word that is not there;
    /// - **no case written or marked.** Arabic's case endings are short vowels
    ///   written as harakat, and modern written Arabic leaves them out of
    ///   nearly all prose; nothing else marks a phrase's role. So `case` is
    ///   empty and `case_marking` is `None`;
    /// - **no suffix rule.** Arabic's plural and its verb paradigms are written
    ///   by interleaving vowels between a root's consonants: كتاب *kitāb*, كتب
    ///   *kutub*; يكتب *yaktub*, كتب *kataba*. Neither is letters appended to
    ///   the word, and a `SuffixRule` that wrote one would write a word Arabic
    ///   does not have. `suffixes` is empty, and an entry lists the one form
    ///   the sentence needs;
    /// - **agreement stated, as far as the mechanism reaches.** A verb agrees with
    ///   its subject and an adjective with its noun, in gender and number.
    ///   `agreement` names them for `amod` and `det`, and `taking_from` names
    ///   `nsubj` with `UPos::Verb`, so a verb takes them from its subject. What
    ///   that cannot do is write the verb: `of_dependents` reads a dependent's
    ///   *own* marked features, and the lexicon's entries carry none, so a
    ///   subject's gender reaches its verb only when the subject's entry lists
    ///   it. An Arabic verb's own person, number and gender are carried by its
    ///   entry, and this profile says so rather than deriving a wrong form.
    ///   `inflects` names `Gender` and `Number`: the language inflects for them,
    ///   and a paradigm entry writes the form it lists.
    ///
    /// Arabic's relative pronoun الذي *alladhī* is a word of its own, and
    /// `relatives` holds it: the masculine singular, which a plural or
    /// non-human antecedent takes whatever its own gender. A relative clause it
    /// opens is read as one when the clause reads at all; a verb-initial
    /// relative clause meets the same gap as the clause above.
    ///
    /// Its digits are the Western ones, a point before the fraction and no
    /// group between digits, so `NumberFormat::ungrouped`. Arabic also writes
    /// the Arabic-Indic digits (٠١٢٣) and groups nothing; this record writes the
    /// one set the crate's numbers are read in.
    ///
    /// ```no_run
    /// use uast_natural_language::{ClauseOrder, LanguageProfile, NullSubject, Spacing};
    ///
    /// let arabic = LanguageProfile::arabic();
    /// assert_eq!(arabic.clause_order, ClauseOrder::SubjectFirst);
    /// assert_eq!(arabic.null_subject, NullSubject::Always);
    /// assert!(arabic.case.is_empty());
    /// assert_eq!(arabic.orthography.spacing, Spacing::Space);
    /// assert!(!arabic.orthography.cased);
    /// ```
    pub fn arabic() -> Self {
        // A verb's dependents follow it: the subject at rank 0 and the object
        // at rank 1, so the object comes after the subject -- Arabic's VSO as
        // far as a table of relations can place it. The adjective follows its
        // noun. A relation the table does not name goes before its head, which
        // is where a word that is not a verb's complement stands.
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Amod, UniversalRelation::Det],
            )
            .taking_from(&[(UniversalRelation::Nsubj, uast_core::UPos::Verb)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["الذي".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::ungrouped(),
            inflects: vec![FeatureName::GENDER, FeatureName::NUMBER],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Portuguese: Romance SVO with post-nominal adjectives, gender/number
    /// agreement, pre-verbal negation (`não`), and preposition-article
    /// contractions (`do`, `da`, `no`, `na`, `ao`).
    pub fn portuguese() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: vec![
                SuffixRule::of(
                    &[UPos::Noun, UPos::Adj],
                    &["Number=Plur"],
                    &["r", "z"],
                    "es",
                ),
                SuffixRule::of(&[UPos::Noun, UPos::Adj], &["Number=Plur"], &[], "s"),
            ],
            fusions: vec![
                Fusion::new(&["de", "o"], "do"),
                Fusion::new(&["de", "a"], "da"),
                Fusion::new(&["de", "os"], "dos"),
                Fusion::new(&["de", "as"], "das"),
                Fusion::new(&["em", "o"], "no"),
                Fusion::new(&["em", "a"], "na"),
                Fusion::new(&["em", "os"], "nos"),
                Fusion::new(&["em", "as"], "nas"),
                Fusion::new(&["a", "o"], "ao"),
                Fusion::new(&["a", "a"], "à"),
                Fusion::new(&["a", "os"], "aos"),
                Fusion::new(&["a", "as"], "às"),
            ],
            relatives: vec!["que".to_string(), "quem".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Dutch: West Germanic V2 with common/neuter gender (`de`/`het`),
    /// verb-second main clauses with modal brackets, and verb-final
    /// subordinate clauses.
    pub fn dutch() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Iobj, 4).when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Obj, 5).when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Obl, 5).when_head(&["VerbForm=Inf"]),
            Rule::after(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Cop, 2).when_head(&["Mood=Int"]),
            Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
            // Heavy comparative adjective phrases with an explicit standard
            // follow their head noun.
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 3).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After).verb_second(),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["die".to_string(), "dat".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Polish: West Slavic SVO with three genders, case inflection, overt
    /// copula (`jest` / `był`), pre-verbal negation (`nie`), and no articles.
    pub fn polish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec![
                "który".to_string(),
                "która".to_string(),
                "które".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Ukrainian: East Slavic SVO with three genders, case inflection, zero
    /// present copula (`Predicate::Bare`) with overt past copula (`був`/`була`),
    /// pre-verbal negation (`не`), and no articles.
    pub fn ukrainian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["який".to_string(), "яка".to_string(), "яке".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Turkish: Turkic agglutinative SOV with morphological case (`Nom`/`Acc`),
    /// zero present copula (`Predicate::Bare`), post-predicate copular negation
    /// (`değil`), verbal negation inflection, no grammatical gender, and no
    /// articles.
    pub fn turkish() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 4),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hindi: Indo-Aryan SOV written in Devanagari (uncased, ending in danda `।`)
    /// with overt clause-final copula (`है`/`था`/`थी`), gender/number agreement,
    /// pre-verbal negation (`नहीं`), and no articles.
    pub fn hindi() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 7)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Advmod, 1)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::GENDER, FeatureName::NUMBER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Swedish: North Germanic V2 with common/neuter gender (`en`/`ett`,
    /// suffixed definite nouns `huset`/`hunden`), post-verbal negation (`inte`),
    /// and modal/future auxiliaries (`kan`, `ska`).
    pub fn swedish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Cop, 2).when_head(&["Mood=Int"]),
            Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
            // Heavy comparative adjective phrases with an explicit standard
            // follow their head noun.
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, uast_core::UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["som".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Vietnamese: Austroasiatic isolating SVO with post-nominal adjectives,
    /// pre-verbal negation (`không`), analytic future (`sẽ`), and no inflection
    /// or articles.
    pub fn vietnamese() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Modern Greek: Hellenic SVO in Greek script with three genders, case
    /// inflection (`Nom`/`Acc`/`Gen`), definite articles (`ο`/`η`/`το`),
    /// pre-verbal negation (`δεν`), and overt copula (`είναι`/`ήταν`).
    pub fn greek() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["που".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Czech: West Slavic SVO with three genders, case inflection, overt
    /// copula (`je`/`byl`/`byla`), pre-verbal negation (`ne`), and no articles.
    pub fn czech() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec![
                "který".to_string(),
                "která".to_string(),
                "které".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Finnish: Uralic SVO with case inflection, no grammatical gender, no
    /// articles, pre-verbal negative auxiliary (`ei`), and modal `voi`.
    pub fn finnish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["joka".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Persian (Farsi): Iranian SOV in Perso-Arabic script (uncased, question
    /// mark `؟`) with clause-final copula (`است`/`بود`/`نیست`), no grammatical
    /// gender, and no definite articles.
    pub fn persian() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::ungrouped(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Bengali: Indo-Aryan SOV in Bengali script (uncased, ending in danda `।`)
    /// with zero present copula (`Predicate::Bare`), overt past copula (`ছিল`),
    /// post-verbal negation (`না`), and no grammatical gender or articles.
    pub fn bengali() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::after(UniversalRelation::Advmod, 3).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::NUMBER, FeatureName::TENSE, FeatureName::PERSON],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tamil: Dravidian agglutinative SOV in Tamil script (uncased) with
    /// accusative case (`-ஐ`), zero present copula (`Predicate::Bare`),
    /// post-predicate negation (`இல்லை`), and no articles.
    pub fn tamil() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Thai: Kra-Dai isolating SVO in unspaced Thai script (`LexiconMorphology`)
    /// with post-nominal adjectives, bare adjective predicates, pre-verbal
    /// negation (`ไม่`), analytic future (`จะ`), and polar question particle `ไหม`.
    pub fn thai() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Discourse, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hebrew: Semitic SVO in Hebrew script (uncased) with proclitic definite
    /// prefix `ה-`, zero present copula (`Predicate::Bare`), overt past copula
    /// (`היה`/`הייתה`), post-nominal adjectives, gender/number agreement, and
    /// pre-verbal negation (`לא`).
    pub fn hebrew() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["ש".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Romanian: Eastern Romance SVO with suffixed definite nouns (`casa`,
    /// `câinele`, `cartea`), analytic indefinite articles (`un`/`o`),
    /// post-nominal adjectives, pre-verbal negation (`nu`), and analytic future
    /// (`va`).
    pub fn romanian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["care".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Hungarian: Uralic SVO with accusative `-t` case (`házat`/`könyvet`),
    /// definite article `a`/`az`, indefinite article `egy`, zero 3sg present
    /// copula (`Predicate::Bare`), overt past copula (`volt`), and pre-verbal
    /// negation (`nem`).
    pub fn hungarian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["amely".to_string(), "aki".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::DEFINITE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Norwegian Bokmål: North Germanic VO with suffixed definite nouns
    /// (`huset`/`hunden`), analytic indefinite articles (`en`/`et`), negation
    /// `ikke`, and modal/future auxiliaries (`kan`, `skal`).
    pub fn norwegian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Cop, 2).when_head(&["Mood=Int"]),
            Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
            // Heavy comparative adjective phrases with an explicit standard
            // follow their head noun.
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, uast_core::UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["som".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Danish: North Germanic VO with suffixed definite nouns (`huset`/`hunden`),
    /// analytic indefinite articles (`en`/`et`), negation `ikke`, and
    /// modal/future auxiliaries (`kan`, `vil`).
    pub fn danish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Cop, 2).when_head(&["Mood=Int"]),
            Rule::before(UniversalRelation::Aux, 2).when_head(&["Mood=Int"]),
            // Heavy comparative adjective phrases with an explicit standard
            // follow their head noun.
            Rule::after(UniversalRelation::Amod, 1).when_dependent(UniversalRelation::Obl, &[]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, uast_core::UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["som".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Bulgarian: South Slavic SVO in Cyrillic with suffixed definite nouns
    /// (`къщата`, `кучето`), no nominal case inflection, overt copula (`е`,
    /// `беше`), pre-verbal negation (`не`), and analytic future (`ще`).
    pub fn bulgarian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec![
                "който".to_string(),
                "която".to_string(),
                "което".to_string(),
            ],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Croatian: South Slavic SVO with three genders, case inflection
    /// (`Nom`/`Acc`/`Dat`), overt copula (`je`/`nije`), analytic future (`će`),
    /// and no articles.
    pub fn croatian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: vec![Fusion::new(&["ne", "je"], "nije")],
            relatives: vec!["koji".to_string(), "koja".to_string(), "koje".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Slovak: West Slavic SVO with three genders, case inflection
    /// (`Nom`/`Acc`/`Dat`), overt copula (`je`/`bol`/`bude`), pre-verbal
    /// negation (`nie`), and no articles.
    pub fn slovak() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec![
                "ktorý".to_string(),
                "ktorá".to_string(),
                "ktoré".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Catalan: Western Romance SVO with post-nominal adjectives, definite
    /// (`el`/`la`) and indefinite (`un`/`una`) articles, pre-verbal negation
    /// (`no`), and synthetic future.
    pub fn catalan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["que".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Lithuanian: Baltic SVO with two genders, case inflection (`Nom`/`Acc`/`Dat`),
    /// overt copula (`yra`/`buvo`/`bus`), synthetic future, pre-verbal negation
    /// (`ne`), and no articles.
    pub fn lithuanian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: vec![
                Fusion::new(&["ne", "esu"], "nesu"),
                Fusion::new(&["ne", "yra"], "nėra"),
                Fusion::new(&["ne", "buvo"], "nebuvo"),
                Fusion::new(&["ne", "bus"], "nebus"),
                Fusion::new(&["ne", "matau"], "nematau"),
                Fusion::new(&["ne", "mato"], "nemato"),
                Fusion::new(&["ne", "matė"], "nematė"),
                Fusion::new(&["ne", "matys"], "nematys"),
                Fusion::new(&["ne", "skaitau"], "neskaitau"),
                Fusion::new(&["ne", "skaito"], "neskaito"),
                Fusion::new(&["ne", "skaitė"], "neskaitė"),
                Fusion::new(&["ne", "skaitys"], "neskaitys"),
            ],
            relatives: vec!["kuris".to_string(), "kuri".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Estonian: Finnic Uralic SVO with case inflection, no grammatical gender
    /// or articles, overt copula (`on`/`oli`), and pre-verbal negation (`ei`).
    pub fn estonian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["mis".to_string(), "kes".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Malay: Austronesian SVO with post-nominal adjectives, bare adjectival
    /// predicates (`Predicate::Bare`), pre-verbal negation (`tidak`), modal
    /// `boleh`, and analytic future (`akan`).
    pub fn malay() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["yang".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tagalog: Austronesian verb-initial (VSO, `ClauseOrder::VerbInitial`)
    /// with bare predicate-initial adjectives (`Malaki ang bahay.`), case-marked
    /// determiners (`ang` Nom / `ng` Acc), pre-predicate negation (`hindi`),
    /// and aspectual/future verb morphology.
    pub fn tagalog() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Urdu: Indo-Aryan SOV in Perso-Arabic script (uncased, ending in `۔` / `؟`)
    /// with overt clause-final copula (`ہے`/`تھا`/`تھی`), gender/number
    /// agreement, pre-verbal negation (`نہیں`), and no articles.
    pub fn urdu() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 7)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Advmod, 1)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::GENDER, FeatureName::NUMBER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Georgian: Kartvelian SOV in Georgian Mkhedruli script (uncased) with
    /// case inflection (`Nom`/`Dat` direct object), no grammatical gender or
    /// articles, and pre-verbal negation (`არ`).
    pub fn georgian() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat {
                decimal_separator: ',',
                grouping_separator: Some('\u{00a0}'),
                grouping_digits: 3,
            },
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Armenian: Indo-European (Armenian branch) in Armenian script (ending in
    /// Armenian full stop `։`) with suffixed definite nouns (`տունը`, `շունը`),
    /// no grammatical gender, overt copula (`է`/`էր`), and pre-verbal negation (`չ`).
    pub fn armenian() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kazakh: Turkic SOV in Cyrillic with accusative case (`үйді`), zero
    /// present copula (`Predicate::Bare`), post-predicate copular negation
    /// (`емес`), no grammatical gender, and no articles.
    pub fn kazakh() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Uzbek: Turkic SOV in Latin script with accusative `-ni` (`uyni`), zero
    /// present copula (`Predicate::Bare`), post-predicate copular negation
    /// (`emas`), no grammatical gender, and no articles.
    pub fn uzbek() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Det, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Slovenian: South Slavic SVO with three genders, case inflection
    /// (`Nom`/`Acc`/`Dat`), overt copula (`je`/`ni` via `ne + je` fusion),
    /// analytic future (`bo`), and no articles.
    pub fn slovenian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: vec![Fusion::new(&["ne", "je"], "ni")],
            relatives: vec![
                "kateri".to_string(),
                "katera".to_string(),
                "katero".to_string(),
            ],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Latvian: Baltic SVO with two genders, case inflection (`Nom`/`Acc`/`Dat`),
    /// overt copula (`ir`/`bija`/`būs`), synthetic future, pre-verbal negation
    /// (`ne` / `nav`), and no articles.
    pub fn latvian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: vec![
                Fusion::new(&["ne", "ir"], "nav"),
                Fusion::new(&["ne", "bija"], "nebija"),
                Fusion::new(&["ne", "būs"], "nebūs"),
                Fusion::new(&["ne", "redz"], "neredz"),
                Fusion::new(&["ne", "redzēja"], "neredzēja"),
                Fusion::new(&["ne", "redzēs"], "neredzēs"),
                Fusion::new(&["ne", "lasa"], "nelasa"),
                Fusion::new(&["ne", "lasīja"], "nelasīja"),
                Fusion::new(&["ne", "lasīs"], "nelasīs"),
            ],
            relatives: vec!["kurš".to_string(), "kura".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Icelandic: North Germanic VO with three genders, case inflection,
    /// suffixed definite nouns (`húsið`, `hundurinn`), post-verbal negation
    /// (`ekki`), and analytic future (`mun`).
    pub fn icelandic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Cop, 9).only(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["sem".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
                (UniversalRelation::Iobj, feature("Case=Dat")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::DEFINITE,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Welsh: Celtic verb-initial (VSO, `ClauseOrder::VerbInitial`) with
    /// definite article `y`, post-nominal adjectives, overt VSO copula
    /// (`mae`/`roedd`), and inflected verbs (`gwêl`/`gwelodd`).
    pub fn welsh() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 0).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 2),
            Rule::before(UniversalRelation::Nsubj, 3).when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::NUMBER, FeatureName::TENSE, FeatureName::MOOD],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Esperanto: constructed international auxiliary language with regular
    /// SVO order, definite article `la`, accusative `-n`, tense/mood endings
    /// (`-as`/`-is`/`-os`/`-u`), pre-verbal negation `ne`, relative `kiu`,
    /// and analytic passive (`estas -ata de`).
    pub fn esperanto() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 1).only(&["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 1)
                .when_dependent(UniversalRelation::Det, &["PronType=Int"]),
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
            Rule::after(UniversalRelation::Iobj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["kiu".to_string(), "kiun".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::VOICE,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Afrikaans: West Germanic SVO with invariant definite (`die`) and
    /// indefinite (`'n`) articles, uninflected verbs, analytic future (`sal`),
    /// modal `kan`, and negation `nie`.
    pub fn afrikaans() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Obj, 9).when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Inf"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head(&["VerbForm=Part"]),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After).verb_second(),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["wat".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat {
                decimal_separator: ',',
                grouping_separator: Some('\u{00a0}'),
                grouping_digits: 3,
            },
            inflects: vec![
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Belarusian: East Slavic SVO with Cyrillic script, bare present copula,
    /// gender/number/case inflection, and pre-verbal negation `не`.
    pub fn belarusian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["які".to_string(), "якая".to_string(), "якое".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced()
                .absorbing_period_after_quoted_terminal()
                .separating_subordinate_clauses_with_comma(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Macedonian: South Slavic SVO with Cyrillic script, suffixed definite
    /// articles (`-от`/`-та`/`-то`/`-те`), analytic future `ќе`, and overt
    /// present copula `е`/`се`.
    pub fn macedonian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["кој".to_string(), "која".to_string(), "кое".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::DEFINITE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Serbian (Cyrillic): South Slavic SVO with overt present copula `је`/`су`,
    /// fused negative copula `није`/`нису`, and gender/number/case inflection.
    pub fn serbian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Advmod, 5).only(&["PronType=Neg"]),
            Rule::before(UniversalRelation::Advmod, 9).only(&["Degree=Sup"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: vec![
                Fusion::new(&["не", "је"], "није"),
                Fusion::new(&["не", "су"], "нису"),
            ],
            relatives: vec!["који".to_string(), "која".to_string(), "које".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Albanian: Indo-European SVO with suffixed definite nouns (`shtëpia`,
    /// `qeni`, `shtëpinë`), post-nominal linking adjectives (`i madh`,
    /// `e madhe`), and pre-verbal negation `nuk`.
    pub fn albanian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Obj, 0).only(&["PronType=Rel"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["që".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::DEFINITE,
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::GENDER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Irish: Goidelic Celtic VSO (`Tá an teach mór.`, `Feiceann an madra an teach.`)
    /// with definite article `an`, post-nominal adjectives, fused negative
    /// copula `níl`, and pre-verbal `ní` with lenited verb forms.
    pub fn irish() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 1),
            Rule::before(UniversalRelation::Aux, 1),
            Rule::before(UniversalRelation::Nsubj, 2).when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: vec![Fusion::new(&["ní", "tá"], "níl")],
            relatives: vec!["a".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::MOOD, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Basque: Ergative-absolutive SOV language isolate (`Etxea handia da.`,
    /// `Txakurrak etxea dakusa.`) with suffixed definite `-a`/`-ak`.
    pub fn basque() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Abs")),
                (UniversalRelation::Obj, feature("Case=Abs")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::DEFINITE,
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Azerbaijani: Oghuz Turkic SOV with Latin script, agglutinative case,
    /// bare present copula (`Ev böyük.`, `Ev böyük deyil.`), and synthetic
    /// present/past/future verbs (`görür`/`gördü`/`görəcək`).
    pub fn azerbaijani() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced().absorbing_period_after_quoted_terminal(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::MOOD,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Telugu: Dravidian SOV in Telugu script with bare nominal/adjectival
    /// present predicates (`ఇల్లు పెద్దది.`), accusative `-ని`, and
    /// gender/number verb agreement.
    pub fn telugu() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER, FeatureName::NUMBER], &[])
                .taking_from(&[
                    (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                    (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                    (UniversalRelation::Nsubj, uast_core::UPos::Aux),
                ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Marathi: Indo-Aryan SOV in Devanagari script with 3-gender agreement
    /// (`घर मोठे आहे.`, `कुत्रा घर पाहतो.`) and overt copula `आहे`/`होते`.
    pub fn marathi() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Adj),
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Amharic: Ethiopic Semitic SOV in Ge'ez script ending in `።`, with
    /// suffixed definite articles (`ቤቱ`, `ውሻው`), accusative `-ን` (`ቤቱን`),
    /// and overt copula `ነው`/`ነበር`.
    pub fn amharic() -> Self {
        let rules = vec![
            Rule::before(UniversalRelation::Nsubj, 1),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Obl, 3),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 2),
            Rule::after(UniversalRelation::Aux, 2),
            Rule::after(UniversalRelation::Case, 0),
            Rule::after(UniversalRelation::Punct, 10),
        ];
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NUMBER], &[]).taking_from(&[
                (UniversalRelation::Nsubj, uast_core::UPos::Verb),
                (UniversalRelation::Nsubj, uast_core::UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::DEFINITE,
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Gujarati: Indo-Aryan SOV in Gujarati script (uncased), 3-gender
    /// agreement (`Masc`/`Fem`/`Neut`), clause-final copula (`છે`) with fused
    /// negative copula (`નથી`).
    pub fn gujarati() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Verb),
                (UniversalRelation::Nsubj, UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Punjabi: Indo-Aryan SOV in Gurmukhi script (uncased, ending in danda `।`),
    /// 2-gender agreement (`Masc`/`Fem`), clause-final copula (`ਹੈ`/`ਸੀ`), and
    /// pre-copular negation (`ਨਹੀਂ`).
    pub fn punjabi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Verb),
                (UniversalRelation::Nsubj, UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Malayalam: Dravidian agglutinative SOV in Malayalam script (uncased),
    /// accusative case (`-നെ`/`-യെ`/`-ത്തെ`), non-agreeing synthetic tense
    /// verbs, and clause-final copula (`ആണ്`) with fused negative (`അല്ല`).
    pub fn malayalam() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kannada: Dravidian agglutinative SOV in Kannada script (uncased),
    /// accusative case (`-ಅನ್ನು`), clause-final copula (`ಇದೆ`) with fused
    /// negative (`ಅಲ್ಲ`).
    pub fn kannada() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Nepali: Indo-Aryan SOV in Devanagari script (uncased, ending in danda
    /// `।`), split-ergative `-ले` (`Case=Erg`) on past transitive subjects,
    /// clause-final copula (`छ`/`थियो`) with fused negative (`छैन`).
    pub fn nepali() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Nom")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Sinhala: Insular Indo-Aryan SOV in Sinhala script (uncased) with
    /// non-agreeing synthetic tense verbs and clause-final copula (`වේ`).
    pub fn sinhala() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Burmese: Sino-Tibetan SOV in unspaced Myanmar script (`LexiconMorphology`),
    /// ending in Myanmar section mark `။`, with clause-final tense copula (`တယ်`).
    pub fn burmese() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Khmer: Austroasiatic analytic SVO in unspaced Khmer script
    /// (`LexiconMorphology`), ending in Khmer khan `។`, with bare adjective
    /// predicates, post-nominal adjectives, analytic future (`នឹង`), and
    /// modal (`អាច`).
    pub fn khmer() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 8),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lao: Kra-Dai analytic SVO in unspaced Lao script (`LexiconMorphology`),
    /// with bare adjective predicates, post-nominal adjectives, pre-verbal
    /// negation (`ບໍ່`), and analytic future (`ຈະ`).
    pub fn lao() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 8),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hausa: Afroasiatic (Chadic) SVO in Latin script with gender-agreeing
    /// clause-final copula (`ne`/`ce`) and pre-verbal future auxiliary (`zai`).
    pub fn hausa() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Aux, 8),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER, FeatureName::NUMBER], &[])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Aux)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::VERB_FORM,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Yoruba: Niger-Congo isolating SVO in tone-marked Latin script with
    /// pre-verbal negation (`kò`), future (`yóò`), modal (`lè`), and copula (`jẹ́`).
    pub fn yoruba() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 8),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Igbo: Niger-Congo SVO in subdot-marked Latin script with copula (`bụ`)
    /// and synthetic `-rụ` past tense (`hụrụ`, `gụrụ`).
    pub fn igbo() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Zulu: Bantu (Niger-Congo) agglutinative SVO in Latin script with bare
    /// noun-class adjectival predicates (`Indlu inkulu.`) and synthetic tense
    /// prefixes (`ibona`/`ibonile`/`izobona`).
    pub fn zulu() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Somali: Cushitic (Afroasiatic) SOV in Latin script with suffixed
    /// definiteness (`guriga`, `eyga`), gender-agreeing clause-final copula
    /// (`yahay`/`tahay`), and synthetic present/past verbs.
    pub fn somali() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[FeatureName::GENDER, FeatureName::NUMBER], &[])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Aux)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::DEFINITE,
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Mongolian: Mongolic SOV in Cyrillic script with bare adjectival
    /// predicates (`Байшин том.`), post-predicate negation (`биш`), accusative
    /// objects (`байшинг`), and synthetic present/past verbs.
    pub fn mongolian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kyrgyz: Turkic SOV in Cyrillic script with bare adjectival predicates
    /// (`Үй чоң.`), post-predicate negation (`эмес`), accusative objects
    /// (`үйдү`, `китепти`), and synthetic tense verbs.
    pub fn kyrgyz() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::PERSON],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tajik: Western Iranian SOV in Cyrillic script with accusative `-ро`
    /// (`хонаро`, `китобро`), clause-final copula (`аст`/`буд`) with fused
    /// negative copula (`нест`), and synthetic present/past verbs.
    pub fn tajik() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Pashto: Eastern Iranian SOV in Perso-Arabic script (uncased, ending in
    /// `۔` / `؟`) with 2-gender agreement (`Masc`/`Fem`) and clause-final
    /// copula (`دی`/`ده`).
    pub fn pashto() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Odia: Indo-Aryan SOV in Odia script (uncased, ending in danda `।`) with
    /// clause-final copula (`ଅଟେ`/`ଥିଲା`), fused negative copula (`ନୁହେଁ`), and
    /// synthetic present/past/future verbs.
    pub fn odia() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::NUMBER,
                FeatureName::TENSE,
                FeatureName::PERSON,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Cebuano: Austronesian (Visayan) VSO in Latin script with bare
    /// adjectival predicates (`Dako ang balay.`), pre-predicate negation
    /// (`dili`), and topic/object case determiners (`ang`/`sa`).
    pub fn cebuano() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Javanese: Austronesian SVO in Latin script with bare adjectival
    /// predicates (`Omah gedhe.`), pre-predicate negation (`ora`), future
    /// auxiliary (`bakal`), and modal (`bisa`).
    pub fn javanese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 6),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sundanese: Austronesian SVO in Latin script with bare adjectival
    /// predicates (`Imah gedé.`), pre-predicate negation (`teu`), future
    /// auxiliary (`bakal`), and modal (`tiasa`).
    pub fn sundanese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 6),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Malagasy: Austronesian **VOS** (Verb-Object-Subject) in Latin script
    /// with definite article (`ny`), bare adjectival predicates
    /// (`Lehibe ny trano.`), pre-predicate negation (`tsy`), and synthetic
    /// present/past/future verbs (`mahita`/`nahita`/`hahita`).
    pub fn malagasy() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Obj, 0),
            Rule::after(UniversalRelation::Nsubj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Maori: Polynesian VSO in Latin script with macrons (`ā ē ī ō ū`),
    /// definite article (`te`), bare adjectival predicates (`Nui te whare.`),
    /// pre-predicate negation (`kāore`), and future TAM marker (`ka`).
    pub fn maori() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 3),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Quechua: Andean SOV in Latin script with suffixed accusative `-ta`
    /// (`wasita`, `liwruta`), bare present adjectival predicates (`Wasi hatun.`),
    /// and synthetic present/past/future verbs (`rikun`/`rikurqan`/`rikunqa`).
    pub fn quechua() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Guarani: Tupian SVO in Latin script with nasal diacritics, bare
    /// adjectival predicates (`Óga tuicha.`), and synthetic tense suffixes
    /// (`ohecha`/`ohechava'ekue`/`ohecháta`).
    pub fn guarani() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Haitian Creole: French-based Creole SVO with post-nominal definite
    /// determiner (`kay la`), bare adjectival predicates (`Kay la gwo.`),
    /// pre-verbal negation (`pa`), future (`pral`), and modal (`ka`).
    pub fn haitian_creole() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Det, 2),
            Rule::before(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Aux, 6),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Kinyarwanda: Bantu SVO in Latin script with copula `ni` / fused
    /// negative copula `si` (`Inzu ni nini.` / `Inzu si nini.`) and
    /// synthetic tense-prefixed verbs (`ibona`/`yabonye`/`izabona`).
    pub fn kinyarwanda() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Shona: Bantu SVO in Latin script with bare adjectival predicates
    /// (`Imba huru.`) and synthetic tense-prefixed verbs
    /// (`inoona`/`yakaona`/`ichaona`).
    pub fn shona() -> Self {
        let mut rules = vec![Rule::after(UniversalRelation::Amod, 1)];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kurdish (Kurmanji): Western Iranian SOV in Latin script with
    /// clause-final copula (`e`/`bû`), fused negative copula (`nîne`),
    /// and synthetic present/past verbs (`dibîne`/`dît`, `dixwîne`/`xwend`).
    pub fn kurdish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Turkmen: Turkic SOV in Latin script with bare adjectival predicates
    /// (`Öý uly.`), post-predicate negation (`däl`), and accusative `-i`/`-y`.
    pub fn turkmen() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tatar: Turkic SOV in Cyrillic script with bare adjectival predicates
    /// (`Өй зур.`), post-predicate negation (`түгел`), and accusative `-не`/`-ны`.
    pub fn tatar() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Maltese: Semitic SVO in Latin script (`ħ`/`ċ`/`ġ`/`ż`) with bare
    /// adjectival predicates (`Dar kbira.`), pre-predicate negation (`mhux`),
    /// and synthetic present/past verbs (`jara`/`ra`).
    pub fn maltese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Samoan: Polynesian VSO in Latin script with definite article (`le`),
    /// bare adjectival predicates (`Tele le fale.`), and pre-predicate
    /// negation (`lē`).
    pub fn samoan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Tongan: Polynesian VSO in Latin script with macrons and fakauʻa,
    /// definite article (`he`), bare adjectival predicates (`Lahi he fale.`),
    /// and pre-predicate negation (`ʻikai`).
    pub fn tongan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Fijian: Austronesian **VOS** (Verb-Object-Subject) in Latin script with
    /// definite article (`na`), bare adjectival predicates (`Levu na vale.`),
    /// and pre-predicate negation (`sega`).
    pub fn fijian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Obj, 0),
            Rule::after(UniversalRelation::Nsubj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Chichewa: Bantu SVO in Latin script with bare adjectival predicates
    /// (`Nyumba yaikulu.`) and synthetic tense-prefixed verbs
    /// (`amaona`/`anaona`/`adzaona`).
    pub fn chichewa() -> Self {
        let mut rules = vec![Rule::after(UniversalRelation::Amod, 1)];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lingala: Bantu SVO in Latin script with copula `ezali` (`Ndako ezali
    /// monene.`) and synthetic tense verbs (`amoni`/`amonaki`/`akomona`).
    pub fn lingala() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Oromo: Cushitic SOV in Latin script with clause-final copula `dha`,
    /// fused negative copula `miti` (`Mana guddaa miti.`), and synthetic
    /// present/past verbs (`arga`/`arge`).
    pub fn oromo() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Wolof: Niger-Congo SVO in Latin script with post-nominal definite
    /// determiner (`kër gi`), bare adjectival predicates (`Kër gi mag.`), and
    /// pre-predicate negation (`du`).
    pub fn wolof() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Det, 2),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: Vec::new(),
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Sardinian: Romance SVO in Latin script with distinctive Latin-derived
    /// articles (`su`/`sa`), postnominal agreeing adjectives (`mannu`/`manna`),
    /// verbal copula (`est`/`fit`), and pre-predicate negation (`no`).
    pub fn sardinian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// West Frisian: West Germanic SVO in Latin script with common/neuter
    /// definite articles (`de`/`it`), verbal copula (`is`/`wie`), and negation (`net`).
    pub fn west_frisian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Faroese: North Germanic SVO in Latin script (`ð`/`ø`/`ú`/`í`) with
    /// three-gender adjectival agreement, `Nom`/`Acc` case, verbal copula (`er`/`var`),
    /// and negation (`ikki`).
    pub fn faroese() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::GENDER, FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Occitan: Romance SVO in Latin script with definite articles (`lo`/`la`,
    /// eliding to `l'ostal`/`l'enfant`), postnominal adjectives, verbal copula
    /// (`es`/`èra`/`serà`), and post-verbal negation (`pas`).
    pub fn occitan() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: vec![
                Fusion::new(&["lo", "ostal"], "l'ostal"),
                Fusion::new(&["lo", "enfant"], "l'enfant"),
            ],
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Breton: Brythonic Celtic SVO in Latin script with postnominal adjectives,
    /// verbal copula (`zo`/`oa`/`vo`), and post-verbal negation (`ket`).
    pub fn breton() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Bashkir: Turkic SOV in Cyrillic script (`ҙ`/`ҫ`/`ҡ`/`ғ`/`һ`/`ө`/`ү`)
    /// with bare adjectival predicates (`Өй ҙур.`), post-predicate negation
    /// (`түгел`), and accusative `-ҙө`/`-ты`.
    pub fn bashkir() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Chuvash: Oghur Turkic SOV in Cyrillic script (`ӑ`/`ӗ`/`ҫ`/`ӳ`) with bare
    /// adjectival predicates (`Пӳрт пысӑк.`), post-predicate negation (`мар`),
    /// and accusative `-е`/`-не`.
    pub fn chuvash() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 1).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Luganda (Ganda): Bantu SVO in Latin script with bare adjectival
    /// predicates (`Ennyumba nnene.`), postnominal adjectives, pre-predicate
    /// negation (`si`), and subject noun-class agreement on verbs
    /// (`Embwa eraba ennyumba.`, `Omwana alaba ennyumba.`).
    pub fn luganda() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Verb)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::NOUN_CLASS],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kalaallisut (Greenlandic): Eskimo-Aleut SOV in Latin script with
    /// ergative/relative subjects on transitive verbs (`Qimmip illu takuaa.`),
    /// absolutive subjects on bare stative predicates (`Illu angivoq.`), and
    /// polysynthetic suffixal negation (`anginngilaq`, `takunngilaa`).
    pub fn kalaallisut() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Abs")),
                (UniversalRelation::Obj, feature("Case=Abs")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Aymara: Aymaran SOV in Latin script with bare predicates (`Uta jach'a.`),
    /// pre-predicate negation (`janiw`), and synthetic tense suffixes
    /// (`uñji`/`uñjäna`/`uñjani`).
    pub fn aymara() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Scottish Gaelic: Goidelic Celtic VSO in Latin script with `tha`/`chan eil`
    /// bipartite negative copula (`Tha an taigh mòr.`, `Chan eil an taigh mòr.`),
    /// dependent verbal negation (`Chì an cù an taigh.`, `Chan fhaic an cù an taigh.`),
    /// definite article `an`, and postnominal adjectives.
    pub fn scottish_gaelic() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 1),
            Rule::before(UniversalRelation::Aux, 1),
            Rule::before(UniversalRelation::Nsubj, 2).when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["a".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Galician: Western Romance SVO in Latin script with gender-agreeing
    /// definite articles (`o`/`a`), verbal copula (`é`/`era`/`será`),
    /// pre-verbal negation (`non`), and postnominal adjectives.
    pub fn galician() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["que".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Northern Sámi: Uralic SVO in Latin script with connegative copula
    /// negation (`Viessu lea stuoris.`, `Viessu ii leat stuoris.`) and
    /// nominative/accusative consonant gradation (`Beana oaidná viesu.`).
    pub fn northern_sami() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kabyle (Taqbaylit): Berber (Afro-Asiatic) SVO in Latin script with bare
    /// stative predicates (`Axxam meqqer.`), pre-predicate negation (`ur`),
    /// postnominal adjectives, and prefixed verbal conjugation (`Aqjun iwala
    /// axxam.`, `Aqrur yeqqar adlis.`).
    pub fn kabyle() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kikuyu (Gĩkũyũ): Bantu SVO in Latin script with `nĩ` copula / fused
    /// negative copula `ti` (`Nyũmba nĩ nene.`, `Nyũmba ti nene.`), postnominal
    /// adjectives, and subject noun-class agreement (`Ngui yonaga nyũmba.`,
    /// `Mwana onaga nyũmba.`).
    pub fn kikuyu() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Verb)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::TENSE,
                FeatureName::NOUN_CLASS,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Akan (Twi): Kwa (Niger-Congo) SVO in Latin script with `yɛ` copula /
    /// fused negative `nyɛ` (`Ofie yɛ kɛse.`, `Ofie nyɛ kɛse.`), synthetic
    /// nasal verbal negation (`Ɔkraman hu ofie.`, `Ɔkraman nhu ofie.`), and
    /// postnominal adjectives.
    pub fn akan() -> Self {
        let mut rules = vec![Rule::after(UniversalRelation::Amod, 1)];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Ewe (Eʋegbe): Kwa (Niger-Congo) SVO in Latin script with postposed
    /// definite article `la` (`Aƒe la lolo.`, `Avu la kpɔa aƒe la.`),
    /// postnominal adjectives before `la`, and synthetic `me-` negation
    /// (`Aƒe la melolo.`).
    pub fn ewe() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Det, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Yakut (Sakha): Siberian Turkic SOV in Cyrillic script with bare
    /// adjectival predicates (`Дьиэ улахан.`), post-predicate negation
    /// (`Дьиэ улахан буолбатах.`), accusative `-ни` (`Ыт дьиэни көрөр.`),
    /// and synthetic negative verbs (`Ыт дьиэни көрбөт.`).
    pub fn yakut() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ossetian (Ирон): Northeastern Iranian SOV in Cyrillic script (`ӕ`)
    /// with `у` / fused negative `нӕу` copula (`Хӕдзар стыр у.`, `Хӕдзар стыр нӕу.`)
    /// and pre-verbal negation `нӕ` (`Куыдз хӕдзар нӕ уыны.`).
    pub fn ossetian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Yiddish (ייִדיש): Germanic SVO in Hebrew script (uncased) with
    /// gender-and-case-agreeing definite articles (`דער`/`דעם`/`דאָס`/`די`),
    /// verbal copula (`איז`), and post-verbal negation (`נישט`).
    pub fn yiddish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::CASE],
                &[UniversalRelation::Det],
            ),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["וואָס".to_string()],
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                spacing: Spacing::Space,
                cased: false,
                absorbs_period_after_quoted_terminal: false,
                separates_subordinate_clauses_with_comma: false,
                word_separator: None,
            },
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::GENDER, FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Romansh (Rumantsch): Rhaeto-Romance SVO in Latin script with gender-agreeing
    /// articles (`il`/`la`) and adjectives (`grond`/`gronda`), copula `è`, and
    /// post-verbal negation (`betg`).
    pub fn romansh() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["che".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Corsican (Corsu): Italo-Dalmatian Romance SVO in Latin script with
    /// gender-agreeing articles (`u`/`a`), copula `hè`, and pre-verbal negation (`ùn`).
    pub fn corsican() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["chì".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Manx (Gaelg): Goidelic Celtic VSO in Latin script with `ta`/`cha nel`
    /// bipartite negative copula, definite article `yn`, and postnominal adjectives.
    pub fn manx() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 1),
            Rule::before(UniversalRelation::Aux, 1),
            Rule::before(UniversalRelation::Nsubj, 2).when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["ny".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Cornish (Kernewek): Brythonic Celtic SVO in Latin script with definite
    /// article `an`, copula `yw`, pre-verbal negation `nyns`, and postnominal adjectives.
    pub fn cornish() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: vec!["a".to_string()],
            case: Vec::new(),
            null_subject: NullSubject::when(&["Mood=Imp"]),
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Mari (Марий йылме): Uralic SOV in Cyrillic script (`ӧ`/`ӱ`) with bare
    /// adjectival predicates (`Пӧрт кугу.`), post-predicate negation (`огыл`),
    /// and accusative `-ым` (`Пий пӧртым ужеш.`).
    pub fn mari() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Udmurt (Удмурт кыл): Permic Uralic SOV in Cyrillic script (`ӥ`/`ӧ`/`ӟ`)
    /// with bare adjectival predicates (`Корка бадӟым.`), post-predicate
    /// negation (`ӧвӧл`), and accusative `-ез` (`Пуны коркаез адӟе.`).
    pub fn udmurt() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Komi (Коми кыв): Permic Uralic SVO in Cyrillic script (`і`/`ӧ`) with
    /// bare adjectival predicates (`Керка ыджыд.`), pre-predicate negation
    /// (`абу`), and prenominal adjectives (`Пон аддзӧ керка.`).
    pub fn komi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Buryat (Буряад хэлэн): Mongolic SOV in Cyrillic script (`ү`/`ө`/`һ`)
    /// with bare adjectival predicates (`Гэр томо.`), post-predicate negation
    /// (`бэшэ`), and prenominal adjectives (`Нохой гэр харана.`).
    pub fn buryat() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Fula (Fulfulde): Atlantic (Niger-Congo) SVO in Latin script with bare
    /// adjectival predicates (`Suudu mawndu.`), pre-predicate negation
    /// (`wonaa`), and postnominal adjectives (`Rawaandu yiyii suudu.`).
    pub fn fula() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::NUMBER, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Nahuatl (Nāhuatl): Uto-Aztecan SVO in Latin script with bare adjectival
    /// predicates (`Kalli weyi.`), pre-predicate negation (`amo`), and
    /// object-prefixed transitive verbs (`Chichi kitta kalli.`, `Konetl kipowa amoxtli.`).
    pub fn nahuatl() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Asturian (Asturianu): Ibero-Romance SVO with `el`/`la`, `ye`/`yera`,
    /// postnominal adjectives, and preverbal `nun` negation.
    pub fn asturian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::NUMBER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Upper Sorbian (Hornjoserbšćina): West Slavic SVO without articles, with
    /// fused negated copula `njeje` and accusative case marking (`chěža`/`chěžu`).
    pub fn upper_sorbian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Tetum (Tetun): Austronesian SVO of Timor-Leste with bare adjectival
    /// predicates (`Uma boot.`), postnominal adjectives, and pre-predicate `la`.
    pub fn tetum() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Bemba (Ichibemba): Bantu SVO with noun-class subject concord (`Imbwa
    /// imona iŋanda.`, `Umwana abelenga icitabo.`) and `te` predicate negation.
    pub fn bemba() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[UniversalRelation::Amod])
                .taking_from(&[
                    (UniversalRelation::Nsubj, UPos::Verb),
                    (UniversalRelation::Nsubj, UPos::Adj),
                ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::NOUN_CLASS, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tumbuka (Chitumbuka): Bantu SVO with noun-class verbal concord
    /// (`Ntcheŵe yikuwona nyumba.`, `Mwana wakuŵazga buku.`) and post-predicate
    /// `yayi` negation (`Nyumba njikuru yayi.`).
    pub fn tumbuka() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[UniversalRelation::Amod])
                .taking_from(&[
                    (UniversalRelation::Nsubj, UPos::Verb),
                    (UniversalRelation::Nsubj, UPos::Adj),
                ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::NOUN_CLASS, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Uyghur (ئۇيغۇرچە): Turkic SOV in Arabic script with `-نى` accusative
    /// marking, bare adjectival predicates with post-predicate `ئەمەس`, and
    /// synthetic verbal negation (`كۆرمەيدۇ`).
    pub fn uyghur() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Chechen (Нохчийн мотт): Nakh-Dagestanian Cyrillic SOV with ergative
    /// transitive subjects (`Беро книга йоьшу.`), dative experiencer on `see`
    /// (`Жӏаьлина цӏа го.`), and copula `ду` / negated `дац`.
    pub fn chechen() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Cop, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Abs")),
                (UniversalRelation::Obj, feature("Case=Abs")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Abkhaz (Аԥсуа бызшәа): Northwest Caucasian Cyrillic SOV with synthetic
    /// stative/verbal negation (`Аҩны дууп.` / `Аҩны дуӡам.`, `Ала аҩны абоит.`
    /// / `Ала аҩны абом.`).
    pub fn abkhaz() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tuvan (Тыва дыл): Siberian Turkic Cyrillic SOV with `-ны` accusative,
    /// bare adjectival predicates with post-predicate `эвес`, and synthetic
    /// verbal negation (`көрбес`).
    pub fn tuvan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Erzya (Эрзянь кель): Mordvinic Uralic Cyrillic SVO with suffixal
    /// definite declension (`кудось` Nom Def / `кудонть` Acc Def), bare
    /// adjectival predicates, and pre-predicate `аволь` negation.
    pub fn erzya() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::DEFINITE, FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Aragonese (Aragonés): Ibero-Romance SVO with `o`/`a`, `ye`/`yera`,
    /// postnominal adjectives, and preverbal `no`.
    pub fn aragonese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::NUMBER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Sicilian (Sicilianu): Italo-Dalmatian Romance SVO with `u`/`a`,
    /// `è`/`era`, postnominal adjectives, and preverbal `nun`.
    pub fn sicilian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::NUMBER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Lower Sorbian (Dolnoserbšćina): West Slavic SVO without articles, with
    /// fused negated copula `njejo` and accusative marking (`wjaža`/`wjažu`).
    pub fn lower_sorbian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kashubian (Kaszëbsczi): West Slavic SVO without articles, with `je`,
    /// `nie`, and accusative marking (`ksążka`/`ksążkã`).
    pub fn kashubian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::NUMBER, FeatureName::CASE],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::NUMBER,
                FeatureName::CASE,
                FeatureName::TENSE,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Karelian (Karjalan kieli): Finnic Uralic SVO with copula `on` /
    /// connegative `ei ole` and partitive/accusative object marking.
    pub fn karelian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Moksha (Мокшень кяль): Mordvinic Uralic Cyrillic SVO with suffixal
    /// definite declension (`кудсь` Nom Def / `кудть` Acc Def) and `аф` negation.
    pub fn moksha() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::DEFINITE, FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kalmyk (Хальмг келн): Mongolic Cyrillic SOV with bare adjectival
    /// predicates (`Гер ик.`) and post-predicate `биш` negation (`Гер ик биш.`).
    pub fn kalmyk() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Southern Altai (Алтай тил): Turkic Cyrillic SOV with `-ны` accusative,
    /// bare adjectival predicates with post-predicate `эмес`, and synthetic
    /// verbal negation (`кӧрбӧйт`).
    pub fn southern_altai() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sango (Yângâ tî sängö): Ubangian Niger-Congo SVO with copula `ayeke`
    /// and clause-final `pepe` negation (`Da ayeke kota pepe.`).
    pub fn sango() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Waray (Winaray): Philippine Austronesian VSO with nominative `an` /
    /// oblique-accusative `han` markers and pre-predicate `diri` negation.
    pub fn waray() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Venetian (Vèneto): Venetan Romance SVO with gendered definite articles
    /// (`el`/`la`), `xe` copula, and pre-verbal `no`.
    pub fn venetian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Walloon (Walon): Oïl Romance SVO with definite article `li`, copula
    /// `est`, and post-verbal `nén` negation (`Li måjhon est nén grande.`).
    pub fn walloon() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Silesian (Ślōnskŏ gŏdka): West Slavic SVO with `je` copula, pre-verbal
    /// `niy`, gender agreement, and accusative objects (`Pies widzi chałpã.`).
    pub fn silesian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Rusyn (Русиньскый язык): East Slavic Cyrillic SVO with `є` copula,
    /// pre-verbal `не`, gender agreement, and accusative objects (`Пес видить хыжу.`).
    pub fn rusyn() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Avar (Авар мацӏ): Nakh-Dagestanian Cyrillic SOV with clause-final
    /// copula `буго` / negative `гьечӏо` and ergative/experiencer alignment.
    pub fn avar() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Cop, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Nom")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Lezghian (Лезги чӏал): Nakh-Dagestanian Cyrillic SOV with clause-final
    /// copula `я` / negative `туш` and ergative/dative-experiencer alignment.
    pub fn lezghian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Cop, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Nom")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Ingush (Гӏалгӏай мотт): Nakh-Dagestanian Cyrillic SOV with clause-final
    /// copula `да` / negative `дац` and ergative/dative-experiencer alignment.
    pub fn ingush() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Cop, 9),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Nom")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Karakalpak (Qaraqalpaq tili): Kipchak Turkic Latin SOV with bare
    /// predicates, post-predicate `emes`, and synthetic verbal negation.
    pub fn karakalpak() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Gagauz (Gagauz dili): Oghuz Turkic Latin SOV with bare predicates,
    /// post-predicate `diil`, and synthetic verbal negation (`görmez`).
    pub fn gagauz() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Dhivehi / Maldivian (ދިވެހި): Indo-Aryan Thaana-script SOV with bare
    /// nominal/adjectival predicates and post-predicate `ނޫން` negation.
    pub fn dhivehi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Inuktitut (ᐃᓄᒃᑎᑐᑦ): Eskimo-Aleut Canadian Aboriginal Syllabics SOV with
    /// synthetic negated predicates (`ᐊᖏᔪᖅ`/`ᐊᖏᙱᑦᑐᖅ`) and modalis objects.
    pub fn inuktitut() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Syriac (ܣܘܪܝܝܐ): Semitic Syriac-script SVO with bare nominal/adjectival
    /// predicates and pre-predicate `ܠܐ` negation (`ܒܝܬܐ ܠܐ ܪܒܐ.`).
    pub fn syriac() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Neapolitan (Napulitano): Italo-Dalmatian Romance SVO with gendered
    /// definite articles (`o`/`a`), `è` copula, and pre-verbal `nun`.
    pub fn neapolitan() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Sranan Tongo: English-based Surinamese Creole SVO with definite article
    /// `a`, bare adjectival predicates (`A oso bigi.`), and pre-predicate `no`.
    pub fn sranan_tongo() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Krio: Sierra Leonean English-based Creole SVO with definite article `di`,
    /// bare adjectival predicates (`Di os big.`), and pre-predicate `no`.
    pub fn krio() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Minangkabau (Baso Minangkabau): Malayic Austronesian SVO with bare
    /// adjectival predicates (`Rumah gadang.`) and pre-predicate `indak`.
    pub fn minangkabau() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Achinese / Acehnese (Basa Acèh): Chamic Austronesian SVO with bare
    /// adjectival predicates (`Rumoh rayek.`) and pre-predicate `hana`.
    pub fn achinese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Balinese (Basa Bali): Malayo-Sumbawan Austronesian SVO with bare
    /// adjectival predicates (`Umah gede.`) and pre-predicate `sing`.
    pub fn balinese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hiligaynon (Ilonggo): Visayan Philippine Austronesian VSO with nominative
    /// `ang` / oblique-accusative `sang` markers and pre-predicate `indi`.
    pub fn hiligaynon() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Kapampangan (Pampanga): Philippine Austronesian VSO with nominative
    /// `ing` / oblique-accusative `king` markers and pre-predicate `ali`.
    pub fn kapampangan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Tibetan (བོད་སྐད): Sino-Tibetan unspaced Tibetan-script SOV ending in
    /// shad `།`, with ergative transitive subjects (`ཁྱིས་`), clause-final
    /// copula (`རེད`/`མ་རེད`), and `LexiconMorphology` segmentation.
    pub fn tibetan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Aux, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Abs")),
                (UniversalRelation::Obj, feature("Case=Abs")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Iloko (Ilocano): Philippine Austronesian VSO with core determiner `ti`,
    /// bare predicates (`Dakkel ti balay.`), and pre-predicate `saan`.
    pub fn iloko() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Bikol: Philippine Austronesian VSO with nominative `an` / accusative
    /// `nin` markers, bare predicates (`Dakula an harong.`), and `dai`.
    pub fn bikol() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Pangasinan: Philippine Austronesian VSO with nominative `say` /
    /// accusative `na` markers, bare predicates (`Baleg say abong.`), and `ag`.
    pub fn pangasinan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::CASE], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Madurese: Malayo-Sumbawan Austronesian SVO with bare predicates
    /// (`Roma raja.`) and pre-predicate `benni`.
    pub fn madurese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Friulian (Furlan): Rhaeto-Romance SVO with gendered definite articles
    /// (`il`/`la`), `je` copula, and pre-verbal `no`.
    pub fn friulian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Piedmontese (Piemontèis): Gallo-Italic Romance SVO with gendered
    /// definite articles (`ël`/`la`), `é` copula, and post-verbal `nen`.
    pub fn piedmontese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Lombard (Lombard): Gallo-Italic Romance SVO with gendered definite
    /// articles (`el`/`la`), `è` copula, and post-verbal `minga`.
    pub fn lombard() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Bambara (Bamanankan): Mande Niger-Congo SOV with qualitative copula `ka`
    /// / fused negative `man` (`So ka bon.` / `So man bon.`).
    pub fn bambara() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Tsonga (Xitsonga): Southern Bantu SVO with copula `i` / fused negative
    /// `ahi` (`Yindlu i yikulu.` / `Yindlu ahi yikulu.`).
    pub fn tsonga() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Santali (ᱥᱟᱱᱛᱟᱲᱤ): Munda Austroasiatic Ol Chiki-script SOV with bare
    /// predicates (`ᱚᱲᱟᱜ ᱢᱟᱨᱟᱝ.`) and pre-predicate `ᱵᱟᱝ` negation.
    pub fn santali() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Standard Moroccan Tamazight (ⵜⴰⵎⴰⵣⵉⵖⵜ): Afro-Asiatic Berber Tifinagh-script
    /// VSO with bare predicates (`ⵜⴰⵎⵇⵇⵔⴰⵏⵜ ⵜⴰⴷⴷⴰⵔⵜ.`) and pre-predicate `ⵓⵔ`.
    pub fn tamazight() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tswana (Setswana): Southern Bantu SVO with disjunctive subject concord
    /// (`e`/`o`), copula `e`, and pre-copula `ga`.
    pub fn tswana() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Aux)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::NOUN_CLASS, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Southern Sotho (Sesotho): Southern Bantu SVO with disjunctive subject
    /// concord (`e`/`o`), copula `e`, and pre-copula `ha`.
    pub fn southern_sotho() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Aux)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::NOUN_CLASS, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Venda (Tshivenda): Southern Bantu SVO with disjunctive subject concord
    /// (`i`/`u`) and copula `ndi` / fused negative `asi`.
    pub fn venda() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::NOUN_CLASS], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Aux)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::NOUN_CLASS,
                FeatureName::TENSE,
                FeatureName::POLARITY,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Efik: Cross River Niger-Congo SVO with bare predicates (`Ufọk okpon.`)
    /// and pre-predicate `idighe`.
    pub fn efik() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mossi (Mooré): Gur Niger-Congo SVO with copula `yaa` / fused negative `ka`.
    pub fn mossi() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Fon (Fongbe): Gbe Niger-Congo SVO with bare predicates (`Xwé kló.`) and
    /// pre-predicate `ma`.
    pub fn fon() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Buginese (Basa Ugi): South Sulawesi Austronesian SVO with bare
    /// predicates (`Bola loppo.`) and pre-predicate `deq`.
    pub fn buginese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ligurian (Lìgure): Gallo-Italic Romance SVO with gendered definite
    /// articles (`o`/`a`), `é` copula, and pre-verbal `no`.
    pub fn ligurian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// N'Ko (ߒߞߏ): Manding Niger-Congo SOV in N'Ko script (`WritingSystem::Nko`)
    /// with pre-predicate `ߞߊ`/`ߡߊ߲` qualitative copula.
    pub fn nko() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Sichuan Yi / Nuosu (ꆈꌠꉙ): Sino-Tibetan unspaced SOV in Yi syllabary
    /// (`WritingSystem::Yi`) with bare predicates (`ꑳꃆ。`), pre-predicate `ꀋ`
    /// negation, and `LexiconMorphology` segmentation.
    pub fn sichuan_yi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Dzongkha (རྫོང་ཁ): Bhutan's Sino-Tibetan unspaced Tibetan-script SOV
    /// ending in shad `།`, with clause-final `ཨིན`/`མེན` copula and
    /// `LexiconMorphology` segmentation.
    pub fn dzongkha() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Cop, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::unspaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Extremaduran (Estremeñu): Asturleonese Romance SVO with gendered
    /// definite articles (`el`/`la`), `es` copula, and pre-verbal `nu`.
    pub fn extremaduran() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Papiamento: Iberian Creole SVO with definite article `e`, `ta`/`tabata`
    /// copula, pre-verbal `ta` TAM auxiliary, and pre-auxiliary `no`.
    pub fn papiamento() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Luo (Dholuo): Nilotic SVO with bare predicate adjectives (`Ot duong.`)
    /// and pre-predicate `ok` negation.
    pub fn luo() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Dinka (Thuɔŋjäŋ): Nilotic SVO with `ee`/`acie` copula and pre-verbal `acï`.
    pub fn dinka() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kimbundu: Angolan Bantu SVO with bare predicates (`Inzo ionene.`) and
    /// pre-predicate `ki` negation.
    pub fn kimbundu() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Umbundu: Angolan Bantu SVO with bare predicates (`Onjo yinene.`) and
    /// pre-predicate `hayi` negation.
    pub fn umbundu() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tiv: Nigerian Bantoid Niger-Congo SVO with bare predicates (`Iyou vese.`)
    /// and clause-final `ga` negation (`Iyou vese ga.`).
    pub fn tiv() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Coptic (Ⲙⲉⲧⲣⲉⲙ̀ⲛⲭⲏⲙⲓ): Afro-Asiatic Egyptian SVO in Coptic script
    /// (`WritingSystem::Coptic`) with gendered definite articles (`ⲡⲓ`/`ϯ`),
    /// post-predicate negator `ⲁⲛ`, and clause-final copula `ⲡⲉ`.
    pub fn coptic() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Cop, 1),
            Rule::after(UniversalRelation::Advmod, 9)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Vai (ꕙꔤ): Mande Niger-Congo SOV in Vai syllabary (`WritingSystem::Vai`)
    /// with pre-predicate `ꖃ`/`ꕮꖃ` copula and pre-verbal `ꕮ`.
    pub fn vai() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Mapudungun: Araucanian (`arau1255`) SVO with bare predicate adjectives
    /// (`Ruka fütra.`) and post-predicate `ngelay` negation.
    pub fn mapudungun() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Low German (Plattdüütsch): West Germanic SVO with gendered definite
    /// articles (`de`/`dat`), `is`/`weer` copula, and post-copula `nich`.
    pub fn low_german() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 9)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Swiss German (Schwiizerdütsch): Alemannic West Germanic SVO with
    /// gendered definite articles (`dr`/`di`/`ds`), `isch` copula, and `nid`.
    pub fn swiss_german() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 9)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Picard: Oïl Gallo-Romance SVO with gendered definite articles
    /// (`ech`/`el`), `est` copula, and post-copula `point`.
    pub fn picard() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 1)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Arpitan (Franco-Provençal): Gallo-Romance SVO with gendered definite
    /// articles (`lo`/`la`), `est` copula, and post-copula `pas`.
    pub fn arpitan() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 1)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            )
            .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Karachay-Balkar (Къарачай-малкъар): Kipchak Turkic Cyrillic SOV with
    /// nominative/accusative case, bare predicates, and clause-final `тюйюлдю`.
    pub fn karachay_balkar() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kumyk (Къумукъ): Kipchak Turkic Cyrillic SOV with nominative/accusative
    /// case, bare predicates, and clause-final `тюгюл`.
    pub fn kumyk() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Nogai (Ногай): Kipchak Turkic Cyrillic SOV with nominative/accusative
    /// case, bare predicates, and clause-final `тувыл`.
    pub fn nogai() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lisu (ꓡꓲ-ꓢꓴ): Sino-Tibetan SOV in Fraser Lisu script (`WritingSystem::Lisu`)
    /// with bare predicates and pre-predicate `ꓟ` negation.
    pub fn lisu() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Bamum (ꚠꚡꚢꚣ): Grassfields Bantoid Niger-Congo SVO in Bamum script
    /// (`WritingSystem::Bamum`) with bare predicates and clause-final `ꛥ` negation.
    pub fn bamum() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Dyula (Julakan): Manding Niger-Congo SOV with post-nominal adjectives
    /// and pre-predicate `ka`/`man` copula.
    pub fn dyula() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Susu (Sosoxui): Mande Niger-Congo SOV with post-nominal adjectives and
    /// pre-predicate `na`/`muna` copula.
    pub fn susu() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Soninke (Sooninkanxanne): Mande Niger-Congo SOV with post-nominal
    /// adjectives and pre-predicate `ni`/`ntaa` copula.
    pub fn soninke() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// West Flemish (West-Vlams): West Germanic SVO with `den`/`et` definite
    /// articles, `is`/`was` copula, and `nie` negation.
    pub fn west_flemish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 9)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Limburgish (Lèmburgs): West Germanic SVO with `de`/`et` definite
    /// articles, `is`/`waor` copula, and `neet` negation.
    pub fn limburgish() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 9)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Chamorro (Fino' CHamoru): Austronesian VSO of Guam & the Northern
    /// Mariana Islands with bare predicates, definite article `i`, and pre-predicate `ti`.
    pub fn chamorro() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Toba Batak (Hata Batak Toba): North Sumatra Austronesian VSO with bare
    /// predicates (`Balga jabu.`) and pre-predicate `ndang` negation.
    pub fn toba_batak() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Bislama: Vanuatu's national Melanesian Creole SVO with predicate marker
    /// `i` (`Cop` and `uast:subj_concord`), `no` negation (`Haos i no bigfala.`).
    pub fn bislama() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Gothic (𐌲𐌿𐍄𐌹𐍃𐌺): East Germanic SVO in Gothic script (uncased),
    /// gender- and case-agreeing definite articles `𐍃𐌰`/`𐌸𐌰𐌽𐌰`/`𐍃𐍉`/`𐌸𐍉`/`𐌸𐌰𐍄𐌰`,
    /// `𐌹𐍃𐍄`/`𐍅𐌰𐍃` copula, and pre-verbal `𐌽𐌹` negation.
    pub fn gothic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::CASE],
                &[UniversalRelation::Det],
            ),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Lepcha (Róng): Himalayan Sino-Tibetan SOV in Lepcha script (uncased)
    /// with post-nominal adjectives, clause-final copula `ᰃᰪᰮ`, and pre-verbal
    /// negation `ᰕᰦ`.
    pub fn lepcha() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Sindhi (سنڌي): Indo-Aryan SOV in Arabic script (uncased) with
    /// clause-final `آهي`/`هو` copula and pre-copular `نہ` negation.
    pub fn sindhi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kashmiri (کٲشُر): Dardic Indo-Aryan V2/SVO in Arabic script (uncased)
    /// with `چھُ`/`اوس` copula and post-copular `نہٕ` negation.
    pub fn kashmiri() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Maithili (मैथिली): Eastern Indo-Aryan SOV in Devanagari script with
    /// clause-final `अछि`/`छल` copula and pre-copular `नहि` negation.
    pub fn maithili() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Bhojpuri (भोजपुरी): Eastern Indo-Aryan SOV in Devanagari script with
    /// clause-final `बा`/`रहल` copula and pre-copular `ना` negation.
    pub fn bhojpuri() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Konkani (कोंकणी): Southern Indo-Aryan SOV in Devanagari script with
    /// clause-final `आसा`/`आसलो` copula and pre-copular `ना` negation.
    pub fn konkani() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Newari (नेपाल भाषा): Himalayan Sino-Tibetan SOV in Devanagari script
    /// with polarity-inflected clause-final copula `दु`/`मदु` (`Polarity=Pos`/`Neg`).
    pub fn newari() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Khasi (Ka Ktien Khasi): Meghalaya Austroasiatic SVO with gender-marking
    /// definite articles `ka`/`u`, post-nominal adjectives, `long` copula, and
    /// pre-verbal `ym` negation.
    pub fn khasi() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Det]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::GENDER, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::Definite,
        }
    }

    /// Mizo / Lushai (Mizo ṭawng): Mizoram Sino-Tibetan SOV with post-nominal
    /// adjectives, clause-final `ni` copula, and post-verbal `lo` negation.
    pub fn mizo() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Cop, 8),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Limbu (Yakthung Pan): Himalayan Kiranti Sino-Tibetan SOV in Limbu script
    /// (uncased) with clause-final `ᤘᤠ` copula and pre-verbal/pre-copular `ᤔᤣᤴ` negation.
    pub fn limbu() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Advmod, 7).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Tai Nüa (Dehong Dai): Southwestern Tai Kra-Dai SVO in Tai Le script
    /// (uncased) with post-nominal adjectives, bare predicates, and pre-predicate
    /// `ᥟᥛᥱ` negation.
    pub fn tai_nua() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tahitian (Reo Tahiti): Eastern Polynesian Austronesian VSO with definite
    /// article `te`, post-nominal adjectives, bare predicates, and clause-initial
    /// `aita` negation.
    pub fn tahitian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Swati (siSwati): Nguni Bantu SVO with post-nominal adjectives, bare
    /// predicates (`Indlu inkhulu.`), and pre-predicate `ayi` negation.
    pub fn swati() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// North Ndebele (isiNdebele): Zimbabwean Nguni Bantu SVO with post-nominal
    /// adjectives, bare predicates (`Umuzi mkhulu.`), and pre-predicate `kawu` negation.
    pub fn north_ndebele() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kongo (Kikongo): Central African Bantu SVO with post-nominal adjectives,
    /// `ke` copula, and clause-final `ve` negation (`Nzo ke nene ve.`).
    pub fn kongo() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kanuri: Saharan SOV of Lake Chad with post-nominal adjectives, bare
    /// predicates (`Fatto kura.`), and post-predicate `gənyi` negation.
    pub fn kanuri() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Herero (Otjiherero): Namibian Bantu SVO with post-nominal adjectives,
    /// `ri` copula, and pre-copular `ka` negation (`Ondjuwo ka ri onene.`).
    pub fn herero() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Marshallese (Kajin M̧ajeļ): Micronesian Austronesian SVO with post-nominal
    /// adjectives and polarity-inflected copula `ej`/`ejjab`.
    pub fn marshallese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Ojibwa (Anishinaabemowin): Great Lakes Algonquian SVO with bare
    /// predicates (`Wiigiwaam micha.`) and pre-predicate `gaawiin` negation.
    pub fn ojibwa() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tai Dam (Black Tai): Kra-Dai SVO in Tai Viet script (uncased) with
    /// post-nominal adjectives, bare predicates, and pre-predicate `ꪚ꪿` negation.
    pub fn tai_dam() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Eastern Cham: Chamic Austronesian SVO in Cham script (uncased) with
    /// post-nominal adjectives, bare predicates, and pre-predicate `ꨀꨯꨨ` negation.
    pub fn eastern_cham() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Rundi (Kirundi): Burundi's national Bantu SVO with post-nominal
    /// adjectives and polarity-inflected copula `ni`/`si` (`Urugo si runini.`).
    pub fn rundi() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Luba-Katanga (Kiluba): DR Congo national Bantu SVO with post-nominal
    /// adjectives and polarity-inflected copula `udi`/`kadipo`.
    pub fn luba_katanga() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Ndonga (Oshindonga): Namibian Ovambo Bantu SVO with post-nominal
    /// adjectives and polarity-inflected copula `oli`/`kali`.
    pub fn ndonga() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kuanyama (Oshikwanyama): Angolan/Namibian Ovambo Bantu SVO with
    /// post-nominal adjectives and polarity-inflected copula `oli`/`hali`.
    pub fn kuanyama() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Inupiaq: Alaskan Inuit-Yupik-Unangan SOV with post-nominal adjectives,
    /// bare predicates (`Iglu aŋiruq.`), and post-predicate `naagga` negation.
    pub fn inupiaq() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Gilbertese (Taetae ni Kiribati): Kiribati Micronesian Austronesian VOS
    /// with definite article `te`, post-nominal adjectives, bare predicates,
    /// and clause-initial `tiaki` negation.
    pub fn gilbertese() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
            // Kiribati's basic order is verb-object-subject.
            Rule::after(UniversalRelation::Obj, 0),
            Rule::after(UniversalRelation::Nsubj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::Definite,
        }
    }

    /// Hiri Motu: Official lingua franca of Papua New Guinea, SOV with
    /// post-nominal adjectives, `be` copula, and clause-final `lasi` negation.
    pub fn hiri_motu() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            // Nominal objects stand before the verb (`ese` after the subject and
            // the verb's subject pronoun `ia` are not modelled).
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::after(UniversalRelation::Advmod, 9).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// South Ndebele (isiNdebele seSewula): South African Nguni Bantu SVO with
    /// post-nominal adjectives, bare predicates (`Ikhaya likulu.`), and
    /// pre-predicate `ali` negation.
    pub fn south_ndebele() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Northern Thai (Kam Müang, ᨣᩤᩴᨾᩮᩬᩥᨦ): Kra-Dai SVO in Tai Tham script
    /// (uncased) with post-nominal adjectives, bare predicates, and
    /// pre-predicate `ᨷᩴ᩵` negation.
    pub fn northern_thai() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mandaic (ࡌࡀࡍࡃࡀࡉࡉࡀ): Eastern Aramaic (Afro-Asiatic) SVO in Mandaic
    /// script (uncased) with post-nominal adjectives, bare present predicates,
    /// and pre-predicate `ࡋࡀ` negation.
    pub fn mandaic() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Baluchi (بلوچی): Northwestern Iranian SOV in Arabic script (uncased)
    /// with pre-nominal adjectives, clause-final `انت` copula, and
    /// pre-verbal / pre-copular `نہ` negation.
    pub fn baluchi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Advmod, 7)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Brahui (براہوئی): Northern Dravidian SOV in Arabic script (uncased) with
    /// pre-nominal adjectives, clause-final `اے` copula, synthetic negative
    /// copula `اف`, and synthetic `-p-` negative verbs (`خنپک`, `خوانپک`).
    pub fn brahui() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Zaza (Zazaki): Northwestern Iranian SOV in Latin script with
    /// post-nominal adjectives, clause-final `o` / negative `nîyo` copula,
    /// and synthetic `nê-` prefixal verbal negation (`nêvîneno`, `nêwaneno`).
    pub fn zaza() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Adyghe (Адыгабзэ): Northwest Caucasian SOV in Cyrillic script with
    /// post-nominal adjectives, bare predicates, and synthetic `-эп` suffixal
    /// negation (`инэп`, `елъэгъурэп`, `еджэрэп`).
    pub fn adyghe() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Khakas (Хакас тілі): Siberian Turkic SOV in Cyrillic script with
    /// pre-nominal adjectives, nominative/accusative case marking, bare
    /// present predicates, clause-final `нимес` nominal/adjectival negation,
    /// and synthetic `-бин-` verbal negation (`кӧрбинче`, `хығырбинча`).
    pub fn khakas() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Veps (Vepsän kelʼ): Finnic Uralic SVO in Latin script with pre-nominal
    /// adjectives, nominative/accusative case marking, `om` copula, and Finnic
    /// negative auxiliary `ei` + connegative stems (`ei ole`, `ei näge`).
    pub fn veps() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Inari Sami (Anarâškielâ): Eastern Sami Uralic SVO in Latin script with
    /// pre-nominal adjectives, nominative/accusative case marking, `lii`
    /// copula, and negative verb `ij` + connegative stems (`ij lah`, `ij oaini`).
    pub fn inari_sami() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Laz (Lazuri nena): Kartvelian SOV in Latin script with pre-nominal
    /// adjectives, clause-final `ren` copula, and pre-verbal / pre-copular
    /// `va` negation.
    pub fn laz() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Verb]),
            Rule::after(UniversalRelation::Advmod, 7)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Cop, 8),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Samaritan (ࠔࠌࠓࠉࠕ): Semitic SVO in Samaritan script (uncased) with
    /// post-nominal adjectives, bare present predicates, and pre-predicate
    /// `ࠋࠀ` negation.
    pub fn samaritan() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Xibe (ᠰᡳᠪᡝ ᡤᡳᠰᡠᠨ): Tungusic SOV in Mongolian/Manchu script (uncased)
    /// with pre-nominal adjectives, bare predicates, post-predicate `ᠸᠠᡴᠠ`
    /// nominal/adjectival negation, and synthetic `-rakū` negative verbs.
    pub fn xibe() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Crimean Tatar (Къырымтатар тили): Kipchak Turkic SOV in Cyrillic script
    /// with pre-nominal adjectives, Nom/Acc case marking, bare predicates,
    /// clause-final `дегиль` nominal/adjectival negation, and synthetic `-мей`
    /// verbal negation.
    pub fn crimean_tatar() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Shor (Шор тили): Siberian Turkic SOV in Cyrillic script with
    /// pre-nominal adjectives, Nom/Acc case marking, bare predicates,
    /// clause-final `эмес` nominal/adjectival negation, and synthetic `-бин-`
    /// verbal negation.
    pub fn shor() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Khanty (Хӑнты ясаӈ): Ob-Ugric Uralic SOV in Cyrillic script with
    /// pre-nominal adjectives, bare predicates, and pre-predicate `ант`
    /// negation.
    pub fn khanty() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mansi (Мāньси лāтыӈ): Ob-Ugric Uralic SOV in Cyrillic script with
    /// pre-nominal adjectives, bare predicates, and pre-predicate `ат`
    /// negation.
    pub fn mansi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Southern Sami (Åarjelsaemien gïele): Western Sami Uralic SVO in Latin
    /// script with pre-nominal adjectives, Nom/Acc case marking, `lea` copula,
    /// and negative verb `ij` + connegative stems.
    pub fn southern_sami() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Lule Sami (Julevsámegiella): Western Sami Uralic SVO in Latin script
    /// with pre-nominal adjectives, Nom/Acc case marking, `le` copula, and
    /// negative verb `ij` + connegative stems.
    pub fn lule_sami() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Skolt Sami (Sääʹmǩiõll): Eastern Sami Uralic SVO in Latin script with
    /// pre-nominal adjectives, Nom/Acc case marking, `lij` copula, and
    /// negative verb `ij` + connegative stems.
    pub fn skolt_sami() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Livonian (Līvõ kēļ): Finnic Uralic SVO in Latin script with pre-nominal
    /// adjectives, Nom/Acc case marking, `um` copula, and Finnic negative
    /// verb `äb` + connegative stems (`äb ūo`, `äb nǟ`).
    pub fn livonian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Phoenician (𐤊𐤍𐤏𐤍𐤉): Canaanite Semitic SVO in Phoenician script
    /// (uncased) with post-nominal adjectives, bare present predicates, and
    /// pre-predicate `𐤁𐤋` negation.
    pub fn phoenician() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Old Turkic (Orkhon): Turkic SOV in Old Turkic runiform script (uncased)
    /// with pre-nominal adjectives, Nom/Acc case marking, bare predicates,
    /// clause-final `𐰼𐰢𐰔` nominal/adjectival negation, and synthetic `-maz`
    /// negative verbs.
    pub fn old_turkic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 4),
            Rule::before(UniversalRelation::Obj, 5),
            Rule::before(UniversalRelation::Obl, 5),
            Rule::after(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ingrian (Ižoran keeli): Finnic Uralic SVO in Latin script with
    /// pre-nominal adjectives, Nom/Acc case marking, `on` copula, and Finnic
    /// `ei` + connegative stems (`ei oo`, `ei näe`).
    pub fn ingrian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Votic (Vaďďa tšeeli): Finnic Uralic SVO in Latin script with
    /// pre-nominal adjectives, Nom/Acc case marking, `on` copula, and Finnic
    /// `eb` + connegative stems (`eb õõ`, `eb näe`).
    pub fn votic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Livvi-Karelian (Livvin kieli): Finnic Uralic SVO in Latin script with
    /// pre-nominal adjectives, Nom/Acc case marking, `on` copula, and Finnic
    /// `ei` + connegative stems (`ei ole`, `ei näe`).
    pub fn livvi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Ket (Остыганна ӄаʼ): Yeniseian SOV in Cyrillic script with pre-nominal
    /// adjectives, bare predicates, and pre-predicate `бәнь` negation.
    pub fn ket() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Central Alaskan Yup'ik (Yugtun): Eskimo-Aleut SOV in Latin script with
    /// post-nominal adjectives, bare predicates, and polysynthetic `-nrit-`
    /// negation.
    pub fn central_yupik() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Aleut (Unangam Tunuu): Eskimo-Aleut SOV in Latin script with
    /// post-nominal adjectives, bare predicates, and polysynthetic `-laka-`
    /// negation.
    pub fn aleut() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Chukchi (Ԓыгъоравэтԓьэн йиԓыйиԓ): Chukotko-Kamchatkan SOV in Cyrillic
    /// script with pre-nominal adjectives, bare predicates, and synthetic
    /// circumfixal `э-...-кэ` negation.
    pub fn chukchi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Nivkh (Нивхгу диф): Language isolate of Sakhalin and the lower Amur,
    /// SOV in Cyrillic script with pre-nominal adjectives, bare predicates,
    /// and synthetic `-ғәв` / `-ӄаук` negation.
    pub fn nivkh() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Old Norse (Norrœnt mál): North Germanic SVO in Younger Futhark Runic
    /// script (uncased), Nom/Acc case marking, grammatical gender agreement on
    /// adjectives (`mikill`/`mikit`, `lítill`/`lítit`), explicit copula
    /// `ᛁᛦ`/`ᚢᛅᛦ`, and post-verbal / pre-adjectival `ᛅᛁᚴᛁ` negation.
    pub fn old_norse() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 7),
            Rule::before(UniversalRelation::Advmod, 8)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[FeatureName::GENDER], &[UniversalRelation::Amod])
                .taking_from(&[(UniversalRelation::Nsubj, UPos::Adj)]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::GENDER, FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Old Church Slavonic (Ⱄⰾⱁⰲⱑⱀⱐⱄⰽⱏ): Early Slavic SVO in Glagolitic script
    /// (cased), Nom/Acc case marking, explicit copula `ⰵⱄⱅⱐ`/`ⰱⱏⰺⱄⱅⱐ`, and
    /// pre-predicate `ⱀⰵ` negation.
    pub fn old_church_slavonic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Tundra Nenets (Ненэцяʼ вада): Northern Samoyedic Uralic SOV in Cyrillic
    /// script with pre-nominal adjectives, Nom/Acc case marking, bare
    /// predicates, and Uralic negative auxiliary `ни` + connegative verbs.
    pub fn tundra_nenets() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Selkup (Шӧльӄумыт әты): Southern Samoyedic Uralic SOV in Cyrillic
    /// script with pre-nominal adjectives, Nom/Acc case marking, bare
    /// predicates, and pre-predicate `ашша` negation.
    pub fn selkup() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Evenki (Эвэды турэн): Northern Tungusic SOV in Cyrillic script with
    /// pre-nominal adjectives, Nom/Acc `-ва`/`-ма` case marking, bare
    /// predicates, and negative auxiliary `эвки` + connegative verbs.
    pub fn evenki() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ludian (Lüüdin kiel'): Finnic Uralic SVO in Latin script with Nom/Acc
    /// case marking, explicit copula `on`/`oli`, and Finnic negative verb `ei`
    /// + present/past connegatives (`ole`/`olnu`, `näge`/`luge`).
    pub fn ludian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Koryak (Нымылан): Chukotko-Kamchatkan SOV in Cyrillic script with
    /// pre-nominal adjectives, bare predicates, and circumfixal `э-...-кэ`
    /// synthetic negation.
    pub fn koryak() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Jamaican Patois (Jumiekan Patwa): English-based Caribbean Creole in
    /// Cassidy-JLU orthography, SVO in Latin script with pre-nominal
    /// adjectives, bare present predicates, past marker `en`, and pre-predicate
    /// `no` negation.
    pub fn jamaican_patois() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mauritian Creole (Kreol Morisien): French-based Creole of Mauritius,
    /// SVO in Latin script with pre-nominal adjectives, bare present
    /// predicates, past copular marker `ti`, and pre-predicate `pa` negation.
    pub fn mauritian_creole() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Seychellois Creole (Kreol Seselwa): French-based Creole of Seychelles,
    /// SVO in Latin script with pre-nominal adjectives, bare present
    /// predicates, past copular marker `ti`, and pre-predicate `pa` negation.
    pub fn seychellois_creole() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Old Irish (Goídelc): Goidelic Celtic VSO in Ogham script (uncased),
    /// post-nominal adjectives, Nom/Acc case marking, explicit copula
    /// `ᚔᚄ`/`ᚁᚐ`, and pre-verbal `ᚅᚔ` negation.
    pub fn old_irish() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 1),
            Rule::before(UniversalRelation::Nsubj, 2).when_head_upos(&[UPos::Adj, UPos::Noun]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Old Persian (𐎠𐎼𐎹): Southwestern Iranian SOV in Old Persian Cuneiform
    /// (uncased), pre-nominal adjectives, Nom/Acc case marking, bare
    /// predicates, and pre-predicate `𐎴𐎡𐎹` negation.
    pub fn old_persian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced().with_word_separator('\u{103D0}')
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Northern Sotho / Sepedi: Sotho-Tswana Bantu SVO in Latin script with
    /// post-nominal adjectives, copula `ke`, and pre-predicate `ga` negation.
    pub fn northern_sotho() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Hmong (Hmoob): Hmong-Mien SVO in Latin RPA orthography with
    /// post-nominal adjectives, bare predicates, and pre-predicate `tsis`
    /// negation.
    pub fn hmong() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Wayuu (Wayuunaiki): Arawakan SVO in Latin script with post-nominal
    /// adjectives, bare predicates, and pre-predicate `nnojo` negation.
    pub fn wayuu() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Shipibo-Konibo: Panoan SOV in Latin script with pre-nominal adjectives,
    /// bare predicates, and synthetic `-yama` negation.
    pub fn shipibo_konibo() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mazanderani (مازرونی): Caspian Iranian SOV in Arabic script (uncased),
    /// pre-nominal adjectives, clause-final copula `هسه`/`نیه`/`بیه`, and
    /// synthetic `ن-` verbal negation.
    pub fn mazanderani() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Gilaki (گیلکی): Caspian Iranian SOV in Arabic script (uncased),
    /// pre-nominal adjectives, clause-final copula `ایسه`/`نییه`/`بؤ`, and
    /// synthetic `ن-` verbal negation.
    pub fn gilaki() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::after(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Nganasan (Няˮ): Northern Samoyedic Uralic SOV in Cyrillic script with
    /// pre-nominal adjectives, Nom/Acc case marking, bare predicates, and
    /// negative auxiliary `нинти` + connegative verbs.
    pub fn nganasan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Even / Lamut (Эвэды): Northern Tungusic SOV in Cyrillic script with
    /// pre-nominal adjectives, Nom/Acc case marking, bare predicates, and
    /// negative auxiliary `эсни` + connegative verbs.
    pub fn even_lamut() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Nsubj, 0),
            Rule::before(UniversalRelation::Obj, 2),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::CASE, FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Akkadian: East Semitic SOV in Sumero-Akkadian Cuneiform with
    /// post-nominal adjectives, bare nominal/adjectival predicates, and
    /// pre-predicate negator `𒌌` (*ul*).
    pub fn akkadian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ancient Egyptian: Afro-Asiatic VSO in Egyptian Hieroglyphs with
    /// post-nominal adjectives, bare nominal/adjectival predicates, and
    /// pre-predicate negator `𓂜` (*n*).
    pub fn ancient_egyptian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 2).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Classical Latin: Italic SOV with nominative/accusative case, three
    /// genders with predicate/attributive adjective agreement, clause-final
    /// copula `est`/`erat`, and pre-predicate negator `non`.
    pub fn latin() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::CASE, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Verb),
                (UniversalRelation::Nsubj, UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Sanskrit: Indo-Aryan SOV in Devanagari with nominative/accusative case,
    /// three genders with predicate adjective agreement, final copula `अस्ति`,
    /// and pre-predicate negator `न`.
    pub fn sanskrit() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(
                &[FeatureName::GENDER, FeatureName::CASE, FeatureName::NUMBER],
                &[UniversalRelation::Amod],
            )
            .taking_from(&[
                (UniversalRelation::Nsubj, UPos::Adj),
                (UniversalRelation::Nsubj, UPos::Verb),
                (UniversalRelation::Nsubj, UPos::Aux),
            ]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: vec![
                (UniversalRelation::Nsubj, feature("Case=Nom")),
                (UniversalRelation::Obj, feature("Case=Acc")),
            ],
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![
                FeatureName::GENDER,
                FeatureName::CASE,
                FeatureName::NUMBER,
                FeatureName::TENSE,
            ],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Old English: West Germanic SVO with pre-nominal adjectives, copula
    /// `is`/`wæs`, and pre-verbal negator `ne`.
    pub fn old_english() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Yucatec Maya: Mayan SVO in Latin script with pre-nominal adjectives,
    /// bare predicates, and pre-predicate negator `maʼ`.
    pub fn yucatec_maya() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lakota: Siouan SOV in Latin script with post-nominal adjectives, bare
    /// predicates, and post-predicate negator `šni`.
    pub fn lakota() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Iban: Malayic Austronesian SVO with post-nominal adjectives, bare
    /// predicates, and pre-predicate negator `enda`.
    pub fn iban() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Scots: West Germanic SVO with pre-nominal adjectives, copula `is`/`wis`,
    /// and post-verbal / post-copular negator `na`.
    pub fn scots() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Cop, 4),
            Rule::before(UniversalRelation::Advmod, 5)
                .only(&["Polarity=Neg"])
                .when_head_upos(&[UPos::Adj, UPos::Noun, UPos::Propn]),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Dargwa: Northeast Caucasian SOV in Cyrillic script with pre-nominal
    /// adjectives, clause-final copula `саби`/`ахӏен`, and synthetic verbal
    /// negation (`чехӏебиули`).
    pub fn dargwa() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Parthian: Western Iranian SOV in Inscriptional Parthian script (`Prti`)
    /// with post-nominal adjectives, pre-predicate negator `𐭍𐭉`, and clause-final
    /// copula `𐭀𐭎𐭕`.
    pub fn parthian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Middle Mongolian: Mongolic SOV in ʼPhags-pa script (`Phag`) with
    /// pre-nominal adjectives, pre-predicate negator `ꡟꡙꡟ`, and final copula `ꡎꡟꡗꡟ`.
    pub fn middle_mongolian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Sumerian: ancient Mesopotamian isolate SOV in Sumero-Akkadian Cuneiform
    /// (`Xsux`) with post-nominal adjectives, pre-predicate negator `𒉡`, and
    /// clause-final enclitic copula `𒀀𒄠`.
    pub fn sumerian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Old French: medieval Gallo-Romance SVO with post-nominal adjectives,
    /// copula `est`, and pre-verbal negator `nen`.
    pub fn old_french() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Old High German: West Germanic SVO with pre-nominal adjectives, copula
    /// `ist`, and pre-verbal negator `ni`.
    pub fn old_high_german() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::german(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// K'iche': Mayan SVO with zero present copula and pre-predicate negator `man`.
    pub fn kiche() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Choctaw: Muskogean SOV with post-nominal adjectives, zero copula, and
    /// clause-final negator `kiyo`.
    pub fn choctaw() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mi'kmaq: Eastern Algonquian SVO with zero copula and pre-predicate negator `mu`.
    pub fn mikmaq() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Amod, 3),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lak: Northeast Caucasian SOV in Cyrillic script with pre-nominal
    /// adjectives, clause-final copula `бур`/`бакъар`, and synthetic verbal
    /// negation (`къаххалбай`).
    pub fn lak() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Aromanian: Eastern Romance SVO with post-nominal adjectives, copula
    /// `easti`, and pre-verbal negator `nu`.
    pub fn aromanian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Kawi (Old Javanese): Austronesian SVO in Javanese script (`Java`) with
    /// post-nominal adjectives, zero copula, and pre-predicate negator `ꦠꦤ꧀`.
    pub fn kawi() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sasak: Austronesian SVO in Balinese script (`Bali`) with post-nominal
    /// adjectives, zero copula, and pre-predicate negator `ᬦ᭄ᬤᬾᬓ᭄`.
    pub fn sasak() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Makasar: South Sulawesi Austronesian SVO in Buginese/Lontara script
    /// (`Bugi`) with post-nominal adjectives, zero copula, and pre-predicate
    /// negator `ᨈᨙᨊ`.
    pub fn makasar() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Batak Karo: Sumatran Austronesian SVO in Batak script (`Batk`) with
    /// post-nominal adjectives, zero copula, and pre-predicate negator `ᯞ`.
    pub fn batak_karo() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Old Sundanese: Austronesian SVO in Sundanese script (`Sund`) with
    /// post-nominal adjectives, zero copula, and pre-predicate negator `ᮠᮔ᮪ᮒᮩ`.
    pub fn old_sundanese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Magahi: Eastern Indo-Aryan SOV in Kaithi script (`Kthi`) with
    /// pre-nominal adjectives, pre-predicate negator `𑂢`, and final copula `𑂯𑂉`.
    pub fn magahi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Old Marathi: Southern Indo-Aryan SOV in Modi script (`Modi`) with
    /// pre-nominal adjectives, pre-predicate negator `𑘡`, and final copula `𑘁𑘮𑘹`.
    pub fn old_marathi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 6).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Chuukese: Micronesian Austronesian SVO with post-nominal adjectives,
    /// zero copula, and pre-predicate negator `ese`.
    pub fn chuukese() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ladin: Rhaeto-Romance SVO with post-nominal adjectives, copula `é`,
    /// and pre-verbal negator `ne`.
    pub fn ladin() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Tabasaran: Northeast Caucasian SOV in Cyrillic script with pre-nominal
    /// adjectives, clause-final copula `ву`/`дар`, and synthetic verbal
    /// negation (`рябкъюрадар`).
    pub fn tabasaran() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Cop, 0),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Avestan: Old Iranian SOV in Avestan script (`Avst`, RTL, uncased) with
    /// pre-nominal adjectives, bare predicates (`𐬥𐬨𐬁𐬥𐬀 𐬨𐬀𐬰𐬀𐬥𐬙.`), and
    /// pre-predicate negation `𐬥𐬋𐬌𐬙`.
    pub fn avestan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Official (Imperial) Aramaic: Northwest Semitic VSO in Imperial Aramaic
    /// script (`Armi`, RTL, uncased) with post-nominal adjectives, bare
    /// predicates (`𐡓𐡁 𐡁𐡉𐡕.`), and pre-predicate negation `𐡋𐡀`.
    pub fn official_aramaic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Pular (Fula): Atlantic Niger-Congo SVO in Adlam script (`Adlm`, RTL,
    /// uncased) with post-nominal adjectives, copula `𞤳𞤮` / negative copula
    /// `𞤱𞤮𞤲𞤢𞥄`, and pre-verbal negation `𞤢𞤤𞤢𞥄`.
    pub fn pular() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::before(UniversalRelation::Cop, 7),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Verbal,
            articles: ArticleSystem::None,
        }
    }

    /// Osage: Dhegiha Siouan SOV in Osage script (`Osge`, uncased) with
    /// post-nominal adjectives, bare predicates (`𐓳𐓣 𐓰𐓘𐓩𐓐𐓘.`), and
    /// post-predicate negation `𐓨𐓘𐓻𐓣`.
    pub fn osage() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Manipuri (Meitei): Sino-Tibetan SOV in Meetei Mayek script (`Mtei`,
    /// uncased) with post-nominal adjectives, bare predicates (`ꯌꯨꯝ ꯆꯥꯎꯕ.`),
    /// and post-predicate negation `ꯅꯠꯇꯦ`.
    pub fn manipuri() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Banjar: Austronesian (Malayic) SVO in Latin script with post-nominal
    /// adjectives, bare predicates (`Banua ganal.`), and pre-predicate `kada`.
    pub fn banjar() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Pohnpeian: Austronesian (Micronesian) SVO in Latin script with
    /// post-nominal adjectives, bare predicates (`Ihmw laud.`), and
    /// pre-predicate `sohte`.
    pub fn pohnpeian() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Palauan: Austronesian (Western Malayo-Polynesian) SVO in Latin script
    /// with post-nominal adjectives, bare predicates (`Blai klou.`), and
    /// pre-predicate `diak`.
    pub fn palauan() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sidamo: Afro-Asiatic (Highland East Cushitic) SOV in Latin script with
    /// pre-nominal adjectives, bare predicates (`Mine lowo.`), and
    /// post-predicate negation `dikko`.
    pub fn sidamo() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Nuer: Nilo-Saharan (Western Nilotic) SVO in Latin script with
    /// post-nominal adjectives, bare predicates (`Duël di̱t.`), and
    /// pre-predicate `ci̱`.
    pub fn nuer() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Rohingya: Eastern Indo-Aryan SOV in Hanifi Rohingya script (`Rohg`, RTL,
    /// uncased) with pre-nominal adjectives, bare predicates (`𐴒𐴡𐴌 𐴋𐴝𐴣𐴍𐴡𐴌.`),
    /// and pre-predicate negation `𐴕𐴡`.
    pub fn rohingya() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Chakma: Eastern Indo-Aryan SOV in Chakma script (`Cakm`, uncased) with
    /// pre-nominal adjectives, bare predicates (`𑄊𑄧𑄢𑄴 𑄝𑄧𑄢𑄴.`), and pre-predicate
    /// negation `𑄚𑄧`.
    pub fn chakma() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mru: Sino-Tibetan SVO in Mro script (`Mroo`, uncased) with post-nominal
    /// adjectives, bare predicates (`𖩀𖩆𖩌 𖩆𖩌𖩍.`), and post-predicate negation `𖩂𖩆𖩐`.
    pub fn mru() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ugaritic: Northwest Semitic VSO in Ugaritic cuneiform alphabet (`Ugar`,
    /// uncased) with post-nominal adjectives, bare predicates (`𐎗𐎁 𐎁𐎚.`), and
    /// pre-predicate negation `𐎍`.
    pub fn ugaritic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Etruscan: Tyrsenian SOV in Old Italic script (`Ital`, uncased) with
    /// post-nominal adjectives, bare predicates (`𐌕𐌌𐌉𐌀 𐌌𐌄𐌙.`), and pre-predicate
    /// negation `𐌄𐌉`.
    pub fn etruscan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sabaean (Old South Arabian): Semitic VSO in Old South Arabian script
    /// (`Sarb`, RTL, uncased) with post-nominal adjectives, bare predicates
    /// (`𐩫𐩨𐩧 𐩨𐩺𐩩.`), and pre-predicate negation `𐩱𐩡`.
    pub fn sabaean() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Serer: Atlantic Niger-Congo SVO in Latin script with post-nominal
    /// adjectives, bare predicates, and synthetic `-er` negation (`Ndok maaker.`,
    /// `Box xooler ndok.`).
    pub fn serer() -> Self {
        let mut rules = vec![Rule::after(UniversalRelation::Amod, 1)];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::spanish(),
            inflects: vec![FeatureName::TENSE, FeatureName::POLARITY],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Wolaytta: Afro-Asiatic (Omotic) SOV in Latin script with pre-nominal
    /// adjectives, bare predicates (`Keeta gita.`), and post-predicate `kees`.
    pub fn wolaytta() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kosraean: Austronesian (Micronesian) SVO in Latin script with
    /// post-nominal adjectives, bare predicates (`Naun luhlap.`), and
    /// pre-predicate `tia`.
    pub fn kosraean() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Yapese: Austronesian (Oceanic) VSO in Latin script with post-nominal
    /// adjectives, bare predicates (`Gaʼ tabinaw.`), and pre-predicate `daab`.
    pub fn yapese() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sora: Munda Austroasiatic SOV in Sora Sompeng script (`Sora`, uncased)
    /// with pre-nominal adjectives, bare predicates (`𑃒𑃝𑃐 𑃓𑃛𑃚.`), and
    /// pre-predicate negation `𑃐𑃓`.
    pub fn sora() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Bassa: Kru Niger-Congo SVO in Bassa Vah script (`Bass`, uncased) with
    /// post-nominal adjectives, bare predicates (`𖫕𖫧𖫧 𖫡𖫪.`), and pre-predicate
    /// negation `𖫕𖫬`.
    pub fn bassa() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sylheti: Eastern Indo-Aryan SOV in Syloti Nagri script (`Sylo`, uncased)
    /// with pre-nominal adjectives, bare predicates (`ꠊꠞ ꠛꠠ.`), and
    /// pre-predicate negation `ꠘꠣ`.
    pub fn sylheti() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Western Kayah (Kayah Li): Karenic Sino-Tibetan SVO in Kayah Li script
    /// (`Kali`, uncased) with post-nominal adjectives, bare predicates
    /// (`ꤒꤟꤢ ꤒꤛꤢ.`), and post-predicate negation `ꤒꤤ`.
    pub fn western_kayah() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Pahlavi (Middle Persian): Western Iranian SOV in Inscriptional Pahlavi
    /// script (`Phli`, RTL, uncased) with post-nominal adjectives, bare
    /// predicates (`𐭧𐭠𐭭𐭪 𐭥𐭦𐭥𐭪.`), and pre-predicate negation `𐭭𐭠`.
    pub fn pahlavi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Sogdian: Eastern Iranian SOV in Sogdian script (`Sogd`, RTL, uncased)
    /// with pre-nominal adjectives, bare predicates (`𐼺𐼷𐽀𐼸 𐼺𐼴𐽀𐼸.`), and
    /// pre-predicate negation `𐼽𐼰`.
    pub fn sogdian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ho: Munda Austroasiatic SOV in Warang Citi script (`Wara`, uncased)
    /// with pre-nominal adjectives, bare predicates (`𑣉𑣘𑣁 𑣖𑣁𑣜𑣁𑣍.`), and
    /// pre-predicate negation `𑣌𑣁`.
    pub fn ho() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Mende: Mande Niger-Congo SOV in Mende Kikakui syllabary (`Mend`, RTL,
    /// uncased) with post-nominal adjectives, bare predicates (`𞠑𞠓 𞠖𞠘.`), and
    /// post-predicate negation `𞠚𞠜`.
    pub fn mende() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lycian: Anatolian Indo-European SOV in Lycian script (`Lyci`, uncased)
    /// with post-nominal adjectives, bare predicates (`𐊕𐊖𐊗 𐊋𐊄𐊅.`), and
    /// pre-predicate negation `𐊏𐊁`.
    pub fn lycian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Khoekhoe (Nama): Khoe-Kwadi SOV in Latin script with click consonants
    /// (`ǀ`/`ǁ`/`ǃ`/`ǂ`), pre-nominal adjectives, bare predicates (`Oms kai.`),
    /// and post-predicate negation `tama`.
    pub fn khoekhoe() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Pali: Middle Indo-Aryan SOV in Brahmi script (`Brah`, uncased) with
    /// pre-nominal adjectives, bare predicates (`𑀕𑁂𑀳 𑀫𑀳𑀦𑁆𑀢.`), and
    /// pre-predicate negation `𑀦`.
    pub fn pali() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Gandhari: Northwestern Prakrit SOV in Kharoshthi script (`Khar`, RTL,
    /// uncased) with pre-nominal adjectives, bare predicates (`𐨒𐨱 𐨨𐨱𐨟.`), and
    /// pre-predicate negation `𐨣`.
    pub fn gandhari() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Saurashtra: Western Indo-Aryan SOV in Saurashtra script (`Saur`, uncased)
    /// with pre-nominal adjectives, bare predicates (`ꢕꢬ ꢪꢸꢞꢸ.`), and
    /// pre-predicate negation `ꢥꢶ`.
    pub fn saurashtra() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Dogri: Western Pahari Indo-Aryan SOV in Dogra script (`Dogr`, uncased)
    /// with pre-nominal adjectives, bare predicates (`𑠌𑠤 𑠠𑠖𑠬.`), and
    /// pre-predicate negation `𑠝𑠩`.
    pub fn dogri() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Aheri Gondi: South-Central Dravidian SOV in Masaram Gondi script (`Gonm`,
    /// uncased) with pre-nominal adjectives, bare predicates (`𑴤𑴮𑴦 𑴠𑴦𑴮.`), and
    /// post-predicate negation `𑴜𑴤`.
    pub fn aheri_gondi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Wancho Naga: Sino-Tibetan SOV in Wancho script (`Wcho`, uncased) with
    /// post-nominal adjectives, bare predicates (`𞋄𞋁𞋆 𞋂𞋁𞋇.`), and
    /// post-predicate negation `𞋈𞋁`.
    pub fn wancho() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tangut (Xixia): Qiangic Sino-Tibetan SOV in Tangut logographic script
    /// (`Tang`, uncased) with post-nominal adjectives, bare predicates (`𗡬 𗊤.`),
    /// and pre-predicate negation `𗗙`.
    pub fn tangut() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Buhid: Austronesian (South Mangyan) VSO in Buhid script (`Buhd`, uncased)
    /// with post-nominal adjectives, bare predicates (`ᝇᝃ ᝊᝎ.`), and
    /// pre-predicate negation `ᝈᝆ`.
    pub fn buhid() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hanunoo: Austronesian (South Mangyan) VSO in Hanunoo script (`Hano`,
    /// uncased) with post-nominal adjectives, bare predicates (`ᜧᜣ ᜪᜮ.`), and
    /// pre-predicate negation `ᜨᜦ`.
    pub fn hanunoo() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tagbanwa: Austronesian (Kalamian/Palawan) VSO in Tagbanwa script (`Tagb`,
    /// uncased) with post-nominal adjectives, bare predicates (`ᝧᝣ ᝪᝮ.`), and
    /// pre-predicate negation `ᝨᝦ`.
    pub fn tagbanwa() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Carian: Anatolian Indo-European SOV in Carian script (`Cari`, uncased).
    pub fn carian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lydian: Anatolian Indo-European SOV in Lydian script (`Lydi`, RTL, uncased).
    pub fn lydian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hieroglyphic Luwian: Anatolian Indo-European SOV in Anatolian Hieroglyphs (`Hluw`, uncased).
    pub fn hieroglyphic_luwian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Meroitic: Ancient Kushite SOV in Meroitic Cursive script (`Merc`, RTL, uncased).
    pub fn meroitic() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ancient North Arabian: Semitic VSO in Old North Arabian script (`Narb`, RTL, uncased).
    pub fn ancient_north_arabian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Nsubj, 0),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbInitial,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Manichaean Middle Persian: Western Iranian SOV in Manichaean script (`Mani`, RTL, uncased).
    pub fn manichaean_middle_persian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Adilabad Gondi: Dravidian SOV in Gunjala Gondi script (`Gong`, uncased).
    pub fn adilabad_gondi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Rejang: Austronesian (Sumatran) SVO in Rejang script (`Rjng`, uncased).
    pub fn rejang() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Lü (Tai Lue): Southwestern Tai SVO in New Tai Lue script (`Talu`, uncased).
    pub fn tai_lue() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ahom: Kra-Dai SVO in Ahom script (`Ahom`, uncased).
    pub fn ahom() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Chorasmian: Eastern Iranian SOV in Chorasmian script (`Chrs`, RTL, uncased).
    pub fn chorasmian() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Zhang-Zhung: West Himalayan Sino-Tibetan SOV in Marchen script (`Marc`, uncased).
    pub fn zhang_zhung() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Kitan: Para-Mongolic SOV in Khitan Small Script (`Kits`, uncased).
    pub fn kitan() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hmong Daw: Hmong-Mien SVO in Pahawh Hmong script (`Hmng`, uncased).
    pub fn hmong_daw() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Hmong Njua: Hmong-Mien SVO in Nyiakeng Puachue Hmong script (`Hmnp`, uncased).
    pub fn hmong_njua() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tedim Chin: Kuki-Chin Sino-Tibetan SOV in Pau Cin Hau script (`Pauc`, uncased).
    pub fn tedim_chin() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Large Flowery Miao: Hmong-Mien SVO in Pollard Miao script (`Plrd`, uncased).
    pub fn large_flowery_miao() -> Self {
        let mut rules = vec![
            Rule::after(UniversalRelation::Amod, 1),
            Rule::before(UniversalRelation::Advmod, 5).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Never,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Old Uighur: Old Turkic SOV in Old Uyghur script (`Ougr`, RTL, uncased).
    pub fn old_uighur() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Toto: Sino-Tibetan SOV in Toto script (`Toto`, uncased).
    pub fn toto() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Amod, 4),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Tase Naga (Tangsa): Sino-Tibetan SOV in Tangsa script (`Tnsa`, uncased).
    pub fn tase_naga() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::after(UniversalRelation::Amod, 1),
            Rule::after(UniversalRelation::Advmod, 0).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Udi (Nakh-Daghestanian SOV in Caucasian Albanian script `Aghb`).
    pub fn udi() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Obj, 3),
            Rule::before(UniversalRelation::Advmod, 4).only(&["Polarity=Neg"]),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::Before),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::VerbLast,
            case_marking: CaseMarking::None,
            orthography: Orthography {
                cased: false,
                ..Orthography::spaced()
            },
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Ancient Greek (Indo-European SOV in Cypriot Syllabary `Cprt`).
    pub fn ancient_greek() -> Self {
        Self::udi()
    }

    /// Linear A (Minoan SOV in Linear A script `Lina`).
    pub fn linear_a() -> Self {
        Self::udi()
    }

    /// Mycenaean Greek (Indo-European SOV in Linear B script `Linb`).
    pub fn mycenaean_greek() -> Self {
        Self::udi()
    }

    /// Medefaidrin (constructed liturgical SVO language in bicameral Medefaidrin script `Medf`).
    pub fn medefaidrin() -> Self {
        let mut rules = vec![
            Rule::before(UniversalRelation::Nsubj, 2),
            Rule::before(UniversalRelation::Advmod, 3).only(&["Polarity=Neg"]),
            Rule::after(UniversalRelation::Obj, 1),
            Rule::after(UniversalRelation::Amod, 1),
        ];
        rules.extend(shared());
        Self {
            order: Linearization::new(rules, Side::After),
            agreement: Agreement::new(&[], &[]),
            suffixes: Vec::new(),
            fusions: Vec::new(),
            relatives: Vec::new(),
            case: Vec::new(),
            null_subject: NullSubject::Always,
            clause_order: ClauseOrder::SubjectFirst,
            case_marking: CaseMarking::None,
            orthography: Orthography::spaced(),
            numbers: NumberFormat::english(),
            inflects: vec![FeatureName::TENSE],
            predicate: Predicate::Bare,
            articles: ArticleSystem::None,
        }
    }

    /// Classical Mongolian (Mongolic SOV with post-verbal negation in Soyombo script `Soyo`).
    pub fn classical_mongolian() -> Self {
        Self::tase_naga()
    }

    /// Mundari (Austroasiatic Munda SOV in Nag Mundari script `Nagm`).
    pub fn mundari() -> Self {
        Self::udi()
    }

    /// Saraiki (Indo-Aryan SOV in Multani script `Mult`).
    pub fn saraiki() -> Self {
        Self::udi()
    }

    /// Mandeali (Western Pahari SOV in Takri script `Takr`).
    pub fn mandeali() -> Self {
        Self::udi()
    }

    /// Kachhi (Indo-Aryan SOV in Khojki script `Khoj`).
    pub fn kachhi() -> Self {
        Self::udi()
    }

    /// Northern Kurdish (Indo-Iranian SOV in Yezidi script `Yezi`).
    pub fn northern_kurdish() -> Self {
        Self::udi()
    }

    /// Classical Newari (Sino-Tibetan SOV in Newa script `Newa`).
    pub fn classical_newari() -> Self {
        Self::udi()
    }

    /// Tosk Albanian (Indo-European SVO in bicameral Vithkuqi script `Vith`).
    pub fn tosk_albanian() -> Self {
        Self::medefaidrin()
    }

    /// Xiang Chinese (Sino-Tibetan SVO in Nüshu script `Nshu`).
    pub fn xiang_chinese() -> Self {
        let mut p = Self::medefaidrin();
        p.orthography.cased = false;
        p
    }

    /// Halh Mongolian (Mongolic SOV with post-verbal negation in Zanabazar Square `Zanb`).
    pub fn halh_mongolian() -> Self {
        Self::classical_mongolian()
    }

    /// Elamite (ancient isolate SOV in Elymaic script `Elym`).
    pub fn elamite() -> Self {
        Self::udi()
    }

    /// Marwari (Indo-Aryan SOV in Mahajani script `Mahj`).
    pub fn marwari() -> Self {
        Self::udi()
    }

    /// Komi-Permyak (Uralic SOV in Old Permic script `Perm`).
    pub fn komi_permyak() -> Self {
        Self::udi()
    }

    /// Old Hungarian (Uralic SOV in bicameral Old Hungarian script `Hung`).
    pub fn old_hungarian() -> Self {
        let mut p = Self::udi();
        p.orthography.cased = true;
        p
    }

    /// Maharastri Prakrit (Indo-Aryan SOV in Siddham script `Sidd`).
    pub fn maharastri_prakrit() -> Self {
        Self::udi()
    }

    /// Sauraseni Prakrit (Indo-Aryan SOV in Bhaiksuki script `Bhks`).
    pub fn sauraseni_prakrit() -> Self {
        Self::udi()
    }

    /// Kangri (Western Pahari SOV in Sharada script `Shrd`).
    pub fn kangri() -> Self {
        Self::udi()
    }

    /// Angika (Indo-Aryan SOV in Tirhuta script `Tirh`).
    pub fn angika() -> Self {
        Self::udi()
    }

    /// Classical Syriac (Semitic SVO in Palmyrene script `Palm`).
    pub fn classical_syriac() -> Self {
        Self::xiang_chinese()
    }

    /// Old Aramaic (Semitic SVO in Nabataean script `Nbat`).
    pub fn old_aramaic() -> Self {
        Self::xiang_chinese()
    }

    /// Jewish Babylonian Aramaic (Semitic SVO in Hatran script `Hatr`).
    pub fn jewish_babylonian_aramaic() -> Self {
        Self::xiang_chinese()
    }

    /// Sindhi Bhil (Indo-Aryan SOV in Khudawadi script `Sind`).
    pub fn sindhi_bhil() -> Self {
        Self::udi()
    }

    /// Eteocypriot (ancient isolate SOV in Cypro-Minoan script `Cpmn`).
    pub fn eteocypriot() -> Self {
        Self::udi()
    }

    /// Arbëreshë Albanian (Indo-European SVO in Elbasan script `Elba`).
    pub fn arbereshe_albanian() -> Self {
        Self::xiang_chinese()
    }

    /// Tulu (Dravidian SOV in Grantha script `Gran`).
    pub fn tulu() -> Self {
        Self::udi()
    }

    /// Mandar (Austronesian SVO in Makasar script `Maka`).
    pub fn mandar() -> Self {
        Self::xiang_chinese()
    }

    /// Old Malay (Austronesian SVO in Kawi script `Kawi`).
    pub fn old_malay() -> Self {
        Self::xiang_chinese()
    }

    /// Bactrian (Indo-Iranian SOV in Psalter Pahlavi script `Phlp`).
    pub fn bactrian() -> Self {
        Self::udi()
    }

    /// Median (Indo-Iranian SOV in Old Sogdian script `Sogo`).
    pub fn median() -> Self {
        Self::udi()
    }

    /// Old Nubian (Nubian SOV with post-verbal negation in Meroitic Hieroglyphs `Mero`).
    pub fn old_nubian() -> Self {
        Self::classical_mongolian()
    }

    /// Literary Chinese (Sino-Tibetan SVO in Bopomofo script `Bopo`).
    pub fn literary_chinese() -> Self {
        Self::xiang_chinese()
    }

    /// Veddah (Indo-Aryan SOV in Dives Akuru script `Diak`).
    pub fn veddah() -> Self {
        Self::udi()
    }

    /// Badaga (Dravidian SOV in Nandinagari script `Nand`).
    pub fn badaga() -> Self {
        Self::udi()
    }

    /// Middle English (Indo-European SVO in bicameral Deseret script `Dsrt`).
    pub fn middle_english() -> Self {
        Self::medefaidrin()
    }

    /// Yola (Indo-European SVO in Shavian script `Shaw`).
    pub fn yola() -> Self {
        Self::xiang_chinese()
    }

    /// Gheg Albanian (Indo-European SVO in Todhri script `Todr`).
    pub fn gheg_albanian() -> Self {
        Self::xiang_chinese()
    }

    /// Bantawa (Sino-Tibetan Kiranti SOV in Kirat Rai script `Krai`).
    pub fn bantawa() -> Self {
        Self::udi()
    }

    /// Gurung (Sino-Tibetan SOV in Gurung Khema script `Gukh`).
    pub fn gurung() -> Self {
        Self::udi()
    }

    /// Sunwar (Sino-Tibetan Kiranti SOV in Sunuwar script `Sunu`).
    pub fn sunwar() -> Self {
        Self::udi()
    }

    /// Gambian Wolof (Niger-Congo SVO in bicameral Garay script `Gara`).
    pub fn gambian_wolof() -> Self {
        Self::medefaidrin()
    }

    /// Korku (Austroasiatic Munda SOV in Ol Onal script `Onao`).
    pub fn korku() -> Self {
        Self::udi()
    }

    /// Kodava (Dravidian SOV in Tulu-Tigalari script `Tutg`).
    pub fn kodava() -> Self {
        Self::udi()
    }

    /// Middle French (Indo-European SVO in Duployan shorthand `Dupl`).
    pub fn middle_french() -> Self {
        Self::xiang_chinese()
    }

    /// Filipino (Austronesian SVO in Tagalog/Baybayin script `Tglg`).
    pub fn filipino() -> Self {
        Self::xiang_chinese()
    }

    /// Xhosa (Nguni Bantu SVO in Latin script).
    pub fn xhosa() -> Self {
        Self::medefaidrin()
    }

    /// Luxembourgish (West Germanic SVO in Latin script).
    pub fn luxembourgish() -> Self {
        Self::medefaidrin()
    }

    /// Norwegian Nynorsk (North Germanic SVO in Latin script).
    pub fn norwegian_nynorsk() -> Self {
        Self::medefaidrin()
    }

    /// Tok Pisin (English-lexifier Creole SVO in Latin script).
    pub fn tok_pisin() -> Self {
        Self::medefaidrin()
    }

    /// Central Kurdish / Sorani (Indo-Iranian SOV in Arabic script).
    pub fn central_kurdish() -> Self {
        Self::udi()
    }

    /// Awadhi (Indo-Aryan SOV in Devanagari script).
    pub fn awadhi() -> Self {
        Self::udi()
    }

    /// Chhattisgarhi (Indo-Aryan SOV in Devanagari script).
    pub fn chhattisgarhi() -> Self {
        Self::udi()
    }

    /// Haryanvi (Indo-Aryan SOV in Devanagari script).
    pub fn haryanvi() -> Self {
        Self::udi()
    }

    /// Shan (Kra-Dai analytic SVO in unspaced Myanmar script, `LexiconMorphology`).
    pub fn shan() -> Self {
        Self::lao()
    }

    /// Mon (Austroasiatic analytic SVO in unspaced Myanmar script, `LexiconMorphology`).
    pub fn mon() -> Self {
        Self::khmer()
    }

    /// Afar (Cushitic Afro-Asiatic SOV in Latin script).
    pub fn afar() -> Self {
        Self::old_hungarian()
    }

    /// Cantonese (Sino-Tibetan analytic SVO in Latin Jyutping/Yale romanization).
    pub fn cantonese() -> Self {
        Self::medefaidrin()
    }

    /// Min Nan Chinese / Hokkien (Sino-Tibetan analytic SVO in Latin Pe̍h-ōe-jī).
    pub fn min_nan_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Bavarian (West Germanic SVO in Latin script).
    pub fn bavarian() -> Self {
        Self::medefaidrin()
    }

    /// Luyia (Bantu Niger-Congo SVO in Latin script).
    pub fn luyia() -> Self {
        Self::medefaidrin()
    }

    /// Kamba (Bantu Niger-Congo SVO in Latin script).
    pub fn kamba() -> Self {
        Self::medefaidrin()
    }

    /// Nyankole / Runyankore (Bantu Niger-Congo SVO in Latin script).
    pub fn nyankole() -> Self {
        Self::medefaidrin()
    }

    /// Acoli (Western Nilotic SVO in Latin script).
    pub fn acoli() -> Self {
        Self::medefaidrin()
    }

    /// Kumaoni (Central Pahari Indo-Aryan SOV in Devanagari script).
    pub fn kumaoni() -> Self {
        Self::udi()
    }

    /// Garhwali (Central Pahari Indo-Aryan SOV in Devanagari script).
    pub fn garhwali() -> Self {
        Self::udi()
    }

    /// Southern Kurdish (Northwestern Iranian SOV in Arabic script).
    pub fn southern_kurdish() -> Self {
        Self::udi()
    }

    /// Wu Chinese / Shanghainese (Sino-Tibetan SVO in Latin Wugniu romanization).
    pub fn wu_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Hakka Chinese (Sino-Tibetan SVO in Latin Pha̍k-fa-sṳ).
    pub fn hakka_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Central Atlas Tamazight (Berber Afro-Asiatic SVO in Latin script).
    pub fn central_atlas_tamazight() -> Self {
        Self::medefaidrin()
    }

    /// Cusco Quechua (Quechuan SOV in Latin script).
    pub fn cusco_quechua() -> Self {
        Self::old_hungarian()
    }

    /// Northern Frisian (West Germanic SVO in Latin script).
    pub fn northern_frisian() -> Self {
        Self::medefaidrin()
    }

    /// Ewondo (Bantu Niger-Congo SVO in Latin script).
    pub fn ewondo() -> Self {
        Self::medefaidrin()
    }

    /// Chiga / Rukiga (Bantu Niger-Congo SVO in Latin script).
    pub fn chiga() -> Self {
        Self::medefaidrin()
    }

    /// Meru / Kimeru (Bantu Niger-Congo SVO in Latin script).
    pub fn meru() -> Self {
        Self::medefaidrin()
    }

    /// Teso / Ateso (Eastern Nilotic SVO in Latin script).
    pub fn teso() -> Self {
        Self::medefaidrin()
    }

    /// Guadeloupean Creole French (Antillean French-lexifier Creole SVO in Latin script).
    pub fn guadeloupean_creole() -> Self {
        Self::medefaidrin()
    }

    /// Tachelhit / Shilha (Berber Afro-Asiatic SVO in Latin script).
    pub fn tachelhit() -> Self {
        Self::medefaidrin()
    }

    /// Tarifit (Berber Afro-Asiatic SVO in Latin script).
    pub fn tarifit() -> Self {
        Self::medefaidrin()
    }

    /// Gan Chinese (Sino-Tibetan SVO in Latin romanization).
    pub fn gan_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Min Dong / Fuzhou Chinese (Sino-Tibetan SVO in Latin Bàng-uâ-cê).
    pub fn min_dong_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Jinyu / Jin Chinese (Sino-Tibetan SVO in Latin romanization).
    pub fn jinyu_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Min Bei Chinese (Sino-Tibetan SVO in Latin romanization).
    pub fn min_bei_chinese() -> Self {
        Self::medefaidrin()
    }

    /// Dhundari / Jaipuri Rajasthani (Indo-Aryan SOV in Devanagari script).
    pub fn dhundari() -> Self {
        Self::udi()
    }

    /// Mewari (Indo-Aryan SOV in Devanagari script).
    pub fn mewari() -> Self {
        Self::udi()
    }

    /// Bagheli (Eastern Hindi Indo-Aryan SOV in Devanagari script).
    pub fn bagheli() -> Self {
        Self::udi()
    }

    /// Bundeli (Western Hindi Indo-Aryan SOV in Devanagari script).
    pub fn bundeli() -> Self {
        Self::udi()
    }

    /// Twi (Kwa Niger-Congo SVO in Latin script).
    pub fn twi() -> Self {
        Self::medefaidrin()
    }

    /// Nigerian Fulfulde (Atlantic Niger-Congo SVO in Latin script).
    pub fn nigerian_fulfulde() -> Self {
        Self::medefaidrin()
    }

    /// Baoulé (Kwa Niger-Congo SVO in Latin script).
    pub fn baoule() -> Self {
        Self::medefaidrin()
    }

    /// Luba-Lulua / Tshiluba (Bantu Niger-Congo SVO in Latin script).
    pub fn luba_lulua() -> Self {
        Self::medefaidrin()
    }

    /// Makhuwa (Bantu Niger-Congo SVO in Latin script).
    pub fn makhuwa() -> Self {
        Self::medefaidrin()
    }

    /// Yao / Chiyao (Bantu Niger-Congo SVO in Latin script).
    pub fn yao() -> Self {
        Self::medefaidrin()
    }

    /// Kalenjin (Southern Nilotic SVO in Latin script).
    pub fn kalenjin() -> Self {
        Self::medefaidrin()
    }

    /// Bagri (Rajasthani Indo-Aryan SOV in Devanagari script).
    pub fn bagri() -> Self {
        Self::udi()
    }

    /// Malvi (Rajasthani Indo-Aryan SOV in Devanagari script).
    pub fn malvi() -> Self {
        Self::udi()
    }

    /// Bhili (Indo-Aryan SOV in Devanagari script).
    pub fn bhili() -> Self {
        Self::udi()
    }

    /// Bosnian (`bs`): South Slavic SVO in Latin script.
    pub fn bosnian() -> Self {
        Self::medefaidrin()
    }

    /// Western Punjabi (`pnb`): Indo-Aryan SOV in Shahmukhi (Arabic) script.
    pub fn western_punjabi() -> Self {
        Self::udi()
    }

    /// Marwari (`rwr`): Rajasthani Indo-Aryan SOV in Devanagari script.
    pub fn marwari_india() -> Self {
        Self::udi()
    }

    /// Kurukh (`kru`): North Dravidian SOV in Devanagari script.
    pub fn kurukh() -> Self {
        Self::udi()
    }

    /// Gondi (`gon`): South-Central Dravidian SOV in Devanagari script.
    pub fn gondi() -> Self {
        Self::udi()
    }

    /// Dagbani (`dag`): Gur (Niger-Congo) SVO in Latin script.
    pub fn dagbani() -> Self {
        Self::medefaidrin()
    }

    /// Edo (`bin`): Edoid (Niger-Congo) SVO in Latin script.
    pub fn edo() -> Self {
        Self::medefaidrin()
    }

    /// Soga (`xog`): Bantu SVO in Latin script.
    pub fn soga() -> Self {
        Self::medefaidrin()
    }

    /// Lozi (`loz`): Bantu SVO in Latin script.
    pub fn lozi() -> Self {
        Self::medefaidrin()
    }

    /// S'gaw Karen (`ksw`): Karenic (Sino-Tibetan) SVO in unspaced Myanmar script.
    pub fn sgaw_karen() -> Self {
        Self::lao()
    }

    /// Tonga (`toi`, Zambia): Bantu SVO in Latin script.
    pub fn tonga_zambia() -> Self {
        Self::medefaidrin()
    }

    /// Nyoro (`nyo`): Bantu SVO in Latin script.
    pub fn nyoro() -> Self {
        Self::medefaidrin()
    }

    /// Maasai (`mas`): Nilotic SVO in Latin script.
    pub fn maasai() -> Self {
        Self::medefaidrin()
    }

    /// Ga (`gaa`): Kwa (Niger-Congo) SVO in Latin script.
    pub fn ga() -> Self {
        Self::medefaidrin()
    }

    /// Kachin / Jingpho (`kac`): Sino-Tibetan SOV in Latin script.
    pub fn kachin() -> Self {
        Self::old_hungarian()
    }

    /// Bodo (`brx`): Sino-Tibetan SOV in Devanagari script.
    pub fn bodo() -> Self {
        Self::udi()
    }

    /// Garo (`grt`): Sino-Tibetan SOV in Latin script.
    pub fn garo() -> Self {
        Self::old_hungarian()
    }

    /// Kok Borok (`trp`): Sino-Tibetan SOV in Latin script.
    pub fn kok_borok() -> Self {
        Self::old_hungarian()
    }

    /// Hakha Chin (`cnh`): Sino-Tibetan SOV in Latin script.
    pub fn hakha_chin() -> Self {
        Self::old_hungarian()
    }

    /// Ndau (`ndc`): Bantu SVO in Latin script.
    pub fn ndau() -> Self {
        Self::medefaidrin()
    }

    /// Nzima (`nzi`): Kwa (Niger-Congo) SVO in Latin script.
    pub fn nzima() -> Self {
        Self::medefaidrin()
    }

    /// Tooro (`ttj`): Bantu SVO in Latin script.
    pub fn tooro() -> Self {
        Self::medefaidrin()
    }

    /// Gusii (`guz`): Bantu SVO in Latin script.
    pub fn gusii() -> Self {
        Self::medefaidrin()
    }

    /// Taita (`dav`): Bantu SVO in Latin script.
    pub fn taita() -> Self {
        Self::medefaidrin()
    }

    /// Farefare (`gur`): Gur (Niger-Congo) SVO in Latin script.
    pub fn farefare() -> Self {
        Self::medefaidrin()
    }

    /// Tyap (`kcg`): Plateau (Niger-Congo) SVO in Latin script.
    pub fn tyap() -> Self {
        Self::medefaidrin()
    }

    /// Obolo (`ann`): Cross River (Niger-Congo) SVO in Latin script.
    pub fn obolo() -> Self {
        Self::medefaidrin()
    }

    /// Pwo Western Karen (`pwo`): Karenic (Sino-Tibetan) SVO in unspaced Myanmar script.
    pub fn pwo_western_karen() -> Self {
        Self::lao()
    }

    /// Ibibio (`ibb`): Cross River (Niger-Congo) SVO in Latin script.
    pub fn ibibio() -> Self {
        Self::medefaidrin()
    }

    /// Kaonde (`kqn`): Bantu SVO in Latin script.
    pub fn kaonde() -> Self {
        Self::medefaidrin()
    }

    /// Maguindanaon (`mdh`): Philippine Austronesian SVO in Latin script.
    pub fn maguindanaon() -> Self {
        Self::medefaidrin()
    }

    /// Maranao (`mrw`): Philippine Austronesian SVO in Latin script.
    pub fn maranao() -> Self {
        Self::medefaidrin()
    }

    /// Tausug (`tsg`): Philippine Austronesian SVO in Latin script.
    pub fn tausug() -> Self {
        Self::medefaidrin()
    }

    /// Gorontalo (`gor`): Sulawesi Austronesian SVO in Latin script.
    pub fn gorontalo() -> Self {
        Self::medefaidrin()
    }

    /// Nias (`nia`): Sumatra Austronesian SVO in Latin script.
    pub fn nias() -> Self {
        Self::medefaidrin()
    }

    /// Tzotzil (`tzo`): Mayan SVO in Latin script.
    pub fn tzotzil() -> Self {
        Self::medefaidrin()
    }

    /// Tzeltal (`tzh`): Mayan SVO in Latin script.
    pub fn tzeltal() -> Self {
        Self::medefaidrin()
    }

    /// Mam (`mam`): Mayan SVO in Latin script.
    pub fn mam() -> Self {
        Self::medefaidrin()
    }

    /// Kekchí (`kek`): Mayan SVO in Latin script.
    pub fn kekchi() -> Self {
        Self::medefaidrin()
    }

    /// Kaqchikel (`cak`): Mayan SVO in Latin script.
    pub fn kaqchikel() -> Self {
        Self::medefaidrin()
    }

    /// Lahu (`lhu`): Tibeto-Burman (Sino-Tibetan) in Latin script.
    pub fn lahu() -> Self {
        Self::medefaidrin()
    }

    /// Akha (`ahk`): Tibeto-Burman (Sino-Tibetan) in Latin script.
    pub fn akha() -> Self {
        Self::medefaidrin()
    }

    /// Miskito (`miq`): Misumalpan in Latin script.
    pub fn miskito() -> Self {
        Self::medefaidrin()
    }

    /// Asháninka (`cni`): Arawakan in Latin script.
    pub fn ashaninka() -> Self {
        Self::medefaidrin()
    }

    /// Aguaruna (`agr`): Chicham (Jivaroan) in Latin script.
    pub fn aguaruna() -> Self {
        Self::medefaidrin()
    }

    /// Ngäbere (`gym`): Chibchan in Latin script.
    pub fn ngabere() -> Self {
        Self::medefaidrin()
    }

    /// Nheengatu (`yrl`): Tupian in Latin script.
    pub fn nheengatu() -> Self {
        Self::medefaidrin()
    }

    /// South Bolivian Quechua (`quh`): Quechuan in Latin script.
    pub fn south_bolivian_quechua() -> Self {
        Self::medefaidrin()
    }

    /// Central Aymara (`ayr`): Aymaran in Latin script.
    pub fn central_aymara() -> Self {
        Self::medefaidrin()
    }

    /// Paraguayan Guaraní (`gug`): Tupian in Latin script.
    pub fn paraguayan_guarani() -> Self {
        Self::medefaidrin()
    }

    /// Aklanon (`akl`): Philippine Austronesian in Latin script.
    pub fn aklanon() -> Self {
        Self::medefaidrin()
    }

    /// Q'anjob'al (`kjb`): Mayan in Latin script.
    pub fn qanjobal() -> Self {
        Self::medefaidrin()
    }

    /// Ixil (`ixl`): Mayan in Latin script.
    pub fn ixil() -> Self {
        Self::medefaidrin()
    }

    /// Poqomchi' (`poh`): Mayan in Latin script.
    pub fn poqomchi() -> Self {
        Self::medefaidrin()
    }

    /// Popti' (`jac`): Mayan in Latin script.
    pub fn popti() -> Self {
        Self::medefaidrin()
    }

    /// Betawi (`bew`): Malayic Austronesian in Latin script.
    pub fn betawi() -> Self {
        Self::medefaidrin()
    }

    /// Ayacucho Quechua (`quy`): Quechuan in Latin script.
    pub fn ayacucho_quechua() -> Self {
        Self::medefaidrin()
    }

    /// Imbabura Highland Quichua (`qvi`): Quechuan in Latin script.
    pub fn imbabura_highland_quichua() -> Self {
        Self::medefaidrin()
    }

    /// Bribri (`bzd`): Chibchan in Latin script.
    pub fn bribri() -> Self {
        Self::medefaidrin()
    }

    /// Shuar (`jiv`): Chicham (Jivaroan) in Latin script.
    pub fn shuar() -> Self {
        Self::medefaidrin()
    }

    /// Zapotec (`zap`): Otomanguean in Latin script.
    pub fn zapotec() -> Self {
        Self::medefaidrin()
    }

    /// Mixtec (`mix`): Otomanguean in Latin script.
    pub fn mixtec() -> Self {
        Self::medefaidrin()
    }

    /// Mezquital Otomi (`ote`): Otomanguean in Latin script.
    pub fn mezquital_otomi() -> Self {
        Self::medefaidrin()
    }

    /// Central Mazahua (`maz`): Otomanguean in Latin script.
    pub fn central_mazahua() -> Self {
        Self::medefaidrin()
    }

    /// Eastern Huasteca Nahuatl (`nhe`): Uto-Aztecan in Latin script.
    pub fn eastern_huasteca_nahuatl() -> Self {
        Self::medefaidrin()
    }

    /// Western Huasteca Nahuatl (`nhw`): Uto-Aztecan in Latin script.
    pub fn western_huasteca_nahuatl() -> Self {
        Self::medefaidrin()
    }

    /// Awa-Cuaiquer (`kwi`): Barbacoan in Latin script.
    pub fn awa_cuaiquer() -> Self {
        Self::medefaidrin()
    }

    /// Tsafiki (`cof`): Barbacoan in Latin script.
    pub fn tsafiki() -> Self {
        Self::medefaidrin()
    }

    /// Cha'palaa (`cbi`): Barbacoan in Latin script.
    pub fn chapalaa() -> Self {
        Self::medefaidrin()
    }

    /// Western Bolivian Guaraní (`gnw`): Tupian in Latin script.
    pub fn western_bolivian_guarani() -> Self {
        Self::medefaidrin()
    }

    /// Tuvaluan (`tvl`): Polynesian Austronesian in Latin script.
    pub fn tuvaluan() -> Self {
        Self::medefaidrin()
    }

    /// Niuean (`niu`): Polynesian Austronesian in Latin script.
    pub fn niuean() -> Self {
        Self::medefaidrin()
    }

    /// Rarotongan (`rar`): Polynesian Austronesian in Latin script.
    pub fn rarotongan() -> Self {
        Self::medefaidrin()
    }

    /// Wallisian (`wls`): Polynesian Austronesian in Latin script.
    pub fn wallisian() -> Self {
        Self::medefaidrin()
    }

    /// East Futunan (`fud`): Polynesian Austronesian in Latin script.
    pub fn east_futunan() -> Self {
        Self::medefaidrin()
    }

    /// Fiji Hindi (`hif`): Indo-Aryan in Latin script.
    pub fn fiji_hindi() -> Self {
        Self::medefaidrin()
    }

    /// Pijin (`pis`): English-lexifier creole in Latin script.
    pub fn pijin() -> Self {
        Self::medefaidrin()
    }

    /// Motu (`meu`): Oceanic Austronesian in Latin script.
    pub fn motu() -> Self {
        Self::medefaidrin()
    }

    /// Matsés (`mcf`): Panoan in Latin script.
    pub fn matses() -> Self {
        Self::medefaidrin()
    }

    /// Cubeo (`cub`): Tucanoan in Latin script.
    pub fn cubeo() -> Self {
        Self::medefaidrin()
    }

    /// Warlpiri (`wbp`): Pama-Nyungan in Latin script.
    pub fn warlpiri() -> Self {
        Self::medefaidrin()
    }

    /// Pitjantjatjara (`pjt`): Pama-Nyungan in Latin script.
    pub fn pitjantjatjara() -> Self {
        Self::medefaidrin()
    }

    /// Eastern Arrernte (`aer`): Pama-Nyungan in Latin script.
    pub fn eastern_arrernte() -> Self {
        Self::medefaidrin()
    }

    /// Tiwi (`tiw`): Tiwian isolate in Latin script.
    pub fn tiwi() -> Self {
        Self::medefaidrin()
    }

    /// East Kewa (`kjs`): Nuclear Trans New Guinea in Latin script.
    pub fn east_kewa() -> Self {
        Self::medefaidrin()
    }

    /// Enga (`enq`): Nuclear Trans New Guinea in Latin script.
    pub fn enga() -> Self {
        Self::medefaidrin()
    }

    /// Central Melanau (`mel`): Austronesian in Latin script.
    pub fn central_melanau() -> Self {
        Self::medefaidrin()
    }

    /// Tuyuca (`tue`): Tucanoan in Latin script.
    pub fn tuyuca() -> Self {
        Self::medefaidrin()
    }

    /// Epena (`sja`): Chocoan in Latin script.
    pub fn epena() -> Self {
        Self::medefaidrin()
    }

    /// Desano (`des`): Tucanoan in Latin script.
    pub fn desano() -> Self {
        Self::medefaidrin()
    }

    /// Kuman (`kue`): Nuclear Trans New Guinea in Latin script.
    pub fn kuman() -> Self {
        Self::medefaidrin()
    }

    /// Gunwinggu / Bininj Kunwok (`gup`): Gunwinyguan in Latin script.
    pub fn gunwinggu() -> Self {
        Self::medefaidrin()
    }

    /// Kala Lagaw Ya (`mwp`): Pama-Nyungan in Latin script.
    pub fn kala_lagaw_ya() -> Self {
        Self::medefaidrin()
    }

    /// Djambarrpuyngu (`djr`): Pama-Nyungan in Latin script.
    pub fn djambarrpuyngu() -> Self {
        Self::medefaidrin()
    }

    /// Kriol (`rop`): Australian English-based creole in Latin script.
    pub fn kriol() -> Self {
        Self::medefaidrin()
    }

    /// Guianese Creole French (`gcr`): French-based creole in Latin script.
    pub fn guianese_creole_french() -> Self {
        Self::medefaidrin()
    }

    /// Saint Lucian Creole French (`acf`): French-based creole in Latin script.
    pub fn saint_lucian_creole_french() -> Self {
        Self::medefaidrin()
    }

    /// Kituba (`ktu`): Kikongo-based creole in Latin script.
    pub fn kituba() -> Self {
        Self::medefaidrin()
    }

    /// Golin (`gvf`): Nuclear Trans New Guinea in Latin script.
    pub fn golin() -> Self {
        Self::medefaidrin()
    }

    /// Awa (`awb`): Nuclear Trans New Guinea in Latin script.
    pub fn awa_png() -> Self {
        Self::medefaidrin()
    }

    /// Kpelle (`kpe`): Mande/Niger-Congo in Latin script.
    pub fn kpelle() -> Self {
        Self::medefaidrin()
    }

    /// Temne (`tem`): Atlantic-Congo/Niger-Congo in Latin script.
    pub fn temne() -> Self {
        Self::medefaidrin()
    }

    /// Duala (`dua`): Bantu/Niger-Congo in Latin script.
    pub fn duala() -> Self {
        Self::medefaidrin()
    }

    /// Basaa (`bas`): Bantu/Niger-Congo in Latin script.
    pub fn basaa() -> Self {
        Self::medefaidrin()
    }

    /// Bulu (`bum`): Bantu/Niger-Congo in Latin script.
    pub fn bulu() -> Self {
        Self::medefaidrin()
    }

    /// Fang (`fan`): Bantu/Niger-Congo in Latin script.
    pub fn fang() -> Self {
        Self::medefaidrin()
    }

    /// Embu (`ebu`): Bantu/Niger-Congo in Latin script.
    pub fn embu() -> Self {
        Self::medefaidrin()
    }

    /// Shambala (`ksb`): Bantu/Niger-Congo in Latin script.
    pub fn shambala() -> Self {
        Self::medefaidrin()
    }

    /// Sena (`seh`): Bantu/Niger-Congo in Latin script.
    pub fn sena() -> Self {
        Self::medefaidrin()
    }

    /// Ngazidja Comorian (`zdj`): Bantu/Niger-Congo in Latin script.
    pub fn ngazidja_comorian() -> Self {
        Self::medefaidrin()
    }

    /// Makhuwa-Meetto (`mgh`): Bantu/Niger-Congo in Latin script.
    pub fn makhuwa_meetto() -> Self {
        Self::medefaidrin()
    }

    /// Sangu (`sbp`): Bantu/Niger-Congo in Latin script.
    pub fn sangu() -> Self {
        Self::medefaidrin()
    }

    /// Bena (`bez`): Bantu/Niger-Congo in Latin script.
    pub fn bena() -> Self {
        Self::medefaidrin()
    }

    /// Asu / Pare (`asa`): Bantu/Niger-Congo in Latin script.
    pub fn asu() -> Self {
        Self::medefaidrin()
    }

    /// Rombo (`rof`): Bantu/Niger-Congo in Latin script.
    pub fn rombo() -> Self {
        Self::medefaidrin()
    }

    /// Machame (`jmc`): Bantu/Niger-Congo in Latin script.
    pub fn machame() -> Self {
        Self::medefaidrin()
    }

    /// Langi (`lag`): Bantu/Niger-Congo in Latin script.
    pub fn langi() -> Self {
        Self::medefaidrin()
    }

    /// Lugbara (`lgg`): Central Sudanic in Latin script.
    pub fn lugbara() -> Self {
        Self::medefaidrin()
    }

    /// Lunda (`lun`): Bantu/Niger-Congo in Latin script.
    pub fn lunda() -> Self {
        Self::medefaidrin()
    }

    /// Turkana (`tuv`): Nilotic in Latin script.
    pub fn turkana() -> Self {
        Self::medefaidrin()
    }

    /// Adhola (`adh`): Nilotic in Latin script.
    pub fn adhola() -> Self {
        Self::medefaidrin()
    }

    /// Alur (`alz`): Nilotic in Latin script.
    pub fn alur() -> Self {
        Self::medefaidrin()
    }

    /// Kumam (`kdi`): Nilotic in Latin script.
    pub fn kumam() -> Self {
        Self::medefaidrin()
    }

    /// Luvale (`lue`): Bantu/Niger-Congo in Latin script.
    pub fn luvale() -> Self {
        Self::medefaidrin()
    }

    /// Yangben (`yav`): Bantu/Niger-Congo in Latin script.
    pub fn yangben() -> Self {
        Self::medefaidrin()
    }

    /// Akoose (`bss`): Bantu/Niger-Congo in Latin script.
    pub fn akoose() -> Self {
        Self::medefaidrin()
    }

    /// Bafut (`bfd`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn bafut() -> Self {
        Self::medefaidrin()
    }

    /// Kom (`bkm`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn kom_cameroon() -> Self {
        Self::medefaidrin()
    }

    /// Maore Comorian (`swb`): Bantu/Niger-Congo in Latin script.
    pub fn maore_comorian() -> Self {
        Self::medefaidrin()
    }

    /// Ndzwani Comorian (`wni`): Bantu/Niger-Congo in Latin script.
    pub fn ndzwani_comorian() -> Self {
        Self::medefaidrin()
    }

    /// Mwali Comorian (`wlc`): Bantu/Niger-Congo in Latin script.
    pub fn mwali_comorian() -> Self {
        Self::medefaidrin()
    }

    /// Samburu (`saq`): Nilotic in Latin script.
    pub fn samburu() -> Self {
        Self::medefaidrin()
    }

    /// Vunjo (`vun`): Bantu/Niger-Congo in Latin script.
    pub fn vunjo() -> Self {
        Self::medefaidrin()
    }

    /// Rwa (`rwk`): Bantu/Niger-Congo in Latin script.
    pub fn rwa() -> Self {
        Self::medefaidrin()
    }

    /// Meta' (`mgo`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn meta_cameroon() -> Self {
        Self::medefaidrin()
    }

    /// Aghem (`agq`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn aghem() -> Self {
        Self::medefaidrin()
    }

    /// Ngiemboon (`nnh`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn ngiemboon() -> Self {
        Self::medefaidrin()
    }

    /// Ngomba (`jgo`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn ngomba() -> Self {
        Self::medefaidrin()
    }

    /// Yemba (`ybb`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn yemba() -> Self {
        Self::medefaidrin()
    }

    /// Ghomálá' (`bbj`): Grassfields Bantu/Niger-Congo in Latin script.
    pub fn ghomala() -> Self {
        Self::medefaidrin()
    }

    /// Pwo Eastern Karen (`kjp`): Karenic/Sino-Tibetan SVO in Latin script.
    pub fn pwo_eastern_karen() -> Self {
        Self::medefaidrin()
    }

    /// Pa'o Karen (`blk`): Karenic/Sino-Tibetan SVO in Latin script.
    pub fn pao_karen() -> Self {
        Self::medefaidrin()
    }

    /// Rakhine (`rki`): Lolo-Burmese/Sino-Tibetan SOV in Latin script.
    pub fn rakhine() -> Self {
        Self::old_hungarian()
    }

    /// Falam Chin (`cfm`): Kuki-Chin/Sino-Tibetan SOV in Latin script.
    pub fn falam_chin() -> Self {
        Self::old_hungarian()
    }

    /// Thado Chin (`tcz`): Kuki-Chin/Sino-Tibetan SOV in Latin script.
    pub fn thado_chin() -> Self {
        Self::old_hungarian()
    }

    /// Angami Naga (`njm`): Angami-Pochuri/Sino-Tibetan SOV in Latin script.
    pub fn angami_naga() -> Self {
        Self::old_hungarian()
    }

    /// Ao Naga (`njo`): Ao/Sino-Tibetan SOV in Latin script.
    pub fn ao_naga() -> Self {
        Self::old_hungarian()
    }

    /// Sumi Naga (`nsm`): Angami-Pochuri/Sino-Tibetan SOV in Latin script.
    pub fn sumi_naga() -> Self {
        Self::old_hungarian()
    }

    /// Tangkhul Naga (`nmf`): Tangkhulic/Sino-Tibetan SOV in Latin script.
    pub fn tangkhul_naga() -> Self {
        Self::old_hungarian()
    }

    /// Lotha Naga (`njh`): Ao/Sino-Tibetan SOV in Latin script.
    pub fn lotha_naga() -> Self {
        Self::old_hungarian()
    }

    /// Lampung Api (`ljp`): Lampungic/Austronesian SVO in Latin script.
    pub fn lampung_api() -> Self {
        Self::medefaidrin()
    }

    /// Musi (`mui`): Malayic/Austronesian SVO in Latin script.
    pub fn musi() -> Self {
        Self::medefaidrin()
    }

    /// Batak Dairi (`btd`): Batak/Austronesian SVO in Latin script.
    pub fn batak_dairi() -> Self {
        Self::medefaidrin()
    }

    /// Batak Simalungun (`bts`): Batak/Austronesian SVO in Latin script.
    pub fn batak_simalungun() -> Self {
        Self::medefaidrin()
    }

    /// Batak Mandailing (`btm`): Batak/Austronesian SVO in Latin script.
    pub fn batak_mandailing() -> Self {
        Self::medefaidrin()
    }

    /// Toraja-Sa'dan (`sda`): South Sulawesi/Austronesian SVO in Latin script.
    pub fn toraja_sadan() -> Self {
        Self::medefaidrin()
    }

    /// Kinaray-a (`krj`): Visayan/Austronesian SVO in Latin script.
    pub fn kinaraya() -> Self {
        Self::medefaidrin()
    }

    /// Masbatenyo (`msb`): Visayan/Austronesian SVO in Latin script.
    pub fn masbatenyo() -> Self {
        Self::medefaidrin()
    }

    /// Surigaonon (`sgd`): Visayan/Austronesian SVO in Latin script.
    pub fn surigaonon() -> Self {
        Self::medefaidrin()
    }

    /// Amis (`ami`): Formosan/Austronesian SVO in Latin script.
    pub fn amis() -> Self {
        Self::medefaidrin()
    }

    /// Braj (`bra`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn braj() -> Self {
        Self::old_hungarian()
    }

    /// Kanauji (`bjj`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn kanauji() -> Self {
        Self::old_hungarian()
    }

    /// Wagdi (`wbr`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn wagdi() -> Self {
        Self::old_hungarian()
    }

    /// Lambadi (`lmn`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn lambadi() -> Self {
        Self::old_hungarian()
    }

    /// Surjapuri (`sjp`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn surjapuri() -> Self {
        Self::old_hungarian()
    }

    /// Rangpuri (`rkt`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn rangpuri() -> Self {
        Self::old_hungarian()
    }

    /// Chittagonian (`ctg`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn chittagonian() -> Self {
        Self::old_hungarian()
    }

    /// Gujari (`gju`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn gujari() -> Self {
        Self::old_hungarian()
    }

    /// Northern Hindko (`hno`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn northern_hindko() -> Self {
        Self::old_hungarian()
    }

    /// Dotyali (`dty`): Indo-Aryan/Indo-European SOV in Latin script.
    pub fn dotyali() -> Self {
        Self::old_hungarian()
    }

    /// Kui (`kxu`): South-Central Dravidian SOV in Latin script.
    pub fn kui() -> Self {
        Self::old_hungarian()
    }

    /// Kuvi (`kxv`): South-Central Dravidian SOV in Latin script.
    pub fn kuvi() -> Self {
        Self::old_hungarian()
    }

    /// Sauria Paharia (`mjt`): Northern Dravidian SOV in Latin script.
    pub fn sauria_paharia() -> Self {
        Self::old_hungarian()
    }

    /// Yerukula (`yeu`): Southern Dravidian SOV in Latin script.
    pub fn yerukula() -> Self {
        Self::old_hungarian()
    }

    /// Kharia (`khr`): Munda/Austroasiatic SOV in Latin script.
    pub fn kharia() -> Self {
        Self::old_hungarian()
    }

    /// Muong (`mtq`): Vietic/Austroasiatic SVO in Latin script.
    pub fn muong() -> Self {
        Self::medefaidrin()
    }

    /// Khmu (`kjg`): Khmuic/Austroasiatic SVO in Latin script.
    pub fn khmu() -> Self {
        Self::medefaidrin()
    }

    /// Kuy (`kdt`): Katuic/Austroasiatic SVO in Latin script.
    pub fn kuy() -> Self {
        Self::medefaidrin()
    }

    /// Bahnar (`bdq`): Bahnaric/Austroasiatic SVO in Latin script.
    pub fn bahnar() -> Self {
        Self::medefaidrin()
    }

    /// Pnar (`pbv`): Khasian/Austroasiatic SVO in Latin script.
    pub fn pnar() -> Self {
        Self::medefaidrin()
    }

    /// Northeastern Thai (`tts`): Tai-Kadai SVO in Latin script.
    pub fn northeastern_thai() -> Self {
        Self::medefaidrin()
    }

    /// Southern Thai (`sou`): Tai-Kadai SVO in Latin script.
    pub fn southern_thai() -> Self {
        Self::medefaidrin()
    }

    /// Zhuang (`za`): Tai-Kadai SVO in Latin script.
    pub fn zhuang() -> Self {
        Self::medefaidrin()
    }

    /// Bouyei (`pcc`): Tai-Kadai SVO in Latin script.
    pub fn bouyei() -> Self {
        Self::medefaidrin()
    }

    /// Southern Dong (`kmc`): Kam-Sui/Tai-Kadai SVO in Latin script.
    pub fn southern_dong() -> Self {
        Self::medefaidrin()
    }

    /// Sui (`swi`): Kam-Sui/Tai-Kadai SVO in Latin script.
    pub fn sui() -> Self {
        Self::medefaidrin()
    }

    /// Nung (`nut`): Tai-Kadai SVO in Latin script.
    pub fn nung() -> Self {
        Self::medefaidrin()
    }

    /// Tày (`tyz`): Tai-Kadai SVO in Latin script.
    pub fn tay() -> Self {
        Self::medefaidrin()
    }

    /// Hlai (`lic`): Hlai/Tai-Kadai SVO in Latin script.
    pub fn hlai() -> Self {
        Self::medefaidrin()
    }

    /// Tai Dón (`twh`): Tai-Kadai SVO in Latin script.
    pub fn tai_don() -> Self {
        Self::medefaidrin()
    }

    /// Northern Luri (`lrc`): Iranian/Indo-European SOV in Latin script.
    pub fn northern_luri() -> Self {
        Self::old_hungarian()
    }

    /// Bakhtiari (`bqi`): Iranian/Indo-European SOV in Latin script.
    pub fn bakhtiari() -> Self {
        Self::old_hungarian()
    }

    /// Southern Luri (`luz`): Iranian/Indo-European SOV in Latin script.
    pub fn southern_luri() -> Self {
        Self::old_hungarian()
    }

    /// Talysh (`tly`): Iranian/Indo-European SOV in Latin script.
    pub fn talysh() -> Self {
        Self::old_hungarian()
    }

    /// Hazaragi (`haz`): Iranian/Indo-European SOV in Latin script.
    pub fn hazaragi() -> Self {
        Self::old_hungarian()
    }

    /// Qashqai (`qxq`): Turkic SOV in Latin script.
    pub fn qashqai() -> Self {
        Self::old_hungarian()
    }

    /// Salar (`slr`): Turkic SOV in Latin script.
    pub fn salar() -> Self {
        Self::old_hungarian()
    }

    /// Dongxiang (`sce`): Mongolic SOV in Latin script.
    pub fn dongxiang() -> Self {
        Self::old_hungarian()
    }

    /// Tu / Monguor (`mjg`): Mongolic SOV in Latin script.
    pub fn tu_monguor() -> Self {
        Self::old_hungarian()
    }

    /// Daur (`dta`): Mongolic SOV in Latin script.
    pub fn daur() -> Self {
        Self::old_hungarian()
    }

    /// Kabardian (`kbd`): Northwest Caucasian (Abkhaz-Adyge) SOV in Latin script.
    pub fn kabardian() -> Self {
        Self::old_hungarian()
    }

    /// Rutul (`rut`): Northeast Caucasian (Nakh-Daghestanian) SOV in Latin script.
    pub fn rutul() -> Self {
        Self::old_hungarian()
    }

    /// Tsakhur (`tkr`): Northeast Caucasian (Nakh-Daghestanian) SOV in Latin script.
    pub fn tsakhur() -> Self {
        Self::old_hungarian()
    }

    /// Võro (`vro`): Finnic/Uralic SVO in Latin script.
    pub fn voro() -> Self {
        Self::medefaidrin()
    }

    /// Kildin Sami (`sjd`): Sami/Uralic SVO in Latin script.
    pub fn kildin_sami() -> Self {
        Self::medefaidrin()
    }

    /// Pite Sami (`sje`): Sami/Uralic SVO in Latin script.
    pub fn pite_sami() -> Self {
        Self::medefaidrin()
    }

    /// Komi-Zyrian (`kpv`): Permic/Uralic SVO in Latin script.
    pub fn komi_zyrian() -> Self {
        Self::medefaidrin()
    }

    /// Itelmen (`itl`): Chukotko-Kamchatkan SOV in Latin script.
    pub fn itelmen() -> Self {
        Self::old_hungarian()
    }

    /// Nanai (`gld`): Tungusic SOV in Latin script.
    pub fn nanai() -> Self {
        Self::old_hungarian()
    }

    /// Ulch (`ulc`): Tungusic SOV in Latin script.
    pub fn ulch() -> Self {
        Self::old_hungarian()
    }

    /// Tamasheq (`taq`): Berber/Afroasiatic SVO in Latin script.
    pub fn tamasheq() -> Self {
        Self::medefaidrin()
    }

    /// Tahaggart Tamahaq (`thv`): Berber/Afroasiatic SVO in Latin script.
    pub fn tahaggart_tamahaq() -> Self {
        Self::medefaidrin()
    }

    /// Tawallammat Tamajaq (`ttq`): Berber/Afroasiatic SVO in Latin script.
    pub fn tawallammat_tamajaq() -> Self {
        Self::medefaidrin()
    }

    /// Nafusi (`jbn`): Berber/Afroasiatic SVO in Latin script.
    pub fn nafusi() -> Self {
        Self::medefaidrin()
    }

    /// Yaqui (`yaq`): Uto-Aztecan SOV in Latin script.
    pub fn yaqui() -> Self {
        Self::old_hungarian()
    }

    /// Central Tarahumara (`tar`): Uto-Aztecan SOV in Latin script.
    pub fn central_tarahumara() -> Self {
        Self::old_hungarian()
    }

    /// Tohono O'odham (`ood`): Uto-Aztecan SOV in Latin script.
    pub fn tohono_oodham() -> Self {
        Self::old_hungarian()
    }

    /// Hopi (`hop`): Uto-Aztecan SOV in Latin script.
    pub fn hopi() -> Self {
        Self::old_hungarian()
    }

    /// Tz'utujil (`tzj`): Mayan SVO in Latin script.
    pub fn tzutujil() -> Self {
        Self::medefaidrin()
    }

    /// Apurinã (`apu`): Arawakan SVO in Latin script.
    pub fn apurina() -> Self {
        Self::medefaidrin()
    }

    /// Baatonum (`bba`): Niger-Congo SOV in Latin script.
    pub fn baatonum() -> Self {
        Self::old_hungarian()
    }

    /// Kabiyè (`kbp`): Gur/Niger-Congo SVO in Latin script.
    pub fn kabiye() -> Self {
        Self::medefaidrin()
    }

    /// Southern Dagaare (`dga`): Gur/Niger-Congo SVO in Latin script.
    pub fn southern_dagaare() -> Self {
        Self::medefaidrin()
    }

    /// Southern Kisi (`kss`): Atlantic-Congo/Niger-Congo SVO in Latin script.
    pub fn southern_kisi() -> Self {
        Self::medefaidrin()
    }

    /// Gbaya (`gba`): Ubangi/Niger-Congo SVO in Latin script.
    pub fn gbaya() -> Self {
        Self::medefaidrin()
    }

    /// Ngambay (`sba`): Central Sudanic SVO in Latin script.
    pub fn ngambay() -> Self {
        Self::medefaidrin()
    }

    /// Pichis Ashéninka (`cpu`): Arawakan SVO in Latin script.
    pub fn pichis_asheninka() -> Self {
        Self::medefaidrin()
    }

    /// Yine (`pib`): Arawakan SVO in Latin script.
    pub fn yine() -> Self {
        Self::medefaidrin()
    }

    /// Comanche (`com`): Uto-Aztecan SOV in Latin script.
    pub fn comanche() -> Self {
        Self::old_hungarian()
    }

    /// Shoshoni (`shh`): Uto-Aztecan SOV in Latin script.
    pub fn shoshoni() -> Self {
        Self::old_hungarian()
    }

    /// Curripaco (`kpc`): Arawakan SVO in Latin script.
    pub fn curripaco() -> Self {
        Self::medefaidrin()
    }

    /// Baniwa (`bwi`): Arawakan SVO in Latin script.
    pub fn baniwa() -> Self {
        Self::medefaidrin()
    }

    /// Caquinte (`cot`): Arawakan SVO in Latin script.
    pub fn caquinte() -> Self {
        Self::medefaidrin()
    }

    /// Capanahua (`kaq`): Panoan SOV in Latin script.
    pub fn capanahua() -> Self {
        Self::old_hungarian()
    }

    /// Cashibo-Cacataibo (`cbr`): Panoan SOV in Latin script.
    pub fn cashibo_cacataibo() -> Self {
        Self::old_hungarian()
    }

    /// Aché (`guq`): Tupian SOV in Latin script.
    pub fn ache() -> Self {
        Self::old_hungarian()
    }

    /// Sacapulteco (`quv`): Mayan SVO in Latin script.
    pub fn sacapulteco() -> Self {
        Self::medefaidrin()
    }

    /// Mocho (`mhc`): Mayan SVO in Latin script.
    pub fn mocho() -> Self {
        Self::medefaidrin()
    }

    /// Wumboko (`bqm`): Bantu/Niger-Congo SVO in Latin script.
    pub fn wumboko() -> Self {
        Self::medefaidrin()
    }

    /// Mvuba (`mxh`): Central Sudanic SVO in Latin script.
    pub fn mvuba() -> Self {
        Self::medefaidrin()
    }

    /// Anufo (`cko`): Kwa/Niger-Congo SVO in Latin script.
    pub fn anufo() -> Self {
        Self::medefaidrin()
    }

    /// Ikposo (`kpo`): Kwa/Niger-Congo SVO in Latin script.
    pub fn ikposo() -> Self {
        Self::medefaidrin()
    }

    /// Mbula-Bwazza (`mbu`): Jarawan Bantu/Niger-Congo SVO in Latin script.
    pub fn mbula_bwazza() -> Self {
        Self::medefaidrin()
    }

    /// Bafia (`ksf`): Bantu/Niger-Congo SVO in Latin script.
    pub fn bafia() -> Self {
        Self::medefaidrin()
    }

    /// Nubaca (`baf`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nubaca() -> Self {
        Self::medefaidrin()
    }

    /// Ngwo (`ngn`): Grassfields/Niger-Congo SVO in Latin script.
    pub fn ngwo() -> Self {
        Self::medefaidrin()
    }

    /// Ngwe (`nwe`): Grassfields/Niger-Congo SVO in Latin script.
    pub fn ngwe() -> Self {
        Self::medefaidrin()
    }

    /// Koti (`eko`): Bantu/Niger-Congo SVO in Latin script.
    pub fn koti() -> Self {
        Self::medefaidrin()
    }

    /// Nande (`nnb`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nande() -> Self {
        Self::medefaidrin()
    }

    /// Nyamwezi (`nym`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nyamwezi() -> Self {
        Self::medefaidrin()
    }

    /// Páez / Nasa Yuwe (`pbb`): isolate SOV in Latin script.
    pub fn paez() -> Self {
        Self::old_hungarian()
    }

    /// Kadiwéu (`kbc`): Guaicuruan SVO in Latin script.
    pub fn kadiweu() -> Self {
        Self::medefaidrin()
    }

    /// Xavánte (`xav`): Macro-Jê SOV in Latin script.
    pub fn xavante() -> Self {
        Self::old_hungarian()
    }

    /// Borôro (`bor`): Bororoan SOV in Latin script.
    pub fn bororo() -> Self {
        Self::old_hungarian()
    }

    /// Chiquitano / Bésiro (`cax`): Chiquitano SVO in Latin script.
    pub fn chiquitano() -> Self {
        Self::medefaidrin()
    }

    /// Sukuma (`suk`): Bantu/Niger-Congo SVO in Latin script.
    pub fn sukuma() -> Self {
        Self::medefaidrin()
    }

    /// Nyaneka (`nyk`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nyaneka() -> Self {
        Self::medefaidrin()
    }

    /// Kisi (`kiz`): Bantu/Niger-Congo SVO in Latin script.
    pub fn kisi() -> Self {
        Self::medefaidrin()
    }

    /// Subiya (`sbs`): Bantu/Niger-Congo SVO in Latin script.
    pub fn subiya() -> Self {
        Self::medefaidrin()
    }

    /// Makonde (`kde`): Bantu/Niger-Congo SVO in Latin script.
    pub fn makonde() -> Self {
        Self::medefaidrin()
    }

    /// Nyamwanga (`mwn`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nyamwanga() -> Self {
        Self::medefaidrin()
    }

    /// Nyakyusa-Ngonde (`nyy`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nyakyusa() -> Self {
        Self::medefaidrin()
    }

    /// Chokwe (`cjk`): Bantu/Niger-Congo SVO in Latin script.
    pub fn chokwe() -> Self {
        Self::medefaidrin()
    }

    /// Koongo (`kng`): Bantu/Niger-Congo SVO in Latin script.
    pub fn koongo() -> Self {
        Self::medefaidrin()
    }

    /// Yeyi (`yey`): Bantu/Niger-Congo SVO in Latin script.
    pub fn yeyi() -> Self {
        Self::medefaidrin()
    }

    /// Nyaturu / Rimi (`rim`): Bantu/Niger-Congo SVO in Latin script.
    pub fn nyaturu() -> Self {
        Self::medefaidrin()
    }

    /// Gogo (`gog`): Bantu/Niger-Congo SVO in Latin script.
    pub fn gogo() -> Self {
        Self::medefaidrin()
    }

    /// Kwere (`cwe`): Bantu/Niger-Congo SVO in Latin script.
    pub fn kwere() -> Self {
        Self::medefaidrin()
    }

    /// Kutu (`kdc`): Bantu/Niger-Congo SVO in Latin script.
    pub fn kutu() -> Self {
        Self::medefaidrin()
    }

    /// Vidunda (`vid`): Bantu/Niger-Congo SVO in Latin script.
    pub fn vidunda() -> Self {
        Self::medefaidrin()
    }

    /// Gayo (`gay`): Austronesian SVO in Latin script.
    pub fn gayo() -> Self {
        Self::medefaidrin()
    }

    /// Kerinci (`kvr`): Austronesian SVO in Latin script.
    pub fn kerinci() -> Self {
        Self::medefaidrin()
    }

    /// Kupang Malay (`mkn`): Austronesian SVO in Latin script.
    pub fn kupang_malay() -> Self {
        Self::medefaidrin()
    }

    /// Ambonese Malay (`abs`): Austronesian SVO in Latin script.
    pub fn ambonese_malay() -> Self {
        Self::medefaidrin()
    }

    /// Manado Malay (`xmm`): Austronesian SVO in Latin script.
    pub fn manado_malay() -> Self {
        Self::medefaidrin()
    }

    /// Ngaju Dayak (`nij`): Austronesian SVO in Latin script.
    pub fn ngaju() -> Self {
        Self::medefaidrin()
    }

    /// Brunei Malay (`kxd`): Austronesian SVO in Latin script.
    pub fn brunei_malay() -> Self {
        Self::medefaidrin()
    }

    /// Ma'anyan (`mhy`): Austronesian SVO in Latin script.
    pub fn maanyan() -> Self {
        Self::medefaidrin()
    }

    /// Atayal (`tay`): Formosan Austronesian in Latin script.
    pub fn atayal() -> Self {
        Self::medefaidrin()
    }

    /// Paiwan (`pwn`): Formosan Austronesian in Latin script.
    pub fn paiwan() -> Self {
        Self::medefaidrin()
    }

    /// Taroko / Seediq (`trv`): Formosan Austronesian in Latin script.
    pub fn taroko() -> Self {
        Self::medefaidrin()
    }

    /// Puyuma (`pyu`): Formosan Austronesian in Latin script.
    pub fn puyuma() -> Self {
        Self::medefaidrin()
    }

    /// Bunun (`bnn`): Formosan Austronesian in Latin script.
    pub fn bunun() -> Self {
        Self::medefaidrin()
    }

    /// Sakizaya (`szy`): Formosan Austronesian in Latin script.
    pub fn sakizaya() -> Self {
        Self::medefaidrin()
    }

    /// Yami / Tao (`tao`): Philippine Austronesian in Latin script.
    pub fn yami() -> Self {
        Self::medefaidrin()
    }

    /// Central Bikol (`bcl`): Philippine Austronesian in Latin script.
    pub fn central_bikol() -> Self {
        Self::medefaidrin()
    }

    /// Cheke Holo (`mrn`): Oceanic Austronesian in Latin script.
    pub fn cheke_holo() -> Self {
        Self::medefaidrin()
    }

    /// Ibatan (`ivb`): Philippine Austronesian in Latin script.
    pub fn ibatan() -> Self {
        Self::medefaidrin()
    }

    /// Kalagan (`kqe`): Philippine Austronesian in Latin script.
    pub fn kalagan() -> Self {
        Self::medefaidrin()
    }

    /// Dobu (`dob`): Oceanic Austronesian in Latin script.
    pub fn dobu() -> Self {
        Self::medefaidrin()
    }

    /// Karbi (`mjw`): Sino-Tibetan SOV in Latin script.
    pub fn karbi() -> Self {
        Self::old_hungarian()
    }

    /// Nyishi (`njz`): Sino-Tibetan SOV in Latin script.
    pub fn nyishi() -> Self {
        Self::old_hungarian()
    }

    /// Adi (`adi`): Sino-Tibetan SOV in Latin script.
    pub fn adi() -> Self {
        Self::old_hungarian()
    }

    /// Apatani (`apt`): Sino-Tibetan SOV in Latin script.
    pub fn apatani() -> Self {
        Self::old_hungarian()
    }

    /// Eastern Tamang (`taj`): Sino-Tibetan SOV in Latin script.
    pub fn eastern_tamang() -> Self {
        Self::old_hungarian()
    }

    /// Western Tamang (`tdg`): Sino-Tibetan SOV in Latin script.
    pub fn western_tamang() -> Self {
        Self::old_hungarian()
    }

    /// Sikkimese / Denjongke (`sip`): Sino-Tibetan SOV in Latin script.
    pub fn sikkimese() -> Self {
        Self::old_hungarian()
    }

    /// Balti (`bft`): Sino-Tibetan SOV in Latin script.
    pub fn balti() -> Self {
        Self::old_hungarian()
    }

    /// Ladakhi (`lbj`): Sino-Tibetan SOV in Latin script.
    pub fn ladakhi() -> Self {
        Self::old_hungarian()
    }

    /// Tshangla (`tsj`): Sino-Tibetan SOV in Latin script.
    pub fn tshangla() -> Self {
        Self::old_hungarian()
    }

    /// Eastern Bru (`bru`): Austroasiatic SVO in Latin script.
    pub fn eastern_bru() -> Self {
        Self::medefaidrin()
    }

    /// Western Bru (`brv`): Austroasiatic SVO in Latin script.
    pub fn western_bru() -> Self {
        Self::medefaidrin()
    }

    /// Pacoh (`pac`): Austroasiatic SVO in Latin script.
    pub fn pacoh() -> Self {
        Self::medefaidrin()
    }

    /// Sedang (`sed`): Austroasiatic SVO in Latin script.
    pub fn sedang() -> Self {
        Self::medefaidrin()
    }

    /// Maa (`cma`): Austroasiatic SVO in Latin script.
    pub fn maa() -> Self {
        Self::medefaidrin()
    }

    /// West Kewa (`kew`): Trans-New Guinea SOV in Latin script.
    pub fn west_kewa() -> Self {
        Self::old_hungarian()
    }

    /// Yessan-Mayo (`yss`): Sepik SOV in Latin script.
    pub fn yessan_mayo() -> Self {
        Self::old_hungarian()
    }

    /// Korafe-Yegha (`kpr`): Trans-New Guinea SOV in Latin script.
    pub fn korafe() -> Self {
        Self::old_hungarian()
    }

    /// Sibe / Nagovisi (`nco`): South Bougainville SOV in Latin script.
    pub fn sibe() -> Self {
        Self::old_hungarian()
    }

    /// Kawacha (`kcb`): Trans-New Guinea SOV in Latin script.
    pub fn kawacha() -> Self {
        Self::old_hungarian()
    }

    /// Sadri (`sck`): Indo-Aryan SOV in Latin script.
    pub fn sadri() -> Self {
        Self::old_hungarian()
    }

    /// Hadothi (`hoj`): Indo-Aryan SOV in Latin script.
    pub fn hadothi() -> Self {
        Self::old_hungarian()
    }

    /// Gamit (`gbl`): Indo-Aryan SOV in Latin script.
    pub fn gamit() -> Self {
        Self::old_hungarian()
    }

    /// Vasavi (`vas`): Indo-Aryan SOV in Latin script.
    pub fn vasavi() -> Self {
        Self::old_hungarian()
    }

    /// Dubli (`dub`): Indo-Aryan SOV in Latin script.
    pub fn dubli() -> Self {
        Self::old_hungarian()
    }

    /// Mahasu Pahari (`bfz`): Indo-Aryan SOV in Latin script.
    pub fn mahasu_pahari() -> Self {
        Self::old_hungarian()
    }

    /// Konda-Dora (`kfc`): Dravidian SOV in Latin script.
    pub fn konda_dora() -> Self {
        Self::old_hungarian()
    }

    /// Northwestern Kolami (`kfb`): Dravidian SOV in Latin script.
    pub fn northwestern_kolami() -> Self {
        Self::old_hungarian()
    }

    /// Duruwa / Parji (`pci`): Dravidian SOV in Latin script.
    pub fn duruwa() -> Self {
        Self::old_hungarian()
    }

    /// Parenga / Gorum (`pcj`): Munda Austroasiatic SOV in Latin script.
    pub fn parenga() -> Self {
        Self::old_hungarian()
    }

    /// Adamawa Fulfulde (`fub`): Atlantic Niger-Congo SVO in Latin script.
    pub fn adamawa_fulfulde() -> Self {
        Self::medefaidrin()
    }

    /// Maasina Fulfulde (`ffm`): Atlantic Niger-Congo SVO in Latin script.
    pub fn maasina_fulfulde() -> Self {
        Self::medefaidrin()
    }

    /// Pulaar (`fuc`): Atlantic Niger-Congo SVO in Latin script.
    pub fn pulaar() -> Self {
        Self::medefaidrin()
    }

    /// Borgu Fulfulde (`fue`): Atlantic Niger-Congo SVO in Latin script.
    pub fn borgu_fulfulde() -> Self {
        Self::medefaidrin()
    }

    /// Central-Eastern Niger Fulfulde (`fuq`): Atlantic Niger-Congo SVO in Latin script.
    pub fn central_eastern_niger_fulfulde() -> Self {
        Self::medefaidrin()
    }

    /// Western Niger Fulfulde (`fuh`): Atlantic Niger-Congo SVO in Latin script.
    pub fn western_niger_fulfulde() -> Self {
        Self::medefaidrin()
    }

    /// Central Kanuri (`knc`): Saharan SOV in Latin script.
    pub fn central_kanuri() -> Self {
        Self::old_hungarian()
    }

    /// Manga Kanuri (`kby`): Saharan SOV in Latin script.
    pub fn manga_kanuri() -> Self {
        Self::old_hungarian()
    }

    /// Bura-Pabir (`bwr`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn bura_pabir() -> Self {
        Self::medefaidrin()
    }

    /// Bole (`bol`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn bole() -> Self {
        Self::medefaidrin()
    }

    /// Ngizim (`ngi`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn ngizim() -> Self {
        Self::medefaidrin()
    }

    /// Ngas (`anc`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn ngas() -> Self {
        Self::medefaidrin()
    }

    /// Wandala (`mfi`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn wandala() -> Self {
        Self::medefaidrin()
    }

    /// Mukulu (`moz`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn mukulu() -> Self {
        Self::medefaidrin()
    }

    /// Mafa (`maf`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn mafa() -> Self {
        Self::medefaidrin()
    }

    /// Kasem (`xsm`): Gur Niger-Congo SVO in Latin script.
    pub fn kasem() -> Self {
        Self::medefaidrin()
    }

    /// Kusaal (`kus`): Gur Niger-Congo SVO in Latin script.
    pub fn kusaal() -> Self {
        Self::medefaidrin()
    }

    /// Bimoba (`bim`): Gur Niger-Congo SVO in Latin script.
    pub fn bimoba() -> Self {
        Self::medefaidrin()
    }

    /// Ntcham (`bud`): Gur Niger-Congo SVO in Latin script.
    pub fn ntcham() -> Self {
        Self::medefaidrin()
    }

    /// Boko (`bqc`): Mande Niger-Congo SOV in Latin script.
    pub fn boko() -> Self {
        Self::old_hungarian()
    }

    /// Jamsay Dogon (`djm`): Dogon SOV in Latin script.
    pub fn jamsay_dogon() -> Self {
        Self::old_hungarian()
    }

    /// Toro So Dogon (`dts`): Dogon SOV in Latin script.
    pub fn toro_so_dogon() -> Self {
        Self::old_hungarian()
    }

    /// Mbum (`mdd`): Adamawa Niger-Congo SVO in Latin script.
    pub fn mbum() -> Self {
        Self::medefaidrin()
    }

    /// Tupuri (`tui`): Adamawa Niger-Congo SVO in Latin script.
    pub fn tupuri() -> Self {
        Self::medefaidrin()
    }

    /// Mundang (`mua`): Adamawa Niger-Congo SVO in Latin script.
    pub fn mundang() -> Self {
        Self::medefaidrin()
    }

    /// Gbaya Sudan (`krs`): Central Sudanic SVO in Latin script.
    pub fn gbaya_sudan() -> Self {
        Self::medefaidrin()
    }

    /// Gbanziri (`gbg`): Ubangi Niger-Congo SVO in Latin script.
    pub fn gbanziri() -> Self {
        Self::medefaidrin()
    }

    /// Mid-Southern Banda (`bjo`): Ubangi Niger-Congo SVO in Latin script.
    pub fn mid_southern_banda() -> Self {
        Self::medefaidrin()
    }

    /// Western Krahn (`krw`): Kru Niger-Congo SVO in Latin script.
    pub fn western_krahn() -> Self {
        Self::medefaidrin()
    }

    /// Bata (`bta`): Chadic Afro-Asiatic SVO in Latin script.
    pub fn bata() -> Self {
        Self::medefaidrin()
    }

    /// Rendille (`rel`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn rendille() -> Self {
        Self::old_hungarian()
    }

    /// Daasanach (`dsh`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn daasanach() -> Self {
        Self::old_hungarian()
    }

    /// Baiso (`bsw`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn baiso() -> Self {
        Self::old_hungarian()
    }

    /// Konso (`kxc`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn konso() -> Self {
        Self::old_hungarian()
    }

    /// Dirasha (`gdl`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn dirasha() -> Self {
        Self::old_hungarian()
    }

    /// Saho (`ssy`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn saho() -> Self {
        Self::old_hungarian()
    }

    /// Awngi (`awn`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn awngi() -> Self {
        Self::old_hungarian()
    }

    /// Bilin (`byn`): Cushitic Afro-Asiatic SOV in Latin script.
    pub fn bilin() -> Self {
        Self::old_hungarian()
    }

    /// Gofa (`gof`): Omotic Afro-Asiatic SOV in Latin script.
    pub fn gofa() -> Self {
        Self::old_hungarian()
    }

    /// Gamo (`gmv`): Omotic Afro-Asiatic SOV in Latin script.
    pub fn gamo() -> Self {
        Self::old_hungarian()
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageProfile;
    use uast_core::{Side, SyntacticWord, UPos, UniversalRelation};

    fn word(relation: &str, features: &[&str]) -> SyntacticWord {
        SyntacticWord {
            form: String::new(),
            lemma: None,
            upos: UPos::X,
            xpos: None,
            features: features
                .iter()
                .map(|feature| feature.parse().expect("a UD feature"))
                .collect(),
            head: None,
            relation: relation.parse().expect("a relation"),
            span: None,
            misc: None,
            concept: None,
            morphemes: Vec::new(),
        }
    }

    #[test]
    fn the_two_profiles_differ_in_adjective_place_and_in_gender() {
        assert_eq!(
            LanguageProfile::english()
                .order
                .key(&word("amod", &[]), None),
            (Side::Before, 3)
        );
        assert_eq!(
            LanguageProfile::spanish()
                .order
                .key(&word("amod", &[]), None),
            (Side::After, 1)
        );
        assert_eq!(LanguageProfile::english().agreement.marked.len(), 1);
        assert_eq!(LanguageProfile::spanish().agreement.marked.len(), 2);
    }

    #[test]
    fn a_focused_subject_stands_after_the_verb() {
        let spanish = LanguageProfile::spanish();
        assert_eq!(
            spanish.order.key(&word("nsubj", &[]), None),
            (Side::Before, 4)
        );
        assert_eq!(
            spanish.order.key(&word("nsubj", &["Prominence=Foc"]), None),
            (Side::After, 0)
        );
    }

    #[test]
    fn a_relation_neither_names_takes_the_default_side() {
        assert_eq!(
            LanguageProfile::spanish()
                .order
                .key(&word("parataxis", &[]), None)
                .0,
            Side::After
        );
    }

    #[test]
    fn a_verb_final_language_puts_every_dependent_first_and_marks_them() {
        let japanese = LanguageProfile::japanese();
        // A named relation the table puts before its head, and the predicate
        // last because every phrase is.
        assert_eq!(
            japanese.order.key(&word("nsubj", &[]), None).0,
            Side::Before
        );
        assert_eq!(japanese.order.key(&word("obj", &[]), None).0, Side::Before);
        assert_eq!(japanese.order.key(&word("cop", &[]), None).0, Side::Before);
        assert_eq!(japanese.order.key(&word("punct", &[]), None).0, Side::After);
        // The particles follow the word they mark.
        assert_eq!(japanese.order.key(&word("case", &[]), None).0, Side::After);
        assert_eq!(japanese.order.key(&word("cc", &[]), None).0, Side::Before);
        // No agreement, no articles, no relative pronoun, no subject needed.
        assert!(japanese.case.is_empty());
        assert_eq!(japanese.null_subject, crate::NullSubject::Always);
        assert!(japanese.agreement.marked.is_empty());
        assert!(japanese.relatives.is_empty());
        // Roles come from the particles, and the text has no spaces or case.
        let topic = japanese
            .case_marking
            .marker("は")
            .expect("the topic particle");
        assert_eq!(topic.relation, None);
        assert_eq!(topic.feature.to_string(), "Prominence=Top");
        let subject = japanese.case_marking.marker("が").expect("が");
        assert_eq!(subject.relation, Some(UniversalRelation::Nsubj));
        assert!(!japanese.orthography.separates());
        assert!(!japanese.orthography.cased);
        // English and Spanish gained nothing: their text is unchanged.
        assert!(LanguageProfile::english().orthography.separates());
        assert!(LanguageProfile::english().orthography.cased);
        assert!(
            LanguageProfile::english()
                .case_marking
                .marker("は")
                .is_none()
        );
    }

    #[test]
    fn the_fitted_japanese_order_agrees_with_the_hand_written_one() {
        // The table is fitted from a treebank's own annotation: where each
        // relation stood. A hand-written table and a learned one that disagree
        // would mean one of them is wrong about Japanese.
        let sentence = uast_core::DependencyAnalysis::from_conllu(
            "1\t富士山\t富士山\tPROPN\t_\t_\t5\tnsubj\t_\t_\n\
             2\tは\tは\tADP\t_\t_\t1\tcase\t_\t_\n\
             3\t日本\t日本\tPROPN\t_\t_\t5\tnmod\t_\t_\n\
             4\tの\tの\tADP\t_\t_\t3\tcase\t_\t_\n\
             5\t活火山\t活火山\tNOUN\t_\t_\t6\tnsubj\t_\t_\n\
             6\tだ\tだ\tAUX\t_\t_\t0\troot\t_\t_\n\
             7\t。\t。\tPUNCT\t_\t_\t6\tpunct\t_\t_\n",
        )
        .expect("a well-formed analysis");
        let learned = uast_core::Linearization::learned(&[sentence]);
        // Where the table places each relation it saw, a Japanese treebank
        // agrees with the hand-written profile: dependents first.
        assert_eq!(learned.key(&word("nsubj", &[]), None).0, Side::Before);
        assert_eq!(learned.key(&word("nmod", &[]), None).0, Side::Before);
        assert_eq!(learned.key(&word("punct", &[]), None).0, Side::After);
        let japanese = LanguageProfile::japanese();
        assert_eq!(
            japanese.order.key(&word("nsubj", &[]), None).0,
            Side::Before
        );
        assert_eq!(japanese.order.key(&word("punct", &[]), None).0, Side::After);
        // A relation neither table saw in this sentence takes the default the
        // table was written with -- after its head, which is where a particle
        // stands.
        assert_eq!(japanese.order.otherwise, Side::After);
    }

    #[test]
    fn a_language_with_nothing_marking_a_role_reads_its_clauses_subject_first() {
        // Chinese marks no role and inflects nothing, so its clause is read the
        // way English's is: the subject first, then the verb. It is the one
        // shape a profile can be read for, and it is what decides which reader
        // runs.
        let chinese = LanguageProfile::chinese();
        assert_eq!(
            crate::ClauseOrder::of(&chinese),
            crate::ClauseOrder::SubjectFirst
        );
        assert!(!chinese.case_marking.marks());
        // And it differs from Japanese in that alone, which is why the two
        // profiles are not one.
        assert_eq!(
            crate::ClauseOrder::of(&LanguageProfile::japanese()),
            crate::ClauseOrder::VerbLast
        );
    }

    #[test]
    fn a_chinese_modifier_stands_before_what_it_modifies() {
        let chinese = LanguageProfile::chinese();
        // Everything that modifies a noun precedes it, a clause included: the
        // noun phrase 我喜欢的猫 is *the cat I like*.
        for relation in ["amod", "nmod", "compound", "acl"] {
            assert_eq!(
                chinese.order.key(&word(relation, &[]), None).0,
                Side::Before,
                "{relation}"
            );
        }
        // An adverb precedes the verb it qualifies -- 喜欢 is preceded by 很 --
        // where English puts it after.
        assert_eq!(
            chinese.order.key(&word("advmod", &[]), None).0,
            Side::Before
        );
        assert_eq!(
            LanguageProfile::english()
                .order
                .key(&word("advmod", &[]), None)
                .0,
            Side::After
        );
        // The clause's own parts stand where a verb that is not last leaves
        // them: the subject before it, the object after.
        assert_eq!(chinese.order.key(&word("nsubj", &[]), None).0, Side::Before);
        assert_eq!(chinese.order.key(&word("obj", &[]), None).0, Side::After);
        // No case is written, no case is marked, and nothing is inflected, so
        // nothing agrees and no word has a form to agree in.
        assert!(chinese.case.is_empty());
        assert!(chinese.inflects.is_empty());
        assert!(chinese.agreement.marked.is_empty());
        assert!(chinese.agreement.relations.is_empty());
        assert_eq!(chinese.null_subject, crate::NullSubject::Always);
        // 的 is a nominaliser, not a relative pronoun, so the list is empty.
        assert!(chinese.relatives.is_empty());
        // Written together, in a script with no capital; numbers with a point
        // and no grouping.
        assert!(!chinese.orthography.separates());
        assert!(!chinese.orthography.cased);
        assert!(!chinese.numbers.groups());
        assert_eq!(chinese.numbers.decimal_separator, '.');
    }
}
