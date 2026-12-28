//! The `units` clause of a numeric alias or a union case.

use crate::Name;
use nx_diagnostics::TextSpan;
use smol_str::SmolStr;

/// One suffix a type takes, and how many of the stored number one of it is.
///
/// Example: `s=1000` in `type Duration = float64 units { ms  s=1000 }`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnitDef {
    /// The suffix: `%` or letters.
    pub name: Name,
    /// The factor in decimal, as written: `1` where the source leaves it out.
    pub factor: SmolStr,
    /// Source span
    pub span: TextSpan,
}

/// The suffixes a numeric alias or a union case takes.
///
/// Example: `units { px  in=96 }`, or `optional units { %=0.01 }`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnitsClause {
    /// Whether a plain number may be written without one of the units. A union case never says so:
    /// there `implicit` decides.
    pub optional: bool,
    /// The units in source order. Parsing has already reported an empty clause and a repeated name.
    pub units: Vec<UnitDef>,
    /// Source span
    pub span: TextSpan,
}

impl UnitsClause {
    /// The clause as the style guide writes it: `units { ms  s=1000 }`. `on_alias` is whether it
    /// belongs to a numeric alias, where `%` always states its factor.
    pub fn spelling(&self, on_alias: bool) -> String {
        let units = self.units.iter().map(|unit| match unit.factor.as_str() {
            "1" if !on_alias || unit.name.as_str() != "%" => unit.name.to_string(),
            factor => format!("{}={factor}", unit.name),
        });
        let optional = if self.optional { "optional " } else { "" };
        format!(
            "{optional}units {{ {} }}",
            units.collect::<Vec<_>>().join("  ")
        )
    }
}
