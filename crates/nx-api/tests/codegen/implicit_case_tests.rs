//! An implicit case leaves no trace: a program that writes `120` where a `Length` is expected has
//! the IR, the generated code and the values of the program that writes the case out.

use crate::same_program::{self, build, generated, images};
use crate::support::{eval_program_artifact, EvalResult};
use nx_codegen::CodegenOptions;

const LIBRARY: &str = r#"
export type Length =
  | auto
  | implicit px { value: float64 } units { px  in=96 }
  | percent { value: float64 } units { % }
export type Track =
  | implicit fixed { value: float64 where >= 0.0 }
  | fr { value: float64 where > 0.0 } units { fr }
export type Insets = | implicit all { value: Length } | none
export type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }
export type Hide = | implicit after { delay: Duration  note: string = "soon" } | never
export type Label = | implicit text { value: string } | none
export type Person = { 
  key id
  id: string
  name: string
}
export type Assignee = | implicit person { who: Person } | nobody
export type Box = { width: Length  height?: Length  padding: Insets = none }
export type Grid = { columns: Track+ }
export type Team = { members?: Assignee+ }
export component <Card width: Length = 80 content label?: Label /> = { <Box width={width} /> }
export let measured(at: Length = 120): Length = { at }
export let wide: Length = 640
export let size: float64 = 12.5
export let guess = 12
export environment scale: float64 = 1
"#;

const NAMES: &str = "import \"./lib/ui.nx\"\n\
                     let yes: boolean = true\nlet count: int = 3\nlet maybe: float64? = 5\n\
                     let sizes: float64+ = {80 120}\nlet none_yet: float64* = {}\n\
                     let ada: Person = <Person id=\"a\" name=\"Ada\" />\n";

#[track_caller]
fn assert_same_program(short: &str, long: &str) {
    same_program::assert_same_program(LIBRARY, short, long);
}

#[track_caller]
fn assert_same_root(short: &str, long: &str) {
    assert_same_program(
        &format!("{NAMES}let root() = {short}"),
        &format!("{NAMES}let root() = {long}"),
    );
}

fn errors(main: &str) -> Vec<String> {
    same_program::errors(LIBRARY, main)
}

#[test]
fn a_plain_value_is_the_case_it_stands_for() {
    for (short, long) in [
        ("<Box width=120 />", "<Box width=<Length.px value=120 /> />"),
        (
            "<Box width={120.5} />",
            "<Box width=<Length.px value=120.5 /> />",
        ),
        ("<Box width={-5} />", "<Box width=<Length.px value=-5 /> />"),
        (
            "<Box width={2 * 60} />",
            "<Box width=<Length.px value={2 * 60} /> />",
        ),
        (
            "<Box width={size} />",
            "<Box width=<Length.px value={size} /> />",
        ),
        (
            "<Box width={count * 2} />",
            "<Box width=<Length.px value={count * 2} /> />",
        ),
        (
            "<Box width={size * 50%} />",
            "<Box width=<Length.px value={size * 0.5} /> />",
        ),
        (
            "<Box width={wide} padding={wide} />",
            "<Box width={wide} padding=<Insets.all value={wide} /> />",
        ),
        (
            "<Box width=auto padding=20px />",
            "<Box width=auto padding=<Insets.all value=<Length.px value=20 /> /> />",
        ),
        (
            "<Box width=auto padding=5% />",
            "<Box width=auto padding=<Insets.all value=<Length.percent value=5 /> /> />",
        ),
        ("{measured(120)}", "{measured(<Length.px value=120 />)}"),
        (
            "<measured at={count} />",
            "<measured at=<Length.px value={count} /> />",
        ),
        (
            "{<Box width=auto /> with { width=12 }}",
            "{<Box width=auto /> with { width=<Length.px value=12 /> }}",
        ),
        (
            "<Card>{\"Save\"}</Card>",
            "<Card><Label.text value=\"Save\" /></Card>",
        ),
        (
            "<Card label=\"Save\" />",
            "<Card label=<Label.text value=\"Save\" /> />",
        ),
        (
            "<Team members={ada} />",
            "<Team members=<Assignee.person who={ada} /> />",
        ),
    ] {
        assert_same_root(short, long);
    }
    let hide = |value: &str| format!("{NAMES}let root(): Hide = {{ {value} }}");
    assert_same_program(&hide("1.5s"), &hide("<Hide.after delay=1.5s />"));
    assert_same_program(&hide("250"), &hide("<Hide.after delay=250 />"));
}

#[test]
fn each_branch_and_item_is_read_on_its_own() {
    for (short, long) in [
        (
            "<Box width={if yes { size } else { if yes { wide } else { 50% } }} />",
            "<Box width={if yes { <Length.px value={size} /> } else { if yes { wide } else { <Length.percent value=50 /> } }} />",
        ),
        (
            "<Box width={provide env.scale=2 { size }} />",
            "<Box width={provide env.scale=2 { <Length.px value={size} /> }} />",
        ),
        (
            "<Box width=1 height={if yes { 5 }} />",
            "<Box width=<Length.px value=1 /> height={if yes { <Length.px value=5 /> }} />",
        ),
        (
            "<Grid columns={80 1fr size} />",
            "<Grid columns={<Track.fixed value=80 /> <Track.fr value=1 /> <Track.fixed value={size} />} />",
        ),
        (
            "<Grid columns={if yes { 80 } else { 1fr 2 }} />",
            "<Grid columns={if yes { <Track.fixed value=80 /> } else { <Track.fr value=1 /> <Track.fixed value=2 /> }} />",
        ),
        (
            "<Grid columns={for n in sizes { n * 2 }} />",
            "<Grid columns={for n in sizes { <Track.fixed value={n * 2} /> }} />",
        ),
    ] {
        assert_same_root(short, long);
    }
}

#[test]
fn each_arm_of_a_match_is_read_on_its_own() {
    // Generated code does not support a match on a number, so this compares the IR.
    let root = |eighty: &str, half: &str| {
        let arms = format!("3 => {eighty} else => {half}");
        build(
            LIBRARY,
            &format!("{NAMES}let root() = <Box width={{if count is {{ {arms} }}}} />"),
        )
    };
    let short = root("80", "50%");
    let long = root("<Length.px value=80 />", "<Length.percent value=50 />");
    assert!(images(&short) == images(&long));
}

#[test]
fn a_sequence_is_read_item_by_item() {
    for (short, long) in [
        ("<Grid columns={sizes} />", "<Grid columns={for value in sizes { <Track.fixed value={value} /> }} />"),
        ("<Grid columns={sizes 1fr} />", "<Grid columns={(for value in sizes { <Track.fixed value={value} /> }) <Track.fr value=1 />} />"),
        ("<Box width=auto height={maybe} />", "<Box width=auto height={for value in maybe { <Length.px value={value} /> }} />"),
        ("<Box width={maybe ?? wide} />", "<Box width={(for value in maybe { <Length.px value={value} /> }) ?? wide} />"),
        ("<Grid columns={if yes { sizes } else { 1fr }} />", "<Grid columns={if yes { for value in sizes { <Track.fixed value={value} /> } } else { <Track.fr value=1 /> }} />"),
        ("<Team members={ada ada} />", "<Team members={<Assignee.person who={ada} /> <Assignee.person who={ada} />} />"),
    ] {
        let root = |body: &str| build(LIBRARY, &format!("{NAMES}let root() = {body}"));
        let (short_program, long_program) = (root(short), root(long));
        for options in [CodegenOptions::javascript(), CodegenOptions::typescript()] {
            let short_code: Vec<_> = generated(&short_program, &options)
                .into_values()
                .map(|code| code.replace("$value", "value"))
                .collect();
            let long_code: Vec<_> = generated(&long_program, &options).into_values().collect();
            assert_eq!(short_code, long_code, "`{short}`");
        }
        match (eval_program_artifact(&short_program), eval_program_artifact(&long_program)) {
            (EvalResult::Ok(short_value), EvalResult::Ok(long_value)) => {
                assert_eq!(short_value, long_value, "`{short}`");
            }
            (short_value, _) => panic!("`{short}`: {short_value:?}"),
        }
    }
}

#[test]
fn every_declared_type_reads_a_plain_value() {
    let program = |twelve: &str, size: &str, twenty: &str| {
        format!(
            "import {{ Length }} from \"./lib/ui.nx\"\n\
             environment gap: Length = {twelve}\n\
             type Pane = {{ size: float64 = 3  width: Length = {size} }}\n\
             type Look = | plain {{ size: float64 = 3  width: Length = {size} }}\n\
             let w: Length = {twelve}\n\
             let f(size: float64 = 2, at: Length = {twelve}): Length = {size}\n\
             component <Counter /> = {{ \n  state {{ w: Length = {twelve} }}\n  <Pane width={{w}} />\n}}\n\
             let read() = {{ env.gap }}\n\
             type Pair = {{ T:type  a: T  b: T }}\n\
             let provided() = {{ provide env.gap={twenty} {{ read() }} }}\n\
             let root() = {{ w f() f(4.0) read() provided() <Pane/> <Look.plain/> <Counter/>\n\
               <Pair T=Length a={{w}} b={twelve} /> }}"
        )
    };
    let case = |value: &str| format!("<Length.px value={value} />");
    assert_same_program(
        &program("12", "{size}", "20"),
        &program(&case("12"), &format!("{{{}}}", case("{size}")), &case("20")),
    );
}
