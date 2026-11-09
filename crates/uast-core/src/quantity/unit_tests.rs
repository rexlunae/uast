//! Behaviour of units and quantities across the catalog, parser and display.

use super::{BaseDimension, Dimension, Prefix, Quantity, Unit, UnitAtom, UnitNotation, UnitTerm};
use crate::{Decimal, Rational};

fn print(text: &str) -> Unit {
    text.parse().unwrap_or_else(|error| panic!("{error}"))
}

fn ucum(text: &str) -> Unit {
    Unit::from_ucum(text).unwrap_or_else(|error| panic!("{error}"))
}

const FORCE: Dimension = Dimension::new([1, 1, -2, 0, 0, 0, 0, 0]);

#[test]
fn the_two_notations_read_the_same_unit() {
    let newton = print("kg·m/s²");
    assert_eq!(ucum("kg.m/s2"), newton);
    assert_eq!(print("kg m s^-2"), newton);
    assert_eq!(print("kg*m*s**-2"), newton);
    assert_eq!(print("kg⋅m⋅s⁻²"), newton);
    assert_eq!(print("kg m / s2"), newton);
    assert_eq!(newton.dimension().unwrap(), FORCE);
    assert_eq!(newton.factor().unwrap().to_string(), "1");
    assert!(newton.is_commensurable(&print("N")));
}

#[test]
fn prefixes_split_only_where_no_atom_matches() {
    let terms = |unit: Unit| unit.terms().to_vec();
    let atom = |symbol: &str| UnitAtom::from_symbol(symbol).unwrap();
    assert_eq!(
        terms(print("km")),
        [UnitTerm::Atom {
            prefix: Some(Prefix::Kilo),
            atom: atom("m"),
            exponent: 1
        }]
    );
    assert_eq!(
        terms(print("cd")),
        [UnitTerm::Atom {
            prefix: None,
            atom: atom("cd"),
            exponent: 1
        }]
    );
    assert_eq!(
        terms(print("Pa")),
        [UnitTerm::Atom {
            prefix: None,
            atom: atom("Pa"),
            exponent: 1
        }]
    );
    assert_eq!(
        terms(print("dam")),
        [UnitTerm::Atom {
            prefix: Some(Prefix::Deca),
            atom: atom("m"),
            exponent: 1
        }]
    );
    assert_eq!(print("µm"), print("um"));
    assert_eq!(print("μm"), print("um"));
    assert_eq!(ucum("mm[Hg]"), print("mmHg"));
    // Customary units take no prefix.
    assert!("kft".parse::<Unit>().is_err());
    assert!("kmin".parse::<Unit>().is_err());
}

#[test]
fn conversions_are_exact() {
    let rational = |text: &str| text.parse::<Rational>().unwrap();
    assert_eq!(
        print("km/h")
            .factor_to(&print("m/s"))
            .unwrap()
            .to_rational(),
        Some(rational("5/18"))
    );
    assert_eq!(
        print("mi").factor_to(&print("km")).unwrap().to_string(),
        "1.609344"
    );
    assert_eq!(
        print("ft_us").factor_to(&print("m")).unwrap().to_rational(),
        Some(rational("1200/3937"))
    );
    assert_eq!(
        print("°").factor_to(&print("rad")).unwrap().power_of_pi(),
        1
    );
    assert_eq!(
        print("°C").convert(rational("100"), &print("°F")).unwrap(),
        rational("212")
    );
    assert_eq!(
        print("°F").convert(rational("-40"), &print("°C")).unwrap(),
        rational("-40")
    );
    assert_eq!(
        print("°C").convert(rational("0"), &print("K")).unwrap(),
        rational("5463/20")
    );
    assert!(print("°C").factor_to(&print("K")).is_err());
    // A temperature inside a product is a difference: no offset applies.
    assert_eq!(
        print("J/(kg·°C)")
            .factor_to(&print("J/(kg·K)"))
            .unwrap()
            .to_string(),
        "1"
    );
    assert!(print("m").factor_to(&print("s")).is_err());
    let degree = print("deg").convert_f64(180.0, &print("rad")).unwrap();
    assert!((degree - std::f64::consts::PI).abs() < 1e-15);
    assert!(
        print("deg")
            .convert(rational("180"), &print("rad"))
            .is_err()
    );
}

#[test]
fn ambiguous_print_products_are_refused() {
    assert!("J/kg·K".parse::<Unit>().is_err());
    assert!("W/m K".parse::<Unit>().is_err());
    assert_eq!(print("J/(kg·K)"), ucum("J/kg/K"));
    // Two divisions mean the same as a square, though they are written differently.
    assert_ne!(print("m/s/s"), print("m/s²"));
    assert_eq!(
        print("m/s/s")
            .factor_to(&print("m/s²"))
            .unwrap()
            .to_string(),
        "1"
    );
    // UCUM reads left to right, so the same text is unambiguous there.
    assert_eq!(ucum("J/kg.K"), print("J·K/kg"));
}

#[test]
fn display_writes_print_notation_and_reads_back() {
    for (text, shown) in [
        ("kg.m/s2", "kg·m/s²"),
        ("J/kg/K", "J/(kg·K)"),
        ("/s", "s⁻¹"),
        ("s-1.m-1", "s⁻¹·m⁻¹"),
        ("10*3/uL", "10³/µL"),
        ("[degF]", "°F"),
        ("{cells}/uL", "{cells}/µL"),
        ("mL{total}", "mL·{total}"),
        ("Ohm.m", "Ω·m"),
        ("1", "1"),
    ] {
        let unit = ucum(text);
        assert_eq!(unit.to_string(), shown, "{text}");
        assert_eq!(print(shown), unit, "{shown}");
        let json = serde_json::to_string(&unit).unwrap();
        assert_eq!(serde_json::from_str::<Unit>(&json).unwrap(), unit);
    }
}

#[test]
fn ten_times_a_unit_is_not_a_power_of_ten() {
    let ten_metres = print("10*m");
    assert_eq!(ten_metres.factor().unwrap().to_string(), "1e1");
    assert_eq!(ten_metres, print("10·m"));
    assert_eq!(print("10*3·m").factor().unwrap().to_string(), "1e3");
}

#[test]
fn the_most_negative_exponent_displays_and_reads_back() {
    let unit = print("m·s⁻¹²⁸");
    assert_eq!(unit.to_string(), "m/s¹²⁸");
    let json = serde_json::to_string(&print("s⁻¹²⁸")).unwrap();
    assert_eq!(serde_json::from_str::<Unit>(&json).unwrap(), print("s⁻¹²⁸"));
    // A denominator exponent of 128 cannot be negated back into an `i8`.
    assert!("m/s¹²⁸".parse::<Unit>().is_err());
}

#[test]
fn ucum_output_reads_back() {
    for text in [
        "kg.m/s2",
        "J/kg/K",
        "/s",
        "10*3/uL",
        "[degF]",
        "mm[Hg]",
        "{cells}/uL",
        "1",
    ] {
        let unit = ucum(text);
        assert_eq!(ucum(&unit.to_ucum().unwrap()), unit, "{text}");
    }
    assert!(print("Torr").to_ucum().is_err());
}

#[test]
fn bad_units_are_errors_not_guesses() {
    for bad in [
        "", "m^", "m^x", "(m", "m)", "{cells", "xyz", "kg..m", "m^200", "0 m",
    ] {
        assert!(bad.parse::<Unit>().is_err(), "{bad:?}");
    }
    // UCUM is case-sensitive and ASCII: print symbols are not codes.
    assert!(Unit::from_ucum("°C").is_err());
    assert!(Unit::from_ucum("kg·m").is_err());
    assert!(Unit::from_ucum("m²").is_err());
    assert!(Unit::from_ucum("m^2").is_err());
    assert_eq!(ucum("10^3/L"), ucum("10*3/L"));
}

#[test]
fn no_print_spelling_is_another_atoms_ucum_code() {
    for atom in UnitAtom::all() {
        for spelling in std::iter::once(atom.symbol()).chain(atom.aliases().iter().copied()) {
            if let Some(other) = UnitAtom::from_ucum(spelling) {
                assert_eq!(other, atom, "{spelling}");
            }
        }
    }
}

#[test]
fn every_atom_round_trips_through_both_notations() {
    for atom in UnitAtom::all() {
        let unit = Unit::from_atom(atom);
        assert_eq!(print(&unit.to_string()), unit, "{}", atom.name());
        if let Ok(code) = unit.to_ucum() {
            assert_eq!(ucum(&code), unit, "{code}");
        }
        // Kilo- spellings that are atoms themselves (none today) are skipped.
        if atom.is_metric() && UnitAtom::from_symbol(&format!("k{}", atom.symbol())).is_none() {
            let kilo = print(&format!("k{}", atom.symbol()));
            assert_eq!(
                kilo.factor().unwrap(),
                atom.factor().checked_mul(Prefix::Kilo.factor()).unwrap()
            );
        }
    }
}

#[test]
fn quantities_keep_their_numeral_and_uncertainty() {
    let g: Quantity = "9.80665 m/s²".parse().unwrap();
    assert_eq!(g.value(), Decimal::new(980665, -5));
    assert_eq!(
        g.unit().dimension().unwrap().exponent(BaseDimension::Time),
        -2
    );
    assert_eq!(g.to_string(), "9.80665 m/s²");

    let proton: Quantity = "1.67262192(5)e-27 kg".parse().unwrap();
    assert_eq!(proton.value(), Decimal::new(167262192, -35));
    assert_eq!(proton.uncertainty(), Some(Decimal::new(5, -35)));

    let room: Quantity = "20 ± 0.5 °C".parse().unwrap();
    assert_eq!(room.uncertainty(), Some(Decimal::new(5, -1)));
    assert!((room.value_in(&print("K")).unwrap() - 293.15).abs() < 1e-9);
    assert_eq!(room.to_string(), "20 ± 0.5 °C");

    let count: Quantity = "42".parse().unwrap();
    assert!(count.unit().is_one());
    let speed = Quantity::parse("88 [mi_i]/h", UnitNotation::Ucum).unwrap();
    assert!((speed.value_in(&print("km/h")).unwrap() - 141.622272).abs() < 1e-9);

    let json = serde_json::to_string(&room).unwrap();
    assert_eq!(serde_json::from_str::<Quantity>(&json).unwrap(), room);
    assert!("m/s".parse::<Quantity>().is_err());
}
