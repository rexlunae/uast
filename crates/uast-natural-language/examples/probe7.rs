use uast_core::{Feature, Lexeme};
fn main() {
    let l = Lexeme {
        headword: "Haus".into(),
        language: "de".parse().unwrap(),
        inflections: vec![uast_core::Inflection {
            form: "Häuser".into(),
            features: vec![
                Feature::from_str_checked("Number=Plur"),
                Feature::from_str_checked("Case=Acc,Nom"),
            ],
            dialect: None,
        }],
        ..Default::default()
    };
    // Three requests, two listed features: one case covers two of them.
    let req = [
        Feature::from_str_checked("Number=Plur"),
        Feature::from_str_checked("Case=Acc,Nom"),
        Feature::from_str_checked("Case=Nom"),
    ];
    println!("form = {:?}", l.form(&req));
}
trait FromStrChecked {
    fn from_str_checked(s: &str) -> Feature;
}
impl FromStrChecked for Feature {
    fn from_str_checked(s: &str) -> Feature {
        s.parse().unwrap()
    }
}
