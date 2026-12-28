//! Type checking of numbers with units: `50%`, `12px`, `1.5s`.
//!
//! One case per type-checking scenario in the `unit-literals` capability. Parsing is covered in
//! `nx-syntax`, and that a program's IR is that of its plain spelling in `nx-codegen`.

use nx_hir::ast::{Expr, Literal};
use nx_hir::Item;
use nx_types::{check_str, Type};

const LENGTH: &str = "type Length = \n  | auto\n  | px { value: float64 } units { px in=96 }\n  | percent { value: float64 } units { % }\n";
const TRACK: &str = "type Track =\n  | auto\n  | fr { value: float64 where > 0.0 } units { fr }\n";
const DURATION: &str = "type Duration = float64 where finite && >= 0.0 units { ms s=1000 }\n";
const PX: &str = "type Spacing = float64 units { px }\n";

/// Each diagnostic of `source` as its code, its message and the text it points at.
fn diagnostics(source: &str) -> Vec<(String, String, String)> {
    check_str(source, "test.nx")
        .all_diagnostics()
        .iter()
        .map(|diagnostic| {
            let at = diagnostic
                .labels()
                .first()
                .and_then(|label| source.get(std::ops::Range::<usize>::from(label.range)))
                .unwrap_or_default()
                .to_string();
            (
                diagnostic.code().unwrap_or_default().to_string(),
                diagnostic.message().to_string(),
                at,
            )
        })
        .collect()
}

/// The one diagnostic of `source`, which must have `code` and point at `at`.
#[track_caller]
fn reported(source: &str, code: &str, at: &str) -> String {
    let found = diagnostics(source);
    assert_eq!(found.len(), 1, "`{source}`: {found:#?}");
    assert_eq!(found[0].0, code, "`{source}`: {found:#?}");
    assert_eq!(found[0].2, at, "`{source}`: {found:#?}");
    found[0].1.clone()
}

/// The value of the declaration `x` in `source`, which must check cleanly, spelled as a literal,
/// a case with its number, or a list of those; and its type.
#[track_caller]
fn checked(source: &str) -> (String, Type) {
    let found = diagnostics(source);
    assert!(found.is_empty(), "`{source}` reported {found:#?}");
    let analysis = check_str(source, "test.nx");
    let module = analysis.lowered_module.as_ref().expect("a lowered module");
    let value = module
        .items()
        .iter()
        .find_map(|item| match item {
            Item::Value(value) if value.name.as_str() == "x" => Some(value.value),
            Item::Function(function) if function.name.as_str() == "x" => Some(function.body),
            _ => None,
        })
        .expect("a declaration named x");
    let ty = analysis.type_of(value).cloned().expect("a type");
    (spelled(module, value), ty)
}

fn spelled(module: &nx_hir::LoweredModule, expr: nx_hir::ExprId) -> String {
    let list = |exprs: &[nx_hir::ExprId]| {
        exprs
            .iter()
            .map(|expr| spelled(module, *expr))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match module.expr(expr) {
        Expr::Literal(Literal::Int(value)) => format!("{value}"),
        Expr::Literal(Literal::Int32(value)) => format!("{value}i32"),
        Expr::Literal(Literal::Float(value)) => format!("{:?}", value.0),
        Expr::Literal(Literal::Float32(value)) => format!("{:?}f32", value.0 as f32),
        Expr::Literal(Literal::Boolean(value)) => format!("{value}"),
        Expr::Ident(name) => name.to_string(),
        Expr::ResolvedUnionCase {
            union,
            case,
            properties,
            ..
        } => {
            let properties: Vec<_> = properties
                .iter()
                .map(|property| format!(" {}={}", property.name, spelled(module, property.value)))
                .collect();
            format!("{union}.{case}{}", properties.concat())
        }
        Expr::Array { elements, .. } => format!("[{}]", list(elements)),
        Expr::BinaryOp { lhs, op, rhs, .. } => {
            format!(
                "({} {op:?} {})",
                spelled(module, *lhs),
                spelled(module, *rhs)
            )
        }
        Expr::If {
            then_branch,
            else_branch,
            ..
        } => format!(
            "if({} {})",
            spelled(module, *then_branch),
            else_branch.map_or("-".into(), |expr| spelled(module, expr))
        ),
        Expr::Match {
            arms, else_branch, ..
        } => {
            let bodies: Vec<_> = arms
                .iter()
                .map(|arm| arm.body)
                .chain(*else_branch)
                .collect();
            format!("match({})", list(&bodies))
        }
        Expr::Coalesce { left, right, .. } => {
            format!(
                "({} ?? {})",
                spelled(module, *left),
                spelled(module, *right)
            )
        }
        Expr::Member { base, member, .. } => format!("{}.{member}", spelled(module, *base)),
        Expr::UnaryOp { op, expr, .. } => format!("({op:?} {})", spelled(module, *expr)),
        Expr::For { body, .. } => format!("for({})", spelled(module, *body)),
        Expr::ConstraintCheck { expr, .. } => format!("check({})", spelled(module, *expr)),
        Expr::Widen { expr, .. } => format!("widen({})", spelled(module, *expr)),
        Expr::RecordLiteral { properties, .. } => format!(
            "record({})",
            list(&properties.iter().map(|p| p.value).collect::<Vec<_>>())
        ),
        other => format!("{other:?}"),
    }
}

#[track_caller]
fn assert_value(source: &str, expected: &str) {
    assert_eq!(checked(source).0, expected, "`{source}`");
}

#[test]
fn a_suffix_selects_the_case_that_lists_it() {
    for (written, expected) in [
        ("12px", "Length.px value=12.0"),
        ("-1.5px", "Length.px value=-1.5"),
        ("1in", "Length.px value=96.0"),
        ("50%", "Length.percent value=50.0"),
        ("33.3%", "Length.percent value=33.3"),
    ] {
        assert_value(&format!("{LENGTH}let x: Length = {written}"), expected);
        assert_value(&format!("{LENGTH}let x: Length = {{{written}}}"), expected);
    }
    let (_, ty) = checked(&format!("{LENGTH}let x: Length = 12px"));
    assert_eq!(ty.to_string(), "Length.px");
}

#[test]
fn a_suffix_no_case_lists_is_reported_with_those_that_are() {
    let message = reported(
        &format!("{LENGTH}let x: Length = 12em"),
        "unknown-unit",
        "12em",
    );
    assert!(message.contains("`px`, `in` and `%`"), "{message}");

    let named = "type Track = | fraction { value: float64 } units { fr }\n";
    assert_value(
        &format!("{named}let x: Track = 2fr"),
        "Track.fraction value=2.0",
    );
    let message = reported(
        &format!("{named}let x: Track = 2fraction"),
        "unknown-unit",
        "2fraction",
    );
    assert!(message.contains("`fr`"), "{message}");

    let shape = "type Shape = | circle { radius: float64 } | square { side: float64 }\n";
    let message = reported(
        &format!("{shape}let x: Shape = 10circle"),
        "unknown-unit",
        "10circle",
    );
    assert!(message.contains("takes no units"), "{message}");
}

#[test]
fn a_case_field_checks_the_number_as_a_construction_would() {
    let message = reported(
        &format!("{TRACK}let x: Track = 0fr"),
        "constraint-violation",
        "0fr",
    );
    assert!(message.contains("`0fr` is 0"), "{message}");

    let sizes = "type Size = | b { n: int32 } units { B KB=1024 } | f { n: float32 } units { f }\n";
    assert_value(&format!("{sizes}let x: Size = 1.5KB"), "Size.b n=1536i32");
    assert_value(&format!("{sizes}let x: Size = 0.1f"), "Size.f n=0.1f32");
    reported(
        &format!("{sizes}let x: Size = 0.3KB"),
        "unit-literal-not-whole",
        "0.3KB",
    );
    reported(
        &format!("{sizes}let x: Size = 9999999KB"),
        "integer-literal-out-of-range",
        "9999999KB",
    );
}

#[test]
fn a_site_of_one_case_takes_that_cases_units() {
    // A match arm narrows `width` to the one case it proves.
    let compared = |with: &str| {
        format!("{LENGTH}let x(width: Length): boolean = {{if width is {{ px => width == {with} else => false }}}}")
    };
    assert_value(
        &compared("1in"),
        "match((width Eq Length.px value=96.0) false)",
    );
    let message = reported(&compared("50%"), "unknown-unit", "50%");
    assert!(message.contains("`Length.px`"), "{message}");
}

#[test]
fn an_inherited_field_may_hold_the_number() {
    let source = "abstract type Measure = { value: float64 }\n\
                  type Length extends Measure = | px units { px } | percent units { % }\n\
                  let x: Length = 12px";
    assert_value(source, "Length.px value=12.0");
}

#[test]
fn a_units_clause_needs_a_place_for_one_number() {
    for (case, problem) in [
        ("| a units { a }", "has no field"),
        ("| a { x: float64 y: float64 } units { a }", "has 2 fields"),
        ("| a { x: string } units { a }", "a `string`"),
        ("| a { x: float64+ } units { a }", "a `float64+`"),
        ("| a { x?: float64 } units { a }", "may leave out"),
    ] {
        let message = reported(&format!("type T = {case}"), "invalid-units", "units { a }");
        assert!(message.contains(problem), "{message}");
    }
    let message = reported(
        "type T = | a { x: float64 } units { px } | b { x: float64 } units { px }",
        "invalid-units",
        "px",
    );
    assert!(message.contains("'a'"), "{message}");

    // One unit can't store two numbers, whichever way the case is written.
    let rate = "type Rate = float64 units { %=0.01 }\n";
    let message = reported(
        &format!("{rate}type T = | a {{ x: Rate }} units {{ % }}"),
        "invalid-units",
        "%",
    );
    assert!(message.contains("`%=0.01`"), "{message}");
    let same = format!("{rate}type T = | a {{ x: Rate }} units {{ %=0.01  rate }}\nlet x: T = 50%");
    assert!(diagnostics(&same).is_empty(), "{:#?}", diagnostics(&same));

    for target in ["string", "float64+", "{ x: int }"] {
        let source = format!("type T = {target} units {{ px }}");
        if target.starts_with('{') {
            // A record takes no clause at all.
            assert!(!diagnostics(&source).is_empty());
        } else {
            reported(&source, "invalid-units", "units { px }");
        }
    }
}

#[test]
fn a_numeric_alias_scales_by_its_factors() {
    for (written, expected) in [("1.5s", "1500.0"), ("1500ms", "1500.0")] {
        assert_value(&format!("{DURATION}let x: Duration = {written}"), expected);
    }
    let message = reported(&format!("{PX}let x: Spacing = 50%"), "unknown-unit", "50%");
    assert!(message.contains("`px`"), "{message}");

    let channel = "type RgbChannel = float64 units { %=2.55 }\n";
    assert_value(&format!("{channel}let x: RgbChannel = 100%"), "255.0");
    assert_value(&format!("{channel}let x: RgbChannel = 50%"), "127.5");

    let size = "type FileSize = int units { B KB=1024 }\n";
    assert_value(&format!("{size}let x: FileSize = 1.5KB"), "1536");
    let message = reported(
        &format!("{size}let x: FileSize = 0.3KB"),
        "unit-literal-not-whole",
        "0.3KB",
    );
    assert!(message.contains("307.2"), "{message}");
    reported(
        "type FileSize = int32 units { B KB=1024 }\nlet x: FileSize = 9999999999KB",
        "integer-literal-out-of-range",
        "9999999999KB",
    );
    reported(
        &format!("{DURATION}let x: Duration = -1s"),
        "constraint-violation",
        "-1s",
    );
}

#[test]
fn an_alias_of_an_alias_has_its_units_unless_it_declares_some() {
    assert_value(
        &format!("{DURATION}type Delay = Duration\nlet x: Delay = 1s"),
        "1000.0",
    );
    assert_value(
        &format!("{DURATION}type Delay = Duration where <= 5000.0\nlet x: Delay = 1s"),
        "1000.0",
    );
    let own = format!("{DURATION}type Seconds = Duration units {{ s }}\n");
    assert_value(&format!("{own}let x: Seconds = 1s"), "1.0");
    reported(&format!("{own}let x: Seconds = 1ms"), "unknown-unit", "1ms");
}

#[test]
fn aliases_with_units_stay_transparent() {
    assert_value(
        &format!(
            "{PX}type Radius = float64 units {{ pt }}\nlet a: Spacing = 1px\nlet x: Radius = {{a}}"
        ),
        "a",
    );
    assert_value(
        &format!("{PX}let a: Spacing = 1px\nlet x: float64 = {{a}}"),
        "a",
    );
    let (_, ty) = checked(&format!("{PX}let a: Spacing = 1px\nlet x = {{a * 2.0}}"));
    assert_eq!(ty.to_string(), "float64");
}

#[test]
fn a_type_of_fractions_takes_percentages() {
    let opacity = "type Opacity = float64 where in 0.0..=1.0 units { %=0.01 }\n";
    assert_value(&format!("{opacity}let x: Opacity = 50%"), "0.5");
    let message = reported(
        &format!("{opacity}let x: Opacity = 150%"),
        "constraint-violation",
        "150%",
    );
    assert!(message.contains("`150%` is 1.5"), "{message}");
    for (ty, expected) in [
        ("float64", ["0.07", "0.333", "1.5"]),
        ("float32", ["0.07f32", "0.333f32", "1.5f32"]),
    ] {
        for (written, expected) in ["7%", "33.3%", "150%"].iter().zip(expected) {
            let source = format!("type Rate = {ty} units {{ %=0.01 }}\nlet x: Rate = {written}");
            assert_value(&source, expected);
        }
    }
    // Past 2^53, a whole number that `float64` cannot hold is reported, as an integer literal is.
    reported(
        "type Big = float64 units { u }\nlet x: Big = 9007199254740993u",
        "float-literal-not-exact",
        "9007199254740993u",
    );
}

#[test]
fn a_type_without_units_takes_no_suffix() {
    for ty in [
        "float64",
        "float32",
        "float64 where finite",
        "float64 where in 0.0..=1.0",
    ] {
        let message = reported(&format!("let x: {ty} = 50%"), "unknown-unit", "50%");
        assert!(message.contains("write `0.5`"), "{message}");
        // The alias has the width of the type it takes the place of.
        let base = &ty[..7];
        let alias = format!("type Fraction = {base} units {{ %=0.01 }}");
        assert!(message.contains(&alias), "{message}");
    }
    reported("let x: float64 = 12px", "unknown-unit", "12px");
    for suffix in ["%", "px"] {
        let written = format!("50{suffix}");
        let message = reported(&format!("let x: int = {written}"), "unknown-unit", &written);
        assert!(!message.contains("0.5"), "{message}");
    }
}

#[test]
fn the_number_of_a_percentage_case_takes_no_percentage() {
    for source in [
        "let x = <Length.percent value=50% />",
        "let c = true\nlet x = <Length.percent value={if c { 50% } else { 2 }} />",
        "let x = <Length.percent value={100.0 - 50%} />",
        "let part: float64 = 5\nlet x = <Length.percent value={part + 50%} />",
    ] {
        let message = reported(&format!("{LENGTH}{source}"), "unknown-unit", "50%");
        assert!(message.contains("as `50`"), "{message}");
        assert!(!message.contains("0.5"), "{message}");
    }
    let default = "type P = | none | percent { value: float64 = 50% } units { % }";
    let message = reported(default, "unknown-unit", "50%");
    assert!(message.contains("as `50`"), "{message}");
}

#[test]
fn without_a_type_no_suffix_means_anything() {
    for written in ["50%", "12px"] {
        for source in [
            format!("let x = {written}"),
            format!("let x: object = {written}"),
        ] {
            let message = reported(&source, "unit-literal-without-type", written);
            assert!(message.contains("type annotation"), "{message}");
            assert_eq!(
                message.contains("write `0.5`"),
                written == "50%",
                "{message}"
            );
        }
    }
}

#[test]
fn another_type_takes_no_suffix() {
    let message = reported("let x: string = 50%", "unit-literal-type-mismatch", "50%");
    assert!(message.contains("`\"50%\"`"), "{message}");
    let message = reported(
        "type R = { a: int }\nlet x: R = 5px",
        "unit-literal-type-mismatch",
        "5px",
    );
    assert!(message.contains("`R`"), "{message}");
    // The site's own type is what is wrong, and it is reported alone.
    assert_eq!(diagnostics("let x: Nope = 5px").len(), 1);
}

#[test]
fn a_sites_type_reaches_through_each_form() {
    let tracks = format!("{TRACK}let cols: int+ = {{1 2}}\nlet n: int = 1\nlet c: boolean = true\nlet o: Track? = {{}}\n");
    for (written, expected) in [
        ("{1fr 2fr}", "[Track.fr value=1.0 Track.fr value=2.0]"),
        ("{(1fr)}", "Track.fr value=1.0"),
        ("{for i in cols { 1fr }}", "for(Track.fr value=1.0)"),
        (
            "{if c { 1fr } else { 2fr }}",
            "if(Track.fr value=1.0 Track.fr value=2.0)",
        ),
        ("{o ?? 3fr}", "(o ?? Track.fr value=3.0)"),
        (
            "{if n is { 1 => 1fr else => {2fr 3fr} }}",
            "match([Track.fr value=1.0] [Track.fr value=2.0 Track.fr value=3.0])",
        ),
    ] {
        assert_value(&format!("{tracks}let x: Track+ = {written}"), expected);
    }
    assert_value(
        &format!("{TRACK}let x(wide: boolean): Track = {{ if wide {{ 1fr }} else {{ 2fr }} }}"),
        "if(Track.fr value=1.0 Track.fr value=2.0)",
    );
    // The type of the whole expression is what the plain spelling has.
    let (_, ty) = checked(&format!("{tracks}let x: Track+ = {{1fr 2fr}}"));
    assert_eq!(ty.to_string(), "Track+");
}

#[test]
fn each_branch_reads_the_same_site() {
    assert_value(
        &format!("{LENGTH}let wide: boolean = true\nlet x: Length = {{if wide {{ 50% }} else {{ 12px }}}}"),
        "if(Length.percent value=50.0 Length.px value=12.0)",
    );
    assert_value(
        "type Rate = float64 units { %=0.01 }\nlet c: boolean = true\nlet x: Rate = {if c { 50% } else { 100% }}",
        "if(0.5 1.0)",
    );
}

#[test]
fn a_property_an_argument_a_default_and_content_are_sites() {
    let declared = format!(
        "{LENGTH}{DURATION}type Box = {{ width: Length = 100% gap: Duration = 1s }}\n\
         let wait(d: Duration = 2s): float64 = {{ d }}\n\
         let list(content tracks: Length+): int = {{ 1 }}\n"
    );
    for body in [
        "let x = <Box width=12px gap=250ms />",
        "let x = {<Box /> with { width=5% }}",
        "let x = {wait(1.5s)}",
        "let x = <wait d=1.5s />",
        "let x = <list>{12px}{5%}</list>",
        "let x = <list>{12px}</list>",
        "component <Card width: Length = 50% /> = { state { d: Duration = 1s } <Box width={width} gap={d} /> }",
    ] {
        let source = format!("{declared}{body}");
        assert!(
            diagnostics(&source).is_empty(),
            "`{body}`: {:#?}",
            diagnostics(&source)
        );
    }
}

#[test]
fn units_reach_a_value_read_by_name() {
    // `d` keeps the units of its declared type without an annotation, in a list and under `?`.
    let base = format!("{DURATION}let d: Duration = 200ms\nlet c: boolean = true\n");
    for (written, expected) in [
        ("let e = {d}\nlet x: float64 = {e + 1s}", "(e Add 1000.0)"),
        (
            "let e = {if c { d } else { d }}\nlet x: float64 = {e + 1s}",
            "(e Add 1000.0)",
        ),
        (
            "let f(o?: Duration): float64 = { 1.0 }\nlet x(o?: Duration): float64 = { (o ?? d) + 1s }",
            "((o ?? d) Add 1000.0)",
        ),
    ] {
        assert_value(&format!("{base}{written}"), expected);
    }
    // A join of types with different units has none.
    for other in [
        "let e: float64 = 1",
        "type S = float64 units { px }\nlet e: S = 1px",
    ] {
        for joined in ["{if c { d } else { e }}", "{if c { e } else { d }}"] {
            let source = format!("{base}{other}\nlet j = {joined}\nlet x: float64 = {{j + 1s}}");
            reported(&source, "unknown-unit", "1s");
        }
    }
}

#[test]
fn a_percentage_scales_beside_times_and_divide() {
    let base = format!("{PX}{LENGTH}let space: Spacing = 16px\nlet w: float32 = 2\n");
    assert_value(
        &format!("{base}let x: float64 = {{space * 50%}}"),
        "(space Mul 0.5)",
    );
    assert_value(
        &format!("{base}let x: float64 = {{50% * space}}"),
        "(0.5 Mul space)",
    );
    assert_value(
        &format!("{base}let x: float32 = {{w / 33.3%}}"),
        "(w Div 0.333f32)",
    );
    reported(
        &format!("{base}let x: Spacing = {{space * 2px}}"),
        "unit-literal-type-mismatch",
        "2px",
    );
}

#[test]
fn a_sum_of_written_numbers_scales_in_a_product() {
    let base = "type Channel = float64 units { %=2.55 }\nlet price: float64 = 50\nlet channel: Channel = 80%\nlet member: boolean = true\n";
    for (written, expected) in [
        ("{price * (1 - 20%)}", "(price Mul (1.0 Sub 0.2))"),
        ("{price * -20%}", "(price Mul -0.2)"),
        (
            "{(100% - 5% - 2%) * price}",
            "(((1.0 Sub 0.05) Sub 0.02) Mul price)",
        ),
        (
            "{price * (1 - 20% * 2 - 5%)}",
            "(price Mul ((1.0 Sub (0.2 Mul 2.0)) Sub 0.05))",
        ),
        (
            "{price * if member { 1 - 20% } else { 1 }}",
            "(price Mul if((1.0 Sub 0.2) widen(1)))",
        ),
        ("{(channel - 20%) * 2}", "((channel Sub 51.0) Mul 2.0)"),
    ] {
        assert_value(&format!("{base}let x: float64 = {written}"), expected);
    }
    // Beside a value, a percentage might be of that value.
    for written in [
        "{(price + 10%) * 2}",
        "{2 * (1 - price - 10%)}",
        "{(price * 2 - 10%) * 3}",
    ] {
        let source = format!("{base}let x: float64 = {written}");
        let message = reported(&source, "unknown-unit", "10%");
        assert!(message.contains("`float64` lists no `%`"), "{message}");
    }
}

#[test]
fn a_form_takes_the_units_of_a_value_in_it() {
    let base = "type Rate = float64 units { %=0.01 }\ntype Channel = float64 units { %=2.55 }\ntype Sale = { price: float64  discount?: Rate  channel?: Channel  plain?: float64 }\nlet sale: Sale = <Sale price=50 />\nlet half: Rate = 50%\nlet channel: Channel = 80%\nlet member: boolean = true\n";
    for (written, expected) in [
        (
            "{sale.price * (1 - (sale.discount ?? 20%))}",
            "(sale.price Mul (1.0 Sub (sale.discount ?? 0.2)))",
        ),
        (
            "{(sale.discount ?? 20%) + 1}",
            "((sale.discount ?? 0.2) Add 1.0)",
        ),
        (
            "{2.0 * (sale.channel ?? 20%)}",
            "(2.0 Mul (sale.channel ?? 51.0))",
        ),
        (
            "{2.0 * if member { channel } else { 20% }}",
            "(2.0 Mul if(channel 51.0))",
        ),
        (
            "{(sale.channel ?? 20%) + half}",
            "((sale.channel ?? 51.0) Add half)",
        ),
        // A plain default does not hide the units, and nor does a minus.
        (
            "{(sale.discount ?? 0) + 10%}",
            "((sale.discount ?? widen(0)) Add 0.1)",
        ),
        (
            "{sale.price * (1 - (sale.discount ?? 0) - 10%)}",
            "(sale.price Mul ((1.0 Sub (sale.discount ?? widen(0))) Sub 0.1))",
        ),
        ("{-half + 10%}", "((Neg half) Add 0.1)"),
        // No value in it declares units, so it is a factor.
        (
            "{2.0 * (sale.plain ?? 20%)}",
            "(2.0 Mul (sale.plain ?? 0.2))",
        ),
    ] {
        assert_value(&format!("{base}let x: float64 = {written}"), expected);
    }
    // Beside another operand, the form and the operand both have that type's units.
    for (written, expected) in [
        (
            "{(sale.discount ?? 20%) > 0.5}",
            "((sale.discount ?? 0.2) Gt 0.5)",
        ),
        (
            "{(sale.discount ?? 20%) > 10%}",
            "((sale.discount ?? 0.2) Gt 0.1)",
        ),
        (
            "{50% <= (sale.channel ?? 20%)}",
            "(127.5 Le (sale.channel ?? 51.0))",
        ),
        ("{(half + 10%) > 50%}", "((half Add 0.1) Gt 0.5)"),
        (
            "{(sale.channel ?? 0) >= 50%}",
            "((sale.channel ?? widen(0)) Ge 127.5)",
        ),
        (
            "{if member { half } else { 0 } > 10%}",
            "(if(half widen(0)) Gt 0.1)",
        ),
        ("{-(half + 10%) < 10%}", "((Neg (half Add 0.1)) Lt 0.1)"),
    ] {
        assert_value(&format!("{base}let x: boolean = {written}"), expected);
    }
    let message = reported(
        &format!("{base}let x: float64 = {{2.0 * (1 - (sale.plain ?? 20%))}}"),
        "unknown-unit",
        "20%",
    );
    assert!(message.contains("`float64` lists no `%`"), "{message}");
    let source = format!("{base}let x: Channel = {{(sale.discount ?? 0) + 10%}}");
    reported(&source, "unit-literal-type-mismatch", "10%");
    // A name or a field that isn't there is the only error.
    for (written, at) in [
        ("(sale.discont ?? 20%) > 10%", "sale.discont"),
        ("missing > 10%", "missing"),
        ("missing + 20%", "missing"),
    ] {
        let found = diagnostics(&format!("{base}let x = {{{written}}}"));
        assert!(
            found.len() == 1 && found[0].2 == at,
            "{written}: {found:#?}"
        );
    }
    let message = reported(
        &format!("{base}let x = {{(\"\" + half) == 10%}}"),
        "unit-literal-type-mismatch",
        "10%",
    );
    assert!(message.contains("`\"10%\"`"), "{message}");
    // A union decides instead, on the other side or as the value of a form.
    let spare =
        format!("{base}{LENGTH}type Box = {{ width?: Length }}\nlet spare: Box = <Box />\n");
    for written in [
        "(spare.width ?? 12px) == 50%",
        "50% != (spare.width ?? 12px)",
    ] {
        let found = diagnostics(&format!("{spare}let x = {{{written}}}"));
        assert!(found.is_empty(), "{written}: {found:#?}");
    }
    let union = "type Width = | auto | implicit px { value: float64 }\nlet w: Width = 5\n";
    let source = format!("{base}{union}let x = {{w == if member {{ auto }} else {{ w }}}}");
    assert!(diagnostics(&source).is_empty());
}

#[test]
fn a_negated_sum_is_read_as_the_sum() {
    let base = "type Channel = float64 units { %=2.55 }\ntype Rate32 = float32 units { %=0.01 }\nlet price: float64 = 50\n";
    assert_value(
        &format!("{base}let x: float64 = {{price * -(1 - 20%)}}"),
        "(price Mul (Neg (1.0 Sub 0.2)))",
    );
    assert_value(
        &format!("{base}let x: Channel = {{-(10% + 20%)}}"),
        "(Neg (25.5 Add 51.0))",
    );
    for source in [
        "let x: Rate32 = {-(10% + 20%)}",
        "let x: float64 = {-(price - 20.0)}",
    ] {
        let found = diagnostics(&format!("{base}{source}"));
        assert!(found.is_empty(), "`{source}`: {found:#?}");
    }
    let source = format!("{base}{LENGTH}let x: Length = {{-(1 - 20%)}}");
    let message = reported(&source, "unit-literal-without-type", "20%");
    assert!(message.contains("write `0.2`"), "{message}");
    let source = format!("{base}let x: Channel = {{-(price * 20%)}}");
    reported(&source, "unit-literal-type-mismatch", "20%");
    let source = format!("{base}let x = {{!(1 - 20%)}}");
    reported(&source, "unit-literal-without-type", "20%");
}

#[test]
fn a_case_whose_percentage_is_hundredths_takes_one_that_scales() {
    let base = "type Size = | auto | implicit relative { fraction: float64 } units { %=0.01 }\ntype Other = | implicit px { value: float64 } | relative { fraction: float64 } units { %=0.01 }\nlet part: float64 = 0.25\n";
    for value in [
        "let x: Size = {part * 50%}",
        "let x = <Size.relative fraction={part * 50%} />",
        "let x: Size = 50%",
    ] {
        let found = diagnostics(&format!("{base}{value}"));
        assert!(found.is_empty(), "`{value}`: {found:#?}");
    }
    let message = reported(
        &format!("{base}let x: Other = {{part * 50%}}"),
        "unit-literal-type-mismatch",
        "50%",
    );
    assert!(message.contains("`Other.relative`"), "{message}");
    // The number offered is what the case stores.
    let message = reported(
        &format!("{base}let x = <Size.relative fraction=50% />"),
        "unknown-unit",
        "50%",
    );
    assert!(message.contains("as `0.5`"), "{message}");
}

#[test]
fn a_percentage_does_not_scale_where_it_means_something_else() {
    let base = format!(
        "{LENGTH}{PX}type Width = | implicit px {{ value: float64 }} | percent {{ value: float64 }} units {{ % }}\ntype Channel = float64 units {{ %=2.55 }}\ntype Percent = float64 units {{ %=1 }}\ntype Rate = float64 units {{ %=0.01 }}\nlet part: float64 = 0.25\nlet rate: Rate = 50%\nlet c: boolean = true\nlet f(rate: Rate): float64 = {{ rate }}\n"
    );
    let scaled = |ty: &str, written: &str| format!("{base}let x: {ty} = {{{written}}}");
    for (source, meaning) in [
        (scaled("Channel", "part * 50%"), "100% is 255"),
        (scaled("Percent", "part * 50%"), "100% is 100"),
        (scaled("Channel", "part * 50% - 8.0"), "100% is 255"),
        (
            scaled("Channel", "if c { part * 50% } else { 10% }"),
            "100% is 255",
        ),
        (scaled("Channel", "part * (1 - 50%)"), "100% is 255"),
        (scaled("Channel+", "(part * 50%) (10%)"), "100% is 255"),
        (
            format!("{base}let x(): Channel = {{part * 50%}}"),
            "100% is 255",
        ),
        (
            format!("{base}let x = <Length.percent value={{part * 50%}} />"),
            "itself a percentage",
        ),
        // A sum with a fraction could be meant as either in the same way.
        (scaled("Channel", "rate + 50%"), "100% is 255"),
        (scaled("Width", "rate + 50%"), "`%` is a `Width.percent`"),
        (
            format!("{base}let x = <Length.percent value={{rate + 50%}} />"),
            "itself a percentage",
        ),
    ] {
        let message = reported(&source, "unit-literal-type-mismatch", "50%");
        assert!(message.contains(meaning), "{message}");
        assert!(message.contains("write `0.5`"), "{message}");
    }
    // Elsewhere it does. An argument, a condition and a named value have sites of their own.
    for (ty, written) in [
        ("float64", "part * 50%"),
        ("Spacing", "part * 50%"),
        ("Rate", "part * 50%"),
        ("Channel", "50% + 10%"),
        ("Channel", "f(part * 50%)"),
        ("Channel", "if part * 50% > 0.1 { 10% } else { 0 }"),
    ] {
        let found = diagnostics(&scaled(ty, written));
        assert!(found.is_empty(), "`{written}` at {ty}: {found:#?}");
    }
}

#[test]
fn a_sum_takes_the_units_of_its_first_operand_that_has_any() {
    let base = format!(
        "{DURATION}{PX}let d: Duration = 200ms\nlet fontSize: Spacing = 16px\nlet n: float64 = 1\nlet opacity: Opacity = 50%\ntype Opacity = float64 where in 0.0..=1.0 units {{ %=0.01 }}\n"
    );
    for (written, expected) in [
        ("{d + 1s + 50ms}", "((d Add 1000.0) Add 50.0)"),
        ("{d + (1s + 50ms)}", "(d Add (1000.0 Add 50.0))"),
        ("{1s + 50ms - d}", "((1000.0 Add 50.0) Sub d)"),
        ("{n + 1s + d}", "((n Add 1000.0) Add d)"),
        ("{d + (n + 1s)}", "(d Add (n Add 1000.0))"),
        ("{opacity + 10%}", "(opacity Add 0.1)"),
        ("{d % 1s}", "(d Mod 1000.0)"),
    ] {
        assert_value(&format!("{base}let x: float64 = {written}"), expected);
    }
    // The first from the left decides, wherever it is nested.
    reported(
        &format!("{base}let x: float64 = {{fontSize + (1s + d)}}"),
        "unknown-unit",
        "1s",
    );
    let message = reported(
        &format!("{base}let x: Spacing = {{fontSize + 50%}}"),
        "unknown-unit",
        "50%",
    );
    assert!(message.contains("`px`"), "{message}");
    // With none, the site's.
    assert_value(
        &format!("{base}type Free = float64 units {{ s=1000 ms }}\nlet x: Free = {{1s + 50ms}}"),
        "(1000.0 Add 50.0)",
    );
    assert_value(
        &format!("{base}let x: Duration = {{1s + 50ms}}"),
        "(1000.0 Add 50.0)",
    );
    let message = reported(&format!("{base}let x = {{n + 1s}}"), "unknown-unit", "1s");
    assert!(message.contains("`float64` declares no units"), "{message}");
    for written in ["n + 10%", "n * 2.0 - 10%", "1 - n - 10%"] {
        let source = format!("{base}let x: float64 = {{{written}}}");
        let message = reported(&source, "unknown-unit", "10%");
        assert!(message.contains("`float64` lists no `%`"), "{message}");
        assert!(message.contains("write `0.1`"), "{message}");
    }
    // Written numbers alone say nothing about a percentage.
    for written in ["1 - 10%", "1.0 - 10%"] {
        let source = format!("let x = {{{written}}}");
        let message = reported(&source, "unit-literal-without-type", "10%");
        assert!(message.contains("write `0.1`"), "{message}");
    }
    // Where there is a type, the message names it.
    for (ty, code) in [
        ("string", "unit-literal-type-mismatch"),
        ("Length", "unknown-unit"),
    ] {
        let source = format!("{LENGTH}let x: {ty} = {{1 - 10%}}");
        let message = reported(&source, code, "10%");
        assert!(message.contains(&format!("`{ty}`")), "{message}");
    }
    let theme = "type Theme = | light | dark\nlet x: Theme = {1 - 10%}";
    let found = diagnostics(theme);
    assert!(
        found
            .iter()
            .all(|(_, message, _)| !message.contains("only on its own")),
        "{found:#?}"
    );
    let found = diagnostics("let x = {1s + 50%}");
    let at: Vec<_> = found
        .iter()
        .map(|(code, _, at)| (code.as_str(), at.as_str()))
        .collect();
    let code = "unit-literal-without-type";
    assert_eq!(at, [(code, "1s"), (code, "50%")]);
}

#[test]
fn a_comparison_takes_the_other_sides_type() {
    let base = format!(
        "{DURATION}{LENGTH}type Channel = float64 units {{ %=2.55 }}\nlet d: Duration = 200ms\nlet width: Length = 12px\nlet channel: Channel = 80%\nlet opacity: Opacity = 50%\ntype Opacity = float64 where in 0.0..=1.0 units {{ %=0.01 }}\nlet n: int = 1\nlet f: float64 = 1\n"
    );
    for (written, expected) in [
        ("{d > 1s}", "(d Gt 1000.0)"),
        ("{1s <= d}", "(1000.0 Le d)"),
        ("{channel > 50%}", "(channel Gt 127.5)"),
        ("{opacity == 50%}", "(opacity Eq 0.5)"),
        ("{width == 12px}", "(width Eq Length.px value=12.0)"),
        ("{50% != width}", "(Length.percent value=50.0 Ne width)"),
    ] {
        assert_value(&format!("{base}let x: boolean = {written}"), expected);
    }
    for written in ["f > 50%", "50% == f", "f / 2.0 > 50%"] {
        let source = format!("{base}let x = {{{written}}}");
        let message = reported(&source, "unknown-unit", "50%");
        assert!(message.contains("`float64` lists no `%`"), "{message}");
    }
    // An ordering has no union to take units from.
    assert!(!diagnostics(&format!("{base}let x = {{width > 12px}}")).is_empty());
}

#[test]
fn a_suffix_beside_a_string_is_not_text() {
    let message = reported(
        "let x: string = {\"width: \" + 50%}",
        "unit-literal-type-mismatch",
        "50%",
    );
    assert!(message.contains("write it in the text"), "{message}");
    reported(
        "let x = {50% + \" wide\"}",
        "unit-literal-type-mismatch",
        "50%",
    );
    // A sum that is not a string yet is one.
    reported(
        "let n: float64 = 1\nlet x: string = {n + 50% + \" wide\"}",
        "unknown-unit",
        "50%",
    );
}

#[test]
fn a_constant_expression_folds_with_the_numbers_it_means() {
    let opacity = "type Opacity = float32 where in 0.0..=1.0 units { %=0.01 }\n";
    assert_value(
        &format!("{opacity}let x: Opacity = {{50% * 0.5}}"),
        "0.25f32",
    );
    assert_eq!(
        diagnostics(&format!("{opacity}let x: Opacity = {{50% * 3.0}}"))[0].0,
        "constraint-violation"
    );
}

#[test]
fn what_a_literal_resolved_to_is_kept_for_editors() {
    let source = format!(
        "{DURATION}{LENGTH}let a: Duration = 1.5s\nlet b: Length = 1in\nlet x = {{2.0 * 5%}}"
    );
    let analysis = check_str(&source, "test.nx");
    let mut found: Vec<_> = analysis
        .unit_literals
        .values()
        .map(|literal| format!("{} x{} {}", literal.value, literal.factor, literal.ty))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "0.05 x0.01 float64",
            "1500 x1000 float64 where finite && >= 0.0",
            "96 x96 Length.px",
        ]
    );
}

// ---- Numbers without a unit ----

/// What each `missing-unit` error of `source` points at, in source order. `source` has nothing else
/// reported.
#[track_caller]
fn without_unit(source: &str) -> Vec<String> {
    diagnostics(source)
        .into_iter()
        .map(|(code, message, at)| {
            assert_eq!(code, "missing-unit", "`{source}`: {message}");
            at
        })
        .collect()
}

#[test]
fn a_written_number_needs_a_unit() {
    let source = |number: &str| format!("{DURATION}let x: Duration = {number}");
    assert_eq!(
        reported(&source("250"), "missing-unit", "250"),
        "`250` needs a unit here; write `250ms` (the same value) or `250s`"
    );
    for (number, value) in [
        ("0", "0.0"),
        ("0.0", "0.0"),
        ("250ms", "250.0"),
        ("0.25s", "250.0"),
    ] {
        assert_value(&source(number), value);
    }
}

#[test]
fn a_unit_is_needed_at_every_kind_of_site() {
    let declared = format!(
        "{DURATION}type Fade = {{ delay: Duration }}\n\
         type Step = (at: Duration, for: Duration)\n\
         let wait(d: Duration): float64 = {{ d }}\n\
         let given: Duration? = {{()}}\n\
         let slow: boolean = true\n"
    );
    for (body, numbers) in [
        ("let d: Duration = 250", &["250"][..]),
        ("type T = { delay: Duration = 250 }", &["250"]),
        ("let x = <Fade delay=250 />", &["250"]),
        ("let x = {wait(250)}", &["250"]),
        ("let x: Step = (250, 1s)", &["250"]),
        ("let x: Duration = {if slow { 250 } else { 1s }}", &["250"]),
        ("let x: Duration = {given ?? 250}", &["250"]),
        ("let x: Duration+ = {100 1s}", &["100"]),
    ] {
        let source = format!("{declared}{body}");
        assert_eq!(without_unit(&source), numbers, "`{body}`");
    }
}

#[test]
fn a_calculated_value_needs_no_unit() {
    let declared = format!("{DURATION}let d: Duration = 1s\nlet n: float64 = 1\n");
    for body in [
        "let x: Duration = {n * 2}",
        "let x: Duration = {d + 100}",
        "let x: Duration = {n}",
        "let x = {d > 250}",
    ] {
        assert!(
            without_unit(&format!("{declared}{body}")).is_empty(),
            "`{body}`"
        );
    }
}

/// A number that a calculation may use in place of a value with a unit needs one, where a suffix
/// would mean the same.
#[test]
fn a_stand_in_needs_a_unit_in_a_calculation() {
    let declared = format!(
        "{DURATION}type Rate = float64 units {{ %=0.01 }}\n\
         type RgbChannel = float64 units {{ %=2.55 }}\n\
         type Len = | implicit px {{ value: float64 }} | percent {{ value: float64 }} units {{ % }}\n\
         type Take = {{ delay?: Duration  rate?: Rate  channel?: RgbChannel }}\n\
         let t: Take = <Take />\nlet d: Duration = 1s\nlet slow: boolean = true\nlet n: int = 1\n"
    );
    for (body, numbers) in [
        ("let x = {(t.delay ?? 250) + 1s}", &["250"][..]),
        ("let x = {2 * (t.delay ?? 250)}", &["250"]),
        ("let x = {(t.delay ?? 250) > 1s}", &["250"]),
        ("let x = {2 * if slow { 250 } else { d }}", &["250"]),
        (
            "let x = {2 * if n is { 1 => 250 2 => d else => 300 }}",
            &["250", "300"],
        ),
        (
            "let x = {2 * if slow { 250 } else { if slow { d } else { 300 } }}",
            &["250", "300"],
        ),
        ("let x: RgbChannel = {(t.channel ?? 128) * 2}", &["128"]),
        // The suffix would be an error, or read by other units.
        ("let x: float64 = {t.delay ?? 250}", &[]),
        ("let x: RgbChannel = {(t.rate ?? 0.2) * 2}", &[]),
        ("let x: Len = {-(t.rate ?? 0.2)}", &[]),
        ("let x = {d + (t.rate ?? 0.2)}", &[]),
        // Nothing in it needs a unit.
        ("let x = {2 * if slow { 250 } else { n }}", &[]),
        ("let x = {2 * if slow { 250 } else { d * 2 }}", &[]),
    ] {
        let source = format!("{declared}{body}");
        assert_eq!(without_unit(&source), numbers, "`{body}`");
        // With a unit, each is accepted.
        let mut fixed = source.clone();
        for number in numbers {
            let unit = if *number == "128" { "%" } else { "ms" };
            fixed = fixed.replace(&format!(" {number} "), &format!(" {number}{unit} "));
            fixed = fixed.replace(&format!(" {number})"), &format!(" {number}{unit})"));
        }
        assert!(without_unit(&fixed).is_empty(), "`{fixed}`");
    }
}

#[test]
fn optional_units_let_a_number_stand() {
    let opacity = "type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }\n";
    for number in ["0.5", "50%"] {
        assert_value(&format!("{opacity}let x: Opacity = {number}"), "0.5");
    }
    // An alias takes over the units with whether they are optional; a clause of its own replaces
    // both.
    let aliases = format!(
        "{DURATION}type Delay = Duration where <= 5000.0\n\
         type Loose = Duration optional units {{ ms s=1000 }}\n\
         type Looser = Loose where > 0.0\ntype Strict = Loose units {{ ms }}\n"
    );
    for (ty, needs) in [
        ("Delay", true),
        ("Loose", false),
        ("Looser", false),
        ("Strict", true),
    ] {
        let found = without_unit(&format!("{aliases}let x: {ty} = 250"));
        assert_eq!(!found.is_empty(), needs, "{ty}");
    }
    // They are optional in a join when either side's are.
    for (a, b) in [("Duration", "Loose"), ("Loose", "Duration")] {
        let source = format!(
            "{aliases}let slow: boolean = true\nlet f(a: {a}, b: {b}, c?: float64) = \
             {{ if slow {{ if slow {{ a }} else {{ b }} }} else {{ 250 }} * 2 }}"
        );
        // One of them still needs its unit, and 250 stands in for it.
        assert_eq!(without_unit(&source).len(), 1, "{source}");
    }
}

/// A real number doesn't have to be exact, while a whole one with a unit does, so there is nothing to
/// offer for one that isn't.
#[test]
fn a_number_past_exact_ones_needs_a_unit_too() {
    let types = "type Size = float64 units { px }\ntype Small = float32 units { px }\n\
                 type Finite = float64 where finite units { px }\n\
                 type Below = float64 where <= 0.0 units { px }\n\
                 type Above = float64 where >= 0.0 units { px }\n";
    for (ty, number, shown) in [
        ("Size", "1.0e23", "`100000000000000000000000`"),
        ("Size", "1.0e999", "this number"),
        ("Size", "-1.0e999", "this number"),
        ("Small", "16777217.0", "`16777217`"),
        ("Finite", "1.0e40", "`1.0e40`"),
        ("Below", "-1.0e999", "this number"),
        ("Above", "1.0e999", "this number"),
    ] {
        assert_eq!(
            reported(
                &format!("{types}let x: {ty} = {number}"),
                "missing-unit",
                number
            ),
            format!("{shown} needs a unit here; the type takes `px`")
        );
    }
    // Outside the constraint, that is the error.
    for (ty, number) in [
        ("Finite", "1.0e999"),
        ("Below", "1.0e999"),
        ("Above", "-1.0e999"),
    ] {
        let source = format!("{types}let x: {ty} = {number}");
        reported(&source, "constraint-violation", number);
    }
}

#[test]
fn only_what_is_accepted_is_offered() {
    let at = |ty: &str, number: &str| {
        let source = format!(
            "{DURATION}type Delay = Duration where <= 5000.0\n\
             type Turn = float64 where >= 0.0 && < 360.0 units {{ turn=360 }}\n\
             type Wait = float64 units {{ min=60  h=3600 }}\n\
             type FileSize = int32 units {{ B  KB=1024  MB=1048576  half=0.5 }}\n\
             type RgbChannel = float64 units {{ %=2.55 }}\n\
             type Reversed = float64 units {{ s=1000  ms }}\n\
             let x: {ty} = {number}"
        );
        reported(&source, "missing-unit", number)
    };
    for (ty, number, advice) in [
        ("Delay", "250", "write `250ms` (the same value)"),
        ("Turn", "90", "write `0.25turn` (the same value)"),
        ("Turn", "100", "the type takes `turn`"),
        ("Wait", "0.5", "the type takes `min` and `h`"),
        (
            "Wait",
            "90",
            "write `1.5min` (the same value), `90min` or `90h`",
        ),
        (
            "Wait",
            "-90",
            "write `-1.5min` (the same value), `-90min` or `-90h`",
        ),
        (
            "FileSize",
            "5",
            "write `5B` (the same value), `5KB` or `5MB`",
        ),
        (
            "FileSize",
            "4000",
            "write `4000B` (the same value), `4000KB` or `4000half`",
        ),
        ("RgbChannel", "128", "write `128%`"),
        (
            "Reversed",
            "250",
            "write `250ms` (the same value) or `250s`",
        ),
    ] {
        let expected = format!("`{number}` needs a unit here; {advice}");
        assert_eq!(at(ty, number), expected, "{ty}");
    }
    // Where the type rejects the number itself, that is the one error.
    for (alias, number, code) in [
        (
            "float64 where < 360.0 units { turn=360 }",
            "400",
            "constraint-violation",
        ),
        (
            "int32 units { B }",
            "9999999999",
            "integer-literal-out-of-range",
        ),
        ("int units { B  KB=1024 }", "1.5", "value-type-mismatch"),
    ] {
        let found = diagnostics(&format!("type T = {alias}\nlet x: T = {number}"));
        assert_eq!(found.len(), 1, "{alias}: {found:#?}");
        assert_eq!(found[0].0, code);
    }
}

#[test]
fn a_number_at_an_implicit_case_needs_the_unit_of_its_field() {
    let hide = format!("{DURATION}type Hide = | implicit after {{ delay: Duration }} | never\n");
    let advice = "`250` needs a unit here; write `250ms` (the same value) or `250s`";
    for value in ["250", "<Hide.after delay=250 />"] {
        let message = reported(
            &format!("{hide}let x: Hide = {value}"),
            "missing-unit",
            "250",
        );
        assert_eq!(message, advice);
    }
    // The case names the unit, and its field has none.
    let length = "type Length = | implicit px { value: float64 } units { px }\n";
    assert_value(
        &format!("{length}let x: Length = 120px"),
        "Length.px value=120.0",
    );
    assert!(without_unit(&format!("{length}let x: Length = 120")).is_empty());

    // Another case takes one of the units, so the number is written in the implicit one.
    let other = format!(
        "{DURATION}type Rate = float64 units {{ %=0.01 }}\n\
         type Wait = | implicit after {{ delay: Duration }} | frames {{ count: float64 }} units {{ ms }}\n\
         type Len = | implicit part {{ value: Rate }} | percent {{ value: float64 }} units {{ % }}\n"
    );
    for (ty, value, at, advice) in [
        (
            "Len",
            "20",
            "20",
            "write `<Len.part value=2000% />` (the same value) or `<Len.part value=20% />`",
        ),
        (
            "Len",
            "-0.2",
            "-0.2",
            "write `<Len.part value=-20% />` (the same value)",
        ),
        (
            "Wait",
            "250",
            "250",
            "write `<Wait.after delay=250ms />` (the same value) or `250s`",
        ),
        // Below a minus, the field's type reads the suffix.
        (
            "Wait",
            "{-(if true { 250 } else { 1s })}",
            "250",
            "write `250ms` (the same value) or `250s`",
        ),
    ] {
        let message = reported(&format!("{other}let x: {ty} = {value}"), "missing-unit", at);
        assert!(message.ends_with(advice), "{message}");
    }
}

#[test]
fn a_missing_unit_changes_no_value() {
    let source = format!("{DURATION}let x: Duration = 250");
    let analysis = check_str(&source, "test.nx");
    let module = analysis.lowered_module.as_ref().expect("a lowered module");
    let value = module.items().iter().find_map(|item| match item {
        Item::Value(value) => Some(spelled(module, value.value)),
        _ => None,
    });
    assert_eq!(value.as_deref(), Some("250.0"));
}
