//! The prelude's `Percentage`: what it takes, and the error for a number written without `%`.
//!
//! One case per scenario of "The prelude declares `Percentage`" in the `language-prelude`
//! capability. These live in `nx-api` because only a real build has a prelude.

mod support;
use nx_api::{
    validate_workspace, NxDiagnostic, NxSeverity, NxWorkspace, NxWorkspaceModule,
    ProgramBuildContext,
};
use nx_value::NxValue;
use support::{eval_source, EvalResult};

const MISSING: &str = "missing-unit";

fn diagnostics_of(modules: &[(&str, &str)]) -> Vec<NxDiagnostic> {
    let modules = modules
        .iter()
        .map(|(name, source)| {
            NxWorkspaceModule::from_source(*name, *source).expect("workspace module")
        })
        .collect();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    validate_workspace(&workspace, &ProgramBuildContext::empty())
}

fn diagnostics(source: &str) -> Vec<NxDiagnostic> {
    diagnostics_of(&[("main.nx", source)])
}

/// The text each error for a missing `%` points at, in source order. `source` has nothing else
/// reported.
#[track_caller]
fn unitless(source: &str) -> Vec<String> {
    let found = diagnostics(source);
    let mut spans: Vec<(usize, usize)> = found
        .iter()
        .map(|diagnostic| {
            assert_eq!(
                diagnostic.code.as_deref(),
                Some(MISSING),
                "`{source}`: {found:#?}"
            );
            assert_eq!(diagnostic.severity, NxSeverity::Error);
            let span = &diagnostic.labels[0].span;
            (span.start_byte as usize, span.end_byte as usize)
        })
        .collect();
    spans.sort_unstable();
    spans
        .into_iter()
        .map(|(start, end)| source[start..end].to_string())
        .collect()
}

#[track_caller]
fn message(source: &str, code: &str) -> String {
    let found = diagnostics(source);
    assert_eq!(found.len(), 1, "`{source}`: {found:#?}");
    assert_eq!(found[0].code.as_deref(), Some(code), "{found:#?}");
    found[0].message.clone()
}

#[track_caller]
fn evaluates(source: &str) -> NxValue {
    match eval_source(source, "main.nx", &ProgramBuildContext::empty()) {
        EvalResult::Ok(value) => value,
        EvalResult::Err(diagnostics) => panic!("`{source}`: {diagnostics:?}"),
    }
}

#[test]
fn a_percentage_is_a_fraction() {
    for (written, value) in [
        ("50%", 0.5),
        ("8.25%", 0.0825),
        ("150%", 1.5),
        ("-20%", -0.2),
        ("0%", 0.0),
    ] {
        let source = format!("let root(): Percentage = {{ {written} }}");
        assert_eq!(evaluates(&source), NxValue::Float(value), "{written}");
        assert!(unitless(&source).is_empty(), "{written}");
    }
    let sum = "let more(p: Percentage): Percentage = { p + 10% }\nlet root() = { more(50%) }";
    assert_eq!(evaluates(sum), NxValue::Float(0.6));
}

#[test]
fn a_number_without_a_percent_sign_is_an_error() {
    let written = |number: &str| message(&format!("let p: Percentage = {number}"), MISSING);
    assert_eq!(
        written("0.2"),
        "`0.2` needs a unit here; write `20%` (the same value)"
    );
    assert_eq!(
        written("20"),
        "`20` needs a unit here; write `2000%` (the same value) or `20%`"
    );
    assert_eq!(
        written("1.0"),
        "`1` needs a unit here; write `100%` (the same value) or `1%`"
    );
    assert_eq!(
        written("-0.07"),
        "`-0.07` needs a unit here; write `-7%` (the same value)"
    );
    for zero in ["0", "0.0", "-0"] {
        let source = format!("let p: Percentage = {zero}");
        assert!(unitless(&source).is_empty(), "{zero}");
    }
}

#[test]
fn the_error_covers_every_place_and_form() {
    for (source, numbers) in [
        (
            "type Sale = { off: Percentage = 0.1 }\nlet s = <Sale off=20 />",
            &["0.1", "20"][..],
        ),
        (
            "let cut(price: float64, by: Percentage = 0.1) = { price * (1 - by) }\nlet x = { cut(5, 20) }",
            &["0.1", "20"],
        ),
        (
            "let f(big: boolean): Percentage = { if big { 0.5 } else { 20% } }",
            &["0.5"],
        ),
        (
            "let f(p?: Percentage): Percentage = { p ?? 0.5 }",
            &["0.5"],
        ),
        ("let all: Percentage+ = {0.1 20% 0.3}", &["0.1", "0.3"]),
        ("let r: <Range T=Percentage/> = {0..0.5}", &["0.5"]),
        (
            "component <Bar fill?: Percentage /> = { state { shown: Percentage = 0.5 } <b/> }\nexternal component <b/>",
            &["0.5"],
        ),
        (
            "type Off =\n  | none\n  | implicit part { value: Percentage }\nlet o: Off = 0.2",
            &["0.2"],
        ),
        (
            "type Box = { content p: Percentage+ }\nlet b = <Box>{0.1}{0.2}</Box>",
            &["0.1", "0.2"],
        ),
        (
            "type Sale = (price: float64, off: Percentage)\nlet s: Sale = (10, 20)\nlet t = {Sale(10, 0.5)}",
            &["20", "0.5"],
        ),
    ] {
        assert_eq!(unitless(source), numbers, "`{source}`");
    }
}

#[test]
fn a_type_built_on_it_needs_it_too() {
    for alias in ["Percentage", "Percentage where in 0.0..=1.0"] {
        let source = format!("type Progress = {alias}\nlet p: Progress = 0.5");
        assert_eq!(unitless(&source), ["0.5"], "{alias}");
    }
    assert!(
        diagnostics("type Progress = Percentage where in 0.0..=1.0\nlet p: Progress = 150%")
            .iter()
            .any(|found| found.code.as_deref() == Some("constraint-violation"))
    );
}

/// `Percentage` in another file's declarations needs `%` where the number is written.
#[test]
fn a_type_built_on_it_in_another_file_needs_it_too() {
    let library = "export type TaxRate = Percentage\nexport type Bill = { tax: TaxRate }";
    let main = "import \"./bill.nx\"\nlet b = <Bill tax=8 />\nlet t: TaxRate = 0.08";
    let found = diagnostics_of(&[("bill.nx", library), ("main.nx", main)]);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found
        .iter()
        .all(|found| found.code.as_deref() == Some(MISSING)));
}

/// The messages for `source`, each with its code, in source order.
fn reported(source: &str) -> Vec<(String, String)> {
    diagnostics(source)
        .into_iter()
        .map(|found| (found.code.unwrap_or_default(), found.message))
        .collect()
}

/// In a construction by position, each value takes `%` as its field's type does.
#[test]
fn a_construction_by_position_takes_percentages_as_its_fields_do() {
    let types = "type Coord = implicit px(value: float64) | percent(value: float64) units { % }\n\
                 type Place = (x: Coord, y: Coord)\n\
                 type Point = (x: float64, y: float64)\n";
    for value in ["{(0, 80%)}", "{Place(0, 80%)}", "(0, 80%)"] {
        assert!(
            unitless(&format!("{types}let p: Place = {value}")).is_empty(),
            "{value}"
        );
        let at_numbers = value.replace("Place", "Point");
        let reported = message(
            &format!("{types}let p: Point = {at_numbers}"),
            "unknown-unit",
        );
        assert!(reported.contains("use the type `Percentage`"), "{reported}");
    }
}

/// The number of a case that lists `%` is a percentage already, by position as in an element.
#[test]
fn a_case_by_position_reads_a_percentage_as_its_element_does() {
    let types = "type W = implicit px(value: float64) | percent(value: float64) units { % }\n";
    let written = |value: &str| {
        let found = diagnostics(&format!(
            "{types}let part: Percentage = 50%\nlet w: W = {value}"
        ));
        assert_eq!(found.len(), 1, "`{value}`: {found:#?}");
        (found[0].code.clone(), found[0].message.clone())
    };
    for value in ["50%", "{part * 100%}"] {
        let (inner, element) = (
            value.trim_matches(['{', '}']),
            written(&format!("<W.percent value={value} />")),
        );
        assert_eq!(written(&format!("{{percent({inner})}}")), element);
        assert_eq!(written(&format!("{{W.percent({inner})}}")), element);
    }
}

/// An undefined function beside a percentage is the one error.
#[test]
fn an_undefined_function_silences_the_percentages_beside_it() {
    for value in [
        "nope(1) == 20%",
        "nope(1) > 20%",
        "nope(1) + 20%",
        "(nope(1) ?? 20%) > 10%",
    ] {
        let found = diagnostics(&format!("let x = {{{value}}}"));
        assert_eq!(found.len(), 1, "`{value}`: {found:#?}");
        assert!(found[0].message.contains("nope"), "{found:#?}");
    }
}

/// What the error says to write is accepted there. Where nothing would be, the constraint's own
/// error is enough.
#[test]
fn the_advice_fits_the_type_s_constraint() {
    let at = |number: &str| {
        reported(&format!(
            "type Progress = Percentage where in 0.0..=1.0\nlet p: Progress = {number}"
        ))
    };
    for (number, expected) in [
        ("20", "`20` needs a unit here; write `20%`"),
        (
            "1",
            "`1` needs a unit here; write `100%` (the same value) or `1%`",
        ),
    ] {
        let found: Vec<_> = at(number)
            .into_iter()
            .filter(|(code, _)| code == MISSING)
            .map(|(_, message)| message)
            .collect();
        assert_eq!(found, [expected], "{number}");
    }
    for number in ["-0.5", "200"] {
        let codes: Vec<_> = at(number).into_iter().map(|(code, _)| code).collect();
        assert_eq!(codes, ["constraint-violation"], "{number}");
    }
    // Every type the number has to fit counts.
    let both = reported(
        "type Progress = Percentage where in 0.0..=1.0\n\
         let f(p?: Percentage): Progress = { p ?? 20 }",
    );
    assert!(
        both.contains(&(
            MISSING.to_string(),
            "`20` needs a unit here; write `20%`".to_string()
        )),
        "{both:#?}"
    );
}

/// Where `%` is another case of a union, the implicit one has to be written out.
#[test]
fn the_advice_keeps_the_union_s_case() {
    let union = "type Len =\n  | implicit part { value: Percentage }\n  \
                 | percent { value: float64 } units { % }\n";
    assert_eq!(
        message(&format!("{union}let a: Len = 0.2"), MISSING),
        "`0.2` needs a unit here; write `<Len.part value=20% />` (the same value)"
    );
    assert_eq!(
        message(&format!("{union}let a: Len = -0.2"), MISSING),
        "`-0.2` needs a unit here; write `<Len.part value=-20% />` (the same value)"
    );
    // An element can't be negated.
    let negated = format!("{union}let f(b?: Percentage): Len = {{ -(b ?? 0.2) }}");
    assert!(unitless(&negated).is_empty());
    let followed = format!("{union}let a: Len = <Len.part value=20% />");
    assert!(unitless(&followed).is_empty());
    assert_eq!(
        message(&format!("{union}let a: Len = {{0.2}}"), MISSING),
        "`0.2` needs a unit here; write `<Len.part value=20% />` (the same value)"
    );
}

/// The case the advice writes out has the name this module knows its union by, if it has one.
#[test]
fn the_advice_names_the_case_as_the_module_can() {
    let library = "export type Len =\n  | implicit part { value: Percentage }\n  \
                   | percent { value: float64 } units { % }\n\
                   export type Part = Len\n\
                   export type Fade = { len?: Len }\n\
                   type Duration = float64 units { ms  s=1000 }\n\
                   export type Wait =\n  | implicit after { delay: Duration }\n  \
                   | frames { count: float64 } units { ms }\n\
                   export type Hide = { wait: Wait }\n";
    let messages = |main: &str| -> Vec<String> {
        let found = diagnostics_of(&[("lib.nx", library), ("main.nx", main)]);
        found.into_iter().map(|found| found.message).collect()
    };
    for (import, fade, advice) in [
        (
            "import \"./lib.nx\"",
            "Fade",
            "write `<Len.part value=30% />` (the same value)",
        ),
        (
            "import \"./lib.nx\" as lib",
            "lib.Fade",
            "write `<lib.Len.part value=30% />` (the same value)",
        ),
        (
            "import { Fade, Len as S.Len } from \"./lib.nx\"",
            "Fade",
            "write `<S.Len.part value=30% />` (the same value)",
        ),
        (
            "import { Fade, Part } from \"./lib.nx\"",
            "Fade",
            "write `<Part.part value=30% />` (the same value)",
        ),
        (
            "import { Fade } from \"./lib.nx\"",
            "Fade",
            "`Len.part` takes `%`, but this module has no name for `Len`",
        ),
    ] {
        assert_eq!(
            messages(&format!("{import}\nlet f = <{fade} len=0.3 />")),
            [format!("`0.3` needs a unit here; {advice}")],
            "{import}"
        );
        let element = advice
            .strip_prefix("write `")
            .and_then(|rest| rest.split_once('`'));
        if let Some((element, _)) = element {
            let followed = format!("{import}\nlet f = <{fade} len={element} />");
            assert_eq!(messages(&followed), [""; 0], "{followed}");
        }
    }
    // Looking for an alias of the union doesn't take the errors of other aliases.
    let library = "export type Some = int*\nexport type Many = Some*\n\
                   type Len = | implicit part { value: Percentage } | percent { value: float64 } units { % }\n\
                   export type Fade = { len?: Len }\n";
    for len in ["0", "0.3"] {
        let main = format!(
            "import {{ Fade, Many }} from \"./lib.nx\"\nlet f = <Fade len={len} />\ntype R = {{ q?: Many }}"
        );
        let found = diagnostics_of(&[("lib.nx", library), ("main.nx", &main)]);
        let lost = found.iter().filter(|found| {
            found.code.as_deref() == Some("second-occurrence-suffix")
                && found.labels[0].file.contains("main.nx")
        });
        assert_eq!(lost.count(), 1, "{len}: {found:#?}");
    }
    // `250s` would be accepted, but it is another value.
    assert_eq!(
        messages("import { Hide } from \"./lib.nx\"\nlet h = <Hide wait=250 />"),
        ["`250` needs a unit here; `Wait.after` takes `ms` and `s`, but this module has no name for `Wait`"]
    );
}

/// The fallback of `??` stands in for the value, so it needs `%` in a calculation too.
#[test]
fn a_fallback_for_a_percentage_needs_it_in_a_calculation() {
    for source in [
        "let cut(price: float64, by?: Percentage) = { price * (1 - (by ?? 20)) }",
        "let big(by?: Percentage) = { (by ?? 20) > 10% }",
        "type Rate = Percentage where in 0.0..=1.0\nlet f(by?: Rate) = { 1 - (by ?? 20) }",
        "let f(p: float64, b: boolean, by?: Percentage) = { p * (if b { by ?? 20 } else { 100% }) }",
    ] {
        assert_eq!(unitless(source), ["20"], "`{source}`");
        // What it says to write is accepted there.
        assert!(
            unitless(&source.replace("20", "20%")).is_empty(),
            "`{source}`"
        );
    }
    // A sum beside a string is a number first.
    for source in [
        "let f(s: string, by?: Percentage) = { s + ((by ?? 20) + 1) }",
        "let f(s: string, by?: Percentage) = { 1 + (by ?? 20) + s }",
    ] {
        assert_eq!(unitless(source), ["20"], "`{source}`");
        assert!(
            unitless(&source.replace("20", "20%")).is_empty(),
            "`{source}`"
        );
    }
    // Where `%` has another meaning for the calculation, no percentage in it is hundredths.
    let types = "type Channel = float64 units { %=2.55 }\n\
                 type W = implicit px(value: float64) | percent(value: float64) units { % }\n\
                 let g(v: Channel) = { v }\n";
    for (result, value) in [
        (": Channel", "1 - (by ?? 20)"),
        (": W", "2 * (by ?? 20)"),
        (": W", "percent((by ?? 20) * 100)"),
        ("", "<W.percent value={(by ?? 20) * 100} />"),
        ("", "g(1 - (by ?? 20))"),
    ] {
        for number in ["20", "0.2"] {
            let value = value.replace("20", number);
            let source = format!("{types}let f(by?: Percentage){result} = {{ {value} }}");
            assert!(unitless(&source).is_empty(), "`{source}`");
        }
    }
    // Where the fallback is a value of another type, `20%` would be an error or another number.
    for source in [
        "let f(by?: Percentage): float64 = { by ?? 20 }",
        "let f(by?: Percentage) = { by ?? 20 }",
        "let f(by?: Percentage) = { \"off: \" + (by ?? 20) }",
        "type Channel = float64 units { %=2.55 }\n\
         let f(c: Channel, by?: Percentage) = { c + (by ?? 20) }",
    ] {
        assert!(unitless(source).is_empty(), "`{source}`");
    }
    for source in [
        "let cut(price: float64, by?: Percentage) = { price * (1 - (by ?? 20%)) }",
        "let cut(price: float64, by?: Percentage) = { price * (1 - (by ?? 0)) }",
        "let cut(price: float64, by?: float64) = { price * (1 - (by ?? 20)) }",
    ] {
        assert!(unitless(source).is_empty(), "`{source}`");
    }
}

/// A whole number is quoted as written, and one that a `float64` can't hold is only that error.
#[test]
fn a_large_whole_number_is_quoted_as_written() {
    assert_eq!(
        message("let p: Percentage = 9007199254740991", MISSING),
        "`9007199254740991` needs a unit here; write `900719925474099100%` (the same value) or \
         `9007199254740991%`"
    );
    for number in ["9007199254740993", "9223372036854775807"] {
        message(
            &format!("let p: Percentage = {number}"),
            "float-literal-not-exact",
        );
    }
}

#[test]
fn numbers_that_are_not_the_value_need_no_unit() {
    for source in [
        "let used(n: float64): Percentage = { n / 40 }",
        "let left(p: Percentage): Percentage = { 1 - p }",
        "let done(p: Percentage) = { p >= 1 }",
        "let half: float64 = 0.5\nlet p: Percentage = {half}",
        // Units of its own make another type of it.
        "type Points = Percentage optional units { bp=0.0001 }\nlet p: Points = 0.5",
        "type Rate = float64 optional units { %=0.01 }\nlet r: Rate = 0.5",
        "type Percentage = float64\nlet p: Percentage = 20",
    ] {
        assert!(unitless(source).is_empty(), "`{source}`");
    }
}

#[test]
fn an_error_about_a_percent_sign_names_the_type() {
    let at_number = "let x: float64 = 50%";
    assert_eq!(
        message(at_number, "unknown-unit"),
        "`float64` has no unit `%`, so it does not take `50%`; for the number 0.5, write `0.5`; \
         if its values are percentages, use the type `Percentage`"
    );
    assert_eq!(
        message("let x = 50%", "unit-literal-without-type"),
        "Nothing here says what `%` means in `50%`; add a type annotation, naming a type that \
         declares `%` in its `units`, such as `Percentage`, or write `0.5`"
    );
    // It is a `float64`, and a module may have a type of its own under the name.
    let narrow = message("let x: float32 = 50%", "unknown-unit");
    assert!(
        narrow.contains("float32 units { %=0.01 }") && !narrow.contains("use the type"),
        "{narrow}"
    );
    let hidden = message(
        &format!("type Percentage = string\n{at_number}"),
        "unknown-unit",
    );
    assert!(!hidden.contains("use the type"), "{hidden}");
}
