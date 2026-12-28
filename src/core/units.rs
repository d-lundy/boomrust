//! Turns one unit into another for what is typed in quick search: `5 km in miles`, `72 f in c`.
//!
//! There are no currencies, because their rates come from the internet.

use super::calculator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Length,
    Area,
    Volume,
    Weight,
    Speed,
    Time,
    Data,
    Temperature,
    Energy,
    Pressure,
}
use Kind::*;

/// How many of the first one of its kind a unit is, and its names. The first name is shown. Case does not
/// matter, and an `s` at the end can be left out here. Volumes are those of the United States.
const UNITS: &[(Kind, f64, &str)] = &[
    (Length, 1.0, "m|meter|metre"),
    (Length, 1000.0, "km|kilometer|kilometre"),
    (Length, 0.01, "cm|centimeter|centimetre"),
    (Length, 0.001, "mm|millimeter|millimetre"),
    (Length, 1e-6, "µm|μm|um|micrometer|micrometre|micron"),
    (Length, 1e-9, "nm|nanometer|nanometre"),
    (Length, 0.0254, "in|inch|inches"),
    (Length, 0.3048, "ft|foot|feet"),
    (Length, 0.9144, "yd|yard"),
    (Length, 1609.344, "mi|mile"),
    (Length, 1852.0, "nmi|nautical mile"),
    (Area, 1.0, "m²|m2|sqm|square meter|square metre"),
    (Area, 1e6, "km²|km2|square kilometer|square kilometre"),
    (Area, 1e-4, "cm²|cm2|square centimeter|square centimetre"),
    (Area, 1e4, "ha|hectare"),
    (Area, 4_046.856_422_4, "acre"),
    (
        Area,
        0.092_903_04,
        "ft²|ft2|sqft|sq ft|square foot|square feet",
    ),
    (
        Area,
        0.000_645_16,
        "in²|in2|sq in|square inch|square inches",
    ),
    (Area, 2_589_988.110_336, "mi²|mi2|sq mi|square mile"),
    (Volume, 1.0, "l|liter|litre"),
    (Volume, 0.001, "ml|milliliter|millilitre|cm³|cm3"),
    (Volume, 0.01, "cl|centiliter|centilitre"),
    (Volume, 0.1, "dl|deciliter|decilitre"),
    (Volume, 1000.0, "m³|m3|cubic meter|cubic metre"),
    (Volume, 3.785_411_784, "gal|gallon"),
    (Volume, 0.946_352_946, "qt|quart"),
    (Volume, 0.473_176_473, "pt|pint"),
    (Volume, 0.236_588_236_5, "cup"),
    (Volume, 0.029_573_529_562_5, "fl oz|floz|fluid ounce"),
    (Volume, 0.014_786_764_781_25, "tbsp|tablespoon"),
    (Volume, 0.004_928_921_593_75, "tsp|teaspoon"),
    (Weight, 1.0, "g|gram"),
    (Weight, 1000.0, "kg|kilo|kilogram"),
    (Weight, 0.001, "mg|milligram"),
    (Weight, 1e6, "t|ton|tonne"),
    (Weight, 453.592_37, "lb|lbs|pound"),
    (Weight, 28.349_523_125, "oz|ounce"),
    (Weight, 6_350.293_18, "st|stone"),
    (Speed, 1.0, "m/s"),
    (Speed, 1.0 / 3.6, "km/h|kmh|kph"),
    (Speed, 0.44704, "mph|mi/h"),
    (Speed, 1852.0 / 3600.0, "kn|knot"),
    (Time, 1.0, "s|sec|second"),
    (Time, 0.001, "ms|millisecond"),
    (Time, 60.0, "min|minute"),
    (Time, 3600.0, "h|hr|hour"),
    (Time, 86400.0, "d|day"),
    (Time, 604_800.0, "week|wk"),
    (Data, 1.0, "bytes|b|byte"),
    (Data, 1e3, "KB|kilobyte"),
    (Data, 1e6, "MB|megabyte"),
    (Data, 1e9, "GB|gigabyte"),
    (Data, 1e12, "TB|terabyte"),
    (Data, 1e15, "PB|petabyte"),
    (Data, 1024.0, "KiB|kibibyte"),
    (Data, 1_048_576.0, "MiB|mebibyte"),
    (Data, 1_073_741_824.0, "GiB|gibibyte"),
    (Data, 1_099_511_627_776.0, "TiB|tebibyte"),
    (Data, 0.125, "bits|bit"),
    (Data, 125.0, "kbit|kilobit"),
    (Data, 125e3, "Mbit|megabit"),
    (Data, 125e6, "Gbit|gigabit"),
    (Temperature, 1.0, "K|kelvin"),
    (Temperature, 1.0, "°C|c|celsius"),
    (Temperature, 5.0 / 9.0, "°F|f|fahrenheit"),
    (Energy, 1.0, "J|joule"),
    (Energy, 1e3, "kJ|kilojoule"),
    (Energy, 4.184, "cal|calorie"),
    (Energy, 4184.0, "kcal|kilocalorie"),
    (Energy, 3600.0, "Wh|watt hour"),
    (Energy, 3.6e6, "kWh|kilowatt hour"),
    (Pressure, 1.0, "Pa|pascal"),
    (Pressure, 100.0, "hPa|mbar|millibar"),
    (Pressure, 1e3, "kPa|kilopascal"),
    (Pressure, 1e5, "bar"),
    (Pressure, 101_325.0, "atm"),
    (Pressure, 6_894.757_293_168, "psi"),
];

struct Unit {
    kind: Kind,
    size: f64,
    /// Where its zero is, in the first unit of its kind.
    zero: f64,
    name: &'static str,
}

fn unit(text: &str) -> Option<Unit> {
    let text = text.trim().to_lowercase();
    let is_it =
        |wanted: &str, names: &str| names.split('|').any(|name| name.to_lowercase() == wanted);
    let find = |wanted: &str| UNITS.iter().find(|(.., names)| is_it(wanted, names));
    // `ms` is no `m`.
    let one = text.strip_suffix('s').filter(|one| one.len() > 2);
    let (kind, size, names) = find(&text).or_else(|| find(one?))?;
    let name = names.split('|').next()?;
    let zero = match name {
        "°C" => 273.15,
        "°F" => 459.67 * 5.0 / 9.0,
        _ => 0.0,
    };
    Some(Unit {
        kind: *kind,
        size: *size,
        zero,
        name,
    })
}

/// The result with its unit. `None` if this does not ask for one.
pub fn convert(text: &str) -> Option<String> {
    if text.len() > calculator::LONGEST {
        return None;
    }
    // From the end, because `in` is also a unit: `5 in in cm`.
    let (from, to) = [" in ", " to "]
        .into_iter()
        .filter_map(|word| {
            let at = text.to_ascii_lowercase().rfind(word)?;
            Some((&text[..at], unit(&text[at + word.len()..])?))
        })
        .max_by_key(|(from, _)| from.len())?;
    let mut places = from.char_indices().map(|(at, _)| at);
    let (at, from_unit) = places.find_map(|at| Some((at, unit(&from[at..])?)))?;
    let amount = match from[..at].trim() {
        "" => 1.0,
        amount => calculator::value(amount)?,
    };
    if from_unit.kind != to.kind {
        return None;
    }
    let result = (amount * from_unit.size + from_unit.zero - to.zero) / to.size;
    let result = match from_unit.zero == to.zero {
        true => amount * from_unit.size / to.size,
        false => result,
    };
    if !result.is_finite() {
        return None;
    }
    // Enough for everything that is measured, and cents of large numbers.
    let before_point = result.abs().max(1.0).log10() as usize + 1;
    let digits = (before_point + 2).clamp(7, 14);
    Some(format!(
        "{} {}",
        calculator::written(result, digits),
        to.name
    ))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn units_are_converted() {
        for (text, right) in [
            ("5 km in miles", "3.106856 mi"),
            ("72 f in c", "22.22222 °C"),
            ("100°C to °F", "212 °F"),
            ("-40 celsius in Fahrenheit", "-40 °F"),
            ("0 k in c", "-273.15 °C"),
            ("3 GB in MB", "3000 MB"),
            ("1 GiB in bytes", "1073741824 bytes"),
            ("100 mbit in mb", "12.5 MB"),
            ("5 in in cm", "12.7 cm"),
            ("12.7cm in in", "5 in"),
            ("3 feet to inches", "36 in"),
            ("1/2 cup in ml", "118.2941 ml"),
            ("(1 + 2) * 2 kg in g", "6000 g"),
            ("mile in km", "1.609344 km"),
            ("100 KM/H in mph", "62.13712 mph"),
            ("90 minutes in hours", "1.5 h"),
            ("5000 ms in s", "5 s"),
            ("2 square feet in square inches", "288 in²"),
            ("1 acre in m2", "4046.856 m²"),
            ("1234567.89 km in m", "1234567890 m"),
            ("30 psi in bar", "2.068427 bar"),
            ("2000 kcal in kwh", "2.324444 kWh"),
        ] {
            assert_eq!(convert(text).as_deref(), Some(right), "{text}");
        }
    }

    #[test]
    fn everything_else_is_left_alone() {
        for text in [
            "",
            "5 km",
            "5 km in",
            " in ",
            "5 km in kg",
            "5 dollars in euros",
            "log in to km",
            "5 in cm",
            "1/0 km in m",
            "abc km in m",
            "Paint in C",
        ] {
            assert_eq!(convert(text), None, "{text}");
        }
    }

    #[test]
    fn each_name_is_there_once() {
        let mut names: Vec<_> = UNITS
            .iter()
            .flat_map(|(.., names)| names.split('|'))
            .map(str::to_lowercase)
            .collect();
        // The sign for a millionth is there twice in Unicode, and both are small letters.
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    proptest! {
        #[test]
        fn there_and_back_is_the_same(amount in 1i32..10_000, a in 0..UNITS.len(), b in 0..UNITS.len()) {
            let first = |at: usize| UNITS[at].2.split('|').next().unwrap();
            let there = convert(&format!("{amount} {} in {}", first(a), first(b)));
            prop_assert_eq!(there.is_some(), UNITS[a].0 == UNITS[b].0);
            if let Some(there) = there.filter(|there| !there.contains('e')) {
                let back = convert(&format!("{there} in {}", first(a))).unwrap();
                let back: f64 = back.split(' ').next().unwrap().parse().unwrap();
                prop_assert!((back / f64::from(amount) - 1.0).abs() < 1e-4, "{}", there);
            }
        }

        #[test]
        fn nothing_breaks_it(text in "([0-9.+*/()-]|km|in|to|°|c|f| |É|K|İ){0,30}") {
            let _ = convert(&text);
        }
    }
}
