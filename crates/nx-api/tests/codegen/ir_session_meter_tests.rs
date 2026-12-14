//! The meter report of the `metered` build against NX source: which site each event is counted
//! at, and that the counts are the same on every run.

use crate::ir_runtime_tests::program;
use nx_ir_runtime::{
    Environment, Event, MeterReport, Program, Session, SessionOptions, SiteCount, SiteKind,
};
use nx_value::NxValue;
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use std::collections::BTreeMap;

struct Run {
    session: Session,
    mirror: HostMirror,
}

impl Run {
    fn start(program: &Program, root: &str, arguments: &[(&str, NxValue)]) -> Run {
        let arguments: BTreeMap<String, NxValue> = arguments
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect();
        let (session, batch) = Session::start(
            program,
            root,
            &arguments,
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the session starts");
        let mut mirror = HostMirror::new();
        mirror.apply(&batch).expect("the mirror applies the build");
        Run { session, mirror }
    }

    /// Taps the `index`th handler of the output with an action of no fields, and flushes.
    fn tap(&mut self, index: usize) {
        let (token, action) = self.mirror.handlers()[index];
        let action = HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        let bytes = encode_dispatch(
            self.session.epoch(),
            self.session.next_dispatch_sequence(),
            &[(token, action)],
        )
        .expect("a dispatch batch");
        self.session.dispatch(&bytes).expect("the dispatch runs");
        if let Some(batch) = self.session.flush().expect("the flush succeeds") {
            self.mirror.apply(&batch).expect("the mirror applies it");
        }
    }

    fn report(&mut self) -> MeterReport {
        self.session.take_meter_report()
    }
}

/// The counts of one kind of event, by site, with times left out.
fn counts(report: &MeterReport, event: Event) -> Vec<&SiteCount> {
    report
        .sites
        .iter()
        .filter(|line| line.event == event)
        .collect()
}

fn total(report: &MeterReport, event: Event) -> u64 {
    counts(report, event).iter().map(|line| line.count).sum()
}

#[test]
fn a_component_body_that_is_an_if_has_a_node_site() {
    let program = program(
        r#"external component <Panel />
           external component <Button label:string emits { Tapped { } } />
           component <Gate open:boolean /> = { if open { <Panel /> } }
           component <Page /> = {
             state { open:boolean = false }
             <div><Button label="Open" onTapped=<State.Update open={open == false} /> /><Gate open={open} /></div>
           }"#,
    );
    let mut run = Run::start(&program, "Page", &[]);
    run.report();
    run.tap(0);
    let report = run.report();
    let nodes: Vec<&SiteCount> = counts(&report, Event::HoleRun)
        .into_iter()
        .filter(|line| line.kind == SiteKind::Node)
        .collect();
    assert_eq!(nodes.len(), 1, "{report:?}");
    assert_eq!(nodes[0].count, 1);
    assert_eq!(nodes[0].module, "main.nx");
    // The branch it switched to is one instantiation, and the tap one handler run at `Page`.
    assert_eq!(total(&report, Event::Instantiation), 1);
    let handlers = counts(&report, Event::HandlerRun);
    assert_eq!(handlers.len(), 1);
    assert_eq!(handlers[0].kind, SiteKind::Component);
    assert_eq!(handlers[0].name.as_deref(), Some("Page"));
}

#[test]
fn deferred_markup_is_charged_where_it_is_made_and_where_it_is_placed() {
    let program = program(
        r#"environment mode: string = "light"
           let provided() = { provide env.mode="dark" { <p>{env.mode}</p> } }"#,
    );
    let rendered = program
        .render_once_reported(
            "provided",
            &BTreeMap::new(),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the root renders");
    assert_eq!(rendered.fuel, 5);
    let report = &rendered.report;
    // The root's body, the override's value and the `envContent` node, each at its node's site,
    // then the `p`'s instantiation and its hole.
    let runs = counts(report, Event::HoleRun);
    let kinds: Vec<SiteKind> = runs.iter().map(|line| line.kind).collect();
    assert_eq!(
        kinds,
        [
            SiteKind::Hole,
            SiteKind::Node,
            SiteKind::Node,
            SiteKind::Node
        ],
        "{report:?}"
    );
    assert_eq!(total(report, Event::HoleRun), 4);
    assert_eq!(total(report, Event::Instantiation), 1);
    assert_eq!(report.flushes.len(), 1);
    assert!(report.flushes[0].ops > 0 && report.flushes[0].cells > 0);
}

const ROWS: &str = include_str!("../../../../specs/ir-conformance/rows/main.nx");

/// The rows page with 1,000 rows, over a selection that moves from one row to another: one run
/// of each row's `selected` prop hole, two `class` holes, the handlers of the row that was
/// picked and of the page that bound its emit, and nothing instantiated.
#[test]
fn selecting_a_row_is_counted_in_template_terms() {
    let program = program(ROWS);
    let mut run = Run::start(&program, "Page", &[("count", NxValue::Int(1_000))]);
    // The page's five commands come first; a row's command follows.
    run.tap(5 + 2);
    run.report();
    run.tap(5 + 7);
    let report = run.report();
    assert_eq!(total(&report, Event::Instantiation), 0, "{report:?}");
    assert_eq!(total(&report, Event::Component), 0);
    let holes: Vec<u64> = counts(&report, Event::HoleRun)
        .iter()
        .filter(|line| line.kind == SiteKind::Hole)
        .map(|line| line.count)
        .collect();
    // The `class` hole of the two rows whose selection changed, and every row's `selected`.
    assert_eq!(holes, [2, 1_000], "{report:?}");
    // The `class` holes are marked scalar, so each is one hole run: the branch it entered is
    // part of it, with no run at its node's site.
    let nodes: Vec<u64> = counts(&report, Event::HoleRun)
        .iter()
        .filter(|line| line.kind == SiteKind::Node)
        .map(|line| line.count)
        .collect();
    assert_eq!(nodes, [] as [u64; 0], "{report:?}");
    let handlers: Vec<(Option<&str>, u64)> = counts(&report, Event::HandlerRun)
        .iter()
        .map(|line| (line.name.as_deref(), line.count))
        .collect();
    assert_eq!(handlers, [(Some("Page"), 1), (Some("RowView"), 1)]);
    // The dispatch wrote nothing; the flush wrote two `SET`s.
    assert_eq!(report.flushes.len(), 1);
    assert_eq!(report.flushes[0].ops, 2);
}

#[test]
fn counts_are_the_same_on_every_run() {
    let program = program(ROWS);
    let run = || {
        let mut run = Run::start(&program, "Page", &[("count", NxValue::Int(50))]);
        let mut reports = vec![run.report()];
        for handler in [5 + 2, 2, 3, 1, 4] {
            run.tap(handler);
            reports.push(run.report());
        }
        reports
            .into_iter()
            .map(|report| report.to_json())
            .collect::<Vec<String>>()
    };
    assert_eq!(run(), run());
}

/// `render_once` is measurable: its report is the report of a session's `start`.
#[test]
fn render_once_reports_what_start_reports() {
    let program = program(ROWS);
    let once = program
        .render_once_reported(
            "fourRows",
            &BTreeMap::new(),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the root renders");
    let mut run = Run::start(&program, "fourRows", &[]);
    assert_eq!(once.report.to_json(), run.report().to_json());
}
