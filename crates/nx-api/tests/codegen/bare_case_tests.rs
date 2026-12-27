//! A case written as a bare name in braces leaves no trace: the program has the IR, the generated
//! code and the values of the one that names the case in full.

use crate::same_program::{self, errors};

const LIBRARY: &str = r#"
export type Align = start | end
export type Track = | auto | fr { value: float64 } units { fr }
export type Length = | auto | implicit px { value: float64 }
export abstract type Placed = { align: Align = {end} }
export type Box extends Placed = { width: Length = auto }
export type Grid = { columns: Track+ }
export component <Switch align: Align = {end} /> = { state { at: Align = {align} } <Box align={at} /> }
export let side(a?: Align): Align = { a ?? start }
export let shade: Align = {end}
export environment placed: Align = start
"#;

const NAMES: &str = "let yes: boolean = true\nlet none_yet(a?: Align): Align? = { a }\n";

#[track_caller]
fn assert_same_root(short: &str, long: &str) {
    let program = |import: &str, root: &str| format!("import {import}\n{NAMES}let root() = {root}");
    same_program::assert_same_program(
        LIBRARY,
        &program("\"./lib/ui.nx\"", short),
        &program("\"./lib/ui.nx\"", long),
    );
}

#[test]
fn a_bare_case_is_the_case_it_names() {
    for (short, long) in [
        ("<Box align={start} />", "<Box align={Align.start} />"),
        (
            "<Box align={if yes { start } else { end }} />",
            "<Box align={if yes { Align.start } else { Align.end }} />",
        ),
        (
            "<Box align={if { yes => start else => end }} />",
            "<Box align={if { yes => Align.start else => Align.end }} />",
        ),
        (
            "<Box align={if side() is { start => end end => start }} />",
            "<Box align={if side() is { start => Align.end end => Align.start }} />",
        ),
        (
            "<Box align={none_yet() ?? end} />",
            "<Box align={none_yet() ?? Align.end} />",
        ),
        (
            "<Grid columns={auto 1fr} />",
            "<Grid columns={Track.auto <Track.fr value=1 />} />",
        ),
        (
            "<Grid columns={auto for n in 1..=2 { auto } if yes { 2fr auto }} />",
            "<Grid columns={Track.auto for n in 1..=2 { Track.auto } \
             if yes { <Track.fr value=2 /> Track.auto }} />",
        ),
        (
            "<Box width={if yes { 120 } else { auto }} />",
            "<Box width={if yes { <Length.px value=120 /> } else { Length.auto }} />",
        ),
        ("{ side(end) }", "{ side(Align.end) }"),
        ("{ side() == start }", "{ side() == Align.start }"),
        ("{ end != side() }", "{ Align.end != side() }"),
        (
            "{ provide env.placed={end} { env.placed } }",
            "{ provide env.placed={Align.end} { env.placed } }",
        ),
        (
            "{ <Box /> with { align={start} } }",
            "{ <Box /> with { align={Align.start} } }",
        ),
        (
            "<Box if yes { align={start} } else { align={end} } />",
            "<Box if yes { align={Align.start} } else { align={Align.end} } />",
        ),
    ] {
        assert_same_root(short, long);
    }
}

#[test]
fn a_bare_case_needs_no_name_for_its_union() {
    let program = |import: &str, value: &str| {
        format!("import {import}\nlet root(yes: boolean = true) = {value}")
    };
    for (short_import, long_import, element, union) in [
        (
            "{ Box } from \"./lib/ui.nx\"",
            "{ Box, Align } from \"./lib/ui.nx\"",
            "Box",
            "Align",
        ),
        (
            "\"./lib/ui.nx\" as ui",
            "\"./lib/ui.nx\" as ui",
            "ui.Box",
            "ui.Align",
        ),
    ] {
        same_program::assert_same_program(
            LIBRARY,
            &program(
                short_import,
                &format!("<{element} align={{if yes {{ start }} else {{ end }}}} />"),
            ),
            &program(
                long_import,
                &format!(
                    "<{element} align={{if yes {{ {union}.start }} else {{ {union}.end }}}} />"
                ),
            ),
        );
    }
}

#[test]
fn an_import_with_the_name_wins_over_the_case() {
    let library = format!(
        "{}export let end: string = \"x\"\n",
        LIBRARY.replace("{end}", "end")
    );
    let source = |value: &str| {
        format!("import \"./lib/ui.nx\"\nlet root(yes: boolean = true) = <Box align={value} />")
    };
    let found = errors(&library, &source("{end}"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("`end` here is a value of type string")
            && found[0].contains("write `align=end`"),
        "{found:?}"
    );
    // The file has the union under another name, or not at all.
    let nested = "<Box align={if yes { end } else { start }} />";
    for (import, fix) in [
        (
            "{ Box, end, Align as Layout.Align } from \"./lib/ui.nx\"",
            "write `Layout.Align.end`",
        ),
        (
            "{ Box, end } from \"./lib/ui.nx\"",
            "'Align' has a case 'end' too",
        ),
    ] {
        let found = errors(
            &library,
            &format!("import {import}\nlet root(yes: boolean = true) = {nested}"),
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains(fix), "{found:?}");
    }
}
