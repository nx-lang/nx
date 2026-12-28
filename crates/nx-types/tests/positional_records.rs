//! Type checking of records and cases constructed by position: `Point(10, 20)`, `(10, 20)` and
//! `rotate(45)`.
//!
//! One test per type-checking scenario of `positional-records`, of the requirements for positional
//! cases in `discriminated-unions`, `implicit-union-cases` and `unbraced-literal-forms`, and of the
//! calls in `function-parameters`. That a construction is the element that names the same fields is
//! checked in `nx-api`.

use nx_types::check_str;

const TYPES: &str = "type Point = (x: float64, y: float64)
type Offset = (x: float64, y: float64)
type Segment = (from: Point, to: Point)
type Transform = | none | translate(x: float64 = 0, y: float64 = 0) | rotate(degrees: float64) | scale(factor: float64) | matrix { a: float64 b: float64 }
type Option = (value: string, label: string, enabled: boolean = true, hint?: string)
type Stop = (offset: float64 where in 0.0..=1.0, color: string)
type User = { name: string  age: int }
type Place = | implicit at(point: Point) | center
type Length = auto | implicit px(value: float64) | percent(value: float64) units { px in=96 }
type Insets = | implicit all(value: Length)
type Fill = | implicit solid(color: string, opacity: float64 = 1)
type State = idle | busy
type Step = (state: State, seconds: float64)
external component <Dot at?: Point points?: Point+ transform?: Transform+ line?: Segment place?: Place width?: Length padding?: Insets fill?: Fill step?: Step user?: User size?: float64 sizes?: float64+ any?: object state?: State />
let yes = true
let origin: Point = (0, 0)
";

/// Each diagnostic of `source` as its code, its message and the text it points at, undefined names
/// first.
fn diagnostics(source: &str) -> Vec<(String, String, String)> {
    let mut found: Vec<_> = check_str(source, "test.nx")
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
        .collect();
    found.sort_by_key(|(code, _, _)| *code != "undefined-identifier");
    found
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
            assert!(
                message.contains(part),
                "`{source}`: {message}\n  has no {part}"
            );
        }
    }
}

// ---- Declarations ----

#[test]
fn a_type_in_parentheses_is_an_alias() {
    accepted("type Name = (string)\nlet n: Name = \"Bob\"");
    accepted("type Pick = (<function a: int />: string)?\nlet p: Pick = {}");
}

#[test]
fn an_implicit_case_has_units() {
    accepted(
        "let a = <Dot width=120 />\nlet b = <Dot width={px(120)} />\nlet c = <Dot width=2in />",
    );
}

#[test]
fn a_base_has_no_required_field() {
    let base = "abstract type Base = { note?: string }\ntype Tag extends Base = (label: string)\n";
    accepted(&format!(
        "{base}let a = {{Tag(\"New\")}}\nlet b = <Tag label=\"New\" note=\"x\" />"
    ));
    reported(
        &format!("{base}let a = {{Tag(\"New\", \"x\")}}"),
        &[(
            "arg-count-mismatch",
            "Tag(\"New\", \"x\")",
            &["takes 1 value, `label`"],
        )],
    );
    let tag = "type Tag extends Entity = (label: string)";
    reported(
        &format!("abstract type Entity = {{ id: int }}\n{tag}"),
        &[(
            "positional-base-requires-field",
            tag,
            &["'Tag'", "'id'", "`{ }`"],
        )],
    );
    accepted("abstract type Entity = { id: int = 1 }\ntype Tag extends Entity = (label: string)");
    let union = "type Event extends Entity = moved(x: float64) | stopped";
    reported(
        &format!("abstract type Entity = {{ id: int }}\n{union}"),
        &[(
            "positional-base-requires-field",
            union,
            &["'Event'", "'id'"],
        )],
    );
    accepted("abstract type Entity = { id: int }\ntype Event extends Entity = moved { x: float64 } | stopped");
}

// ---- By name ----

#[test]
fn a_record_is_constructed_anywhere_by_its_name() {
    accepted("let p = {Point(10, 20)}\nlet q: Point = {p}\nlet r: float64 = {p.x + Point(1, 2).y}");
    accepted("type P = Point\nlet p: Point = {P(10, 20)}");
    accepted("let p = {Point(1, 2) with { x=5 }}\nlet q: Point = <Point ...{Point(1, 2)} />");
    reported(
        "let p = {Point(10, 20)}\nlet q: Offset = {p}",
        &[(
            "value-type-mismatch",
            "let q: Offset = {p}",
            &["Offset", "Point"],
        )],
    );
    accepted("let a = {Transform.rotate(45)}\nlet b: Transform = {a}");
}

#[test]
fn omissible_fields_may_be_left_out() {
    accepted(
        "let a = {Option(\"s\", \"Small\")}\nlet b = {Option(\"s\", \"Small\", false, \"x\")}",
    );
    reported(
        "let a = {Option(\"s\")}",
        &[(
            "arg-count-mismatch",
            "Option(\"s\")",
            &["'Option' needs a value for `label`"],
        )],
    );
    reported(
        "let a = {Option(\"s\", \"t\", true, \"x\", 1)}",
        &[(
            "arg-count-mismatch",
            "Option(\"s\", \"t\", true, \"x\", 1)",
            &["takes 2 to 4 values", "`value`", "5 are given"],
        )],
    );
    accepted("let a = <Dot transform={translate(10) translate()} />");
}

#[test]
fn a_value_that_does_not_fit_is_reported_at_its_field() {
    for source in [
        "let a = {Point(10, \"b\")}",
        "let a: Point = (10, \"b\")",
        "let a = <Dot points={origin (10, \"b\")} />",
    ] {
        reported(
            source,
            &[(
                "positional-value-type-mismatch",
                "\"b\"",
                &["Field 'y' of 'Point'", "float64", "string"],
            )],
        );
    }
}

#[test]
fn a_fields_constraint_is_checked() {
    let element = diagnostics(&format!("{TYPES}let a = <Stop offset=2 color=\"red\" />"));
    let found = diagnostics(&format!("{TYPES}let a = {{Stop(2, \"red\")}}"));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(element.len(), 1, "{element:#?}");
    assert_eq!(found[0].0, element[0].0);
    assert_eq!(found[0].2, "2");
}

#[test]
fn a_record_and_a_case_may_have_one_name() {
    let types = "type Circle = (r: float64)\ntype Shape = Circle(r: float64) | Square(s: float64)\nexternal component <Draw shape: Shape />\n";
    accepted(&format!(
        "{types}let a = <Draw shape={{Circle(5)}} />\nlet c = {{Circle(5)}}\nlet d: Circle = {{c}}"
    ));
    reported(
        &format!("{types}let c = {{Circle(5)}}\nlet d: Shape = {{c}}"),
        &[(
            "value-type-mismatch",
            "let d: Shape = {c}",
            &["Shape", "Circle"],
        )],
    );
    // A case declared with braces isn't constructed so, and the record of its name is.
    let types = "type Circle = (r: float64)\ntype Shape = Circle { r: float64 } | Square\nexternal component <Draw shape: Shape />\n";
    reported(
        &format!("{types}let a = <Draw shape={{Circle(5)}} />"),
        &[(
            "property-type-mismatch",
            "shape={Circle(5)}",
            &["Shape", "found Circle"],
        )],
    );
}

#[test]
fn a_type_is_no_function_and_a_companion_is_not_positional() {
    reported(
        "external component <Maker make: <function x: float64 y: float64 />: Point />\nlet a = <Maker make={Point} />",
        &[(
            "undefined-identifier",
            "Point",
            &["type, not a function", "`let make(x: float64, y: float64): Point = { Point(x, y) }`"],
        )],
    );
    reported(
        "let a = {Point.Update(1)}",
        &[(
            "record-construction-requires-element",
            "Point.Update(1)",
            &["<Point.Update ... />"],
        )],
    );
    reported(
        "let a = {Point}",
        &[(
            "undefined-identifier",
            "Point",
            &["is a type", "`Point(...)`"],
        )],
    );
    accepted("external component <List TItem: type items?: TItem+ />\nlet a = <List TItem=Point items={(1, 2) Point(3, 4)} />");
}

#[test]
fn a_space_makes_two_items() {
    reported(
        "let a = <Dot points={Point (10, 20)} />",
        &[(
            "separated-construction",
            "Point (10, 20)",
            &["`Point(10, 20)`"],
        )],
    );
    accepted("let a = <Dot points={origin (10, 20)} />");
}

// ---- Without a name ----

#[test]
fn a_list_and_its_branches_give_a_record() {
    accepted("let a = <Dot points={(0, 80) if yes { (25, 45) } else { (25, 70) } origin} />");
    accepted("let a = <Dot points={if yes { (25, 45) }} />");
}

#[test]
fn a_loop_gives_a_record() {
    accepted("let values: float64+ = {1 2 3}\nlet a = <Dot points={for v, i in values { (i * 25, v) }} />");
}

#[test]
fn a_result_an_argument_a_default_and_a_fallback_give_a_record() {
    let shift = "let shift(p: Point, by: Point = (0, 0)): Point = {(p.x + by.x, p.y + by.y)}\n";
    accepted(&format!("{shift}let a: Point = {{shift((1, 2), (3, 4))}}"));
    accepted("let f(at?: Point): Point = { at ?? (0, 0) }");
    reported(
        "let f(at?: Point) = { at ?? (0, 0) }",
        &[("construction-without-type", "(0, 0)", &["type annotation"])],
    );
}

#[test]
fn values_hold_values() {
    accepted("let a = <Dot line=((0, 0), (10, 20)) />");
    accepted("let a = {Segment((0, 0), origin)}");
    reported(
        "let a = <Dot line=((0, 0), (10, \"b\")) />",
        &[(
            "positional-value-type-mismatch",
            "\"b\"",
            &["'y' of 'Point'"],
        )],
    );
}

#[test]
fn a_comparison_gives_a_record() {
    accepted("let f(p: Point): boolean = { p == (0, 0) }");
    accepted("let f(p: Point): boolean = { (0, 0) != p }");
    accepted("let f(): boolean = { Point(1, 2) == (1, 2) }");
    accepted("let f(p?: Point): boolean = { (p ?? (1, 2)) == (1, 2) }");
}

#[test]
fn too_many_values_name_the_fields() {
    reported(
        "let a = <Dot points={(1, 2, 3)} />",
        &[(
            "arg-count-mismatch",
            "(1, 2, 3)",
            &["'Point' takes 2 values, `x` and `y`"],
        )],
    );
}

#[test]
fn each_site_has_its_own_record() {
    accepted("let a: Offset = (1, 2)\nlet b: Point = (1, 2)");
    reported(
        "let a: Offset = (1, 2)\nlet b: Point = {a}",
        &[(
            "value-type-mismatch",
            "let b: Point = {a}",
            &["Point", "Offset"],
        )],
    );
}

// ---- Without a type ----

#[test]
fn values_where_nothing_is_expected_ask_for_a_type() {
    for source in [
        "let p = (10, 20)",
        "let p = {(10, 20)}",
        "let a = <Dot any=(10, 20) />",
    ] {
        reported(
            source,
            &[(
                "construction-without-type",
                "(10, 20)",
                &["let p: Offset = (10, 20)", "`Offset(10, 20)`"],
            )],
        );
    }
    accepted("let a = <Dot any={Point(10, 20)} />");
}

#[test]
fn a_records_name_before_fewer_than_two_values_needs_braces() {
    let one = "type Size = (width: float64, height: float64 = 1)\nexternal component <Card size?: Size />\n";
    accepted(&format!("{one}let a = <Card size={{Size(5)}} />"));
    for (value, form) in [
        ("Size(5)", "write `size={Size(5)}`"),
        ("Size()", "write `size={Size()}`"),
        ("Size(5, 6)", "write `size=(5, 6)`"),
    ] {
        reported(
            &format!("{one}let a = <Card size={value} />"),
            &[("unresolved-contextual-name", value, &[form])],
        );
    }
}

#[test]
fn the_type_in_the_example_takes_the_values() {
    let code = "construction-without-type";
    reported(
        "let p = (0.5, \"red\")",
        &[(code, "(0.5, \"red\")", &["let p: Stop = (0.5, \"red\")"])],
    );
    let none = "add a type annotation, or the type's name before the parentheses";
    for source in ["(2, \"red\")", "(\"a\", \"b\")", "(1, 2, 3)"] {
        reported(&format!("let p = {source}"), &[(code, source, &[none])]);
    }
}

#[test]
fn values_at_a_union_need_a_name() {
    reported(
        "let a = <Dot transform=(10, 5) />",
        &[(
            "construction-type-mismatch",
            "(10, 5)",
            &[
                "'Transform' needs its name",
                "`translate(…)`",
                "`rotate(…)`",
            ],
        )],
    );
    reported(
        "let a = <Dot state=(1, 2) />",
        &[(
            "construction-type-mismatch",
            "(1, 2)",
            &["`idle` or `busy`"],
        )],
    );
}

#[test]
fn values_at_a_record_with_braces_show_the_element() {
    reported(
        "let a = <Dot user=(\"Bob\", 42) />",
        &[(
            "construction-type-mismatch",
            "(\"Bob\", 42)",
            &["`<User ... />`"],
        )],
    );
    reported(
        "let a: Point.Update = (1, 2)",
        &[(
            "construction-type-mismatch",
            "(1, 2)",
            &["`<Point.Update ... />`"],
        )],
    );
    reported(
        "abstract type Named = { name: string }\nlet a: Named = (1, 2)",
        &[(
            "construction-type-mismatch",
            "(1, 2)",
            &["abstract", "name of a type"],
        )],
    );
}

#[test]
fn values_at_a_scalar_name_its_type() {
    reported(
        "let a = <Dot size=(1, 2) />",
        &[(
            "construction-type-mismatch",
            "(1, 2)",
            &["'size'", "expects float64"],
        )],
    );
    reported(
        "let a = <Dot sizes=(1, 2) />",
        &[(
            "construction-type-mismatch",
            "(1, 2)",
            &["float64*", "`{1 2}`"],
        )],
    );
}

#[test]
fn one_mistake_is_reported_once() {
    reported(
        "let p = {(nope.x, 2)}",
        &[
            ("undefined-identifier", "nope", &[]),
            ("construction-without-type", "(nope.x, 2)", &[]),
        ],
    );
    reported(
        "let q = (idle, 2)",
        &[("construction-without-type", "(idle, 2)", &[])],
    );
    reported(
        "let q = {(idle, 2in)}",
        &[("construction-without-type", "(idle, 2in)", &[])],
    );
    reported(
        "external component <Bad at: Missing />\nlet a = <Bad at=(1, 2) />",
        &[("unresolved-type", "Missing", &[])],
    );
}

// ---- Cases ----

#[test]
fn a_list_of_cases() {
    accepted("let a = <Dot transform={translate(10, 5) rotate(45) none} />");
    accepted("let f(t: Transform): boolean = { t == rotate(45) }");
    accepted("let a = <Dot transform={if yes { rotate(45) } else { none }} />");
}

#[test]
fn an_unbraced_case_wins_over_a_function() {
    accepted("let rotate(n: string): float64 = { 1 }\nlet a = <Dot transform=rotate(45) />");
}

#[test]
fn a_standard_function_wins_in_braces() {
    let edit = "type Edit = merge(a: int) | none\nexternal component <Page edit?: Edit />\n";
    accepted(&format!("{edit}let a = <Page edit=merge(1) />"));
    reported(
        &format!("{edit}let a = <Page edit={{merge(1)}} />"),
        &[(
            "intrinsic-arg-count",
            "merge(1)",
            &[
                "expects 2 arguments",
                "`merge` here is a function",
                "write `edit=merge(1)`",
            ],
        )],
    );
}

#[test]
fn a_function_wins_in_braces() {
    let rotate = "let rotate(n: float64): float64 = { n }\n";
    reported(
        &format!("{rotate}let a = <Dot transform={{rotate(45)}} />"),
        &[(
            "property-type-mismatch",
            "transform={rotate(45)}",
            &[
                "expects Transform*",
                "`rotate` here is a function",
                "write `transform=rotate(45)`",
            ],
        )],
    );
    reported(
        &format!("{rotate}let a = <Dot transform={{none rotate(45)}} />"),
        &[(
            "property-type-mismatch",
            "transform={none rotate(45)}",
            &[
                "`rotate` here is a function",
                "write `Transform.rotate(45)`",
            ],
        )],
    );
    // The function's own error says so too.
    reported(
        "let rotate(a: float64, b: float64): Transform = { none }\nlet a = <Dot transform={rotate(45)} />",
        &[(
            "arg-count-mismatch",
            "rotate(45)",
            &["'rotate' needs an argument for `b`", "write `transform=rotate(45)`"],
        )],
    );
    reported(
        "component <Card rotate: <function degrees: float64 />: Transform /> = { <Dot transform={rotate(45)} /> }",
        &[(
            "positional-call-of-function-value",
            "rotate(45)",
            &["<rotate", "write `transform=rotate(45)`"],
        )],
    );
}

#[test]
fn a_value_that_is_no_function_does_not_win() {
    accepted("component <Card scale: float64 /> = { <Dot transform={scale(2)} size={scale} /> }");
}

#[test]
fn a_site_typed_by_one_case_takes_that_case() {
    let f = |value: &str| {
        format!("let f(t: Transform): boolean = {{ if t is {{ translate => t == {value} else => false }} }}")
    };
    accepted(&f("translate(10, 5)"));
    reported(
        &f("(10, 5)"),
        &[("construction-type-mismatch", "(10, 5)", &["`translate(…)`"])],
    );
}

#[test]
fn a_name_that_is_no_case_is_undefined() {
    reported(
        "let a = <Dot transform={rotat(45)} />",
        &[(
            "undefined-identifier",
            "rotat",
            &["'Transform'", "did you mean `rotate`?"],
        )],
    );
    reported(
        "let a = {rotate(45)}",
        &[("undefined-identifier", "rotate", &[])],
    );
    reported(
        "let a = <Dot transform=rotat(45) />",
        &[(
            "unresolved-contextual-name",
            "rotat(45)",
            &["did you mean `rotate`?"],
        )],
    );
}

#[test]
fn a_case_declared_otherwise_is_not_called() {
    for source in [
        "let a = {Transform.matrix(1, 2)}",
        "let a = <Dot transform={matrix(1, 2)} />",
        "let a = <Dot transform=matrix(1, 2) />",
    ] {
        let found = diagnostics(&format!("{TYPES}{source}"));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(found[0].0, "payload-union-case-requires-constructor");
        assert!(
            found[0].1.contains("<Transform.matrix ... />"),
            "{found:#?}"
        );
    }
    reported(
        "let a = {State.idle()}",
        &[(
            "union-case-takes-no-values",
            "State.idle()",
            &["`State.idle`"],
        )],
    );
    reported(
        "let a = <Dot state=idle() />",
        &[("union-case-takes-no-values", "idle()", &["`idle`"])],
    );
}

#[test]
fn a_bare_name_of_a_positional_case_shows_the_parentheses() {
    reported(
        "let a = <Dot transform=rotate />",
        &[(
            "payload-union-case-requires-constructor",
            "transform=rotate",
            &["`rotate(...)`"],
        )],
    );
    reported(
        "let a = <Dot transform=translate />",
        &[(
            "payload-union-case-requires-constructor",
            "transform=translate",
            &["`translate()`"],
        )],
    );
    reported(
        "let a = <Dot transform={rotate} />",
        &[("undefined-identifier", "rotate", &["`rotate(...)`"])],
    );
    reported(
        "let a = {Transform.rotate}",
        &[(
            "payload-union-case-requires-constructor",
            "Transform.rotate",
            &["`Transform.rotate(...)`"],
        )],
    );
}

// ---- Implicit cases ----

#[test]
fn values_reach_the_implicit_cases_record() {
    accepted(
        "let a = <Dot place=(10, 20) />\nlet b = <Dot place={if yes { (1, 2) } else { center }} />",
    );
    accepted("let f(place: Place): boolean = { place == at((10, 20)) }");
    reported(
        "let f(place: Place): boolean = { place == (10, 20) }",
        &[(
            "construction-type-mismatch",
            "(10, 20)",
            &["Place.at", "`at((10, 20))`"],
        )],
    );
    reported(
        "type Outer = | implicit inner(place: Place)\nlet a: Outer = (10, 20)",
        &[("construction-type-mismatch", "(10, 20)", &["`inner(…)`"])],
    );
}

#[test]
fn a_case_of_the_implicit_cases_union_needs_the_case() {
    for source in [
        "let a = <Dot padding=px(20) />",
        "let a = <Dot padding={px(20)} />",
    ] {
        let found = diagnostics(&format!("{TYPES}{source}"));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].1.contains("padding=all(px(20))"), "{found:#?}");
    }
    accepted("let a = <Dot padding=all(px(20)) />");
}

#[test]
fn values_do_not_fill_the_implicit_case() {
    reported(
        "let a = <Dot fill=(\"red\", 0.5) />",
        &[(
            "construction-type-mismatch",
            "(\"red\", 0.5)",
            &["`solid(…)`"],
        )],
    );
    accepted("let a = <Dot fill=solid(\"red\", 0.5) />");
}

// ---- Without braces ----

#[test]
fn unbraced_values_are_literals() {
    accepted("let f(x: float64) = { <Dot at=(0, -20) />\n<Dot at=({x + 1}, 20) /> }");
    accepted("let idle = 1\nlet a = <Dot step=(idle, 20) />");
    accepted(
        "let origin2(): Point = (0, 0)\ntype Box = { at: Point = (0, 0)  turn: Transform = rotate(0) }\nenvironment center: Point = (0.5, 0.5)\ncomponent <Mover from: Point = (1, 2) /> = { state { at: Point = (0, 0) } <Dot at={at} /> }",
    );
}

#[test]
fn an_unbraced_name_is_only_a_case() {
    reported(
        "let start(n: int): Point = (0, 0)\nlet a = <Dot at=start(1) />",
        &[(
            "unresolved-contextual-name",
            "start(1)",
            &["`at={start(1)}`"],
        )],
    );
    reported(
        "let a = <Dot at=Point(1, 2) />",
        &[(
            "unresolved-contextual-name",
            "Point(1, 2)",
            &["`at=(1, 2)`"],
        )],
    );
    reported(
        "let a = <Dot any=Point(1, 2) />",
        &[(
            "unresolved-contextual-name",
            "Point(1, 2)",
            &["`any={Point(1, 2)}`"],
        )],
    );
}

// ---- Calls ----

#[test]
fn an_argument_is_reported_by_its_parameter() {
    let f = "let f(a: int, b: string) = { a }\n";
    reported(
        &format!("{f}let x = {{f(1, 2)}}"),
        &[("type-mismatch", "2", &["'b'", "expects string"])],
    );
    reported(
        &format!("{f}let x = {{f(1)}}"),
        &[(
            "arg-count-mismatch",
            "f(1)",
            &["'f' needs an argument for `b`"],
        )],
    );
    reported(
        &format!("{f}let x = {{f(1, \"a\", 3)}}"),
        &[(
            "arg-count-mismatch",
            "f(1, \"a\", 3)",
            &["takes 2 arguments, `a` and `b`", "3 are given"],
        )],
    );
}
