//! Keys: a record's key clause, a `for` loop's written key, and the default key a loop takes from
//! its item type, from the `add-type-keys` change.
//!
//! A base in another module is covered by the corpus `keys` program and the IR emitter tests,
//! which compile whole programs.

use nx_types::{analyze_str, LoopKey, ModuleArtifact};

fn analyze(source: &str) -> ModuleArtifact {
    analyze_str(source, "test.nx")
}

fn codes(source: &str) -> Vec<(String, String)> {
    analyze(source)
        .errors()
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code().unwrap_or("").to_string(),
                diagnostic.message().to_string(),
            )
        })
        .collect()
}

fn assert_clean(source: &str) {
    let errors = codes(source);
    assert!(errors.is_empty(), "expected no errors, got: {errors:?}");
}

/// Asserts exactly one error, with this code, whose message mentions every one of `parts`.
fn assert_error(source: &str, code: &str, parts: &[&str]) {
    let errors = codes(source);
    assert_eq!(errors.len(), 1, "expected one {code}, got: {errors:?}");
    assert_eq!(errors[0].0, code, "{errors:?}");
    for part in parts {
        assert!(
            errors[0].1.contains(part),
            "expected {part:?} in {:?}",
            errors[0].1
        );
    }
}

/// Every loop's key, in source order: a written key as its source text, a default key as its
/// fields, and `-` for a loop with no key.
fn loop_keys(source: &str) -> Vec<String> {
    let artifact = analyze(source);
    assert!(artifact.is_ok(), "{:?}", artifact.errors());
    let module = artifact.lowered_module.as_ref().expect("lowered");
    let mut loops: Vec<(u32, String)> = module
        .exprs()
        .filter_map(|(id, expr)| match expr {
            nx_hir::ast::Expr::For { span, .. } => {
                let key = match artifact.loop_keys.get(&id) {
                    None => "-".to_string(),
                    Some(LoopKey::Written(key)) => {
                        let key_span = module.expr_span(*key);
                        source[u32::from(key_span.start()) as usize
                            ..u32::from(key_span.end()) as usize]
                            .to_string()
                    }
                    Some(LoopKey::Fields(fields)) => fields
                        .iter()
                        .map(|field| field.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                };
                Some((u32::from(span.start()), key))
            }
            _ => None,
        })
        .collect();
    loops.sort();
    loops.into_iter().map(|(_, key)| key).collect()
}

#[test]
fn a_single_field_key() {
    assert_clean("type Member = { key email name: string email: string }");
}

#[test]
fn the_key_clause_comes_before_type_parameters() {
    assert_clean("type Entry = { key id TItem: type id: string item: TItem }");
}

#[test]
fn a_key_clause_after_a_field_is_misplaced() {
    assert_error(
        "type Member = { name: string key email email: string }",
        "misplaced-key-clause",
        &["first line of the record body"],
    );
}

#[test]
fn a_key_clause_on_an_action_or_a_union_case_is_misplaced() {
    assert_error(
        "action Joined = { key id id: string }",
        "misplaced-key-clause",
        &["only a `type` record"],
    );
    assert_error(
        "type Event = a { n: int } | b { key id id: string }",
        "misplaced-key-clause",
        &["only a `type` record"],
    );
}

#[test]
fn an_inherited_field_may_be_a_key_field() {
    assert_clean(
        "abstract type Entity = { id: string }\n\
         type Member extends Entity = { key id name: string }",
    );
}

#[test]
fn an_unknown_key_field() {
    assert_error(
        "type Member = { key mail email: string }",
        "unknown-key-field",
        &["'mail'", "'Member'"],
    );
}

#[test]
fn an_unknown_key_field_of_a_record_with_no_fields_lists_none() {
    let errors = codes("type Marker = { key id }");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "unknown-key-field");
    assert!(!errors[0].1.contains("it has"), "{}", errors[0].1);
}

/// A clause the parser had to recover reports the syntax error alone, not a key error for a name
/// the parser invented or a field it read as the key's.
#[test]
fn a_syntax_error_in_a_key_clause_adds_no_key_error() {
    for source in [
        "type M = { key { } email: string }",
        "type M = { key email: string }",
        "type M = { key team.id team: string }",
    ] {
        let errors = codes(source);
        assert!(!errors.is_empty(), "{source}: expected a syntax error");
        assert!(
            errors.iter().all(|(code, _)| !code.contains("key")),
            "{source}: {errors:?}"
        );
    }
}

#[test]
fn a_field_named_twice() {
    let source = "type Member = { key { email email } email: string }";
    let artifact = analyze(source);
    let errors = artifact.errors();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code(), Some("duplicate-key-field"));
    let span = errors[0].labels()[0].range;
    assert_eq!(
        u32::from(span.start()) as usize,
        source.rfind("email }").unwrap()
    );
}

#[test]
fn key_types() {
    assert_clean(
        "type Role = admin | guest\n\
         type Id = int64 where >= 0\n\
         type Grant = { key { user role tenant } user: Id role: Role tenant: string }\n\
         type Flags = { key { a b c d } a: int b: int32 c: boolean d: string = \"x\" }",
    );
}

#[test]
fn unsuitable_key_fields() {
    let base = "abstract type Entity = { id: string }\n";
    for (field, decl, why) in [
        ("score", "score: float64", "a float"),
        ("nickname", "nickname?: string", "optional"),
        ("tags", "tags: string+", "a sequence"),
        ("owner", "owner: Entity", "abstract record"),
        ("shape", "shape: Shape", "a union whose cases have fields"),
        ("any", "any: object", "not a key type"),
    ] {
        let source = format!(
            "{base}type Shape = circle {{ r: int }} | square {{ side: int }}\n\
             type Member = {{ key {field} {decl} }}"
        );
        assert_error(&source, "invalid-key-field-type", &[field, why]);
    }
    assert_error(
        "type Entry = { key item TItem: type item: TItem }",
        "invalid-key-field-type",
        &["item", "a type parameter"],
    );
}

#[test]
fn a_record_of_key_types_is_a_key_field() {
    let source = "type Role = admin | guest\n\
                  type MemberRef = { workspace: string email: string role: Role }\n\
                  type Member = { key ref ref: MemberRef name: string }\n\
                  let names(members: Member+) = { for m in members { m.name } }";
    assert_eq!(loop_keys(source), vec!["ref"]);
}

#[test]
fn records_nest_through_aliases() {
    assert_clean(
        "type TeamRef = { org: string team: string }\n\
         type MemberRef = { team: TeamRef email: string }\n\
         type Ref = MemberRef\n\
         type Member = { key ref ref: Ref }",
    );
}

#[test]
fn a_keyed_record_as_a_key_field_is_compared_by_all_its_fields() {
    assert_clean(
        "type Workspace = { key id id: string name: string }\n\
         type Member = { key { workspace email } workspace: Workspace email: string }",
    );
    assert_error(
        "type Workspace = { key id id: string name: string members: Member+ }\n\
         type Member = { key { workspace email } workspace: Workspace email: string }",
        "invalid-key-field-type",
        &["'workspace'", "`workspace.members`"],
    );
}

#[test]
fn a_derived_record_as_a_key_field() {
    assert_clean(
        "component <Picker /> = { state { team: string page: int = 0 } <Panel /> }\n\
         type Saved = { key view view: Picker.State }",
    );
}

#[test]
fn a_record_with_an_unsuitable_field() {
    assert_error(
        "type MemberRef = { email: string score: float64 }\n\
         type Member = { key ref ref: MemberRef }",
        "invalid-key-field-type",
        &["'ref'", "`MemberRef`", "score: float64", "`ref.score`"],
    );
    assert_error(
        "type MemberRef = { email: string note?: string }\n\
         type Member = { key ref ref: MemberRef }",
        "invalid-key-field-type",
        &["'ref'", "optional", "note?: string", "`ref.note`"],
    );
    assert_error(
        "type Marker = { }\ntype Member = { key m m: Marker }",
        "invalid-key-field-type",
        &["'m'", "`Marker` has no fields"],
    );
}

#[test]
fn a_recursive_record() {
    assert_error(
        "type Node = { id: string parent: Node }\ntype Item = { key node node: Node }",
        "invalid-key-field-type",
        &["'node'", "`Node` contains itself through `parent`"],
    );
}

#[test]
fn a_subtype_inherits_its_bases_key() {
    let source = "abstract type Entity = { key id id: string }\n\
                  type Member extends Entity = { name: string }\n\
                  let names(members: Member+) = { for m in members { m.name } }";
    assert_eq!(loop_keys(source), vec!["id"]);
}

#[test]
fn a_subtype_cant_declare_a_second_key() {
    assert_error(
        "abstract type Entity = { key id id: string }\n\
         type Member extends Entity = { key email email: string }",
        "redeclared-key",
        &["'Member'", "'Entity'"],
    );
}

const MEMBER: &str = "type MemberRef = { workspace: string email: string }\n\
                      type Member = { key email email: string workspace: string name: string \
                      score: float64 nickname?: string ref: MemberRef }\n";

#[test]
fn a_loop_keyed_by_a_field() {
    let source = format!(
        "{MEMBER}let f(members: Member+) = {{ for m in members key m.name {{ m.name }} }}\n\
         let g(members: Member+) = {{ for m in members key {{ m.workspace m.email }} {{ m }} }}\n\
         let h(members: Member+) = {{ for m in members key {{ m.email }} {{ m }} }}\n\
         let r(members: Member+) = {{ for m in members key m.ref {{ m }} }}\n\
         let i(members: Member+) = {{ for m, n in members key n {{ m }} }}"
    );
    assert_eq!(
        loop_keys(&source),
        vec![
            "m.name",
            "{ m.workspace m.email }",
            // A one-item brace is that item.
            "m.email",
            "m.ref",
            "n"
        ]
    );
}

#[test]
fn a_loop_key_does_not_change_the_loops_type() {
    let keyed = analyze(&format!(
        "{MEMBER}let f(members: Member+) = {{ for m in members key m.name {{ m.name }} }}"
    ));
    let plain = analyze(&format!(
        "{MEMBER}let f(members: Member+) = {{ for m in members {{ m.name }} }}"
    ));
    let ty = |artifact: &ModuleArtifact| {
        artifact
            .type_env
            .lookup(&nx_hir::Name::new("f"))
            .map(ToString::to_string)
    };
    assert!(keyed.is_ok() && plain.is_ok());
    assert_eq!(ty(&keyed), ty(&plain));
}

#[test]
fn an_empty_loop_key() {
    assert_error(
        &format!("{MEMBER}let f(members: Member+) = {{ for m in members key {{}} {{ m }} }}"),
        "invalid-for-key",
        &["empty"],
    );
}

#[test]
fn unsuitable_loop_keys() {
    for (key, parts) in [
        ("m.score", vec!["float64", "a float"]),
        ("m.nickname", vec!["string?", "absent"]),
        ("{ m.email m.score }", vec!["float64"]),
    ] {
        assert_error(
            &format!("{MEMBER}let f(members: Member+) = {{ for m in members key {key} {{ m }} }}"),
            "invalid-for-key",
            &parts,
        );
    }
    assert_error(
        &format!("{MEMBER}let f(members: Member+) = {{ for m in members key m {{ m }} }}"),
        "invalid-for-key",
        &["`Member`", "score: float64", "`m.score`"],
    );
}

#[test]
fn the_item_types_key_is_the_default() {
    let source = "type Member = { key email email: string name: string }\n\
                  type Pair = { key { workspace email } email: string workspace: string }\n\
                  type One = { key { email } email: string }\n\
                  let a(members: Member+) = { for m in members { m.name } }\n\
                  let b(pairs: Pair+) = { for p in pairs { p.email } }\n\
                  let c(ones: One+) = { for o in ones { o.email } }\n\
                  let d(members: Member+) = { for m in members key m.name { m } }\n\
                  let e(m?: Member) = { for x in m { x.name } }\n\
                  let f(labels: string+) = { for label in labels { label } }";
    assert_eq!(
        loop_keys(source),
        vec!["email", "workspace email", "email", "m.name", "email", "-"]
    );
}

#[test]
fn iterating_a_union_of_a_keyed_base() {
    let source = "abstract type Entity = { key id id: string }\n\
                  type Shape extends Entity = circle { r: int } | square { side: int }\n\
                  let ids(shapes: Shape+) = { for s in shapes { s.id } }";
    assert_eq!(loop_keys(source), vec!["id"]);
}

#[test]
fn an_alias_and_an_applied_generic_supply_their_key() {
    let source = "type Member = { key email email: string }\n\
                  type Staff = Member\n\
                  type Entry = { key id TItem: type id: string item: TItem }\n\
                  let a(staff: Staff+) = { for s in staff { s.email } }\n\
                  let b(entries: <Entry TItem=int/>+) = { for e in entries { e.item } }";
    assert_eq!(loop_keys(source), vec!["email", "id"]);
}

#[test]
fn names_spelled_key() {
    assert_clean(
        "type Pair = { key: string value: int }\n\
         type Entry = { TKey: type key: TKey }\n\
         let k(p: Pair) = { p.key }\n\
         let <Row key: string /> = <p>{key}</p>\n\
         let r(item: Pair) = <Row key={item.key} />",
    );
    let artifact = analyze("type Pair = { key: string value: int }");
    let module = artifact.lowered_module.as_ref().expect("lowered");
    let Some(nx_hir::Item::Record(pair)) = module.find_item("Pair") else {
        panic!("expected Pair");
    };
    assert!(pair.key.is_none());
}
