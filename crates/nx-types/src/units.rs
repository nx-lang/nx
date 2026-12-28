//! Units of numeric types, and the exact arithmetic that gives a number with a unit its value.

use nx_hir::{Name, UnitsClause};
use std::fmt;
use std::sync::Arc;

/// A decimal number, held exactly.
///
/// <para>`7%` is 0.07, which has no exact binary form, so a conversion is computed here and rounded
/// once, to the type the number ends up at.</para>
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Decimal {
    negative: bool,
    /// The digits from the most significant, with no zero at either end; empty for zero.
    digits: Vec<u8>,
    /// The power of ten the digits, read as a whole number, are multiplied by.
    exponent: i64,
}

/// Exponents beyond this are held at it: they are past every floating-point type's range anyway.
const EXPONENT_LIMIT: i64 = 1_000_000;

impl Decimal {
    /// Reads a decimal literal: digits, an optional fraction and exponent, and an optional sign.
    pub fn parse(text: &str) -> Option<Self> {
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (mantissa, exponent) = match text.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => {
                let digits = exponent.trim_start_matches(['+', '-']);
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                // Only the size can fail to parse here.
                let size = digits.parse::<i64>().unwrap_or(EXPONENT_LIMIT);
                let size = size.min(EXPONENT_LIMIT);
                let exponent = if exponent.starts_with('-') {
                    -size
                } else {
                    size
                };
                (mantissa, exponent)
            }
            None => (text, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if whole.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let digits = whole
            .bytes()
            .chain(fraction.bytes())
            .map(|b| b - b'0')
            .collect();
        Some(Self::normalized(
            negative,
            digits,
            exponent - fraction.len() as i64,
        ))
    }

    fn normalized(negative: bool, mut digits: Vec<u8>, mut exponent: i64) -> Self {
        while digits.last() == Some(&0) {
            digits.pop();
            exponent += 1;
        }
        let leading = digits.iter().take_while(|digit| **digit == 0).count();
        digits.drain(..leading);
        if digits.is_empty() {
            // Zero has one form. An integer literal has no negative zero, so neither has this.
            return Self {
                negative: false,
                digits,
                exponent: 0,
            };
        }
        Self {
            negative,
            digits,
            exponent,
        }
    }

    /// The exact product.
    pub fn times(&self, other: &Self) -> Self {
        let mut product = vec![0u32; self.digits.len() + other.digits.len()];
        for (i, a) in self.digits.iter().enumerate().rev() {
            let mut carry = 0;
            for (j, b) in other.digits.iter().enumerate().rev() {
                let sum = product[i + j + 1] + u32::from(*a) * u32::from(*b) + carry;
                product[i + j + 1] = sum % 10;
                carry = sum / 10;
            }
            product[i] += carry;
        }
        Self::normalized(
            self.negative != other.negative,
            product.into_iter().map(|digit| digit as u8).collect(),
            self.exponent + other.exponent,
        )
    }

    /// 1, the factor of a unit that keeps the number as it is.
    pub(crate) fn one() -> Self {
        Self::normalized(false, vec![1], 0)
    }

    /// 0.01, what one percent is as a fraction.
    pub fn percent() -> Self {
        Self::normalized(false, vec![1], -2)
    }

    /// Whether the number is a whole one.
    pub fn is_whole(&self) -> bool {
        self.exponent >= 0
    }

    /// The number as an `i64`, when it is one.
    pub fn to_i64(&self) -> Option<i64> {
        // Past 19 digits no whole number fits, and writing it out could be very long.
        if !self.is_whole() || self.digits.len() as i64 + self.exponent > 19 {
            return None;
        }
        self.to_string().parse().ok()
    }

    /// The exact quotient, or `None` when it has no finite decimal form. `None` too for a divisor
    /// of zero, and for one longer than any factor a unit is likely to have.
    pub fn divided_by(&self, divisor: &Self) -> Option<Self> {
        if divisor.digits.is_empty() || divisor.digits.len() > 30 {
            return None;
        }
        let by: u128 = divisor.digit_text().parse().ok()?;
        // Each factor of 2 or 5 in the divisor takes at most one decimal, and it has fewer than four
        // of them for each of its digits.
        let decimals = divisor.digits.len() * 4;
        let mut remainder = 0;
        let mut quotient = Vec::with_capacity(self.digits.len() + decimals);
        for digit in self.digits.iter().copied().chain(vec![0; decimals]) {
            remainder = remainder * 10 + u128::from(digit);
            quotient.push((remainder / by) as u8);
            remainder %= by;
        }
        (remainder == 0).then(|| {
            Self::normalized(
                self.negative != divisor.negative,
                quotient,
                self.exponent - divisor.exponent - decimals as i64,
            )
        })
    }

    /// The nearest `float64`, infinite when out of range.
    pub fn to_f64(&self) -> f64 {
        self.scientific().parse().unwrap_or(f64::NAN)
    }

    /// The nearest `float32`, rounded once from the exact number.
    pub fn to_f32(&self) -> f32 {
        self.scientific().parse().unwrap_or(f32::NAN)
    }

    /// Whether `value` is exactly this number.
    pub fn equals_float(&self, value: f64) -> bool {
        // Every finite binary float has a finite decimal form, which this prints in full.
        value.is_finite() && Self::parse(&format!("{value:.1100}")).as_ref() == Some(self)
    }

    fn scientific(&self) -> String {
        let sign = if self.negative { "-" } else { "" };
        if self.digits.is_empty() {
            return "0".to_string();
        }
        format!("{sign}{}e{}", self.digit_text(), self.exponent)
    }

    fn digit_text(&self) -> String {
        self.digits
            .iter()
            .map(|digit| char::from(b'0' + digit))
            .collect()
    }
}

/// Plain decimal notation, `0.005`, or with an exponent where that would be very long.
impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.digit_text();
        if digits.is_empty() {
            return f.write_str("0");
        }
        if self.negative {
            f.write_str("-")?;
        }
        let point = digits.len() as i64 + self.exponent;
        if !(-20..=40).contains(&point) {
            let (first, rest) = digits.split_at(1);
            let rest = if rest.is_empty() { "0" } else { rest };
            return write!(f, "{first}.{rest}e{}", point - 1);
        }
        if point <= 0 {
            write!(f, "0.{}{digits}", "0".repeat(-point as usize))
        } else if point as usize >= digits.len() {
            write!(f, "{digits}{}", "0".repeat(point as usize - digits.len()))
        } else {
            let (whole, fraction) = digits.split_at(point as usize);
            write!(f, "{whole}.{fraction}")
        }
    }
}

/// One suffix a type takes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Unit {
    /// The suffix: `%` or letters.
    pub name: Name,
    /// How many of the stored number one of the unit is.
    pub factor: Decimal,
}

/// The suffixes a numeric type takes, in declaration order. Empty for a type that declares none.
#[derive(Debug, Clone, Default)]
pub struct Units {
    list: Option<Arc<[Unit]>>,
    optional: bool,
}

impl Units {
    /// The units a `units` clause declares.
    pub fn from_clause(clause: &UnitsClause) -> Self {
        let units: Vec<Unit> = clause
            .units
            .iter()
            .filter_map(|def| {
                Some(Unit {
                    name: def.name.clone(),
                    factor: Decimal::parse(&def.factor)?,
                })
            })
            .collect();
        Self {
            list: (!units.is_empty()).then(|| units.into()),
            optional: clause.optional,
        }
    }

    /// Whether a number of the type has to be written with one of the units.
    pub fn is_required(&self) -> bool {
        !self.optional && !self.is_empty()
    }

    /// These units, as those of a type joined with one that has the same: optional when either's
    /// are.
    pub(crate) fn joined_with(&self, other: &Self) -> Self {
        Self {
            list: self.list.clone(),
            optional: self.optional || other.optional,
        }
    }

    /// Whether the type declares no units.
    pub fn is_empty(&self) -> bool {
        self.list.is_none()
    }

    /// The units, in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = &Unit> {
        self.list.iter().flat_map(|units| units.iter())
    }

    /// The unit named `name`, if the type takes it.
    pub fn get(&self, name: &str) -> Option<&Unit> {
        self.iter().find(|unit| unit.name.as_str() == name)
    }

    /// Whether both take the same suffixes with the same factors, in whatever order.
    pub fn same_as(&self, other: &Self) -> bool {
        self.iter().count() == other.iter().count()
            && self.iter().all(|unit| {
                other
                    .get(unit.name.as_str())
                    .is_some_and(|found| found.factor == unit.factor)
            })
    }

    /// The unit names as a message lists them: `px`, `in` and `%`.
    pub(crate) fn listed(&self) -> String {
        list_names(self.iter().map(|unit| unit.name.as_str()))
    }
}

/// Names in backticks, joined as a sentence lists them.
pub(crate) fn list_names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();
    match names.split_last() {
        None => String::new(),
        Some((only, [])) => only.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// What an author can write instead, joined as a sentence lists alternatives.
pub(crate) fn list_or(forms: &[String]) -> String {
    match forms.split_last() {
        None => String::new(),
        Some((only, [])) => only.clone(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(text: &str) -> Decimal {
        Decimal::parse(text).unwrap_or_else(|| panic!("{text} is a decimal"))
    }

    #[test]
    fn a_decimal_has_one_form_however_it_is_written() {
        for (text, spelled) in [
            ("50", "50"),
            ("1.50", "1.5"),
            ("0.07", "0.07"),
            ("-90", "-90"),
            ("1.5e3", "1500"),
            ("1.5e-3", "0.0015"),
            ("007", "7"),
            ("0", "0"),
            ("-0.0", "0"),
            ("0.0e99999999999999999999", "0"),
            ("1.0e300", "1.0e300"),
            ("1.25e-30", "1.25e-30"),
        ] {
            assert_eq!(decimal(text).to_string(), spelled, "{text}");
        }
        assert_eq!(decimal("1"), decimal("1.0"));
        for text in ["", "-", ".5", "1e", "1ex", "px"] {
            assert_eq!(Decimal::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_product_is_exact_and_rounds_once() {
        // In binary, 1.1 * 100.0 is 110.00000000000001.
        assert_eq!(decimal("1.1").times(&decimal("100")).to_f64(), 110.0);
        assert_eq!(decimal("100").times(&decimal("2.55")), decimal("255"));
        assert_eq!(decimal("99").times(&decimal("99")), decimal("9801"));
        assert_eq!(decimal("-1.5").times(&decimal("1000")), decimal("-1500"));
        assert_eq!(decimal("0").times(&decimal("1000")), decimal("0"));
        assert_eq!(decimal("7").times(&Decimal::percent()).to_f64(), 0.07);
        assert_eq!(decimal("33.3").times(&Decimal::percent()).to_f64(), 0.333);
        assert_eq!(decimal("33.3").times(&Decimal::percent()).to_f32(), 0.333);
        assert_eq!(decimal("0").times(&Decimal::percent()), decimal("0"));
    }

    #[test]
    fn a_quotient_is_exact_or_none() {
        for (value, by, quotient) in [
            ("0.2", "0.01", Some("20")),
            ("-0.07", "0.01", Some("-7")),
            ("90", "360", Some("0.25")),
            ("1", "1024", Some("0.0009765625")),
            ("255", "2.55", Some("100")),
            ("0", "3", Some("0")),
            ("128", "2.55", None),
            ("100", "360", None),
            ("1", "0", None),
        ] {
            assert_eq!(
                decimal(value)
                    .divided_by(&decimal(by))
                    .map(|q| q.to_string()),
                quotient.map(str::to_string),
                "{value} / {by}"
            );
        }
    }

    #[test]
    fn a_whole_number_converts_when_it_fits() {
        assert_eq!(decimal("1.5e3").to_i64(), Some(1500));
        assert_eq!(decimal("-9223372036854775808").to_i64(), Some(i64::MIN));
        assert_eq!(decimal("9223372036854775808").to_i64(), None);
        assert_eq!(decimal("1.0e300").to_i64(), None);
        assert_eq!(decimal("1.5").to_i64(), None);
        assert!(decimal("1.0e20").equals_float(1e20));
        assert!(!decimal("9007199254740993").equals_float(9007199254740993.0));
        assert!(!decimal("0.1").equals_float(0.1));
        assert!(decimal("0.5").equals_float(0.5));
        assert!(!decimal("1.0e400").equals_float(f64::INFINITY));
    }
}
