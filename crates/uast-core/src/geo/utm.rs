//! A Universal Transverse Mercator coordinate on WGS 84.

use super::Ordinate;
use serde::{Deserialize, Serialize};

/// WGS 84's semi-major axis and flattening.
const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
/// UTM's scale on the central meridian, false easting and southern false northing.
const K0: f64 = 0.9996;
const FALSE_EASTING: f64 = 500_000.0;
const FALSE_NORTHING: f64 = 10_000_000.0;

/// A position in a UTM zone: the zone (1 to 60), the hemisphere, and the
/// easting and northing in metres.
///
/// The projection is Krüger's series to sixth order in the third flattening
/// (Karney 2011), good to a few nanometres within a zone, and the zones keep
/// their Norway and Svalbard exceptions. UTM covers 80° south to 84° north; the
/// poles are UPS's, which this does not do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Utm {
    pub zone: u8,
    pub north: bool,
    pub easting: Ordinate,
    pub northing: Ordinate,
}

/// The third flattening and the series built on it.
struct Series {
    e: f64,
    radius: f64,
    alpha: [f64; 6],
    beta: [f64; 6],
}

fn series() -> Series {
    let n = F / (2.0 - F);
    let (n2, n3, n4, n5, n6) = (n * n, n.powi(3), n.powi(4), n.powi(5), n.powi(6));
    Series {
        e: (F * (2.0 - F)).sqrt(),
        radius: A / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0 + n6 / 256.0),
        alpha: [
            n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0 + 41.0 * n4 / 180.0 - 127.0 * n5 / 288.0
                + 7891.0 * n6 / 37800.0,
            13.0 * n2 / 48.0 - 3.0 * n3 / 5.0 + 557.0 * n4 / 1440.0 + 281.0 * n5 / 630.0
                - 1_983_433.0 * n6 / 1_935_360.0,
            61.0 * n3 / 240.0 - 103.0 * n4 / 140.0
                + 15061.0 * n5 / 26880.0
                + 167_603.0 * n6 / 181_440.0,
            49561.0 * n4 / 161_280.0 - 179.0 * n5 / 168.0 + 6_601_661.0 * n6 / 7_257_600.0,
            34729.0 * n5 / 80640.0 - 3_418_889.0 * n6 / 1_995_840.0,
            212_378_941.0 * n6 / 319_334_400.0,
        ],
        beta: [
            n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0 - n4 / 360.0 - 81.0 * n5 / 512.0
                + 96199.0 * n6 / 604_800.0,
            n2 / 48.0 + n3 / 15.0 - 437.0 * n4 / 1440.0 + 46.0 * n5 / 105.0
                - 1_118_711.0 * n6 / 3_870_720.0,
            17.0 * n3 / 480.0 - 37.0 * n4 / 840.0 - 209.0 * n5 / 4480.0 + 5569.0 * n6 / 90720.0,
            4397.0 * n4 / 161_280.0 - 11.0 * n5 / 504.0 - 830_251.0 * n6 / 7_257_600.0,
            4583.0 * n5 / 161_280.0 - 108_847.0 * n6 / 3_991_680.0,
            20_648_693.0 * n6 / 638_668_800.0,
        ],
    }
}

impl Utm {
    /// The zone a longitude and latitude fall in, with the exceptions for
    /// south-west Norway (zone 32 is widened) and Svalbard (31, 33, 35, 37).
    pub fn zone_of(longitude: f64, latitude: f64) -> u8 {
        let mut zone = (((longitude + 180.0) / 6.0).floor() as i64).rem_euclid(60) as u8 + 1;
        if (56.0..64.0).contains(&latitude) && (3.0..12.0).contains(&longitude) {
            zone = 32;
        }
        if (72.0..=84.0).contains(&latitude) && (0.0..42.0).contains(&longitude) {
            zone = match longitude {
                l if l < 9.0 => 31,
                l if l < 21.0 => 33,
                l if l < 33.0 => 35,
                _ => 37,
            };
        }
        zone
    }

    /// A longitude and latitude projected into the zone they fall in.
    pub fn from_lon_lat(longitude: f64, latitude: f64) -> Option<Self> {
        if !(-80.0..=84.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return None;
        }
        Self::in_zone(longitude, latitude, Self::zone_of(longitude, latitude))
    }

    /// A longitude and latitude projected into a given zone, which may be a
    /// neighbour of the one they fall in.
    pub fn in_zone(longitude: f64, latitude: f64, zone: u8) -> Option<Self> {
        if !(1..=60).contains(&zone)
            || !(-90.0..=90.0).contains(&latitude)
            || !longitude.is_finite()
        {
            return None;
        }
        let s = series();
        let central = f64::from(zone - 1) * 6.0 - 180.0 + 3.0;
        let lambda = (longitude - central).to_radians();
        let tau = latitude.to_radians().tan();
        let sigma = (s.e * (s.e * tau / (1.0 + tau * tau).sqrt()).atanh()).sinh();
        let tau_prime = tau * (1.0 + sigma * sigma).sqrt() - sigma * (1.0 + tau * tau).sqrt();
        let xi_prime = tau_prime.atan2(lambda.cos());
        let eta_prime =
            (lambda.sin() / (tau_prime * tau_prime + lambda.cos().powi(2)).sqrt()).asinh();
        let (mut xi, mut eta) = (xi_prime, eta_prime);
        for (j, alpha) in s.alpha.iter().enumerate() {
            let k = 2.0 * (j + 1) as f64;
            xi += alpha * (k * xi_prime).sin() * (k * eta_prime).cosh();
            eta += alpha * (k * xi_prime).cos() * (k * eta_prime).sinh();
        }
        let north = latitude >= 0.0;
        let northing = K0 * s.radius * xi + if north { 0.0 } else { FALSE_NORTHING };
        Some(Self {
            zone,
            north,
            easting: Ordinate::new(K0 * s.radius * eta + FALSE_EASTING),
            northing: Ordinate::new(northing),
        })
    }

    /// The longitude and latitude this position names, unless the zone is not
    /// 1 to 60 or a coordinate is not finite.
    pub fn to_lon_lat(&self) -> Option<(f64, f64)> {
        if !(1..=60).contains(&self.zone)
            || !self.easting.value().is_finite()
            || !self.northing.value().is_finite()
        {
            return None;
        }
        let s = series();
        let x = self.easting.value() - FALSE_EASTING;
        let y = self.northing.value() - if self.north { 0.0 } else { FALSE_NORTHING };
        let (xi, eta) = (y / (K0 * s.radius), x / (K0 * s.radius));
        let (mut xi_prime, mut eta_prime) = (xi, eta);
        for (j, beta) in s.beta.iter().enumerate() {
            let k = 2.0 * (j + 1) as f64;
            xi_prime -= beta * (k * xi).sin() * (k * eta).cosh();
            eta_prime -= beta * (k * xi).cos() * (k * eta).sinh();
        }
        let tau_prime = xi_prime.sin() / (eta_prime.sinh().powi(2) + xi_prime.cos().powi(2)).sqrt();
        let e2 = s.e * s.e;
        let mut tau = tau_prime;
        for _ in 0..8 {
            let sigma = (s.e * (s.e * tau / (1.0 + tau * tau).sqrt()).atanh()).sinh();
            let tau_i = tau * (1.0 + sigma * sigma).sqrt() - sigma * (1.0 + tau * tau).sqrt();
            let delta = (tau_prime - tau_i) / (1.0 + tau_i * tau_i).sqrt()
                * (1.0 + (1.0 - e2) * tau * tau)
                / ((1.0 - e2) * (1.0 + tau * tau).sqrt());
            tau += delta;
            if delta.abs() < 1e-12 {
                break;
            }
        }
        let central = f64::from(self.zone - 1) * 6.0 - 180.0 + 3.0;
        let longitude = central + eta_prime.sinh().atan2(xi_prime.cos()).to_degrees();
        Some((longitude, tau.atan().to_degrees()))
    }
}

#[cfg(test)]
mod tests {
    use super::Utm;

    #[test]
    fn the_eiffel_tower_projects_and_returns() {
        let utm = Utm::from_lon_lat(2.2945, 48.8582).unwrap();
        assert_eq!((utm.zone, utm.north), (31, true));
        assert!((utm.easting.value() - 448_251.795).abs() < 0.01, "{utm:?}");
        assert!(
            (utm.northing.value() - 5_411_932.678).abs() < 0.01,
            "{utm:?}"
        );
        let (lon, lat) = utm.to_lon_lat().unwrap();
        assert!((lon - 2.2945).abs() < 1e-9 && (lat - 48.8582).abs() < 1e-9);
    }

    #[test]
    fn the_south_and_the_exceptions() {
        let sydney = Utm::from_lon_lat(151.2153, -33.8568).unwrap();
        assert_eq!((sydney.zone, sydney.north), (56, false));
        let (lon, lat) = sydney.to_lon_lat().unwrap();
        assert!((lon - 151.2153).abs() < 1e-9 && (lat + 33.8568).abs() < 1e-9);

        assert_eq!(Utm::zone_of(5.0, 60.0), 32, "Bergen is in widened zone 32");
        assert_eq!(Utm::zone_of(15.0, 78.0), 33, "Longyearbyen");
        assert_eq!(Utm::from_lon_lat(0.0, 85.0), None, "UPS covers the poles");
        assert_eq!(Utm::in_zone(f64::NAN, 10.0, 31), None);
        let mut nowhere = sydney;
        nowhere.zone = 0;
        assert_eq!(nowhere.to_lon_lat(), None);
    }
}
