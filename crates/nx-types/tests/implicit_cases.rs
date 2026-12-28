//! Type checking of plain values at a union with an implicit case: `120` where a `Length` is
//! expected.
//!
//! One case per type-checking scenario in the `implicit-union-cases` capability. Parsing is covered
//! in `nx-syntax`, and that a program is the one that writes the case out in `nx-api`.

use nx_types::check_str;

const TYPES: &str = "type Length =
  | auto
  | implicit px { value: float64 } units { px in=96 }
  | percent { value: float64 } units { % }
type Insets = | implicit all { value: Length } | none
type Track = | implicit fixed { value: float64 where >= 0.0 } | fr { value: float64 } units { fr }
type Label = | implicit text { value: string } | none
type Box = { width: Length = auto  height?: Length  padding: Insets = none }
type Grid = { columns: Track+ }
component <Row content sizes: Track+ /> = { sizes }
component <Button content label: Label /> = { label }
let n: float64 = 5
let maybe: float64? = 5
let w: Length = 7
let yes = true
";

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

#[track_caller]
fn accepted(source: &str) {
    let found = diagnostics(&format!("{TYPES}{source}"));
    assert!(found.is_empty(), "`{source}`: {found:#?}");
}

/// Checks that `source` has one diagnostic, with `code`, pointing at `at` and saying each of
/// `parts`.
#[track_caller]
fn reported(source: &str, code: &str, at: &str, parts: &[&str]) -> String {
    let found = diagnostics(&format!("{TYPES}{source}"));
    assert_eq!(found.len(), 1, "`{source}`: {found:#?}");
    let (found_code, message, found_at) = &found[0];
    assert_eq!(
        (found_code.as_str(), found_at.as_str()),
        (code, at),
        "`{source}`: {message}"
    );
    for part in parts {
        assert!(message.contains(part), "`{source}`: {message}");
    }
    message.clone()
}

#[test]
fn an_implicit_case_holds_one_plain_value() {
    for declaration in [
        "type Fill = | none | implicit solid { size: int  opacity: float64 = 1  note?: string }",
        "abstract type Base = { size: int }\ntype Fill extends Base = | none | implicit solid",
        "type Kind = implicit | explicit\nlet kind: Kind = implicit",
    ] {
        accepted(declaration);
    }

    let one_field = "An implicit case has one required field";
    for (case, problem) in [
        ("solid", "'solid' has none"),
        ("solid { size: int = 1 }", "'solid' has none"),
        ("solid { size?: int }", "'solid' has none"),
        ("solid { a: int  b: int }", "'solid' has 2"),
        (
            "solid { sizes: float64+ }",
            "'solid' has `sizes`, a `float64+`",
        ),
    ] {
        reported(
            &format!("type Fill = | none | implicit {case}"),
            "invalid-implicit-case",
            "implicit",
            &[one_field, problem],
        );
    }

    reported(
        "type Fill = | implicit a { x: int } | implicit b { x: string }",
        "invalid-implicit-case",
        "implicit",
        &["Case 'a' of 'Fill' is already implicit"],
    );
    for field in ["object", "Fill"] {
        reported(
            &format!("type Fill = | none | implicit solid {{ of: {field} }}"),
            "invalid-implicit-case",
            "implicit",
            &[&format!("`{field}`, also takes 'Fill' itself")],
        );
    }
    reported(
        "abstract type Base = { size: int = 1 }\ntype Fill extends Base = | implicit of { base: Base } | none",
        "invalid-implicit-case",
        "implicit",
        &["`Base`, also takes 'Fill' itself"],
    );
}

#[test]
fn a_mismatch_names_the_implicit_case() {
    let wide = reported(
        "let x = <Box width=\"wide\" />",
        "record-field-type-mismatch",
        "width=\"wide\"",
        &[
            "expects Length, or a float64 for `Length.px`, found string",
            "auto",
        ],
    );
    // A bare name can write only a case with no field.
    assert!(!wide.contains("percent"), "{wide}");
    let label = reported(
        "let x = <Button label=5 />",
        "property-type-mismatch",
        "label=5",
        &["expects Label, or a string for `Label.text`, found int"],
    );
    assert!(!label.contains("quotes"), "{label}");
    reported(
        "let x = <Box width={maybe} />",
        "record-field-type-mismatch",
        "width={maybe}",
        &["found float64?", "may be empty", "`??`"],
    );
    // Content shows the type that was written, too.
    reported(
        "let x = <Row>{maybe}</Row>",
        "content-type-mismatch",
        "<Row>{maybe}</Row>",
        &["found float64?", "may be empty"],
    );
    accepted("let x = <Box height={maybe} width={maybe ?? w} />");
    // Only the branch that does not fit is reported.
    reported(
        "let x: Length = {if yes { 5 } else { \"wide\" }}",
        "value-type-mismatch",
        "\"wide\"",
        &["found string"],
    );
}

#[test]
fn the_fields_own_check_is_the_only_report() {
    reported(
        "let x: Track = -5",
        "constraint-violation",
        "-5",
        &["`value`", ">= 0.0"],
    );
    accepted("let x: Track = {n}\nlet xs: Track+ = {1 n 2fr}");
}

#[test]
fn one_value_goes_through_one_implicit_case() {
    accepted("let x = <Box padding={w} />\nlet y = <Box padding=20px />");
    reported(
        "let x = <Box padding=20 />",
        "record-field-type-mismatch",
        "padding=20",
        &["expects Insets, or a Length for `Insets.all`, found int"],
    );
}

#[test]
fn a_suffix_no_case_lists_is_read_at_the_implicit_field() {
    for source in ["let x = <Box padding=20kg />", "let x = <Box width=20kg />"] {
        reported(source, "unknown-unit", "20kg", &["`px`, `in` and `%`"]);
    }
    let duration = "type Duration = float64 units { ms s=1000 }\ntype Hide = | implicit after { delay: Duration } | never\n";
    accepted(&format!("{duration}let x: Hide = 1.5s"));
    reported(
        &format!("{duration}let x: Hide = 5kg"),
        "unknown-unit",
        "5kg",
        &["`ms` and `s`"],
    );
    // At such a union only a case can say what a percentage is.
    let pixels = "type Pixels = | implicit px { value: float64 } | none\n";
    reported(
        &format!("{pixels}let x: Pixels = 50%"),
        "unknown-unit",
        "50%",
        &["takes no units"],
    );
    for sum in ["n + 50%", "50% - n"] {
        reported(
            &format!("let x: Length = {{{sum}}}"),
            "unknown-unit",
            "50%",
            &["cannot be part of a calculation", "`Length`"],
        );
    }
    // Neither can a product be told from a percentage where a case lists `%`.
    for product in [
        "n * 50%",
        "n * 50% - 8",
        "n * (1 - 50%)",
        "if true { n * 50% } else { 12 }",
    ] {
        reported(
            &format!("let x: Length = {{{product}}}"),
            "unit-literal-type-mismatch",
            "50%",
            &["write `0.5`", "`<Length.percent value={…} />`"],
        );
    }
    accepted(&format!("{pixels}let x: Pixels = {{n * 50%}}"));
    accepted("let half: float64 = {n * 50%}\nlet x: Length = {half}");
}

#[test]
fn text_of_an_element_is_not_a_plain_value() {
    accepted("let x = <Button>{\"Save\"}</Button>\nlet y = <Row>{80}{1fr}{n}</Row>");
    reported(
        "let x = <Button>Save</Button>",
        "content-type-mismatch",
        "<Button>Save</Button>",
        &["`{\"Save\"}`"],
    );
    let row = reported(
        "let x = <Row>wide {80}</Row>",
        "content-type-mismatch",
        "<Row>wide {80}</Row>",
        &["expects Track+, found text"],
    );
    assert!(!row.contains("braces"), "{row}");
    reported(
        "let x = <Row>{80}{\"wide\"}</Row>",
        "content-type-mismatch",
        "\"wide\"",
        &["found string"],
    );
}

#[test]
fn a_bare_name_selects_a_case_of_the_expected_union_only() {
    let message = reported(
        "let x = <Box padding=auto />",
        "unresolved-contextual-name",
        "padding=auto",
        &["Insets"],
    );
    assert!(message.contains("none"), "{message}");
}

#[test]
fn a_value_without_an_annotation_is_read_by_its_inferred_type() {
    for source in [
        "let x: Length = {later}\nlet later = 12",
        "let x: Length = {later * 2}\nlet later = 12",
        "let x: Length = {if yes { later } else { 5 }}\nlet later = 12",
        "let x(): Length = {later()}\nlet later() = { 12 }",
        "let x = <Row>{later}{5}</Row>\nlet later = 12",
        "let x: Length = {later}\nlet later = <Length.percent value=50 />",
    ] {
        accepted(source);
    }
    reported(
        "let x: Length = {later}\nlet later = \"wide\"",
        "value-type-mismatch",
        "let x: Length = {later}",
        &["found string"],
    );
    // Not on top of the error that explains it.
    for source in [
        "let x: Length = {nope}",
        "type R = { w: Length = {nope} }",
        "type U = | c { w: Length = {nope} }",
    ] {
        reported(source, "undefined-identifier", "nope", &[]);
    }
    // A union without an implicit case takes no plain value.
    reported(
        "type Plain = | a { v: int } | b\nlet x: Plain = {later}\nlet later = 12",
        "value-type-mismatch",
        "let x: Plain = {later}",
        &["found int"],
    );
}

#[test]
fn a_default_knows_the_fields_it_reads() {
    accepted(
        "type Pane = { size: float64 = 3  limit?: float64  width: Length = {size}  most: Length = {limit ?? w} }
type Look = | plain { size: int = 3  width: Length = {size} }
abstract type Sized = { size: float64 = 3 }
type Card extends Sized = { width: Length = {size} }",
    );
    reported(
        "type Pane = { name: string  width: Length = {name} }",
        "record-default-type-mismatch",
        "width: Length = {name}",
        &["found string"],
    );
    // Its own name and a later field's are the module's, as they are when the default runs.
    let size = "let size: float64 = 5\nlet label = \"a\"\n";
    accepted(&format!(
        "{size}type Pane = {{ width: Length = {{size}}  size: string = {{label}} }}
type Own = {{ size: Length = {{size}} }}
type Look = | plain {{ width: Length = {{size}}  size: string = \"a\" }}"
    ));
}

#[test]
fn an_operator_does_not_read_a_plain_value_as_a_case() {
    for source in ["w == 120", "120 != w", "w == n"] {
        reported(
            &format!("let x = {{{source}}}"),
            "type-mismatch",
            source,
            &["`Length.px`"],
        );
    }
    // Writing the case out would not make an ordering work.
    let message = reported("let x = {w < 120}", "type-mismatch", "w < 120", &[]);
    assert!(!message.contains("Length.px"), "{message}");
    let message = reported("let x = {w == \"a\"}", "type-mismatch", "w == \"a\"", &[]);
    assert!(!message.contains("Length.px"), "{message}");
    accepted("let x = {w == 120px}");
}

#[test]
fn a_function_is_not_converted_through_its_result() {
    let takes =
        "let run(f: <function />: Length): Length = { <f /> }\nlet five(): float64 = { 5 }\n";
    let found = diagnostics(&format!("{TYPES}{takes}let x() = {{ run(five) }}"));
    assert_eq!(found.len(), 1, "{found:#?}");
    // A function is a value like any other at a field that takes one.
    accepted(
        "type Action = | implicit call { run: <function />: float64 } | none\nlet five(): float64 = { 5 }\nlet x(): Action = {five}",
    );
}

#[test]
fn a_union_without_an_implicit_case_takes_no_plain_value() {
    let message = reported(
        "type Plain = | px { value: float64 } | auto\nlet x: Plain = 120",
        "value-type-mismatch",
        "let x: Plain = 120",
        &["expects Plain, found int"],
    );
    assert!(!message.contains("Plain.px"), "{message}");
}

#[test]
fn what_was_read_as_a_case_is_kept_for_editors() {
    let source = format!(
        "{TYPES}let x: Length = {{n}}\nlet y: Track = {{n}}\nlet z = <Grid columns={{80 1fr}} />"
    );
    let analysis = check_str(&source, "test.nx");
    let module = analysis.lowered_module.as_ref().expect("a module");
    let mut found: Vec<_> = analysis
        .implicit_cases
        .iter()
        .map(|(id, read)| {
            let span = std::ops::Range::<usize>::from(module.expr_span(*id));
            format!("{} {} {}", &source[span], read.value_ty, read.case_ty)
        })
        .collect();
    found.sort();
    // The defaults and values of the shared types are read the same way.
    for wanted in [
        "n float64 Length.px",
        "n float64 Track.fixed",
        "80 float64 Track.fixed",
    ] {
        assert!(found.iter().any(|read| read == wanted), "{found:#?}");
    }
}
