//! A value or function without a type has the type of its source wherever it is read: above or
//! below its declaration, in another file, and in a program that imports its library.

use crate::support::{eval_program_artifact, EvalResult};
use nx_api::{
    build_workspace_program_artifact, validate_workspace, LibraryRegistry, NxDiagnostic,
    NxLibraryModule, NxLibrarySource, NxWorkspace, NxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext,
};
use nx_codegen::{emit_nx_ir, NxIrEmitOptions};
use serde_json::{json, Value};
use std::path::Path;

const LIBRARY_ROOT: &str = "libraries/declared";

/// Declarations every case can use, the same from any file.
const TYPES: &str = r#"
export type Paint = | none | implicit color { color: Color }
export type Length = | auto | implicit px { value: float64 } | percent { value: float64 }
export type Duration = float64 units { ms s=1000 }
export type State = | on | off
export type P = { a: int  b: int = 7 }
export type Half = { x: float64 }
export type Palette = { red: Color }
export abstract component <UI />
export external component <Text extends UI t: string />
export external component <Box fill?: Paint width?: Length kid?: UI />
"#;

struct Files {
    name: &'static str,
    main: String,
    other: Option<String>,
    library: Option<String>,
}

/// `uses` with the exported declarations of `declared` above it, below it, in another file and in
/// a library.
fn arrangements(declared: &str, uses: &str) -> Vec<Files> {
    let import = |from: &str| format!("import \"@nx/color\"\nimport \"{from}\"\n{uses}\n");
    let file = |body: String| format!("import \"@nx/color\"\n{body}\n");
    vec![
        Files {
            name: "above",
            main: file(format!("{TYPES}{declared}\n{uses}")),
            other: None,
            library: None,
        },
        Files {
            name: "below",
            main: file(format!("{uses}\n{declared}\n{TYPES}")),
            other: None,
            library: None,
        },
        Files {
            name: "in another file",
            main: import("./declared.nx"),
            other: Some(file(format!("{TYPES}{declared}"))),
            library: None,
        },
        Files {
            name: "in a library",
            main: import("./libraries/declared"),
            other: None,
            library: Some(file(format!("{TYPES}{declared}"))),
        },
    ]
}

fn workspace(files: &[(&str, &str)]) -> NxWorkspace {
    let modules = files
        .iter()
        .map(|(identity, source)| {
            NxWorkspaceModule::from_source(*identity, *source).expect("workspace module")
        })
        .collect();
    NxWorkspace::new(modules).expect("workspace")
}

fn library_context(files: &[(&str, &str)]) -> ProgramBuildContext {
    let modules = files
        .iter()
        .map(|(path, source)| NxLibraryModule::new(*path, *source))
        .collect();
    let registry = LibraryRegistry::new();
    registry
        .load_libraries_from_sources(&[NxLibrarySource::new(LIBRARY_ROOT, modules)])
        .unwrap_or_else(|diagnostics| panic!("library: {diagnostics:#?}"));
    registry.build_context()
}

impl Files {
    fn workspace(&self) -> NxWorkspace {
        let mut files = vec![("main.nx", self.main.as_str())];
        files.extend(self.other.as_deref().map(|other| ("declared.nx", other)));
        workspace(&files)
    }

    fn context(&self) -> ProgramBuildContext {
        match &self.library {
            Some(library) => library_context(&[("declared.nx", library)]),
            None => ProgramBuildContext::empty(),
        }
    }

    fn errors(&self) -> Vec<String> {
        messages(&validate_workspace(&self.workspace(), &self.context()))
    }

    #[track_caller]
    fn build(&self) -> ProgramArtifact {
        build_workspace_program_artifact(&self.workspace(), "main.nx", &self.context())
            .unwrap_or_else(|diagnostics| panic!("{}: {}\n{diagnostics:#?}", self.name, self.main))
    }
}

fn messages(diagnostics: &[NxDiagnostic]) -> Vec<String> {
    let mut messages = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect::<Vec<_>>();
    messages.sort();
    messages
}

#[track_caller]
fn evaluate(artifact: &ProgramArtifact) -> Value {
    match eval_program_artifact(artifact) {
        EvalResult::Ok(value) => serde_json::to_value(&value).expect("json"),
        EvalResult::Err(diagnostics) => panic!("{diagnostics:#?}"),
    }
}

/// Checks that `uses` has exactly these errors, wherever `declared` is.
#[track_caller]
fn assert_errors(declared: &str, uses: &str, expected: &[&str]) {
    for files in arrangements(declared, uses) {
        let found = files.errors();
        assert_eq!(found, expected, "{} `{declared}`: `{uses}`", files.name);
    }
}

/// Checks that `root` of `uses` is accepted and has this value, wherever `declared` is.
#[track_caller]
fn assert_value(declared: &str, uses: &str, expected: Value) {
    for files in arrangements(declared, uses) {
        assert_eq!(files.errors(), Vec::<String>::new(), "{}", files.name);
        assert_eq!(
            evaluate(&files.build()),
            expected,
            "{} `{declared}`: `{uses}`",
            files.name
        );
    }
}

#[track_caller]
fn file_errors(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut found = validate_workspace(&workspace(files), &ProgramBuildContext::empty())
        .iter()
        .map(|diagnostic| {
            let file = diagnostic.labels[0].file.clone();
            (file, diagnostic.message.clone())
        })
        .collect::<Vec<_>>();
    let mut reversed = files.to_vec();
    reversed.reverse();
    let mut again = validate_workspace(&workspace(&reversed), &ProgramBuildContext::empty())
        .iter()
        .map(|diagnostic| {
            let file = diagnostic.labels[0].file.clone();
            (file, diagnostic.message.clone())
        })
        .collect::<Vec<_>>();
    found.sort();
    again.sort();
    assert_eq!(found, again, "the order of files changed the errors");
    found
}

#[test]
fn a_color_fits_a_paint() {
    assert_value(
        "export let red = #f00",
        "let root() = <Box fill={red} />",
        json!({
            "$type": "Box",
            "fill": {
                "$type": "Paint.color",
                "color": { "$type": "Color.srgb", "r": 1.0, "g": 0.0, "b": 0.0, "alpha": 1.0 },
            },
        }),
    );
}

#[test]
fn a_plain_number_fits_a_length() {
    for (declared, width) in [
        ("export let size = 12", "size"),
        ("export let size() = { 12 }", "size()"),
        ("export let size = 6", "size * 2"),
    ] {
        assert_value(
            declared,
            &format!("let root() = <Box width={{{width}}} />"),
            json!({ "$type": "Box", "width": { "$type": "Length.px", "value": 12.0 } }),
        );
    }
    assert_value(
        "export let half = <Length.percent value=50 />",
        "let root() = <Box width={half} />",
        json!({ "$type": "Box", "width": { "$type": "Length.percent", "value": 50.0 } }),
    );
}

#[test]
fn a_wrong_value_is_reported() {
    assert_errors(
        "export let title = \"hi\"",
        "let w: int = {title}",
        &["Initializer for value 'w' expects int, found string"],
    );
    assert_errors(
        "export let f() = { \"x\" }",
        "let a: int = { f() }\nlet g(): int = { f() }",
        &[
            "Initializer for value 'a' expects int, found string",
            "Return value for function 'g' expects int, found string",
        ],
    );
}

#[test]
fn operators_know_their_operands() {
    assert_value(
        "export let n = 5",
        "let label = {\"v\" + n}\nlet root() = { label }",
        json!("v5"),
    );
    // An integer division, as it is beside `let n: int = 5`.
    for declared in ["export let n = 5", "export let n: int = 5"] {
        assert_value(
            declared,
            "let h = {n / 2}\nlet half = <Half x={n / 2} />\nlet root() = { half.x + h }",
            json!(4.0),
        );
    }
}

#[test]
fn a_function_is_called_from_anywhere() {
    assert_value(
        "export let f() = { 1 }",
        "let a: int = { f() }\nlet g(): int = { f() }\nlet root() = { a + g() }",
        json!(2),
    );
    assert_value(
        "export let f() = { 2 }",
        "let v = { f() + 1 }\ntype R = { a: int = { f() } }\nlet r = <R />\n\
         let root() = { r.a + v }",
        json!(5),
    );
}

#[test]
fn an_import_alias_reaches_the_type() {
    let ui = "import \"@nx/color\"\nexport let red = #f00\nexport let size() = { 3 }\n";
    let main = |uses: &str| {
        format!("import \"@nx/color\"\nimport \"./ui.nx\" as q\nlet c: Color = {{q.red}}\n{uses}\n")
    };
    assert_eq!(
        file_errors(&[("main.nx", &main("let n: int = {q.size()}")), ("ui.nx", ui)]),
        []
    );
    assert_eq!(
        file_errors(&[
            (
                "main.nx",
                &main("let n: int = {q.red}\nlet s: string = {q.size()}")
            ),
            ("ui.nx", ui),
        ])
        .into_iter()
        .map(|(_, message)| message)
        .collect::<Vec<_>>(),
        [
            "Initializer for value 'n' expects int, found Color.srgb",
            "Initializer for value 's' expects string, found int",
        ]
    );
}

#[test]
fn a_function_is_called_as_an_element() {
    let title = "export let <Title/> = <Text t=\"x\" />";
    assert_value(
        title,
        "let root() = <Box kid=<Title/> />",
        json!({ "$type": "Box", "kid": { "$type": "Text", "t": "x" } }),
    );
    assert_errors(
        title,
        "let n: int = <Title/>",
        &["Initializer for value 'n' expects int, found Text"],
    );
}

#[test]
fn a_match_and_a_with_know_their_subject() {
    assert_value(
        "export let ready: boolean = true\n\
         export let s = {if ready { State.on } else { State.off }}\n\
         export let p = <P a=1 />",
        "let n = {if s is { on => 1 off => 2 }}\nlet q = {p with { a=3 }}\n\
         let root() = { q.a * 10 + n }",
        json!(31),
    );
}

#[test]
fn a_spread_knows_its_fields() {
    let widened = json!({
        "$type": "Box",
        "width": { "$type": "Length.px", "value": 12.0 },
    });
    for (declared, spread) in [
        ("export let look = <Box.Props.Update width=12 />", "...look"),
        (
            "export let look = {wide}\nexport let wide = <Box.Props.Update width=12 />",
            "...look",
        ),
        (
            "export let look(n: int) = { <Box.Props.Update width={n} /> }",
            "...{look(12)}",
        ),
        (
            "export type Theme = { box: Box.Props.Update }\n\
             export let theme = <Theme box=<Box.Props.Update width=12 /> />",
            "...theme.box",
        ),
        (
            "export type Look = { width: int }\nexport let look = <Look width=12 />",
            "...look",
        ),
        (
            "export type Look = { width: int }\nexport let look = {if true { <Look width=12 /> }}",
            "...look",
        ),
    ] {
        let uses = format!("let root() = <Box {spread} />");
        assert_value(declared, &uses, widened.clone());
    }
    // An element function without a result type passes its own props on.
    assert_value(
        "export let <Wide width?: Length /> = <Box ...props />",
        "let root() = <Wide width=12 />",
        widened,
    );
    let look = "export type Look = { width: int  t: string }\n\
                export let look = <Look width=12 t=\"a\" />";
    assert_errors(
        look,
        "let root() = <Box ...look />",
        &["`...look` holds `t`, but 'Box' has no such property"],
    );
    assert_errors(
        look,
        "let root() = <Text ...look />",
        &["`...look` holds `width`, but 'Text' has no such property"],
    );
    assert_errors(
        "export let look = \"wide\"",
        "let root() = <Box ...look />",
        &["A spread needs a record, whose fields it sets as properties; the value of `...look` is `string`"],
    );
}

#[test]
fn a_type_passes_through_declarations_and_files() {
    let a =
        |then: &str| format!("import \"./b.nx\"\nexport let x = {{y}}\nexport let w = 1\n{then}\n");
    let b = "import \"./a.nx\"\nexport let y = {z}\nexport let z = 3\nlet also: int = {x + w}\n";
    assert_eq!(
        file_errors(&[("a.nx", &a("let n: int = {x}")), ("b.nx", b)]),
        []
    );
    assert_eq!(
        file_errors(&[("a.nx", &a("let n: string = {x}")), ("b.nx", b)]),
        [(
            "a.nx".to_string(),
            "Initializer for value 'n' expects string, found int".to_string()
        )]
    );
}

#[test]
fn a_file_can_read_a_type_it_does_not_import() {
    let theme = "import \"@nx/color\"\n\
                 export type Palette = { red: Color }\n\
                 export type Shape = | circle { r: int } | square { side: int }\n\
                 export type Row = { key id id: string n: int }\n\
                 export let palette = <Palette red=#f00 />\n\
                 export let shape = <Shape.circle r=4 />\n\
                 export let shapes = { <Shape.circle r=1 /> <Shape.square side=2 /> }\n\
                 export let rows = { <Row id=\"a\" n=1 /> <Row id=\"b\" n=2 /> }\n";
    let main = |uses: &str| {
        format!("import {{ palette, shape, shapes, rows }} from \"./theme.nx\"\n{uses}\n")
    };
    let check = |uses: &str| {
        file_errors(&[("main.nx", &main(uses)), ("theme.nx", theme)])
            .into_iter()
            .map(|(_, message)| message)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        check(
            "let red = {palette.red}\nlet r: int = {shape.r}\nlet other = {palette with { red=#0f0 }}\n\
             let sides: int+ = {for s in shapes { if s is { circle => 0 square => 4 } }}\n\
             let ns: int* = {for row in rows { row.n }}"
        ),
        Vec::<String>::new()
    );
    let blue = check("let blue = {palette.blue}");
    assert!(
        matches!(&blue[..], [message] if message.contains("blue") && message.contains("Palette")),
        "{blue:?}"
    );
    // A declaration of this file with the same name is another type.
    assert_eq!(
        check("type Palette = { red: string }\nlet mine: Palette = {palette}").len(),
        1
    );
    assert_eq!(
        check("type Palette = { red: string }\nlet red: string = {palette.red}"),
        ["Initializer for value 'red' expects string, found Color"]
    );
}

#[test]
fn a_type_that_is_not_in_the_value_is_still_asked_for() {
    for value in ["let gap = 12px", "let mode = dark"] {
        let found = file_errors(&[("main.nx", value)]);
        assert_eq!(found.len(), 1, "{value}: {found:?}");
    }
}

#[test]
fn a_recursive_function_needs_a_result_type() {
    let fact = |result: &str| {
        format!("let fact(n: int){result} = {{ if n == 0 {{ 1 }} else {{ n * fact(n - 1) }} }}\n")
    };
    assert_eq!(
        file_errors(&[("main.nx", &fact(""))]),
        [(
            "main.nx".to_string(),
            "`fact` calls itself, so its result type can't be inferred; write one, as in \
             `let fact(…): Type = …`"
                .to_string()
        )]
    );
    assert_eq!(file_errors(&[("main.nx", &fact(": int"))]), []);

    let pair = |even: &str, odd: &str| {
        format!(
            "let even(n: int){even} = {{ if n == 0 {{ true }} else {{ odd(n - 1) }} }}\n\
             let odd(n: int){odd} = {{ if n == 0 {{ false }} else {{ even(n - 1) }} }}\n"
        )
    };
    let found = file_errors(&[("main.nx", &pair("", ""))]);
    assert!(
        matches!(&found[..], [(_, message)] if message.contains("`even` uses itself through `odd`")),
        "{found:?}"
    );
    assert_eq!(file_errors(&[("main.nx", &pair(": boolean", ""))]), []);
    assert_eq!(file_errors(&[("main.nx", &pair("", ": boolean"))]), []);
}

#[test]
fn values_that_read_each_other_are_reported_once() {
    let found = file_errors(&[("main.nx", "let a = {b}\nlet b = {a}\nlet c: int = {a}\n")]);
    assert!(
        matches!(&found[..], [(_, message)] if message.contains("`a` reads itself through `b`")),
        "{found:?}"
    );
    let typed = "let a: int = { if false { b } else { 1 } }\nlet b = {a}\nlet root() = { a }\n";
    let files = Files {
        name: "typed",
        main: typed.to_string(),
        other: None,
        library: None,
    };
    assert_eq!(files.errors(), Vec::<String>::new());
    assert_eq!(evaluate(&files.build()), json!(1));

    let found = file_errors(&[
        ("b.nx", "import \"./a.nx\"\nexport let b = {a}\n"),
        ("a.nx", "import \"./b.nx\"\nexport let a = {b}\n"),
        ("c.nx", "import \"./a.nx\"\nlet c: int = {a}\n"),
    ]);
    assert!(
        matches!(&found[..], [(file, message)] if file == "a.nx"
            && message.contains("`a` reads itself through `b` in 'b.nx'")),
        "{found:?}"
    );
}

#[test]
fn a_spread_reads_its_operand() {
    let types = "type P = { a: int  b: int = 7 }\n";
    let found = file_errors(&[(
        "main.nx",
        &format!("{types}let one = <P ...two />\nlet two = <P a=1 ...one />\n"),
    )]);
    assert!(
        matches!(&found[..], [(_, message)] if message.contains("`one` reads itself through `two`")),
        "{found:?}"
    );
    let found = file_errors(&[
        (
            "main.nx",
            &format!("import \"./a.nx\"\n{types}let one = <P a=1 ...x />\n"),
        ),
        ("a.nx", "export let x = {nope}\n"),
    ]);
    assert!(
        matches!(&found[..], [(file, _)] if file == "a.nx"),
        "{found:?}"
    );
}

#[test]
fn a_cycle_does_not_hide_another_mistake() {
    let found = file_errors(&[(
        "main.nx",
        "let fact(n: int) = { if n == nope { 1 } else { n * fact(n - 1) } }\n",
    )]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|(_, message)| message.contains("nope")));
    assert!(found.iter().any(|(_, message)| message.contains("itself")));
}

#[test]
fn a_component_is_not_on_a_cycle() {
    assert_eq!(
        file_errors(&[(
            "main.nx",
            "let dot = <Dot/>\ncomponent <Dot/> = { <b>{size}</b> }\n\
             let size = { width(dot) }\nlet width(d: Dot): int = { 1 }\n"
        )]),
        []
    );
}

#[test]
fn one_mistake_is_reported_once() {
    let main = format!(
        "import \"@nx/color\"\nimport \"./a.nx\"\n{TYPES}let box = <Box width={{x}} fill={{x}} />\n\
         let more = {{x}}\nlet long = {{x > 1s}}\nlet n: int = {{more}}\nlet m = {{y * 2}}\n\
         let k: string = {{m}}\nlet f() = {{x}}\nlet g: int = {{f()}}\n"
    );
    assert_eq!(
        file_errors(&[
            ("main.nx", &main),
            (
                "a.nx",
                "export let x = {nope}\nexport let y = {x + 1}\nexport let z: int = 3\n"
            ),
        ]),
        [(
            "a.nx".to_string(),
            "Undefined identifier 'nope'".to_string()
        )]
    );
}

#[test]
fn a_syntax_error_in_one_file_leaves_the_others_checked_together() {
    let found = file_errors(&[
        ("broken.nx", "let = \n"),
        ("a.nx", "export let x = \"a\"\n"),
        ("main.nx", "import \"./a.nx\"\nlet n: int = {x}\n"),
    ]);
    assert!(
        found.contains(&(
            "main.nx".to_string(),
            "Initializer for value 'n' expects int, found string".to_string()
        )),
        "{found:?}"
    );
}

/// What a library's files infer reaches importers, by where each type is declared.
#[test]
fn a_library_publishes_what_its_files_infer() {
    let context = library_context(&[
        (
            "a.nx",
            "export let chained = {other}\n\
             export let total() = { count() }\n\
             export let red = {theme.red}\n",
        ),
        (
            "b.nx",
            "import \"@nx/color\" as colors\n\
             type Theme = { red: colors.Color }\n\
             export let other = 3\n\
             export let count() = { 3 }\n\
             export let theme = <Theme red=#f00 />\n",
        ),
        ("c.nx", "export type Color = { wrong: string }\n"),
        (
            "d.nx",
            "export type Text = { t: string }\n\
             export let <Title/>: Text = <Text t=\"x\" />\n",
        ),
    ]);
    let check = |main: &str| {
        messages(&validate_workspace(
            &workspace(&[("main.nx", main)]),
            &context,
        ))
    };
    assert_eq!(
        check(
            "import \"@nx/color\"\n\
             import { chained, total, red } from \"./libraries/declared\"\n\
             let a: int = {chained}\nlet b: int = {total()}\nlet c: Color = {red}\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        check(
            "import { chained, total, red } from \"./libraries/declared\"\n\
             let a: string = {chained}\nlet b: string = {total()}\nlet c: string = {red}\n"
        ),
        [
            "Initializer for value 'a' expects string, found int",
            "Initializer for value 'b' expects string, found int",
            "Initializer for value 'c' expects string, found @nx/color/color.nx:Color",
        ]
    );
    for own in ["", "type Text = { t: string }\n"] {
        assert_eq!(
            check(&format!(
                "import {{ Title }} from \"./libraries/declared\"\n{own}let n: int = <Title/>\n"
            )),
            ["Initializer for value 'n' expects int, found Text"]
        );
    }
}

/// The type of an inherited property is the one its declaration wrote.
#[test]
fn an_inherited_property_has_the_type_of_its_declaration() {
    let base = "export type Pad = | none | some { n: int }\n\
                export abstract component <Base pad: Pad />\n\
                export abstract type Padded = { pad: Pad }\n";
    for mid in [
        "import \"./base.nx\" as q\n\
         export component <Panel extends q.Base /> = { <b pad={pad} /> }\n\
         export type Sheet extends q.Padded = { n: int = 1 }\n",
        "import { Base, Padded } from \"./base.nx\"\ntype Pad = float64\n\
         export component <Panel extends Base /> = { <b pad={pad} /> }\n\
         export type Sheet extends Padded = { n: int = 1 }\n",
    ] {
        for own in ["", "type Pad = float64\n"] {
            let main = |value: &str| {
                format!(
                    "import \"./mid.nx\" as m\nimport \"./base.nx\" as q\n{own}\
                     let a = <m.Panel pad={value} />\nlet b = <m.Sheet pad={value} />\n"
                )
            };
            let check = |value: &str| {
                file_errors(&[
                    ("main.nx", &main(value)),
                    ("mid.nx", mid),
                    ("base.nx", base),
                ])
            };
            assert_eq!(check("<q.Pad.some n=1 />"), [], "{own}{mid}");
            for wrong in ["\"x\"", "2.0"] {
                let found = check(wrong);
                assert_eq!(found.len(), 2, "{own}{mid}{wrong}: {found:?}");
                assert!(
                    found
                        .iter()
                        .all(|(_, message)| message.contains("expects Pad")),
                    "{found:?}"
                );
            }
        }
    }
}

/// The program of the `inferred-types` corpus entry has the IR it has with every type written,
/// apart from the declared types themselves.
#[test]
fn a_program_without_types_has_the_ir_of_one_with_them() {
    let corpus =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/ir-conformance/inferred-types");
    let read = |name: &str| std::fs::read_to_string(corpus.join(name)).expect("corpus source");
    let (main, theme) = (read("main.nx"), read("theme.nx"));
    let annotate = |source: &str, types: &[(&str, &str)]| {
        types.iter().fold(source.to_string(), |source, (from, ty)| {
            assert_eq!(source.matches(from).count(), 1, "{from}");
            source.replace(from, &format!("{}: {ty} =", from.trim_end_matches(" =")))
        })
    };
    let typed_main = annotate(
        &main,
        &[
            ("let scale =", "int"),
            ("let mode =", "string"),
            ("let count() =", "int"),
            ("let ratio =", "Sized"),
            ("let pick =", "<function/>: int"),
            ("let root() =", "string"),
            ("let palettes() =", "theme.Palette+"),
            ("let sizes() =", "float64+"),
            ("let steps() =", "int*"),
            ("let faded() =", "theme.Palette"),
            ("let same() =", "boolean"),
        ],
    );
    let typed_theme = annotate(
        &theme,
        &[
            ("let palette =", "Palette"),
            ("let base =", "Palette"),
            ("let half =", "float64"),
            ("let channels =", "int"),
            ("let faint =", "Swatch.Props.Update"),
            ("let labelled() =", "string"),
            ("amount: float64 = { half } /> =", "Palette"),
        ],
    );
    let explained = |main: &str, theme: &str| {
        let artifact = build_workspace_program_artifact(
            &workspace(&[("main.nx", main), ("theme.nx", theme)]),
            "main.nx",
            &ProgramBuildContext::empty(),
        )
        .unwrap_or_else(|diagnostics| panic!("{diagnostics:#?}"));
        let options = NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        };
        emit_nx_ir(&artifact, &options)
            .expect("nx ir")
            .iter()
            .map(|image| nx_ir::explain_nx_ir_image(&image.bytes).expect("explained"))
            .collect::<String>()
    };
    let inferred = explained(&main, &theme);
    let written = explained(&typed_main, &typed_theme);
    let without_types = |text: &str| {
        text.lines()
            .filter(|line| !line.contains("fingerprint"))
            .map(|line| {
                let after = if line.starts_with("value ") {
                    ": "
                } else {
                    "): "
                };
                match line.find(after) {
                    Some(at) if line.starts_with("value ") || line.starts_with("function ") => {
                        format!("{} =", line[..at + after.len()].trim_end_matches(": "))
                    }
                    _ => line.to_string(),
                }
            })
            .collect::<Vec<_>>()
    };
    assert!(written.contains("value scale: int =") && inferred.contains("value scale =\n"));
    assert_eq!(without_types(&inferred), without_types(&written));
}
