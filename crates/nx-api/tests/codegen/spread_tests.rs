//! A spread leaves no trace: a program that writes `...props` or `...look` has the IR, the
//! generated code and the values of the program that writes out what it sets.

use crate::same_program::{self, build};
use crate::support::{eval_program_artifact, EvalResult};

const LIBRARY: &str = r#"
export type Length = | auto | implicit px { value: float64 }
export abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />
export external component <Text extends UIElement text: string size: float64 = 14 />
export external component <Box extends UIElement
  padding: Length = 0
  level: int where >= 1 = 1
  note?: string
  content child?: UIElement
/>
export type Sizes = { padding: int opacity: int level: int }
export type Card = { name: string  padding: float64 = 1  tags?: string+ }
export type Tile = { name: string  padding: float64 = 2 }
"#;

const NAMES: &str = "import \"./lib/ui.nx\"\n";

#[track_caller]
fn assert_same_program(spread: &str, written: &str) {
    same_program::assert_same_program(
        LIBRARY,
        &format!("{NAMES}{spread}"),
        &format!("{NAMES}{written}"),
    );
}

#[track_caller]
fn evaluated(source: &str) -> EvalResult {
    eval_program_artifact(&build(LIBRARY, &format!("{NAMES}{source}")))
}

/// Checks that `root()` gives the same value with a spread as with `written`.
#[track_caller]
fn assert_same_value(names: &str, spread: &str, written: &str) {
    let value = |root: &str| match evaluated(&format!("{names}\nlet root() = {root}")) {
        EvalResult::Ok(value) => value,
        EvalResult::Err(diagnostics) => panic!("`{root}`: {diagnostics:?}"),
    };
    assert_eq!(value(spread), value(written), "`{spread}`");
}

#[test]
fn props_are_passed_on_as_if_written() {
    let tag = |box_: &str| {
        format!(
            "component <Tag extends UIElement label: string /> = \
             {{ {box_}<Text text={{label}} /></Box> }}\n\
             let root() = <Tag label=\"New\" grow=2 />"
        )
    };
    assert_same_program(
        &tag("<Box ...props>"),
        &tag("<Box opacity={opacity} grow={grow}>"),
    );
    assert_same_program(
        &tag("<Box ...props opacity={opacity * 0.5}>"),
        &tag("<Box grow={grow} opacity={opacity * 0.5}>"),
    );
}

#[test]
fn a_record_sets_the_properties_of_its_fields() {
    let root = |tile: &str| {
        format!(
            "let card(card: Card): Tile = {{ {tile} }}\n\
             let root() = {{ card(<Card name=\"a\" padding=3 />) }}"
        )
    };
    assert_same_program(
        "type Named = { name: string }\nlet of(named: Named): Card = { <Card ...named padding=3 /> }\n\
         let root() = { of(<Named name=\"a\" />) }",
        "type Named = { name: string }\nlet of(named: Named): Card = { <Card name={named.name} padding=3 /> }\n\
         let root() = { of(<Named name=\"a\" />) }",
    );
    assert_same_program(
        &root("<Tile name={card.name} padding={card.padding} />"),
        &root("<Tile name={card.name} padding={card.padding} />"),
    );
}

#[test]
fn a_field_converts_as_a_written_value_does() {
    let box_ = |entries: &str| {
        format!(
            "let sized(sizes: Sizes) = <Box {entries} />\n\
             let root() = {{ sized(<Sizes padding=3 opacity=1 level=2 />) }}"
        )
    };
    assert_same_program(
        &box_("...sizes"),
        &box_("padding={sizes.padding} opacity={sizes.opacity} level={sizes.level}"),
    );
    let failed = |entries: &str| match evaluated(&format!(
        "let sized(sizes: Sizes) = <Box {entries} />\n\
         let root() = {{ sized(<Sizes padding=3 opacity=1 level=0 />) }}"
    )) {
        EvalResult::Ok(value) => panic!("expected a failed constraint, got: {value:?}"),
        EvalResult::Err(diagnostics) => diagnostics[0].message.clone(),
    };
    assert_eq!(
        failed("...sizes"),
        failed("padding={sizes.padding} opacity={sizes.opacity} level={sizes.level}")
    );
}

#[test]
fn an_update_record_sets_what_it_holds() {
    let update = |entries: &str| {
        format!(
            "let boxed(changes: Tile.Update): Pads = {{ <Pads {entries} /> }}\n\
             type Pads = {{ name: string = \"d\"  padding: float64 = 9 }}\n\
             let root() = {{ boxed(<Tile.Update padding=3 />) boxed(<Tile.Update />) }}"
        )
    };
    assert_same_program(
        &update("...changes"),
        &update(
            "if changes.name? { name={changes.name} } \
             if changes.padding? { padding={changes.padding} }",
        ),
    );
}

/// What each spread that evaluates something once stands for, as the value it gives.
#[test]
fn an_operand_in_braces_is_evaluated_once_where_it_applies() {
    let names = "type Look = { padding: float64  note?: string }\n\
                 let look(by: int): Look = { <Look padding={4 / by} /> }\n\
                 let maybe(yes: boolean): Look? = { if yes { look(2) } }\n\
                 type Out = { padding: float64 = 1  note?: string  tone: string = \"t\" }\n\
                 let out(on: boolean, by: int): Out+ = {\n\
                   <Out if on { ...{look(by)} } />\n\
                   <Out if on { tone=\"x\" } else { ...{look(1)} } />\n\
                   <Out padding=8 ...{maybe(on)} />\n\
                   <Out if by is { 0 => ...{look(1)} 1 => ...{look(2)} else => padding=7 } />\n\
                 }";
    assert_same_value(
        names,
        "{ out(false, 0) out(true, 1) }",
        "{ <Out /> <Out padding=4 /> <Out padding=8 /> <Out padding=4 /> \
           <Out padding=4 /> <Out tone=\"x\" /> <Out padding=2 /> <Out padding=2 /> }",
    );
}

#[test]
fn an_update_record_clears_what_it_holds_empty() {
    let names = "type Pad = { padding: float64  note?: string  tags?: string+ }\n\
                 let pad(changes: Pad.Update): Pad = \
                 { <Pad note=\"a\" tags={\"x\" \"y\"} ...changes padding=1 /> }\n\
                 let maybe(changes?: Pad.Update): Pad = { <Pad note=\"a\" padding=1 ...changes /> }\n\
                 let patch(changes: Pad.Update): Pad.Update = { <Pad.Update ...changes padding=1 /> }";
    assert_same_value(
        names,
        "{ pad(<Pad.Update />) pad(<Pad.Update note={} />) \
           pad(<Pad.Update note=\"b\" tags={\"z\"} padding=5 />) \
           maybe() maybe(<Pad.Update padding=5 note={} />) }",
        "{ <Pad note=\"a\" tags={\"x\" \"y\"} padding=1 /> <Pad tags={\"x\" \"y\"} padding=1 /> \
           <Pad note=\"b\" tags={\"z\"} padding=1 /> <Pad note=\"a\" padding=1 /> <Pad padding=5 /> }",
    );
    assert_same_value(
        names,
        "{ patch(<Pad.Update note={} />) patch(<Pad.Update padding=3 />) }",
        "{ <Pad.Update note={} padding=1 /> <Pad.Update padding=1 /> }",
    );
}

#[test]
fn props_is_a_value_and_reads_past_what_hides_a_prop() {
    let names = "let <Marks n: int note: string = \"n\" /> = {\n\
                   for n in both() { <Mark ...props own={n} also={props.n} /> }\n\
                 }\n\
                 type Mark = { n: int  own: int  also: int }\n\
                 let <Whole n: int /> = { same(props) }\n\
                 let same(p: Whole.Props): int = { p.n }\n\
                 let both(): int+ = {5 6}\n\
                 let <With n: int /> = { <Mark ...{props with { n=9 }} own=1 also=2 /> }";
    assert_same_value(
        names,
        "{ <Marks n=1 /> <With n=1 /> }",
        "{ <Mark n=1 own=5 also=1 /> <Mark n=1 own=6 also=1 /> <Mark n=9 own=1 also=2 /> }",
    );
    assert_same_value(names, "<Whole n=4 />", "{4}");
}

#[test]
fn a_prop_read_from_props_is_the_prop() {
    let tag = |label: &str, titled: &str| {
        format!(
            "component <Tag extends UIElement label: string tone: string = \"t\" /> = {{\n\
               state {{ title: string = {{{label}}} }}\n\
               <Box grow={{grow}} opacity={{opacity}}><Text text={{{label} + title + {titled}}} /></Box>\n\
             }}\n\
             let titled(p: Tag.Props): string = {{ p.label }}\n\
             let root() = <Tag label=\"New\" />"
        )
    };
    assert_same_program(
        &tag("props.label", "titled(props)"),
        &tag(
            "label",
            "titled(<Tag.Props opacity={opacity} grow={grow} label={label} tone={tone} />)",
        ),
    );
    // A handler captures the prop that it reads, and no other. Generated code has no handlers, so
    // only the images are compared.
    let press = |label: &str| {
        let main = format!(
            "{NAMES}\
             external component <Press extends UIElement emits {{ Pressed {{ at: int }} }} />\n\
             component <Tag extends UIElement label: string /> = {{\n\
               state {{ title: string = \"\" }}\n\
               <Press ...props onPressed=<Tag.State.Update title={{{label}}} /> />\n\
             }}\n\
             let root() = <Tag label=\"New\" />"
        );
        same_program::images(&build(LIBRARY, &main))
    };
    assert!(press("props.label") == press("label"));
}

#[test]
fn a_module_can_use_only_the_update_record_of_props() {
    for (declared, name) in [
        ("external component <Local fontSize: int = 1 />", "Local"),
        (
            "component <Local fontSize: int = 1 /> = { <p>{fontSize}</p> }",
            "Local",
        ),
        ("abstract component <Local fontSize: int = 1 />", "Local"),
        (
            "let <Local fontSize: int = 1 /> = <p>{fontSize}</p>",
            "Local",
        ),
        ("", "Text"),
    ] {
        let field = if name == "Text" { "size" } else { "fontSize" };
        let root = format!("{declared}\nlet root() = <{name}.Props.Update {field}=3 />");
        match evaluated(&root) {
            EvalResult::Ok(value) => assert!(
                format!("{value:?}").contains(&format!("{name}.Props.Update")),
                "{value:?}"
            ),
            EvalResult::Err(diagnostics) => panic!("`{root}`: {diagnostics:?}"),
        }
    }
}

#[test]
fn an_operand_sees_its_elements_environment() {
    assert_same_value(
        "environment size: int = 1\nenvironment tile: Tile = <Tile name=\"d\" />\n\
         let look(n: int): Card = { <Card name={\"n\" + n} padding={n} /> }\n\
         type Out = { name: string  padding: float64 = 2  tags?: string+ }",
        "{ <Out env.size=5 ...{look(env.size)} /> \
           <Out env.tile=<Tile name=\"e\" /> ...env.tile /> <Out ...env.tile name=\"o\" /> }",
        "{ <Out name=\"n5\" padding=5 /> <Out name=\"e\" /> <Out name=\"o\" /> }",
    );
}

#[test]
fn an_untyped_value_of_another_module_is_reported() {
    let library = "export external component <Box padding: int = 0 note?: string />\n\
                   export let look = <Box.Props.Update note=\"card\" />\n\
                   export let typed: Box.Props.Update = <Box.Props.Update note=\"card\" />";
    let root = |spread: &str| {
        let main = format!("import \"./lib/ui.nx\"\nlet root(): object = {{ <Box {spread} /> }}");
        same_program::errors(library, &main)
    };
    assert_eq!(
        root("...look"),
        [
            "Nothing says which properties `...look` sets: the type of its value is not known here; \
          add a type annotation where it is declared"
        ]
    );
    assert!(root("...typed").is_empty());
}
