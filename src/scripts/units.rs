use super::math::{decimal, real};
use super::*;
pub(super) const ITEMS: &[Operation] = &[
    tool!("c-to-f", "Převeď °C na °F", "20", "68", |s| {
        let n = real(s)?;
        decimal(n * 1.8 + 32.)
    }),
    tool!("f-to-c", "Převeď °F na °C", "68", "20", |s| {
        let n = real(s)?;
        decimal((n - 32.) / 1.8)
    }),
    tool!("km-to-mi", "Převeď km na mi", "1.609344", "1", |s| {
        let n = real(s)?;
        decimal(n / 1.609344)
    }),
    tool!("mi-to-km", "Převeď mi na km", "1", "1.609344", |s| {
        let n = real(s)?;
        decimal(n * 1.609344)
    }),
    tool!("cm-to-in", "Převeď cm na in", "2.54", "1", |s| {
        let n = real(s)?;
        decimal(n / 2.54)
    }),
    tool!("in-to-cm", "Převeď in na cm", "1", "2.54", |s| {
        let n = real(s)?;
        decimal(n * 2.54)
    }),
    tool!("m-to-ft", "Převeď m na ft", "0.3048", "1", |s| {
        let n = real(s)?;
        decimal(n / 0.3048)
    }),
    tool!("ft-to-m", "Převeď ft na m", "1", "0.3048", |s| {
        let n = real(s)?;
        decimal(n * 0.3048)
    }),
    tool!("kg-to-lb", "Převeď kg na lb", "0.45359237", "1", |s| {
        let n = real(s)?;
        decimal(n / 0.45359237)
    }),
    tool!("lb-to-kg", "Převeď lb na kg", "1", "0.45359237", |s| {
        let n = real(s)?;
        decimal(n * 0.45359237)
    }),
    tool!("kph-to-mps", "Převeď km/h na m/s", "36", "10", |s| {
        let n = real(s)?;
        decimal(n / 3.6)
    }),
    tool!("mps-to-kph", "Převeď m/s na km/h", "10", "36", |s| {
        let n = real(s)?;
        decimal(n * 3.6)
    }),
    tool!(
        "deg-to-rad",
        "Převeď ° na rad",
        "180",
        "3.1415926536",
        |s| {
            let n = real(s)?;
            decimal(n.to_radians())
        }
    ),
    tool!(
        "rad-to-deg",
        "Převeď rad na °",
        "3.141592653589793",
        "180",
        |s| {
            let n = real(s)?;
            decimal(n.to_degrees())
        }
    ),
    tool!("mib-to-bytes", "Převeď MiB na B", "2", "2097152", |s| {
        let n = real(s)?;
        decimal(n * 1048576.)
    }),
    tool!("bytes-to-mib", "Převeď B na MiB", "2097152", "2", |s| {
        let n = real(s)?;
        decimal(n / 1048576.)
    }),
];
