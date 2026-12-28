//! The prelude's `Percentage`: what it takes, and the warning for a number written without `%`.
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

const WARNING: &str = "percentage-without-unit";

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

/// The text each warning for a missing `%` points at, in source order. `source` has nothing else
/// reported.
#[track_caller]
fn warned(source: &str) -> Vec<String> {
    let found = diagnostics(source);
    let mut spans: Vec<(usize, usize)> = found
        .iter()
        .map(|diagnostic| {
            assert_eq!(
                diagnostic.code.as_deref(),
                Some(WARNING),
                "`{source}`: {found:#?}"
            );
            assert_eq!(diagnostic.severity, NxSeverity::Warning);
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
        assert!(warned(&source).is_empty(), "{written}");
    }
    let sum = "let more(p: Percentage): Percentage = { p + 10% }\nlet root() = { more(50%) }";
    assert_eq!(evaluates(sum), NxValue::Float(0.6));
}

#[test]
fn a_number_without_a_percent_sign_is_a_warning() {
    let written = |number: &str| message(&format!("let p: Percentage = {number}"), WARNING);
    assert_eq!(written("0.2"), "`0.2` is 20% here; write `20%`");
    assert_eq!(
        written("20"),
        "`20` is 2000% here; write `2000%`, or `20%` if that is what you mean"
    );
    assert_eq!(
        written("1.0"),
        "`1` is 100% here; write `100%`, or `1%` if that is what you mean"
    );
    assert_eq!(written("-0.07"), "`-0.07` is -7% here; write `-7%`");
    for zero in ["0", "0.0", "-0"] {
        let source = format!("let p: Percentage = {zero}");
        assert!(warned(&source).is_empty(), "{zero}");
    }
}

/// The number still has the value written.
#[test]
fn the_warning_changes_no_value() {
    assert_eq!(
        evaluates("let root(): Percentage = { 0.2 }"),
        NxValue::Float(0.2)
    );
}

#[test]
fn the_warning_covers_every_place_and_form() {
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
    ] {
        assert_eq!(warned(source), numbers, "`{source}`");
    }
}

#[test]
fn a_type_built_on_it_warns_too() {
    for alias in ["Percentage", "Percentage where in 0.0..=1.0"] {
        let source = format!("type Progress = {alias}\nlet p: Progress = 0.5");
        assert_eq!(warned(&source), ["0.5"], "{alias}");
    }
    assert!(
        diagnostics("type Progress = Percentage where in 0.0..=1.0\nlet p: Progress = 150%")
            .iter()
            .any(|found| found.code.as_deref() == Some("constraint-violation"))
    );
}

/// `Percentage` in another file's declarations warns where the number is written.
#[test]
fn a_type_built_on_it_in_another_file_warns_too() {
    let library = "export type TaxRate = Percentage\nexport type Bill = { tax: TaxRate }";
    let main = "import \"./bill.nx\"\nlet b = <Bill tax=8 />\nlet t: TaxRate = 0.08";
    let found = diagnostics_of(&[("bill.nx", library), ("main.nx", main)]);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found
        .iter()
        .all(|found| found.code.as_deref() == Some(WARNING)));
}

#[test]
fn numbers_that_are_not_the_value_do_not_warn() {
    for source in [
        "let used(n: float64): Percentage = { n / 40 }",
        "let left(p: Percentage): Percentage = { 1 - p }",
        "let done(p: Percentage) = { p >= 1 }",
        "let half: float64 = 0.5\nlet p: Percentage = {half}",
        // Units of its own make another type of it.
        "type Points = Percentage units { bp=0.0001 }\nlet p: Points = 0.5",
        "type Rate = float64 units { %=0.01 }\nlet r: Rate = 0.5",
        "type Percentage = float64\nlet p: Percentage = 20",
    ] {
        assert!(warned(source).is_empty(), "`{source}`");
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
