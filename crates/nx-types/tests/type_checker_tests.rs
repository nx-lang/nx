//! Integration tests for the NX type checker.
//!
//! These tests verify end-to-end type checking behavior on realistic NX code.

use nx_types::{check_str, FunctionParam, Type, TypeCheckSession};

// ============================================================================
// Type Inference Tests (T131, T136)
// ============================================================================

#[test]
fn test_infer_literal_types() {
    let source = r#"
        let x = 42
        let y = 3.14
        let z = "hello"
        let w = true
    "#;

    let result = check_str(source, "literals.nx");
    assert!(result.lowered_module.is_some());

    // Should parse without errors
    // Type inference happens but we don't have let statements fully working yet
}

#[test]
fn test_infer_binary_operations() {
    let source = r#"
        let <Add a:int b:int /> = a + b
    "#;

    let result = check_str(source, "binop.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_infer_function_call() {
    let source = r#"
        let <Add a:int b:int /> = a + b
        let <Main /> = <Add a=1 b=2 />
    "#;

    let result = check_str(source, "call.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_infer_array_types() {
    let source = r#"
        let <Numbers /> = [1, 2, 3, 4, 5]
    "#;

    let result = check_str(source, "array.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_constant_union_definition_type_checks() {
    let source = r#"
        type Direction = north | south | east | west
        let current: Direction = { Direction.north }
    "#;

    let result = check_str(source, "enum.nx");
    assert!(result.is_ok(), "Enum usage should type check");
}

#[test]
fn test_unknown_union_case_diagnostic() {
    let source = r#"
        type Direction = north | south
        let useDirection(): Direction = { Direction.nort }
    "#;

    let result = check_str(source, "bad-enum.nx");
    assert!(
        result
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("undefined-union-case")),
        "Expected undefined-union-case diagnostic, got {:?}",
        result
            .errors()
            .iter()
            .map(|diag| diag.code())
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_default_type_mismatch_diagnostic() {
    let source = r#"
        type User = {
          name: string = 123
          age: int = 42
        }
    "#;

    let result = check_str(source, "record-default.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("record-default-type-mismatch")),
        "Expected record-default-type-mismatch diagnostic, got {:?}",
        errors
            .iter()
            .map(|d| d.code().unwrap_or("<none>"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_union_case_default_type_mismatch_diagnostic() {
    let source = r#"
        type LoadState =
          | idle
          | failed {
              message: string = 123
              retryable: boolean = true
            }
    "#;

    let result = check_str(source, "union-default.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("union-case-default-type-mismatch")),
        "Expected union-case-default-type-mismatch diagnostic, got {:?}",
        errors
            .iter()
            .map(|d| d.code().unwrap_or("<none>"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_union_payload_case_construction_type_checks() {
    let source = r#"
        type LoadState =
          | idle
          | failed {
              message: string
              retryable: boolean = true
              code?: int
            }

        let state: LoadState = <LoadState.failed message={"Offline"} />
    "#;

    let result = check_str(source, "union-construction.nx");
    assert!(
        result.is_ok(),
        "Expected payload union case construction to type check, got {:?}",
        result.errors()
    );
}

#[test]
fn test_union_fieldless_case_shorthand_type_checks() {
    let source = r#"
        type LoadState = idle | loading
        let state: LoadState = { LoadState.idle }
    "#;

    let result = check_str(source, "union-fieldless.nx");
    assert!(
        result.is_ok(),
        "Expected fieldless union case shorthand to type check, got {:?}",
        result.errors()
    );
}

#[test]
fn test_payload_union_case_shorthand_is_rejected() {
    let source = r#"
        type LoadState = | failed { message:string }
        let state: LoadState = { LoadState.failed }
    "#;

    let result = check_str(source, "union-payload-shorthand.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("payload-union-case-requires-constructor")),
        "Expected payload-union-case-requires-constructor diagnostic, got {:?}",
        errors
    );
}

#[test]
fn test_union_case_construction_rejects_missing_and_unknown_fields() {
    let missing = check_str(
        r#"
            type LoadState = | failed { message:string retryable:boolean = true }
            let state: LoadState = <LoadState.failed />
        "#,
        "union-missing-field.nx",
    );
    assert!(
        missing
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("missing-union-case-field")),
        "Expected missing-union-case-field diagnostic, got {:?}",
        missing.errors()
    );

    let unknown = check_str(
        r#"
            type LoadState = | failed { message:string }
            let state: LoadState = <LoadState.failed message={"Offline"} code={500} />
        "#,
        "union-unknown-field.nx",
    );
    assert!(
        unknown
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("unknown-union-case-field")),
        "Expected unknown-union-case-field diagnostic, got {:?}",
        unknown.errors()
    );
}

#[test]
fn test_union_case_construction_rejects_field_type_mismatch() {
    let source = r#"
        type LoadState = | failed { message:string }
        let state: LoadState = <LoadState.failed message={500} />
    "#;

    let result = check_str(source, "union-field-mismatch.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("union-case-field-type-mismatch")),
        "Expected union-case-field-type-mismatch diagnostic, got {:?}",
        errors
    );
}

#[test]
fn test_optional_union_field_accepts_the_written_empty_value() {
    let source = r#"
        type InitialExperience = | welcome { message:string }
        type ChatLinkConfig = { initialExperience?:InitialExperience }
        let root(): ChatLinkConfig = <ChatLinkConfig initialExperience={} />
    "#;

    let result = check_str(source, "optional-union-field-empty.nx");
    assert!(
        result.is_ok(),
        "Expected the written empty value at an optional union field to type check, got {:?}",
        result.errors()
    );
}

#[test]
fn test_optional_union_helper_return_accepts_the_empty_value() {
    let source = r#"
        type InitialExperience = | welcome { message:string }
        let none(): InitialExperience? = {}
    "#;

    let result = check_str(source, "optional-union-return-empty.nx");
    assert!(
        result.is_ok(),
        "Expected the empty value at an optional union return to type check, got {:?}",
        result.errors()
    );
}

#[test]
fn test_exactly_one_union_targets_reject_the_empty_value() {
    let return_result = check_str(
        r#"
            type InitialExperience = | welcome { message:string }
            let invalid(): InitialExperience = {}
        "#,
        "exactly-one-union-return-empty.nx",
    );
    let return_errors = return_result.errors();
    assert!(
        return_errors.iter().any(|diag| {
            diag.code() == Some("return-type-mismatch")
                && diag.message().contains("InitialExperience")
                && diag.message().contains("{}")
        }),
        "Expected precise exactly-one union return diagnostic, got {:?}",
        return_errors
    );

    let field_result = check_str(
        r#"
            type InitialExperience = | welcome { message:string }
            type ChatLinkConfig = { initialExperience:InitialExperience }
            let root(): ChatLinkConfig = <ChatLinkConfig initialExperience={} />
        "#,
        "exactly-one-union-field-empty.nx",
    );
    let field_errors = field_result.errors();
    assert!(
        field_errors.iter().any(|diag| {
            diag.code() == Some("record-field-type-mismatch")
                && diag.message().contains("InitialExperience")
                && diag.message().contains("{}")
        }),
        "Expected precise exactly-one union field diagnostic, got {:?}",
        field_errors
    );
}

#[test]
fn test_union_cases_satisfy_extended_abstract_record() {
    let source = r#"
        abstract type EventBase = { source:string = "ui" }
        type UiEvent extends EventBase = | clicked { x:int }
        let event: EventBase = <UiEvent.clicked x={1} />
    "#;

    let result = check_str(source, "union-base-compat.nx");
    assert!(
        result.is_ok(),
        "Expected union case to satisfy extended abstract record, got {:?}",
        result.errors()
    );
}

#[test]
fn test_union_cases_compare_with_extended_abstract_record() {
    let source = r#"
        abstract type EventBase = { source:string = "ui" }
        type UiEvent extends EventBase = clicked { x:int } | closed
        let compareUnion(event: UiEvent, base: EventBase): boolean = { event == base }
        let compareCase(base: EventBase): boolean = { <UiEvent.clicked x={1} /> != base }
    "#;

    let result = check_str(source, "union-base-comparison.nx");
    assert!(
        result.is_ok(),
        "Expected union and union case comparisons against abstract base to type check, got {:?}",
        result.errors()
    );
}

#[test]
fn test_duplicate_union_case_syntax_diagnostic_suppresses_hir_duplicate() {
    let source = "type LoadState = idle | idle";

    let result = check_str(source, "union-duplicate-case.nx");
    let duplicate_diagnostics = result
        .all_diagnostics()
        .iter()
        .filter(|diagnostic| {
            diagnostic.code() == Some("duplicate-union-case")
                || diagnostic
                    .message()
                    .contains("declares case 'idle' more than once")
        })
        .collect::<Vec<_>>();

    assert_eq!(
        duplicate_diagnostics.len(),
        1,
        "Expected one duplicate-case diagnostic, got {:?}",
        result
            .all_diagnostics()
            .iter()
            .map(|diagnostic| (diagnostic.code(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        duplicate_diagnostics[0].code(),
        Some("duplicate-union-case")
    );
}

#[test]
fn test_union_sibling_cases_infer_owning_union_in_sequences() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        let states: LoadState+ = { LoadState.idle <LoadState.failed message={"Offline"} /> }
    "#;

    let result = check_str(source, "union-common-supertype.nx");
    assert!(
        result.is_ok(),
        "Expected sibling union cases to infer owning union, got {:?}",
        result.errors()
    );
}

#[test]
fn test_union_shared_inherited_field_is_accessible() {
    let source = r#"
        abstract type EventBase = { source:string }
        type UiEvent extends EventBase = clicked { x:int } | closed
        let read(event: UiEvent): string = { event.source }
    "#;

    let result = check_str(source, "union-shared-field.nx");
    assert!(
        result.is_ok(),
        "Expected inherited union field access to type check, got {:?}",
        result.errors()
    );
}

#[test]
fn test_union_case_field_requires_narrowing() {
    let source = r#"
        type LoadState = failed { message:string } | loaded { count:int }
        let read(state: LoadState): string = { state.message }
    "#;

    let result = check_str(source, "union-case-field-access.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("union-case-field-requires-narrowing")),
        "Expected union-case-field-requires-narrowing diagnostic, got {:?}",
        errors
    );
}

#[test]
fn test_exhaustive_union_match_narrows_identifier() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        let view(state: LoadState): string = {
            if state is {
                LoadState.idle => ""
                LoadState.failed => state.message
            }
        }
    "#;

    let result = check_str(source, "union-match-narrowing.nx");
    assert!(
        result.is_ok(),
        "Expected exhaustive union match to narrow the identifier, got {:?}",
        result.errors()
    );
}

#[test]
fn test_non_exhaustive_union_match_without_else_is_rejected() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        let view(state: LoadState): string = {
            if state is {
                LoadState.idle => ""
            }
        }
    "#;

    let result = check_str(source, "union-match-non-exhaustive.nx");
    let errors = result.errors();
    // The missing case is the one mistake: the match is not also read as an `else { }` that
    // makes the body `string?` and mismatches the return type.
    assert_eq!(errors.len(), 1, "{:?}", errors);
    assert_eq!(errors[0].code(), Some("non-exhaustive-union-match"));
}

#[test]
fn test_union_match_else_allows_partial_coverage() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        let view(state: LoadState): string = {
            if state is {
                LoadState.idle => ""
                else => "fallback"
            }
        }
    "#;

    let result = check_str(source, "union-match-else.nx");
    assert!(
        result.is_ok(),
        "Expected else arm to allow partial union match coverage, got {:?}",
        result.errors()
    );
}

#[test]
fn test_union_match_rejects_pattern_from_other_union() {
    let source = r#"
        type LoadState = | idle
        type SaveState = | idle
        let view(state: LoadState): string = {
            if state is {
                SaveState.idle => ""
                else => "fallback"
            }
        }
    "#;

    let result = check_str(source, "union-match-wrong-union.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("wrong-union-pattern")),
        "Expected wrong-union-pattern diagnostic, got {:?}",
        errors
    );
}

#[test]
fn test_property_fragment_required_property_must_be_on_every_path() {
    let accepted = check_str(
        r#"
            let <Button label:string /> = <button>{label}</button>
            let <Main primary:boolean /> = <Button if primary { label="Save" } else { label="Cancel" } />
        "#,
        "property-fragment-required-accepted.nx",
    );
    assert!(
        accepted.is_ok(),
        "Expected every-branch required property to type check, got {:?}",
        accepted.errors()
    );

    let rejected = check_str(
        r#"
            let <Button label:string /> = <button>{label}</button>
            let <Main primary:boolean /> = <Button if primary { label="Save" } />
        "#,
        "property-fragment-required-rejected.nx",
    );
    assert!(
        rejected
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("missing-property")),
        "Expected missing-property diagnostic, got {:?}",
        rejected.errors()
    );
}

#[test]
fn test_property_fragment_condition_list_without_else_has_empty_required_path() {
    let rejected = check_str(
        r#"
            let <Badge tone:string /> = <span>{tone}</span>
            let <Main isError:boolean /> = <Badge if { isError => tone="danger" } />
        "#,
        "property-fragment-condition-list-required-rejected.nx",
    );
    assert!(
        rejected
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("missing-property")),
        "Expected missing-property diagnostic, got {:?}",
        rejected.errors()
    );

    let accepted = check_str(
        r#"
            let <Badge tone:string /> = <span>{tone}</span>
            let <Main isError:boolean /> = <Badge if { isError => tone="danger" else => tone="neutral" } />
        "#,
        "property-fragment-condition-list-required-accepted.nx",
    );
    assert!(
        accepted.is_ok(),
        "Expected else arm to satisfy required property, got {:?}",
        accepted.errors()
    );
}

#[test]
fn test_property_fragment_duplicates_are_path_sensitive() {
    let accepted = check_str(
        r#"
            let <Badge tone:string /> = <span>{tone}</span>
            let <Main isError:boolean /> = <Badge if isError { tone="danger" } else { tone="neutral" } />
        "#,
        "property-fragment-mutually-exclusive-duplicates.nx",
    );
    assert!(
        accepted.is_ok(),
        "Expected mutually exclusive same-key branches to type check, got {:?}",
        accepted.errors()
    );

    let rejected = check_str(
        r#"
            let <Badge tone:string /> = <span>{tone}</span>
            let <Main isError:boolean /> = <Badge tone="neutral" if isError { tone="danger" } />
        "#,
        "property-fragment-static-duplicate.nx",
    );
    assert!(
        rejected
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("duplicate-property")),
        "Expected duplicate-property diagnostic, got {:?}",
        rejected.errors()
    );
}

#[test]
fn test_property_fragment_content_property_rules_are_path_sensitive() {
    let accepted = check_str(
        r#"
            component <Panel content body:Element /> = {
                <section>{body}</section>
            }
            let <Main compact:boolean /> = {
                <Panel if compact { body=<span /> } else { body=<section /> } />
            }
        "#,
        "property-fragment-content-accepted.nx",
    );
    assert!(
        accepted.is_ok(),
        "Expected mutually exclusive content branches to type check, got {:?}",
        accepted.errors()
    );

    let rejected = check_str(
        r#"
            component <Panel content body:Element /> = {
                <section>{body}</section>
            }
            let <Main compact:boolean /> = {
                <Panel if compact { body=<span /> }><Badge /></Panel>
            }
        "#,
        "property-fragment-content-conflict.nx",
    );
    assert!(
        rejected
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("content-binding-conflict")),
        "Expected content-binding-conflict diagnostic, got {:?}",
        rejected.errors()
    );
}

#[test]
fn test_property_fragment_match_uses_union_narrowing() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        let <Notice message:string /> = <div>{message}</div>
        let view(state: LoadState) = {
            <Notice if state is {
                LoadState.failed => message={state.message}
                else => message=""
            } />
        }
    "#;

    let result = check_str(source, "property-fragment-match-narrowing.nx");
    assert!(
        result.is_ok(),
        "Expected property-list match arm to narrow the identifier, got {:?}",
        result.errors()
    );
}

#[test]
fn test_property_fragment_match_rejects_non_exhaustive_union() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        let <Notice message:string /> = <div>{message}</div>
        let view(state: LoadState) = {
            <Notice if state is {
                LoadState.failed => message={state.message}
            } />
        }
    "#;

    let result = check_str(source, "property-fragment-match-non-exhaustive.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("non-exhaustive-union-match")),
        "Expected non-exhaustive-union-match diagnostic, got {:?}",
        errors
    );
}

#[test]
fn test_property_fragment_match_rejects_wrong_union_pattern() {
    let source = r#"
        type LoadState = idle | failed { message:string }
        type SaveState = | failed
        let <Notice message:string /> = <div>{message}</div>
        let view(state: LoadState) = {
            <Notice if state is {
                SaveState.failed => message=""
                else => message=""
            } />
        }
    "#;

    let result = check_str(source, "property-fragment-match-wrong-union.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("wrong-union-pattern")),
        "Expected wrong-union-pattern diagnostic, got {:?}",
        errors
    );
}

#[test]
fn test_record_in_collections_type_checks() {
    let source = r#"
        type User = { name: string age: int }
        let a: User = { <User name="A" age=1 /> }
        let b: User = { <User name="B" age=2 /> }
        let users: User+ = { a b }
    "#;

    let result = check_str(source, "record-sequence.nx");
    assert!(
        result.is_ok(),
        "record sequences should type check, diagnostics: {:?}",
        result
            .errors()
            .iter()
            .map(|d| (d.code(), d.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_empty_record_definition_parses() {
    let source = r#"
        type Empty = {}
        let make(): Empty = { <Empty /> }
    "#;

    let result = check_str(source, "empty-record.nx");
    assert!(result.is_ok(), "empty record definition should type check");
}

#[test]
fn test_abstract_record_instantiation_is_rejected() {
    let source = r#"
        abstract type UserBase = {
          name: string
        }

        let root(): UserBase = { <UserBase name={"Ada"} /> }
    "#;

    let result = check_str(source, "abstract-record-instantiation.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("abstract-record-instantiation")),
        "Expected abstract-record-instantiation diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_inheritance_accepts_concrete_leaf_for_abstract_ancestor() {
    let source = r#"
        abstract type Entity = {
          id: int
        }

        abstract type UserBase extends Entity = {
          name: string
        }

        type User extends UserBase = {
          isAdmin: boolean = false
        }

        let consume(entity: Entity): int = { 1 }
        let root(): int = { consume(<User id={1} name={"Ada"} />) }
    "#;

    let result = check_str(source, "record-inheritance-subtyping.nx");
    assert!(
        result.errors().is_empty(),
        "Expected abstract ancestor substitution to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_inheritance_accepts_concrete_leaf_for_abstract_return_type() {
    let source = r#"
        abstract type Entity = {
          id: int
        }

        abstract type UserBase extends Entity = {
          name: string
        }

        type User extends UserBase = {
          isAdmin: boolean = false
        }

        let make(): UserBase = { <User id={1} name={"Ada"} /> }
    "#;

    let result = check_str(source, "record-inheritance-return-subtyping.nx");
    assert!(
        result.errors().is_empty(),
        "Expected abstract return type substitution to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_literal_rejects_unknown_record_field() {
    let source = r##"
        type ChatLinkConfig = { standaloneAppearance:string }
        let config: ChatLinkConfig = {
          <ChatLinkConfig accentColor={"#3b82f6"} standaloneAppearance={"split"} />
        }
    "##;

    let result = check_str(source, "record-unknown-field.nx");
    assert!(
        result
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("unknown-record-field")),
        "Expected unknown-record-field diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_literal_unknown_record_fields_use_value_spans() {
    let source = r##"
        type ChatLinkConfig = { standaloneAppearance:string }
        let config: ChatLinkConfig = {
          <ChatLinkConfig accentColor={"#3b82f6"} label={"Preview"} standaloneAppearance={"split"} />
        }
    "##;

    let result = check_str(source, "record-unknown-field-spans.nx");
    let unknown_field_spans = result
        .errors()
        .iter()
        .filter(|diag| diag.code() == Some("unknown-record-field"))
        .map(|diag| {
            diag.labels()
                .first()
                .expect("unknown-record-field diagnostic should have a primary label")
                .range
        })
        .collect::<Vec<_>>();

    assert_eq!(
        unknown_field_spans.len(),
        2,
        "Expected two unknown-record-field diagnostics, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
    assert_ne!(
        unknown_field_spans[0], unknown_field_spans[1],
        "Unknown record field diagnostics should point at each supplied value span"
    );
}

#[test]
fn test_record_literal_field_type_mismatches_use_value_spans() {
    let source = r##"
        type ChatLinkConfig = { count:int enabled:boolean }
        let config: ChatLinkConfig = {
          <ChatLinkConfig count={"many"} enabled={"yes"} />
        }
    "##;

    let result = check_str(source, "record-field-mismatch-spans.nx");
    let mismatch_spans = result
        .errors()
        .iter()
        .filter(|diag| diag.code() == Some("record-field-type-mismatch"))
        .map(|diag| {
            diag.labels()
                .first()
                .expect("record-field-type-mismatch diagnostic should have a primary label")
                .range
        })
        .collect::<Vec<_>>();

    assert_eq!(
        mismatch_spans.len(),
        2,
        "Expected two record-field-type-mismatch diagnostics, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
    assert_ne!(
        mismatch_spans[0], mismatch_spans[1],
        "Record field type mismatch diagnostics should point at each supplied value span"
    );
}

#[test]
fn test_element_style_record_rejects_unknown_record_field() {
    let source = r##"
        type ChatLinkConfig = { content standaloneAppearance:string }
        let config: ChatLinkConfig = {
          <ChatLinkConfig accentColor={"#3b82f6"}>split</ChatLinkConfig>
        }
    "##;

    let result = check_str(source, "element-record-unknown-field.nx");
    assert!(
        result
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("unknown-record-field")),
        "Expected unknown-record-field diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_action_record_rejects_unknown_record_field() {
    let source = r#"
        action SearchSubmitted = { query:string }
        let action: SearchSubmitted = {
          <SearchSubmitted query={"docs"} source={"toolbar"} />
        }
    "#;

    let result = check_str(source, "action-record-unknown-field.nx");
    assert!(
        result
            .errors()
            .iter()
            .any(|diag| diag.code() == Some("unknown-record-field")),
        "Expected unknown-record-field diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_derived_record_accepts_inherited_fields_and_rejects_unknown_record_field() {
    let source = r##"
        abstract type AppearanceBase = { variant:string }
        type SplitAppearance extends AppearanceBase = { links?:string+ }
        let appearance: SplitAppearance = {
          <SplitAppearance variant={"split"} links={ "docs" } accentColor={"#3b82f6"} />
        }
    "##;

    let result = check_str(source, "derived-record-unknown-field.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("unknown-record-field")),
        "Expected unknown-record-field diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
    assert!(
        !errors
            .iter()
            .any(|diag| diag.code() == Some("unknown-record-field")
                && diag.message().contains("variant")),
        "Inherited field 'variant' should be accepted, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_inheritance_uses_shared_abstract_supertype_for_branches() {
    let source = r#"
        abstract type Entity = {
          id: int
        }

        abstract type UserBase extends Entity = {
          name: string
        }

        type User extends UserBase = {
          isAdmin: boolean = false
        }

        type StaffUser extends UserBase = {
          department: string
        }

        let choose(flag: boolean): UserBase = {
          if flag {
            <User id={1} name={"Ada"} />
          } else {
            <StaffUser id={2} name={"Sam"} department={"Ops"} />
          }
        }
    "#;

    let result = check_str(source, "record-inheritance-branch-supertype.nx");
    assert!(
        result.errors().is_empty(),
        "Expected sibling derived records to infer their shared abstract supertype, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_action_inheritance_accepts_concrete_leaf_for_abstract_parameter() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        action ValueChanged extends InputAction = {
          value: string
        }

        let consume(action: InputAction): int = { 1 }
        let root(): int = { consume(<ValueChanged source={"ui"} value={"docs"} />) }
    "#;

    let result = check_str(source, "action-inheritance-subtyping.nx");
    assert!(
        result.errors().is_empty(),
        "Expected abstract action substitution to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_action_inheritance_allows_inherited_fields_in_record_literal() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        action ValueChanged extends InputAction = {
          value: string
        }

        let make(): ValueChanged = { <ValueChanged source={"ui"} value={"docs"} /> }
    "#;

    let result = check_str(source, "action-inheritance-record-literal.nx");
    assert!(
        result.errors().is_empty(),
        "Expected derived action construction to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_action_inheritance_reports_inherited_field_type_mismatch() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        action ValueChanged extends InputAction = {
          value: string
        }

        let make(): ValueChanged = { <ValueChanged source={1} value={"docs"} /> }
    "#;

    let result = check_str(source, "action-inheritance-field-mismatch.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("record-field-type-mismatch")),
        "Expected inherited field mismatch diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_inline_emitted_action_inheritance_allows_inherited_fields() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        component <SearchBox emits { ValueChanged extends InputAction { value: string } } /> = {
          <TextInput />
        }

        let make(): SearchBox.ValueChanged = {
          <SearchBox.ValueChanged source={"ui"} value={"docs"} />
        }
    "#;

    let result = check_str(source, "inline-action-inheritance.nx");
    assert!(
        result.errors().is_empty(),
        "Expected inline emitted action inheritance to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_inline_emitted_action_inheritance_allows_abstract_parent_subtyping() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        component <SearchBox emits { ValueChanged extends InputAction { value: string } } /> = {
          <TextInput />
        }

        let read(action: InputAction): int = { 1 }
        let result(): int = { read(<SearchBox.ValueChanged source={"keyboard"} value={"docs"} />) }
    "#;

    let result = check_str(source, "inline-action-inheritance-subtyping.nx");
    assert!(
        result.errors().is_empty(),
        "Expected inline emitted action subtyping to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_inline_emitted_action_inheritance_reports_inherited_field_type_mismatch() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        component <SearchBox emits { ValueChanged extends InputAction { value: string } } /> = {
          <TextInput />
        }

        let make(): SearchBox.ValueChanged = {
          <SearchBox.ValueChanged source={1} value={"docs"} />
        }
    "#;

    let result = check_str(source, "inline-action-inheritance-mismatch.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("record-field-type-mismatch")),
        "Expected inherited field property mismatch diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_abstract_action_instantiation_is_rejected() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        let root(): InputAction = { <InputAction source={"ui"} /> }
    "#;

    let result = check_str(source, "abstract-action-instantiation.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("abstract-record-instantiation")),
        "Expected abstract-record-instantiation diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_abstract_derived_action_instantiation_is_rejected() {
    let source = r#"
        abstract action InputAction = {
          source: string
        }

        abstract action SearchAction extends InputAction = {
          query: string
        }

        let root(): SearchAction = { <SearchAction source={"toolbar"} query={"docs"} /> }
    "#;

    let result = check_str(source, "abstract-derived-action-instantiation.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("abstract-record-instantiation")),
        "Expected abstract-record-instantiation diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_component_inheritance_accepts_inherited_props_and_content() {
    let source = r#"
        abstract component <PanelBase title:string content body:Element />

        component <Panel extends PanelBase /> = {
          <section>
            <h1>{title}</h1>
            {body}
          </section>
        }

        let root() = { <Panel title={"Docs"}><Badge /></Panel> }
    "#;

    let result = check_str(source, "component-inheritance-props-content.nx");
    assert!(
        result.errors().is_empty(),
        "Expected inherited component props/content to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_abstract_component_instantiation_is_rejected() {
    let source = r#"
        abstract component <SearchBase placeholder:string />
        let root() = { <SearchBase placeholder={"docs"} /> }
    "#;

    let result = check_str(source, "abstract-component-instantiation.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("abstract-component-instantiation")),
        "Expected abstract-component-instantiation diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_external_component_state_only_body_type_checks() {
    let source = r#"
        external component <SearchBox placeholder:string /> = {
          state { query:string }
        }

        let root() = { <SearchBox placeholder={"docs"} /> }
    "#;

    let result = check_str(source, "external-component-state-only.nx");
    assert!(
        result.errors().is_empty(),
        "Expected external component with state-only body to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_external_component_value_satisfies_abstract_base_type() {
    let source = r#"
        abstract external component <Question label:string />
        external component <ShortTextQuestion extends Question placeholder?:string />

        let question: Question = <ShortTextQuestion label={"Name"} placeholder={"Enter your name"} />
    "#;

    let result = check_str(source, "external-component-base-type.nx");
    assert!(
        result.errors().is_empty(),
        "Expected derived external component value to satisfy abstract base type, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_external_component_sequence_uses_common_base_type() {
    let source = r#"
        abstract external component <Question label:string />
        external component <ShortTextQuestion extends Question />
        external component <LongTextQuestion extends Question />

        let questions: Question+ = {
          <ShortTextQuestion label={"Name"} />
          <LongTextQuestion label={"Details"} />
        }
    "#;

    let result = check_str(source, "external-component-common-base-sequence.nx");
    assert!(
        result.errors().is_empty(),
        "Expected mixed derived external component sequence to satisfy Question+, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_external_component_rejects_unrelated_for_abstract_base() {
    let source = r#"
        abstract external component <A label:string />
        external component <B extends A />
        external component <C label:string />

        let x: A = <C label={"x"} />
    "#;

    let result = check_str(source, "external-component-unrelated-base.nx");
    assert!(
        !result.errors().is_empty(),
        "Expected type errors when unrelated external component is assigned to abstract base, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_duplicate_inherited_component_prop_reports_diagnostic() {
    let source = r#"
        abstract component <SearchBase placeholder:string />

        component <SearchBox extends SearchBase placeholder:string /> = {
          <button />
        }
    "#;

    let result = check_str(source, "duplicate-inherited-component-prop.nx");
    assert!(
        result.diagnostics.iter().any(|diag| diag
            .message()
            .contains("redeclares inherited prop 'placeholder'")),
        "Expected duplicate inherited component prop diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_inherited_component_handler_collision_reports_diagnostic() {
    let source = r#"
        action SearchSubmitted = { searchString:string }

        abstract component <SearchBase emits { SearchSubmitted } />

        component <SearchBox extends SearchBase onSearchSubmitted:string /> = {
          <button />
        }
    "#;

    let result = check_str(source, "inherited-component-handler-collision.nx");
    assert!(
        result.diagnostics.iter().any(|diag| {
            diag.message()
                .contains("collides with emitted action handler 'onSearchSubmitted'")
        }),
        "Expected inherited component handler collision diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_multi_level_component_inheritance_accumulates_props_and_emits() {
    let source = r#"
        action SearchSubmitted = { searchString:string }
        action DoSearch = { search:string }

        abstract component <SearchBase placeholder:string emits { SearchSubmitted } />

        abstract component <SearchChrome extends SearchBase showSearchIcon:boolean = true />

        component <SearchBox extends SearchChrome highlight:boolean = false /> = {
          <TextInput placeholder={placeholder} />
        }

        let render() = <SearchBox
          placeholder="docs"
          showSearchIcon=true
          highlight=true
          onSearchSubmitted=<DoSearch search={action.searchString} />
        />
    "#;

    let result = check_str(source, "multi-level-component-inheritance.nx");
    assert!(
        result.is_ok(),
        "Expected multi-level component inheritance to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_duplicate_inherited_field_reports_diagnostic() {
    let source = r#"
        abstract type UserBase = {
          name: string
        }

        type User extends UserBase = {
          name: string
          email: string
        }
    "#;

    let result = check_str(source, "duplicate-inherited-field.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.message().contains("redeclares inherited field 'name'")),
        "Expected duplicate inherited field diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_concrete_record_cannot_be_used_as_base() {
    let source = r#"
        abstract type Entity = {
          id: int
        }

        type User extends Entity = {
          name: string
        }

        type Admin extends User = {
          level: int
        }
    "#;

    let result = check_str(source, "concrete-record-base.nx");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag.code() == Some("lowering-error")
                && diag
                    .message()
                    .contains("only abstract records may be extended")),
        "Expected concrete-base diagnostic, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

// ============================================================================
// Type Mismatch Detection Tests (T132)
// ============================================================================

#[test]
fn test_type_mismatch_in_binary_op() {
    // Note: This test documents expected behavior for type mismatch detection
    // Currently the grammar may not parse all mixed-type expressions
    let source = r#"
        let <Test a:int b:string /> = a + b
    "#;

    let result = check_str(source, "mismatch.nx");

    // May have parse or type errors - the important thing is we detect issues
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_type_mismatch_in_comparison() {
    // Note: Documents expected behavior - type errors should be caught
    let source = r#"
        let <Test a:int b:string /> = if a == b then <div>Yes</div> else <div>No</div>
    "#;

    let result = check_str(source, "comparison_mismatch.nx");

    // Should parse successfully
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_type_mismatch_in_array() {
    // Note: Currently the grammar handles arrays uniformly
    // Type errors in heterogeneous arrays would be detected during type inference
    let source = r#"
        let <Test /> = [1, 2, 3, 4]
    "#;

    let result = check_str(source, "array_ok.nx");

    // Should parse successfully with homogeneous array
    assert!(result.lowered_module.is_some());
    assert!(result.errors().is_empty() || result.errors().len() < 2);
}

#[test]
fn test_occurrence_type_mismatch_diagnostics_preserve_rendered_shapes() {
    let source = r#"
        let rejectMany(items:string+): string? = { items }
        let rejectZero(items?:string): string+ = { items }
        let rejectEmpty(items?:string+): string+ = { items }
    "#;

    let result = check_str(source, "occurrence-mismatch.nx");
    let messages = result
        .errors()
        .iter()
        .map(|diagnostic| diagnostic.message())
        .collect::<Vec<_>>();

    assert!(
        messages
            .iter()
            .any(|message| message.contains("expects string?, found string+")),
        "Expected one-or-more at optional mismatch message, got {:?}",
        messages
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("expects string+, found string?")),
        "Expected optional at one-or-more mismatch message, got {:?}",
        messages
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("expects string+, found string*")),
        "Expected zero-or-more at one-or-more mismatch message, got {:?}",
        messages
    );
}

// ============================================================================
// Undefined Identifier Detection Tests (T133)
// ============================================================================

#[test]
fn test_undefined_identifier() {
    // Elements referencing undefined identifiers are detected during type inference
    // but may be allowed if they could be HTML tags
    let source = r#"
        let <Test name:string /> = <div>{name}</div>
    "#;

    let result = check_str(source, "defined.nx");

    // Should parse successfully - 'name' is defined as a parameter
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_undefined_function() {
    let source = r#"
        let <Test /> = <UndefinedComponent />
    "#;

    let result = check_str(source, "undefined_func.nx");

    // Elements are allowed to reference undefined components (they might be HTML tags)
    // So this shouldn't error
    assert!(result.lowered_module.is_some());
}

// ============================================================================
// Function Parameter Type Checking Tests (T135)
// ============================================================================

#[test]
fn test_function_with_parameters() {
    let source = r#"
        let <Button text:string disabled:boolean /> =
            <button>{text}</button>
    "#;

    let result = check_str(source, "function_params.nx");
    assert!(result.lowered_module.is_some());

    if let Some(module) = &result.lowered_module {
        // One function with two parameters, followed by its derived props items
        let functions = module
            .items()
            .iter()
            .filter(|item| matches!(item, nx_hir::Item::Function(_)))
            .count();
        assert_eq!(functions, 1);
    }
}

#[test]
fn test_function_parameter_reference() {
    let source = r#"
        let <Greet name:string /> = <div>{name}</div>
    "#;

    let result = check_str(source, "param_ref.nx");
    assert!(result.lowered_module.is_some());

    // Parameter 'name' should be in scope within the function body
}

#[test]
fn test_function_with_default_params() {
    let source = r#"
        let <Button text:string="Click me" /> = <button>{text}</button>
    "#;

    let result = check_str(source, "default_params.nx");
    assert!(result.lowered_module.is_some());
}

// ============================================================================
// Element Type Checking Tests
// ============================================================================

#[test]
fn test_element_with_properties() {
    let source = r#"
        <button class="btn" disabled="true">Click me</button>
    "#;

    let result = check_str(source, "element_props.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_nested_elements() {
    let source = r#"
        <div>
            <button>Click</button>
            <input />
        </div>
    "#;

    let result = check_str(source, "nested.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_element_with_interpolation() {
    let source = r#"
        let <Greet name:string /> = <div>Hello {name}!</div>
    "#;

    let result = check_str(source, "interpolation.nx");
    assert!(result.lowered_module.is_some());
}

// ============================================================================
// Complex Type Inference Tests
// ============================================================================

#[test]
fn test_nested_function_calls() {
    let source = r#"
        let <Inner x:int /> = <span>{x}</span>
        let <Outer /> = <Inner x=42 />
    "#;

    let result = check_str(source, "nested_calls.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_conditional_expressions() {
    let source = r#"
        let <Test flag:boolean /> = if flag then <div>Yes</div> else <div>No</div>
    "#;

    let _result = check_str(source, "conditional.nx");
    // May or may not parse depending on grammar support
    // This documents expected behavior
}

// ============================================================================
// Session-Based Type Checking Tests
// ============================================================================

#[test]
fn test_session_multiple_files() {
    let mut session = TypeCheckSession::new();

    session.add_file(
        "button.nx",
        r#"
        let <Button text:string /> = <button>{text}</button>
    "#,
    );

    session.add_file(
        "app.nx",
        r#"
        let <App /> = <Button text="Click me" />
    "#,
    );

    let results = session.check_all();
    assert_eq!(results.len(), 2);

    for (name, result) in &results {
        assert!(
            result.lowered_module.is_some(),
            "File {} should parse",
            name
        );
    }
}

#[test]
fn test_session_with_errors() {
    let mut session = TypeCheckSession::new();

    session.add_file("valid.nx", "<button />");
    session.add_file("invalid.nx", "let x = ");

    let results = session.check_all();
    assert_eq!(results.len(), 2);

    // At least one should have errors
    let total_errors: usize = results.iter().map(|(_, r)| r.errors().len()).sum();
    assert!(total_errors > 0);
}

// ============================================================================
// Type System Features Tests
// ============================================================================

#[test]
fn test_type_compatibility() {
    // Test that the type system correctly handles compatibility
    assert!(Type::int().is_compatible_with(&Type::int()));
    assert!(!Type::int().is_compatible_with(&Type::string()));

    // Test optional compatibility
    let optional_int = Type::optional(Type::int());
    assert!(Type::int().is_compatible_with(&optional_int));
    assert!(!optional_int.is_compatible_with(&Type::int()));
}

#[test]
fn test_array_type_compatibility() {
    let arr_int = Type::one_or_more(Type::int());
    let arr_int2 = Type::one_or_more(Type::int());
    let arr_str = Type::one_or_more(Type::string());

    assert!(arr_int.is_compatible_with(&arr_int2));
    assert!(!arr_int.is_compatible_with(&arr_str));
}

#[test]
fn test_annotated_zero_or_more_let_accepts_braced_sequence_literal() {
    let source = r#"
        type ChatBrandLink = { label:string = "docs" }
        let links: ChatBrandLink* = { <ChatBrandLink /> <ChatBrandLink /> }
    "#;

    let result = check_str(source, "zero-or-more-let.nx");
    assert!(
        result.errors().is_empty(),
        "Expected zero-or-more let binding to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_record_optional_sequence_field_accepts_braced_sequence_literal() {
    let source = r#"
        type ChatBrandLink = { label:string = "docs" }
        type Brand = { links?: ChatBrandLink+ }
        let brand: Brand = { <Brand links={ <ChatBrandLink /> <ChatBrandLink /> } /> }
    "#;

    let result = check_str(source, "optional-sequence-record-field.nx");
    assert!(
        result.errors().is_empty(),
        "Expected optional-sequence record field binding to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_component_optional_sequence_prop_accepts_braced_sequence_literal() {
    let source = r#"
        type ChatBrandLink = { label:string = "docs" }
        component <Brand links?: ChatBrandLink+ /> = { <div /> }
        let brand: Brand = { <Brand links={ <ChatBrandLink /> <ChatBrandLink /> } /> }
    "#;

    let result = check_str(source, "optional-sequence-component-prop.nx");
    assert!(
        result.errors().is_empty(),
        "Expected optional-sequence component prop binding to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_zero_or_more_binding_rejects_incompatible_item_types_with_full_shape() {
    let source = r#"
        type ChatBrandLink = { label:string = "docs" }
        type OtherLink = { href:string = "/docs" }
        let links: ChatBrandLink* = { <OtherLink /> <OtherLink /> }
    "#;

    let result = check_str(source, "zero-or-more-value-mismatch.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("value-type-mismatch")
                && diag.message().contains("ChatBrandLink*")
                && diag.message().contains("OtherLink+")),
        "Expected value-type-mismatch with full occurrence shapes, got {:?}",
        errors
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_optional_sequence_property_rejects_incompatible_item_types_with_full_shape() {
    let source = r#"
        type ChatBrandLink = { label:string = "docs" }
        type OtherLink = { href:string = "/docs" }
        component <Brand links?: ChatBrandLink+ /> = { <div /> }
        let brand: Brand = { <Brand links={ <OtherLink /> <OtherLink /> } /> }
    "#;

    let result = check_str(source, "optional-sequence-property-mismatch.nx");
    let errors = result.errors();
    assert!(
        errors
            .iter()
            .any(|diag| diag.code() == Some("property-type-mismatch")
                && diag.message().contains("ChatBrandLink*")
                && diag.message().contains("OtherLink+")),
        "Expected property-type-mismatch with full occurrence shapes, got {:?}",
        errors
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_function_type_compatibility() {
    let f1 = Type::function(vec![FunctionParam::new("n", Type::int())], Type::string());
    let f2 = Type::function(vec![FunctionParam::new("n", Type::int())], Type::string());
    let f3 = Type::function(
        vec![FunctionParam::new("n", Type::string())],
        Type::string(),
    );

    assert!(f1.is_compatible_with(&f2));
    assert!(!f1.is_compatible_with(&f3));
}

// ============================================================================
// Error Recovery Tests
// ============================================================================

#[test]
fn test_error_recovery_continues_checking() {
    let source = r#"
        let <First a:int /> = <div>{a}</div>
        let <Second x:int /> = <span>{x}</span>
    "#;

    let result = check_str(source, "recovery.nx");

    // Should parse and continue checking even with errors
    assert!(result.lowered_module.is_some());

    // Should have processed both functions
    if let Some(module) = &result.lowered_module {
        let functions = module
            .items()
            .iter()
            .filter(|item| matches!(item, nx_hir::Item::Function(_)))
            .count();
        assert_eq!(functions, 2);
    }
}

// ============================================================================
// Real-World Examples Tests
// ============================================================================

#[test]
fn test_realistic_component() {
    let source = r#"
        let <Card title:string content:string /> =
            <div>
                <h2>{title}</h2>
                <p>{content}</p>
            </div>
    "#;

    let result = check_str(source, "card.nx");
    assert!(result.lowered_module.is_some());
    assert!(result.errors().is_empty() || result.errors().len() < 3);
}

#[test]
fn test_form_component() {
    let source = r#"
        let <Input name:string type:string /> =
            <input name="{name}" type="{type}" />

        let <Form /> =
            <form>
                <Input name="email" type="email" />
                <Input name="password" type="password" />
                <button>Submit</button>
            </form>
    "#;

    let result = check_str(source, "form.nx");
    assert!(result.lowered_module.is_some());
}

// ============================================================================
// Documentation Tests (verify examples work)
// ============================================================================

#[test]
fn test_readme_example() {
    let source = r#"
        let <Button text:string /> = <button>{text}</button>
    "#;

    let result = check_str(source, "readme.nx");
    assert!(result.lowered_module.is_some());
}

#[test]
fn test_generic_records_example_type_checks() {
    let source = include_str!("../../../examples/nx/generic-records.nx");

    let result = check_str(source, "generic-records.nx");
    assert!(
        result.errors().is_empty(),
        "Expected examples/nx/generic-records.nx to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_component_example_with_update_records() {
    let source = include_str!("../../../examples/nx/component.nx");

    let result = check_str(source, "component.nx");
    assert!(
        result.errors().is_empty(),
        "Expected examples/nx/component.nx to type check, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
    let module = result.lowered_module.expect("lowered module");
    assert!(
        matches!(
            module.find_item("Counter.State.Update"),
            Some(nx_hir::Item::Record(_))
        ),
        "Expected the Counter example's state to have an update record"
    );
    assert!(
        matches!(
            module.find_item("Counter.State.Property"),
            Some(nx_hir::Item::Union(union_def)) if union_def.property_target().is_some()
        ),
        "Expected the Counter example's state to have a property union"
    );
}

// ============================================================================
// Former primitive spellings
// ============================================================================

fn messages_for(source: &str, file_name: &str) -> Vec<String> {
    check_str(source, file_name)
        .diagnostics
        .iter()
        .map(|diag| diag.message().to_string())
        .collect()
}

#[test]
fn test_boolean_diagnostics_name_the_canonical_type() {
    let if_condition = messages_for(
        r#"let <A s:string /> = { if s { 1 } else { 2 } }"#,
        "if-condition.nx",
    );
    assert!(
        if_condition.contains(&"If condition must be boolean, found string".to_string()),
        "got {:?}",
        if_condition
    );

    let logical_operator = messages_for(r#"let <A s:string /> = { s && s }"#, "logical-and.nx");
    assert!(
        logical_operator.contains(
            &"Logical operator And requires boolean operands, found string and string".to_string()
        ),
        "got {:?}",
        logical_operator
    );

    let logical_not = messages_for(r#"let <A s:string /> = { !s }"#, "logical-not.nx");
    assert!(
        logical_not.contains(&"Logical NOT requires boolean, found string".to_string()),
        "got {:?}",
        logical_not
    );

    let property_condition = messages_for(
        r#"
            external component <Notice density:string />
            let <A s:string /> = <Notice if s { density="tight" } else { density="wide" } />
        "#,
        "property-condition.nx",
    );
    assert!(
        property_condition
            .contains(&"property-list if condition expects boolean, found string".to_string()),
        "got {:?}",
        property_condition
    );
}

#[test]
fn test_no_diagnostic_names_a_former_primitive_spelling() {
    let sources: &[(&str, &str)] = &[
        (r#"let <A s:string /> = { if s { 1 } else { 2 } }"#, "a.nx"),
        (r#"let <A s:string /> = { s && s }"#, "b.nx"),
        (r#"let <A s:string /> = { !s }"#, "c.nx"),
        (
            r#"
                external component <B v:float64 />
                let <A /> = <B v=1 />
            "#,
            "d.nx",
        ),
    ];

    for (source, file_name) in sources {
        for message in messages_for(source, file_name) {
            for stale in ["bool", "i32", "i64", "f32", "f64"] {
                assert!(
                    !message
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| word == stale),
                    "diagnostic names the removed spelling '{}': {}",
                    stale,
                    message
                );
            }
        }
    }
}

#[test]
fn test_capitalized_primitive_spellings_are_not_primitives() {
    let source = r#"
        external component <B v:INT64 />
        let <Host /> = <B v=1 />
    "#;

    let result = check_str(source, "capitalized-primitive.nx");
    assert!(
        !result.errors().is_empty(),
        "Expected 'INT64' to be an ordinary named type, not the int64 primitive"
    );

    let canonical = r#"
        external component <B v:int64 />
        let <Host /> = <B v=1 />
    "#;
    let ok = check_str(canonical, "canonical-primitive.nx");
    assert!(
        ok.errors().is_empty(),
        "Expected the canonical spelling to type check, got {:?}",
        ok.diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_user_defined_type_may_take_a_former_primitive_name() {
    // `i64` was a primitive spelling before the rename and is an ordinary name now, so a user
    // may declare a type with it.
    let source = r#"
        type i64 = { value:int }
        type Holder = { n:i64 }
    "#;

    let result = check_str(source, "user-defined-i64.nx");
    assert!(
        result.errors().is_empty(),
        "Expected a user-defined type named 'i64' to resolve, got {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn test_int_is_a_primitive_and_is_not_displaced_by_a_user_declaration() {
    // `int` is a primitive, so a same-named declaration does not capture uses of the name —
    // exactly as for `string` or `boolean`. Binding a string to `n:int` must still be rejected.
    let source = r#"
        type int = { value:string }
        external component <B n:int />
        let <Host /> = <B n="hello" />
    "#;

    let result = check_str(source, "user-defined-int.nx");
    assert!(
        !result.errors().is_empty(),
        "Expected `n:int` to resolve to the primitive and reject a string binding"
    );
}

/// Top-level values are inferred in declaration order, so an initializer can read a value declared
/// before it whatever order the prepared bindings happen to iterate in.
#[test]
fn top_level_values_are_inferred_in_declaration_order() {
    let result = check_str(
        r#"
        let a = 1
        let b = {a + 1}
        let c = {b + 1}
        let d = {c + 1}
        let e = {d + 1}
        "#,
        "value-order.nx",
    );
    assert!(result.errors().is_empty(), "{:?}", result.diagnostics);
    for name in ["b", "c", "d", "e"] {
        assert_eq!(
            result
                .type_env
                .lookup(&nx_hir::Name::new(name))
                .map(|ty| ty.to_string()),
            Some("int".to_string()),
            "value '{}'",
            name
        );
    }
}

#[test]
fn test_a_property_mismatch_under_conditions_is_reported_once_per_element() {
    let source = r#"
        type Theme = { accent:string size?:int }
        component <Badge accent:string size?:int /> = { <div /> }
        let flag = true
        let theme = <Theme accent=5 if flag { size=1 } if flag { size=2 } />
        let badge() = <Badge accent=6 if flag { size=1 } />
    "#;

    let result = check_str(source, "conditional-mismatch-once.nx");
    let mismatches = result
        .errors()
        .into_iter()
        .filter(|diag| diag.message().contains("accent"))
        .count();
    assert_eq!(
        mismatches,
        2,
        "{:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| (diag.code(), diag.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn inactive_property_branches_are_statically_checked() {
    for source in [
        "let root() = <box if false { value={missing} } />",
        "type User = { age:int = 30 }\nlet root() = <User if false { age=\"wrong\" } />",
    ] {
        let checked = check_str(source, "inactive-properties.nx");
        assert!(!checked.is_ok(), "inactive branches must still be checked");
    }
}

#[test]
fn record_calls_resolve_types_without_reclassifying_factories_or_values() {
    for call in ["User()", "Alias(1)", "User(1, 2)"] {
        let checked = check_str(
            &format!(
                "type User = {{ age:int = 30 }}\ntype Alias = User\nlet root() = {{ {call} }}"
            ),
            "record-call.nx",
        );
        assert_eq!(checked.errors().len(), 1, "{:?}", checked.errors());
        assert_eq!(
            checked.errors()[0].code(),
            Some("record-construction-requires-element")
        );
    }
    let accepted = check_str("type User = { age:int = 30 }\nlet make(age:int): User = <User age={age} />\nlet root() = { make(42) }", "factory.nx");
    assert!(accepted.is_ok(), "{:?}", accepted.errors());
}

#[test]
fn generic_record_calls_and_shadowing_keep_their_semantic_classification() {
    let rejected = check_str(
        "type Box = { T:type value:T }\nlet root() = { Box(42) }",
        "generic-call.nx",
    );
    assert_eq!(rejected.errors().len(), 1, "{:?}", rejected.errors());
    assert_eq!(
        rejected.errors()[0].code(),
        Some("record-construction-requires-element")
    );
    let accepted = check_str(
        "type Box = { T:type value:T }\nlet root() = <Box T=int value=42 />",
        "generic-element.nx",
    );
    assert!(accepted.is_ok(), "{:?}", accepted.errors());
    let shadowed = check_str(
        "type User = { value:int }\nlet f(User: <function value:int />: int): int = { User(1) }",
        "shadowed.nx",
    );
    assert!(
        shadowed
            .errors()
            .iter()
            .any(|error| error.code() == Some("positional-call-of-function-value")),
        "{:?}",
        shadowed.errors()
    );
    assert!(!shadowed
        .errors()
        .iter()
        .any(|error| error.code() == Some("record-construction-requires-element")));
}

#[test]
fn intrinsic_content_cannot_conflict_with_body_content() {
    for source in [
        "let root() = <box if true { content=1 }><child /></box>",
        "let root() = <box content=1><child /></box>",
    ] {
        let checked = check_str(source, "content-conflict.nx");
        assert!(
            checked
                .errors()
                .iter()
                .any(|error| error.code() == Some("intrinsic-content-conflict")),
            "{:?}",
            checked.errors()
        );
    }
}

#[test]
fn defaulted_required_properties_reject_explicit_empty_conditional_bindings() {
    let checked = check_str(
        r#"type Defaults = { tags: string+ = { "a" } }
        let root() = <Defaults if true { tags={} } />"#,
        "defaulted-required-empty.nx",
    );
    assert!(
        checked
            .errors()
            .iter()
            .any(|error| error.code() == Some("record-field-type-mismatch")),
        "a default does not make an explicit empty binding valid: {:?}",
        checked.errors()
    );
}

#[test]
fn an_else_if_causes_no_other_error() {
    for source in [
        "let f(n: int): int = { if n == 1 { 1 } else if n == 2 { 2 } else { 3 } }",
        "external component <Box width: int />\n\
         let f(a: boolean) = <Box if a { width=1 } else if !a { width=2 } else { width=3 } />",
        "type S = idle | busy\n\
         let f(done: boolean, s: S): int = { if done { 0 } else if s is { idle => 1 busy => 2 } }",
    ] {
        let messages: Vec<_> = check_str(source, "else-if.nx")
            .all_diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.message().to_string())
            .collect();
        assert_eq!(messages.len(), 1, "`{source}`: {messages:?}");
        assert!(messages[0].contains("NX has no `else if`"), "{messages:?}");
    }
}
