//! Quantities with units, for sizing: hosts, vCPU, memory, storage,
//! bandwidth, recovery times. A quantity is written as text, a number and a
//! unit (`512 GiB`, `25 Gbps`, `4 h`), so it reads well in any file format
//! and survives translation into languages with no quantity type. Units are
//! named after QUDT where QUDT has a name.
//!
//! Every unit belongs to a dimension, and values only convert within one.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    /// A plain count: hosts, cores, vCPU, licences.
    Count,
    /// Stored data.
    Data,
    /// Data per second.
    DataRate,
    /// Operations per second.
    Rate,
    Frequency,
    Time,
    Ratio,
    Power,
}

/// (symbol, dimension, factor to the dimension's base unit, QUDT name)
const UNITS: &[(&str, Dimension, f64, &str)] = &[
    ("", Dimension::Count, 1.0, "NUM"),
    ("count", Dimension::Count, 1.0, "NUM"),
    ("B", Dimension::Data, 1.0, "BYTE"),
    ("KB", Dimension::Data, 1e3, "KiloBYTE"),
    ("MB", Dimension::Data, 1e6, "MegaBYTE"),
    ("GB", Dimension::Data, 1e9, "GigaBYTE"),
    ("TB", Dimension::Data, 1e12, "TeraBYTE"),
    ("PB", Dimension::Data, 1e15, "PetaBYTE"),
    ("KiB", Dimension::Data, 1024.0, "KibiBYTE"),
    ("MiB", Dimension::Data, 1048576.0, "MebiBYTE"),
    ("GiB", Dimension::Data, 1073741824.0, "GibiBYTE"),
    ("TiB", Dimension::Data, 1099511627776.0, "TebiBYTE"),
    ("PiB", Dimension::Data, 1125899906842624.0, "PebiBYTE"),
    ("bps", Dimension::DataRate, 1.0, "BIT-PER-SEC"),
    ("Kbps", Dimension::DataRate, 1e3, "KiloBIT-PER-SEC"),
    ("Mbps", Dimension::DataRate, 1e6, "MegaBIT-PER-SEC"),
    ("Gbps", Dimension::DataRate, 1e9, "GigaBIT-PER-SEC"),
    ("Tbps", Dimension::DataRate, 1e12, "TeraBIT-PER-SEC"),
    ("IOPS", Dimension::Rate, 1.0, "NUM-PER-SEC"),
    ("per_s", Dimension::Rate, 1.0, "NUM-PER-SEC"),
    ("Hz", Dimension::Frequency, 1.0, "HZ"),
    ("MHz", Dimension::Frequency, 1e6, "MegaHZ"),
    ("GHz", Dimension::Frequency, 1e9, "GigaHZ"),
    ("ms", Dimension::Time, 0.001, "MilliSEC"),
    ("s", Dimension::Time, 1.0, "SEC"),
    ("min", Dimension::Time, 60.0, "MIN"),
    ("h", Dimension::Time, 3600.0, "HR"),
    ("d", Dimension::Time, 86400.0, "DAY"),
    ("%", Dimension::Ratio, 0.01, "PERCENT"),
    ("W", Dimension::Power, 1.0, "W"),
    ("kW", Dimension::Power, 1e3, "KiloW"),
];

/// A unit of measure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub symbol: &'static str,
    pub dimension: Dimension,
    factor: f64,
    pub qudt: &'static str,
}

impl Unit {
    pub fn parse(s: &str) -> Option<Unit> {
        let s = s.trim();
        UNITS
            .iter()
            .find(|(sym, ..)| *sym == s)
            .or_else(|| {
                UNITS
                    .iter()
                    .find(|(sym, ..)| !sym.is_empty() && sym.eq_ignore_ascii_case(s))
            })
            .map(|&(symbol, dimension, factor, qudt)| Unit {
                symbol,
                dimension,
                factor,
                qudt,
            })
    }

    pub fn all() -> impl Iterator<Item = Unit> {
        UNITS.iter().map(|&(symbol, dimension, factor, qudt)| Unit {
            symbol,
            dimension,
            factor,
            qudt,
        })
    }
}

/// A number with a unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantity {
    pub value: f64,
    pub unit: Unit,
}

impl Quantity {
    /// Read `512 GiB`, `25Gbps`, `4 h` or a bare number (a count, or the
    /// `default` unit when one is given).
    pub fn parse(s: &str, default: Option<&str>) -> Option<Quantity> {
        let s = s.trim();
        let split = s
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
            .unwrap_or(s.len());
        let (num, unit) = s.split_at(split);
        let value: f64 = num.trim().parse().ok()?;
        let unit = match unit.trim() {
            "" => Unit::parse(default.unwrap_or(""))?,
            u => Unit::parse(u)?,
        };
        Some(Quantity { value, unit })
    }

    /// The same amount in another unit of the same dimension.
    pub fn to(&self, unit: &str) -> Option<f64> {
        let u = Unit::parse(unit)?;
        (u.dimension == self.unit.dimension).then(|| self.value * self.unit.factor / u.factor)
    }

    /// The amount in the dimension's base unit (bytes, bits per second, seconds).
    pub fn base(&self) -> f64 {
        self.value * self.unit.factor
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = if self.value.fract() == 0.0 {
            format!("{}", self.value as i64)
        } else {
            format!("{}", self.value)
        };
        if self.unit.symbol.is_empty() || self.unit.symbol == "count" {
            f.write_str(&v)
        } else {
            write!(f, "{v} {}", self.unit.symbol)
        }
    }
}

/// Whether text is a quantity of the same dimension as `unit`.
pub fn conforms(s: &str, unit: &str) -> bool {
    let Some(want) = Unit::parse(unit) else {
        return false;
    };
    Quantity::parse(s, Some(unit)).is_some_and(|q| q.unit.dimension == want.dimension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_converts() {
        let q = Quantity::parse("512 GiB", None).unwrap();
        assert_eq!(q.to("MiB"), Some(524288.0));
        assert_eq!(q.to("Gbps"), None);
        let b = Quantity::parse("25Gbps", None).unwrap();
        assert_eq!(b.to("Mbps"), Some(25000.0));
        assert_eq!(
            Quantity::parse("4", Some("h")).unwrap().to("min"),
            Some(240.0)
        );
        assert_eq!(
            Quantity::parse("16", None).unwrap().unit.dimension,
            Dimension::Count
        );
        assert!(Quantity::parse("lots", None).is_none());
        assert_eq!(Quantity::parse("2 TB", None).unwrap().to_string(), "2 TB");
    }

    #[test]
    fn conformance_is_by_dimension() {
        assert!(conforms("2 TiB", "GB"));
        assert!(conforms("300", "GB"));
        assert!(!conforms("2 h", "GB"));
    }
}
