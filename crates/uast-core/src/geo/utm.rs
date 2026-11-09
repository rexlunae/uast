//! A Universal Transverse Mercator coordinate on WGS 84.

use super::Ordinate;
use super::utm_series::UtmSeries;
use serde::{Deserialize, Serialize};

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

impl Utm {
    /// The zone a longitude and latitude fall in, with the exceptions for
    /// south-west Norway (zone 32 is widened) and Svalbard (31, 33, 35, 37).
    pub fn zone_of(longitude: f64, latitude: f64) -> u8 {
        // 180° is the eastern edge of zone 60, not the western edge of zone 1.
        let mut zone = if longitude >= 180.0 {
            60
        } else {
            (((longitude + 180.0) / 6.0).floor() as i64).rem_euclid(60) as u8 + 1
        };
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
            || !(-80.0..=84.0).contains(&latitude)
            || !longitude.is_finite()
        {
            return None;
        }
        let s = UtmSeries::wgs84();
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
        let s = UtmSeries::wgs84();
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
        // A neighbour zone's position can lie across the antimeridian.
        let longitude = (longitude + 180.0).rem_euclid(360.0) - 180.0;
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
        assert_eq!(Utm::in_zone(0.0, 85.0, 31), None, "UPS covers the poles");
        assert_eq!(Utm::zone_of(180.0, 0.0), 60);
        assert_eq!(Utm::zone_of(-180.0, 0.0), 1);
        let across = Utm::in_zone(-179.9, 10.0, 60).unwrap();
        let (lon, _) = across.to_lon_lat().unwrap();
        assert!((lon + 179.9).abs() < 1e-9, "{lon}");
        let mut nowhere = sydney;
        nowhere.zone = 0;
        assert_eq!(nowhere.to_lon_lat(), None);
    }
}
