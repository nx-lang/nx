//! A number with a unit leaves no trace: a program that writes `1.5s` or `12px` has the IR, the
//! generated code and the values of the program that writes the number or the case it means. The units
//! here are optional, so that the plain number can be written to compare with.

use crate::same_program::{self, images};
use crate::support::{eval_program_artifact, EvalResult};
use nx_api::ProgramArtifact;

const LIBRARY: &str = r#"
export type Length =
  | auto
  | px { value: float64 } units { px  in=96 }
  | percent { value: float64 } units { % }
type Track = | fr { value: float64 where > 0.0 } units { fr } | fixed { pixels: int32 } units { px }
export type Tracks = Track
export type Duration = float64 where finite && >= 0.0 optional units { ms  s=1000 }
type Hidden = float32 optional units { deg  turn=360 }
export let delay: Duration = 200
export let angle(): Hidden = { 90 }
export let turned: Hidden = {angle()}
type Opacity = float32 where in 0.0..=1.0 optional units { %=0.01 }
export type Box = { width: Length  delay: Duration = 0  opacity: Opacity = 1 }
export type Grid = { columns: Track+ }
export let wait(d: Duration = 1s): float64 = { d }
export let derived = {delay}
export let shown: Box = <Box width=1px delay=2s />
"#;

fn build(main: &str) -> ProgramArtifact {
    same_program::build(LIBRARY, main)
}

/// The messages of the errors a main module is reported for.
fn errors(main: &str) -> Vec<String> {
    same_program::errors(LIBRARY, main)
}

#[track_caller]
fn assert_same_program(suffixed: &str, plain: &str) {
    same_program::assert_same_program(LIBRARY, suffixed, plain);
}

#[test]
fn a_program_with_units_is_the_program_it_spells() {
    let all = "import { Length, Box, Grid, Duration, delay, turned, wait } from \"./lib/ui.nx\"\nlet yes: boolean = true\nlet rows: int+ = {1 2}\n";
    for (suffixed, plain) in [
        ("<Box width=12px />", "<Box width={<Length.px value=12 />} />"),
        ("<Box width=1.5in />", "<Box width={<Length.px value=144.0 />} />"),
        (
            "<Box width={if yes { 50% } else { 12px }} />",
            "<Box width={if yes { <Length.percent value=50 /> } else { <Length.px value=12 /> }} />",
        ),
        (
            "<Box width=auto delay=1.5s opacity=33.3% />",
            "<Box width=auto delay=1500.0 opacity=0.333 />",
        ),
        ("{delay + 1s + 50ms}", "{delay + 1000.0 + 50.0}"),
        ("{delay > 1s}", "{delay > 1000.0}"),
        ("{turned + 0.25turn}", "{turned + 90.0}"),
        ("{delay * 50%}", "{delay * 0.5}"),
        ("{<Box width=12px /> with { width=5% }}", "{<Box width={<Length.px value=12 />} /> with { width={<Length.percent value=5 />} }}"),
        ("{for r in rows { r * 5% }}", "{for r in rows { r * 0.05 }}"),
        ("{wait(2s)}", "{wait(2000)}"),
        ("<wait d=2s />", "<wait d=2000 />"),
    ] {
        assert_same_program(
            &format!("{all}let root() = {suffixed}"),
            &format!("{all}let root() = {plain}"),
        );
    }

    let declare = |wait: &str, tint: &str| {
        format!(
            "import {{ Duration }} from \"./lib/ui.nx\"\n\
             type Fade = {{ time: Duration = {wait}  to: Tint = {tint} }}\n\
             type Tint = float32 where in 0.0..=1.0 optional units {{ %=0.01 }}\n\
             let fade(time: Duration = {wait}): Fade = {{ <Fade time={{time}} /> }}\n\
             let root() = {{ fade() }}"
        )
    };
    assert_same_program(&declare("1.5s", "80%"), &declare("1500.0", "0.8"));
}

#[test]
fn an_imported_value_has_its_types_units_in_a_values_initializer() {
    let imports = "import { delay, shown } from \"./lib/ui.nx\"\n";
    let program = |later: &str, long: &str, field: &str| {
        format!(
            "{imports}let later: float64 = {{delay + {later}}}\nlet long: boolean = {{delay > {long}}}\n\
             let field: float64 = {{shown.delay + {field}}}\nlet root() = {{ later }}\n"
        )
    };
    assert_same_program(
        &program("1s", "1.5s", "50ms"),
        &program("1000.0", "1500.0", "50.0"),
    );
    // Its type is known there, so a wrong use of it is reported there too.
    let wrong = errors(&format!("{imports}let text: string = {{delay}}\n"));
    assert!(
        matches!(&wrong[..], [message] if message.contains("string")),
        "{wrong:?}"
    );
}

#[test]
fn a_value_declared_later_has_its_annotations_units() {
    let program = |later: &str, long: &str| {
        format!(
            "import {{ Duration }} from \"./lib/ui.nx\"\nlet long: boolean = {{later > {long}}}\n\
             let more: Duration = {{later + {long}}}\nlet later: Duration = {later}\n\
             let root() = {{ more }}\n"
        )
    };
    assert_same_program(&program("2s", "1s"), &program("2000.0", "1000.0"));
}

#[test]
fn a_value_without_an_annotation_has_its_inferred_types_units() {
    // `derived` is a library's, `delayed` is in this file, below its use.
    for (value, plain) in [
        ("boolean = {derived > 1s}", "boolean = {derived > 1000.0}"),
        ("float64 = {derived + 1s}", "float64 = {derived + 1000.0}"),
        ("float64 = {derived * 50%}", "float64 = {derived * 0.5}"),
    ] {
        let program = |value: &str| {
            format!("import {{ derived }} from \"./lib/ui.nx\"\nlet root(): {value}\n")
        };
        assert_same_program(&program(value), &program(plain));
        let program = |value: &str| {
            let value = value.replace("derived", "f()");
            format!(
                "import {{ delay }} from \"./lib/ui.nx\"\nlet root(): {value}\nlet f() = {{delay}}\n"
            )
        };
        assert_same_program(&program(value), &program(plain));
    }
    // A unit that the type doesn't have is the same error as beside an annotated value.
    for (import, value) in [("derived", "derived"), ("delay", "delay")] {
        let found = errors(&format!(
            "import {{ {import} }} from \"./lib/ui.nx\"\nlet r(): float64 = {{{value} + 50%}}\n"
        ));
        assert!(
            matches!(&found[..], [message] if message.contains("has no unit `%`")),
            "{value}: {found:?}"
        );
    }
}

#[test]
fn a_union_the_module_cannot_name_gives_its_cases() {
    // `Track` is private to the library, so no plain spelling of its case exists here.
    let source =
        "import { Grid } from \"./lib/ui.nx\"\nlet root() = <Grid columns={1fr 24px 0.5fr} />";
    let value = match eval_program_artifact(&build(source)) {
        EvalResult::Ok(value) => serde_json::to_value(&value).expect("json"),
        EvalResult::Err(diagnostics) => panic!("{diagnostics:?}"),
    };
    let columns = &value["columns"];
    assert_eq!(
        columns,
        &serde_json::json!([
            { "$type": "Track.fr", "value": 1.0 },
            { "$type": "Track.fixed", "pixels": 24 },
            { "$type": "Track.fr", "value": 0.5 },
        ]),
        "{value:#}"
    );

    // Through the exported alias, the case can be written, and is the same value.
    assert_same_program(
        "import { Grid, Tracks } from \"./lib/ui.nx\"\nlet root() = <Grid columns={2fr} />",
        "import { Grid, Tracks } from \"./lib/ui.nx\"\nlet root() = <Grid columns={<Tracks.fr value=2 />} />",
    );
}

#[test]
fn a_value_with_units_matches_plain_numbers() {
    let program = |second: &str, half: &str| {
        format!(
            "import {{ Duration }} from \"./lib/ui.nx\"\n\
             let named(d: Duration): string = {{ if d is {{ 1000 => \"second\" else => \"other\" }} }}\n\
             type Share = float32 where in 0.0..=1.0 optional units {{ %=0.01 }}\n\
             let part(p: Share): string = {{ if p is {{ 0.5 => \"half\" else => \"\" }} }}\n\
             let root() = {{ named({second}) + part({half}) }}\n"
        )
    };
    // Generated code does not support a match on a number, so this compares the IR.
    let suffixed = build(&program("1s", "50%"));
    assert!(images(&suffixed) == images(&build(&program("1000.0", "0.5"))));
    match eval_program_artifact(&suffixed) {
        EvalResult::Ok(value) => assert!(format!("{value:?}").contains("secondhalf"), "{value:?}"),
        EvalResult::Err(diagnostics) => panic!("{diagnostics:?}"),
    }
}

#[test]
fn a_range_of_an_alias_with_units_reads_its_bounds_by_it() {
    let clip =
        "type Seconds = float64 optional units { ms  s=1000 }\ntype Clip = { span: <Range T=Seconds/> }\n";
    assert_same_program(
        &format!("{clip}let root() = <Clip span={{0s..1.5s}} />"),
        &format!("{clip}let root() = <Clip span={{0.0..1500.0}} />"),
    );
    let bytes = "type Bytes = int optional units { B  KB=1024 }\ntype Pages = { at: <Range T=Bytes/> }\nlet pages: Pages = <Pages at={0B..2KB} />\n";
    assert_same_program(
        &format!("{bytes}let root() = {{for b in pages.at {{ if b == 1KB {{ b }} }}}}"),
        &format!("{bytes}let root() = {{for b in pages.at {{ if b == 1024 {{ b }} }}}}"),
    );
    // Beside a range, a range with a typed bound is read by the other's type, not by the bound's.
    let top = "let top: Bytes = 2KB\ntype Spare = { at?: <Range T=Bytes/> }\nlet spare: Spare = <Spare />\n";
    for (suffixed, plain) in [
        ("{pages.at == (0B..top)}", "{pages.at == (0..top)}"),
        ("{(0B..top) == pages.at}", "{(0..top) == pages.at}"),
        (
            "{(spare.at ?? (0B..top)) == (0B..2KB)}",
            "{(spare.at ?? (0..top)) == (0..2048)}",
        ),
    ] {
        assert_same_program(
            &format!("{bytes}{top}let root() = {suffixed}"),
            &format!("{bytes}{top}let root() = {plain}"),
        );
    }
}

#[test]
fn the_design_types_and_colors_take_units() {
    let imports =
        "import { Durations, LineHeight, Spacing, Opacity } from \"@nx/design\"\nimport \"@nx/color\" as c\n\
                   import \"@nx/graphics\" as g\nimport \"@nx/math\" as m\n\
                   type Box = { padding: Spacing  opacity: Opacity = 1 }\n\
                   let blue: c.Color = #3366ff\n\
                   type Text = { lineHeight: LineHeight }\n";
    for (suffixed, plain) in [
        (
            "<Durations fast=100ms normal=0.2s slow=300ms />",
            "<Durations fast=100.0ms normal=200.0ms slow=0.3s />",
        ),
        (
            "<Box padding=12px opacity=80% />",
            "<Box padding=12.0px opacity=0.8 />",
        ),
        ("{c.rgb(100%, 50%, 0%)}", "{c.rgb(255.0, 127.5, 0.0)}"),
        (
            "{c.rgba(100%, 50%, 0%, 25%)}",
            "{c.rgba(255.0, 127.5, 0.0, 0.25)}",
        ),
        ("{c.srgb(100%, 50%, 0%)}", "{c.srgb(1.0, 0.5, 0.0)}"),
        ("{c.hsl(120deg, 50%, 50%)}", "{c.hsl(120.0deg, 0.5, 0.5)}"),
        ("{c.hwb(-0.25turn, 0%, 20%)}", "{c.hwb(-90.0deg, 0.0, 0.2)}"),
        (
            "{c.rotateHue(blue, -90deg)}",
            "{c.rotateHue(blue, -0.25turn)}",
        ),
        ("{c.lighten(blue, 10%)}", "{c.lighten(blue, 0.1)}"),
        ("<Text lineHeight=150% />", "<Text lineHeight=1.5 />"),
        (
            "<g.GradientStop offset=50% color=#f00 />",
            "<g.GradientStop offset=0.5 color=#f00 />",
        ),
        ("{m.lerp(10, 20, 50%)}", "{m.lerp(10, 20, 0.5)}"),
        (
            "{c.oklch(70%, 50%, 1turn)}",
            "{c.oklch(0.7, 0.2, 360.0deg)}",
        ),
        ("{c.oklab(70%, -25%, 10%)}", "{c.oklab(0.7, -0.1, 0.04)}"),
        (
            "<c.Color.oklch l=70% c=50% h=0.5turn />",
            "<c.Color.oklch l=0.7 c=0.2 h=180.0deg />",
        ),
        (
            "<c.Color.oklab l=70% a=-50% b=100% />",
            "<c.Color.oklab l=0.7 a=-0.2 b=0.4 />",
        ),
    ] {
        assert_same_program(
            &format!("{imports}let root() = {suffixed}"),
            &format!("{imports}let root() = {plain}"),
        );
    }

    for (body, message) in [
        ("<Box padding=50% />", "`px`"),
        ("<g.Circle cx=50% cy=0 r=1 />", "has no unit `%`"),
        ("{m.sqrt(50%)}", "has no unit `%`"),
        ("<Box padding=1px opacity=150% />", "`150%` is 1.5"),
        ("<c.Color.oklch l=70% c=0.1 h=1turn />", "`1turn` is 360"),
        ("{c.hsl(50%, 0, 0)}", "`deg` and `turn`"),
    ] {
        let messages = errors(&format!("{imports}let root() = {body}"));
        assert!(
            messages.len() == 1 && messages[0].contains(message),
            "`{body}`: {messages:#?}"
        );
    }
}
