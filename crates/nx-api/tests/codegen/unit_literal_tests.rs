//! A number with a unit leaves no trace: a program that writes `1.5s` or `12px` has the IR, the
//! generated code and the values of the program that writes the number or the case it means.

use crate::support::{eval_program_artifact, EvalResult};
use nx_api::{
    build_workspace_program_artifact, NxWorkspace, NxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext,
};
use nx_codegen::{emit_nx_ir, emit_program, CodegenOptions, NxIrEmitOptions};
use std::collections::BTreeMap;

const LIBRARY: &str = r#"
export type Length =
  | auto
  | px { value: float64 } units { px  in=96 }
  | percent { value: float64 } units { % }
type Track = | fr { value: float64 where > 0.0 } units { fr } | fixed { pixels: int32 } units { px }
export type Tracks = Track
export type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }
type Hidden = float32 units { deg  turn=360 }
export let delay: Duration = 200
export let angle(): Hidden = { 90 }
export let turned: Hidden = {angle()}
export type Box = { width: Length  delay: Duration = 0  opacity: float32 where in 0.0..=1.0 = 1 }
export type Grid = { columns: Track+ }
export let wait(d: Duration = 1s): float64 = { d }
export let derived = {delay}
export let shown: Box = <Box width=1px delay=2s />
"#;

fn build(main: &str) -> ProgramArtifact {
    let modules = [("lib/ui.nx", LIBRARY), ("main.nx", main)]
        .into_iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(identity, source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("`{main}`: {diagnostics:#?}"));
    assert!(
        artifact.diagnostics.is_empty(),
        "`{main}`: {:#?}",
        artifact.diagnostics
    );
    artifact
}

/// The messages of the errors a main module is reported for.
fn errors(main: &str) -> Vec<String> {
    let modules = [("lib/ui.nx", LIBRARY), ("main.nx", main)]
        .into_iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(identity, source).expect("workspace module")
        })
        .collect::<Vec<_>>();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let program =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty());
    match program {
        Ok(artifact) => (artifact.diagnostics.iter())
            .map(|diagnostic| diagnostic.message().to_string())
            .collect(),
        Err(diagnostics) => diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect(),
    }
}

/// Every module's image without its debug section, with the fingerprint, a hash of the source
/// text, blanked.
fn images(artifact: &ProgramArtifact) -> BTreeMap<String, Vec<u8>> {
    let options = NxIrEmitOptions {
        modules: Some(Vec::new()),
        debug: false,
    };
    emit_nx_ir(artifact, &options)
        .expect("nx ir")
        .into_iter()
        .map(|image| {
            let fingerprint = image.metadata.fingerprint.to_le_bytes();
            let mut bytes = image.bytes;
            let at = bytes
                .windows(fingerprint.len())
                .position(|window| window == fingerprint)
                .expect("the image holds its fingerprint");
            bytes[at..at + fingerprint.len()].fill(0);
            (image.identity, bytes)
        })
        .collect()
}

fn generated(artifact: &ProgramArtifact, options: &CodegenOptions) -> BTreeMap<String, String> {
    emit_program(artifact, options)
        .expect("generated code")
        .files
        .into_iter()
        .map(|file| {
            // Each file names the program's fingerprint, a hash of the source text.
            let code = file
                .content
                .lines()
                .filter(|line| !line.starts_with("// nx-fingerprint:"))
                .collect::<Vec<_>>()
                .join("\n");
            (file.relative_path.to_string_lossy().into_owned(), code)
        })
        .collect()
}

#[track_caller]
fn assert_same_program(suffixed: &str, plain: &str) {
    let (with_units, without) = (build(suffixed), build(plain));
    assert!(
        images(&with_units) == images(&without),
        "`{suffixed}` and `{plain}` have different IR"
    );
    for options in [CodegenOptions::javascript(), CodegenOptions::typescript()] {
        assert_eq!(
            generated(&with_units, &options),
            generated(&without, &options),
            "`{suffixed}`"
        );
    }
    let evaluate = |artifact: &ProgramArtifact| match eval_program_artifact(artifact) {
        EvalResult::Ok(value) => value,
        EvalResult::Err(diagnostics) => panic!("`{suffixed}`: {diagnostics:?}"),
    };
    assert_eq!(evaluate(&with_units), evaluate(&without), "`{suffixed}`");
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
             type Fade = {{ time: Duration = {wait}  to: float32 where in 0.0..=1.0 = {tint} }}\n\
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
fn a_unit_beside_a_value_of_unknown_type_asks_for_an_annotation() {
    for value in [
        "boolean = {derived > 1s}",
        "float64 = {derived + 1s}",
        "float64 = {derived + 50%}",
    ] {
        let found = errors(&format!(
            "import {{ derived }} from \"./lib/ui.nx\"\nlet r(): {value}\n"
        ));
        assert!(
            matches!(&found[..], [message] if message.contains("add a type annotation")),
            "{value}: {found:?}"
        );
    }
    // A function's result is not known either until the function is inferred.
    for value in [
        "boolean = {f() > 1s}",
        "float64 = {f() + 1s}",
        "float64 = {f() + 50%}",
    ] {
        let found = errors(&format!(
            "import {{ delay }} from \"./lib/ui.nx\"\nlet r(): {value}\nlet f() = {{delay}}\n"
        ));
        assert!(
            matches!(&found[..], [message] if message.contains("add a type annotation")),
            "{value}: {found:?}"
        );
    }
    // A site that has the units, and an operator that takes a fraction, need nothing more.
    assert_eq!(
        errors(
            "import { Duration, derived } from \"./lib/ui.nx\"\n\
             let r(): Duration = {derived + 1s}\nlet s(): float64 = {derived * 50%}\n"
        ),
        Vec::<String>::new()
    );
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
             let part(p: float32 where in 0.0..=1.0): string = {{ if p is {{ 0.5 => \"half\" else => \"\" }} }}\n\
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
        "type Seconds = float64 units { ms  s=1000 }\ntype Clip = { span: <Range T=Seconds/> }\n";
    assert_same_program(
        &format!("{clip}let root() = <Clip span={{0s..1.5s}} />"),
        &format!("{clip}let root() = <Clip span={{0.0..1500.0}} />"),
    );
    let bytes = "type Bytes = int units { B  KB=1024 }\ntype Pages = { at: <Range T=Bytes/> }\nlet pages: Pages = <Pages at={0B..2KB} />\n";
    assert_same_program(
        &format!("{bytes}let root() = {{for b in pages.at {{ if b == 1KB {{ b }} }}}}"),
        &format!("{bytes}let root() = {{for b in pages.at {{ if b == 1024 {{ b }} }}}}"),
    );
}

#[test]
fn the_design_types_and_colors_take_units() {
    let imports =
        "import { Durations, Spacing, Opacity } from \"@nx/design\"\nimport \"@nx/color\" as c\n\
                   type Box = { padding: Spacing  opacity: Opacity = 1 }\n\
                   let blue: c.Color = #3366ff\n";
    for (suffixed, plain) in [
        (
            "<Durations fast=100ms normal=0.2s slow=300 />",
            "<Durations fast=100.0 normal=200.0 slow=300 />",
        ),
        (
            "<Box padding=12px opacity=80% />",
            "<Box padding=12.0 opacity=0.8 />",
        ),
        ("{c.rgb(100%, 50%, 0%)}", "{c.rgb(255.0, 127.5, 0.0)}"),
        (
            "{c.rgba(100%, 50%, 0%, 25%)}",
            "{c.rgba(255.0, 127.5, 0.0, 0.25)}",
        ),
        ("{c.srgb(100%, 50%, 0%)}", "{c.srgb(1.0, 0.5, 0.0)}"),
        ("{c.hsl(120deg, 50%, 50%)}", "{c.hsl(120.0, 0.5, 0.5)}"),
        ("{c.hwb(-0.25turn, 0%, 20%)}", "{c.hwb(-90.0, 0.0, 0.2)}"),
        ("{c.rotateHue(blue, -90deg)}", "{c.rotateHue(blue, -90.0)}"),
        ("{c.oklch(70%, 50%, 1turn)}", "{c.oklch(0.7, 0.2, 360.0)}"),
        ("{c.oklab(70%, -25%, 10%)}", "{c.oklab(0.7, -0.1, 0.04)}"),
        (
            "<c.Color.oklch l=70% c=50% h=0.5turn />",
            "<c.Color.oklch l=0.7 c=0.2 h=180.0 />",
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
