//! Type checking of bare names of cases inside braces: `{end}` where an `Align` is expected.
//!
//! One case per type-checking scenario of the bare-name requirement in `discriminated-unions`. That
//! a program is the one that names each case in full is checked in `nx-api`.

use nx_types::check_str;

const TYPES: &str = "type Align = start | end
type Track = | auto | fr { value: float64 } units { fr }
type Length = | auto | implicit px { value: float64 }
external component <Box align?: Align width?: Length columns?: Track+ content?: object+ />
let side(a?: Align): Align = { a ?? start }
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

/// Checks that `source` has one diagnostic for each of `expected`, by code, text pointed at and
/// what the message says.
#[track_caller]
fn reported(source: &str, expected: &[(&str, &str, &[&str])]) {
    let found = diagnostics(&format!("{TYPES}{source}"));
    let places: Vec<_> = found
        .iter()
        .map(|(code, _, at)| (code.as_str(), at.as_str()))
        .collect();
    let wanted: Vec<_> = expected.iter().map(|(code, at, _)| (*code, *at)).collect();
    assert_eq!(places, wanted, "`{source}`: {found:#?}");
    for ((_, message, _), (_, _, parts)) in found.iter().zip(expected) {
        for part in *parts {
            assert!(message.contains(part), "`{source}`: {message}");
        }
    }
}

/// Checks that each name of `names` is undefined in `source`, which has no other problem.
#[track_caller]
fn undefined(source: &str, names: &[&str]) {
    let expected: Vec<_> = names
        .iter()
        .map(|name| ("undefined-identifier", *name, &[] as &[&str]))
        .collect();
    reported(source, &expected);
}

#[test]
fn the_expected_type_reaches_a_name_through_each_form() {
    for value in [
        "{end}",
        "{(end)}",
        "{if yes { end } else { start }}",
        "{if { yes => end else => start }}",
        "{if side() is { start => end end => start }}",
        "{maybe ?? end}",
        "{provide env.scale=2 { end }}",
    ] {
        accepted(&format!(
            "environment scale: int = 1\nlet a(maybe?: Align) = {{ <Box align={value} /> }}"
        ));
    }
    for value in [
        "{auto 1fr}",
        "{for n in list { auto }}",
        "{auto if yes { auto 2fr }}",
        "{if yes { auto } else { 1fr }}",
    ] {
        accepted(&format!(
            "let list: int+ = {{1 2}}\nlet a = <Box columns={value} />"
        ));
    }
}

#[test]
fn each_place_with_a_type_reads_a_name() {
    accepted(
        "abstract type Placed = { align: Align = {end} }
type Item extends Placed = { other: Align = {start}  list: Align+ = {start end} }
type Shape = | dot | line { align: Align = {end} }
environment align: Align = start
component <Bar align: Align = {end} /> = { state { at: Align = {start} } <Box align={at} /> }
component <Cell content align: Align /> = { <Box align={align} /> }
let positional(a: Align, b: Align = {end}): Align = { if yes { a } else { start } }
let <Fn align: Align = {end} /> : Align = { start }
let value: Align = {end}
let list: Align+ = {start end}
let s = { side(end) }
let p = { positional(start, end) }
let f = <Fn align={if yes { start } else { end }} />
let r = <Item align={end} other={start} list={end start} />
let u = { r with { align={start} } }
let l = <Shape.line align={start} />
let c = <Cell>{end}</Cell>
let o = { provide env.align={end} { env.align } }
let bundle = <env.Update align={end} />
let fragment = <Box if yes { align={end} } />
",
    );
}

#[test]
fn a_name_is_a_case_beside_a_plain_value() {
    accepted("let a(wide: boolean) = <Box width={if wide { 120 } else { auto }} />");
    accepted("let a = <Box width={auto} />");
    undefined("let a = <Box width={atuo} />", &["atuo"]);
}

#[test]
fn a_name_is_a_case_in_a_comparison() {
    accepted("let isEnd(x: Align): boolean = { x == end }");
    accepted("let isEnd(x?: Align): boolean = { end != x }");
    accepted("let isAuto(x: Length): boolean = { x == auto }");
    accepted("let first = {Align.start}\nlet isEnd = { first == end }");
    undefined("let a(x: Align): boolean = { x == edn }", &["edn"]);
    undefined("let a(x: int): boolean = { x == end }", &["end"]);
}

#[test]
fn a_visible_value_wins() {
    accepted("let a(end: Align) = { <Box align={end} /> }");
    accepted("component <Bar end: Align /> = { <Box align={if yes { end } else { start }} /> }");
    accepted("let end = {Align.start}\nlet a = <Box align={end} />");
    // As a value of its type, a value that has the name is checked like any other.
    reported(
        "component <Bar end: string /> = { <Box align={end} /> }",
        &[(
            "property-type-mismatch",
            "align={end}",
            &[
                "expects Align",
                "`end` here is a value of type string",
                "write `align=end`",
            ],
        )],
    );
    reported(
        "component <Bar end: string on: boolean /> = { <Box align={if on { end } else { start }} /> }",
        &[(
            "property-type-mismatch",
            "align={if on { end } else { start }}",
            &["`end` here is a value of type string", "write `Align.end`"],
        )],
    );
    reported(
        "let a(auto: string) = { <Box width={auto} /> }",
        &[(
            "property-type-mismatch",
            "width={auto}",
            &[
                "`auto` here is a value of type string",
                "write `width=auto`",
            ],
        )],
    );
    reported(
        "let list: int+ = {1 2}\nlet a = { for end in list { side(end) } }",
        &[(
            "type-mismatch",
            "end",
            &[
                "'a'",
                "`end` here is a value of type int",
                "write `Align.end`",
            ],
        )],
    );
    reported(
        "let a(x: Align, end: string) = { x == end }",
        &[(
            "type-mismatch",
            "x == end",
            &["`end` here is a value of type string", "write `Align.end`"],
        )],
    );
    // Only a case that the name alone writes is offered.
    let source = format!("{TYPES}let a(fr: string) = {{ <Box columns={{fr}} /> }}");
    assert!(!diagnostics(&source)[0].1.contains("for the case"));
}

#[test]
fn a_type_or_a_component_of_the_same_name_does_not_win() {
    accepted(
        "type Shape = Circle | Square
type Square = { side: int }
component <Circle /> = { <div /> }
external component <Icon shape: Shape />
let a = <Icon shape={Circle} />
let b = <Icon shape={if yes { Square } else { Circle }} />",
    );
    // Where no union is expected such a name stays the error it is, which building the IR gives.
    accepted("component <Circle /> = { <div /> }\nlet a = { Circle }");
    undefined(
        "component <Circle /> = { <div /> }\nlet a = <Box align={Circle} />",
        &["Circle"],
    );
}

#[test]
fn a_misspelled_case_is_reported_with_the_union() {
    reported(
        "let a = <Box columns={atuo 1fr} />",
        &[(
            "undefined-identifier",
            "atuo",
            &["'atuo'", "'Track'", "did you mean `auto`?"],
        )],
    );
    reported(
        "let a = <Box align={if yes { fin } else { start }} />",
        &[("undefined-identifier", "fin", &["'Align'", "start, end"])],
    );
    reported(
        "let a = <Box columns={fr} />",
        &[("undefined-identifier", "fr", &["`<Track.fr ... />`"])],
    );
}

#[test]
fn a_name_without_an_expected_union_is_undefined() {
    undefined("let a = { end }", &["end"]);
    undefined("let a = { end == start }", &["end", "start"]);
    undefined("let a = { if end { 1 } else { 2 } }", &["end"]);
    undefined("let a = { if end is { start => 1 end => 2 } }", &["end"]);
    undefined("let a = { 1 + end }", &["end"]);
    undefined("let a = { \"x\" + end }", &["end"]);
    undefined("let a = { -end }", &["end"]);
    undefined("let a = { !end }", &["end"]);
    undefined("let a = { end() }", &["end"]);
    undefined("let a = { side(fin()) }", &["fin"]);
    undefined("let a = { for x in end { x } }", &["end"]);
    undefined("let a = { end.length }", &["end"]);
    undefined("let a = <Box align={end.start} />", &["end"]);
    undefined("let a = { end?.length }", &["end"]);
    undefined("let a = { end? }", &["end"]);
    undefined("let a = <Unknown align={end} />", &["end"]);
    undefined("let a = <Unknown>{end}</Unknown>", &["end"]);
    undefined("let a = <Unknown ...end />", &["end"]);
    undefined("let a = { provide env with end { 1 } }", &["end"]);
    undefined("let a: string = { end }", &["end"]);
    undefined("let f() = { end }\nlet g() = { f() }", &["end"]);
    undefined("let a: int = {if yes { end } else { 2 }}", &["end"]);
    // A name before a `.` keeps its meaning.
    accepted("let a = <Box align={Align.end} />");
}

#[test]
fn a_default_does_not_read_a_later_field_as_a_case() {
    for source in [
        "component <Bar align: Align = {end} end: Align = start /> = { <Box align={align} /> }",
        "component <Bar end: Align = {end} /> = { <Box align={end} /> }",
        "component <Bar /> = { state { end: Align = {end} } <Box align={end} /> }",
        "component <Bar align: Align = {end} /> = { state { end: Align = start } <Box align={end} /> }",
        "type R = { align: Align = {end}  end: Align = start }",
        "type U = | one { align: Align = {end}  end: Align = start }",
        "let f(align: Align = {end}, end: Align = start) = { align }",
        "let <F align: Align = {end} end: Align = start /> = { align }",
    ] {
        undefined(source, &["end"]);
    }
    // An earlier field is a value, and another declaration's field is nothing to this one.
    accepted("type R = { end: Align = start  align: Align = {end} }");
    accepted("type Q = { end: Align = start }\ntype R = { align: Align = {end} }");
}

#[test]
fn a_qualified_case_in_a_default_is_read_when_its_field_has_the_unions_name() {
    accepted("external component <Card Align: Align = {Align.end} />");
    accepted("type Card = { Align: Align = {Align.end} }");
}

#[test]
fn an_undefined_name_is_reported_once_however_often_it_is_inferred() {
    undefined(
        "let a = { b }\nlet b = <Box align={nope} />\nlet c = { b }",
        &["nope"],
    );
    undefined(
        "let a = <Box align={nope} if yes { width=1 } else { width=2 } if yes { columns={} } />",
        &["nope"],
    );
}
