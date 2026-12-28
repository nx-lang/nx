//! A record or a case constructed by position leaves no trace: the program has the IR, the
//! generated code and the values of the one that names the fields in an element.

use crate::same_program::{self, build, generated};
use nx_codegen::CodegenOptions;

const LIBRARY: &str = r##"
export type Point = (x: float64, y: float64)
export type Segment = (from: Point, to: Point)
export type Align = start | end
export type Length = | auto | implicit px(value: float64) | percent(value: float64) units { px in=96 }
export type Transform = | none | translate(x: float64 = 0, y: float64 = 0) | rotate(degrees: float64, about: Point = (0, 0))
export type Place = | implicit at(point: Point) | center
export type Stop = (offset: float32 where in 0.0..=1.0, align: Align, width: Length)
export type Option = (value: string, label: string, enabled: boolean = true, hint?: string)
export type Words = (title: string, content text?: string+)
export type Circle = (r: float64)
export type Shape = Circle(r: float64) | Square(s: float64)
export type Box = {
  at: Point = (0, 0)
  turn: Transform = rotate(0)
  points?: Point+
  line?: Segment
  transform?: Transform+
  place?: Place
  width?: Length
  stops?: Stop+
  shape?: Shape
}
export component <Mover from: Point = (1, 2) /> = { state { at: Point = {from} } <Box at={at} /> }
export let shift(p: Point, by: Point = (0, 0)): Point = {(p.x + by.x, p.y + by.y)}
export let corner(): Point = (0, 1)
export environment middle: Point = (0.5, 0.5)
"##;

const NAMES: &str = "let yes: boolean = true
let values: float64+ = {1 2}
let none_yet(p?: Point): Point? = { p }
let turned(t: Transform): Transform = { t }
";

#[track_caller]
fn assert_same_root(short: &str, long: &str) {
    let program = |root: &str| format!("import \"./lib/ui.nx\"\n{NAMES}let root() = {root}");
    same_program::assert_same_program(LIBRARY, &program(short), &program(long));
}

#[test]
fn a_construction_is_the_element_that_names_its_fields() {
    for (short, long) in [
        ("{Point(10, 20)}", "<Point x=10 y=20 />"),
        ("{Point(10, 20).x}", "{(<Point x=10 y=20 />).x}"),
        ("<Box at=(10, 20) />", "<Box at=<Point x=10 y=20 /> />"),
        ("<Box at={(10, 20)} />", "<Box at=<Point x=10 y=20 /> />"),
        (
            "<Box points={(0, 80) if yes { (25, 45) } else { (25, 70) } corner()} />",
            "<Box points={<Point x=0 y=80 /> if yes { <Point x=25 y=45 /> } else { <Point x=25 y=70 /> } corner()} />",
        ),
        (
            "<Box points={for v, i in values { (i * 25, v) }} />",
            "<Box points={for v, i in values { <Point x={i * 25} y={v} /> }} />",
        ),
        (
            "<Box line=((0, 0), (10, 20)) />",
            "<Box line=<Segment from=<Point x=0 y=0 /> to=<Point x=10 y=20 /> /> />",
        ),
        (
            "{shift((1, 2), (3, 4))}",
            "{shift(<Point x=1 y=2 />, <Point x=3 y=4 />)}",
        ),
        ("{shift((1, 2))}", "{shift(<Point x=1 y=2 />)}"),
        (
            "{shift(none_yet() ?? (0, 0))}",
            "{shift(none_yet() ?? <Point x=0 y=0 />)}",
        ),
        ("{corner() == (0, 1)}", "{corner() == <Point x=0 y=1 />}"),
        (
            "{Option(\"s\", \"Small\")}",
            "<Option value=\"s\" label=\"Small\" />",
        ),
        (
            "{Words(\"Title\", {\"a\" \"b\"})}",
            "<Words title=\"Title\" text={\"a\" \"b\"} />",
        ),
        (
            "<Box stops={(0, start, 2in) (1, {end}, 120) (0.5, start, auto)} />",
            "<Box stops={<Stop offset=0 align=start width=2in /> <Stop offset=1 align=end width=120 /> <Stop offset=0.5 align=start width=auto />} />",
        ),
        ("{ provide env.middle=(1, 2) { env.middle } }", "{ provide env.middle=<Point x=1 y=2 /> { env.middle } }"),
        ("{ <Box /> with { at=(1, 2) } }", "{ <Box /> with { at=<Point x=1 y=2 /> } }"),
        ("{ Point(1, 2) with { x=5 } }", "{ <Point x=1 y=2 /> with { x=5 } }"),
    ] {
        assert_same_root(short, long);
    }
}

#[test]
fn a_case_is_the_element_that_names_its_fields() {
    for (short, long) in [
        (
            "<Box transform={translate(10, 5) rotate(45) none} />",
            "<Box transform={<Transform.translate x=10 y=5 /> <Transform.rotate degrees=45 /> none} />",
        ),
        (
            "<Box transform=rotate(45, (1, 2)) />",
            "<Box transform=<Transform.rotate degrees=45 about=<Point x=1 y=2 /> /> />",
        ),
        ("{Transform.rotate(45)}", "<Transform.rotate degrees=45 />"),
        (
            "<Box transform={translate(10) translate()} />",
            "<Box transform={<Transform.translate x=10 /> <Transform.translate />} />",
        ),
        (
            "<Box transform={if yes { rotate(45) } else { none }} />",
            "<Box transform={if yes { <Transform.rotate degrees=45 /> } else { Transform.none }} />",
        ),
        (
            "{turned(rotate(45)) == rotate(45)}",
            "{turned(<Transform.rotate degrees=45 />) == <Transform.rotate degrees=45 />}",
        ),
        ("<Box width={px(120)} />", "<Box width=<Length.px value=120 /> />"),
        ("<Box width=120 />", "<Box width=<Length.px value=120 /> />"),
        (
            "<Box place=(10, 20) />",
            "<Box place=<Place.at point=<Point x=10 y=20 /> /> />",
        ),
        (
            "<Box place={if yes { (10, 20) } else { center }} />",
            "<Box place={if yes { <Place.at point=<Point x=10 y=20 /> /> } else { center }} />",
        ),
        (
            "<Box place=at((10, 20)) />",
            "<Box place=<Place.at point=<Point x=10 y=20 /> /> />",
        ),
        ("<Box shape={Circle(5)} />", "<Box shape=<Shape.Circle r=5 /> />"),
        ("{Circle(5)}", "<Circle r=5 />"),
    ] {
        assert_same_root(short, long);
    }
}

#[test]
fn a_declaration_is_the_one_in_braces() {
    let positional = "export type Point = (x: float64, y: float64 = 0)
export type Transform = | translate(x: float64 = 0, note?: string) | none
export type Words = (title: string, content text?: string+)";
    let braces = "export type Point = { x: float64  y: float64 = 0 }
export type Transform = | translate { x: float64 = 0  note?: string } | none
export type Words = { title: string  content text?: string+ }";
    let main = "import \"./lib/ui.nx\"\nlet root() = {<Point x=1 /> with { y=2 }}";
    let (positional, braces) = (build(positional, main), build(braces, main));
    // The main module names the library's fingerprint, so only the library's own image is equal.
    let library = |artifact| same_program::images(artifact).remove("lib/ui.nx");
    assert!(library(&positional).is_some() && library(&positional) == library(&braces));
    for options in [CodegenOptions::javascript(), CodegenOptions::typescript()] {
        assert_eq!(
            generated(&positional, &options),
            generated(&braces, &options)
        );
    }
}

#[test]
fn an_import_names_the_type() {
    let program = |import: &str, value: &str| format!("import {import}\nlet root() = {value}");
    for (import, name) in [
        (
            "{ Box, Point, Transform } from \"./lib/ui.nx\"",
            ["Point", "Transform"],
        ),
        ("\"./lib/ui.nx\" as ui", ["ui.Point", "ui.Transform"]),
        (
            "{ Point as G.Point, Transform as G.Transform } from \"./lib/ui.nx\"",
            ["G.Point", "G.Transform"],
        ),
    ] {
        let [point, transform] = name;
        same_program::assert_same_program(
            LIBRARY,
            &program(import, &format!("{{{point}(10, 20)}}")),
            &program(import, &format!("<{point} x=10 y=20 />")),
        );
        same_program::assert_same_program(
            LIBRARY,
            &program(import, &format!("{{{transform}.rotate(45)}}")),
            &program(import, &format!("<{transform}.rotate degrees=45 />")),
        );
    }
    // Where the place gives the type, it needs no import.
    let import = "{ Box, Point, Transform } from \"./lib/ui.nx\"";
    for (short, long) in [
        ("<Box at=(1, 2) />", "<Box at=<Point x=1 y=2 /> />"),
        (
            "<Box transform={rotate(45)} />",
            "<Box transform=<Transform.rotate degrees=45 /> />",
        ),
    ] {
        same_program::assert_same_program(
            LIBRARY,
            &program("{ Box } from \"./lib/ui.nx\"", short),
            &program(import, long).replace(
                "{ Box, Point, Transform }",
                if long.contains("Point") {
                    "{ Box, Point }"
                } else {
                    "{ Box, Transform }"
                },
            ),
        );
    }
}
