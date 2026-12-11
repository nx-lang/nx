# The `nx-api` codegen session tests, mapped to what the TypeScript runtime runs

Task 8.3 of `add-typescript-session`. The Rust session is tested against NX source by 78 tests of
`crates/nx-api/tests/codegen/`: 38 in `ir_session_tests.rs`, 35 in `ir_session_update_tests.rs` and
5 in `ir_session_meter_tests.rs`. This file maps each to what holds the TypeScript runtime to the
same behavior. (The design and the tasks said 73, which left out the meter tests.)

## What a test is mapped to

- **A session script**, `specs/value-stream/runtime/<program>/<module>--<root>.json`. The Rust
  runner records the batches, the mirror's value, the fuel, the meter report and each dispatch's
  effects for every step; `runtime/typescript/test/session-scripts.test.mjs` replays the script and
  must give the same, byte for byte, on three runs. Written below as `program/Root`.
- **A render-once record**, an entry of `specs/value-stream/render-once/<program>.json`: the value,
  the fuel and the meter report of one root, or the code it fails with, which
  `test/render-once.test.mjs` checks. Written below as `program::root`.
- **A check written by hand** in `runtime/typescript/test/`, named by its file and its label. The
  13 checks of `session-audit.test.mjs` are the tests no corpus program can hold: a corpus root has
  to give in ordinary evaluation what the session gives, and these are the roots where the two
  differ by design, the comparisons of the two, and the checks of a diagnostic's message.
- **Does not apply**, with the reason.

The corpus program `specs/ir-conformance/session-audit` was added for this audit. It holds the
programs of the tests that no other corpus program held: 44 render-once records and 25 session
scripts.

## What the audit found

Two differences in the TypeScript runtime, both fixed with the audit:

1. **`diff` over records that hold deferred markup did not end.** `diff` keeps a fragment an
   `envContent` node yielded as it is, to compare it by computation, and the equality then walked
   the fragment's own fields, which reach themselves. Rust's `values_equal` compares such a
   fragment as the markup formula it stands for. The TypeScript equality now does the same
   (`formulaOf` in `src/evaluate.ts`), and compares two formulas by computation whether or not the
   evaluation has an operation budget; before, an evaluation with no budget compared them as
   records. That changes ordinary evaluation too, not only a session's render: `diff`, `==` over
   records and patterns in `evaluateFunction` or a component's lifecycle with no `maxOperations`
   now leave out a state field only a handler body reads, as they did under a budget and as Rust
   does. `test/session-audit.test.mjs` pins it: "ordinary evaluation compares two markup formulas
   by computation with and without an operation budget".
   Found by `session-audit::diffAlike`, `diffUnlike`, `diffForced`, `diffDeferred` and `diffOther`.
2. **A flush wrote a node again when a computation gave an equal handler that was another
   object.** `sameWritten` took two handlers for the same only when they were one object; Rust's
   `same_written` compares them by node and capture. A root value that changed under a kept record
   whose markup holds a handler made the flush build that markup's nodes again, where Rust writes
   nothing. Found by `session-audit/Bodies`, step 7.

No Rust bug was found.

## `ir_session_tests.rs` (38)

| Test | Covered by |
| --- | --- |
| `an_authored_component_is_replaced_by_its_output` | `components/root`; `session.test.mjs`: "a component is rendered in place" |
| `a_component_root_takes_its_arguments_by_name_and_its_state_from_its_defaults` | `session-updates/Counter` (the prop `start` given, the state default `{start}`); `session-audit/Rows.wide` (`count` given, two state defaults that read it); `rows/Page` |
| `a_root_that_is_no_entrypoint_is_refused` | `session.test.mjs`: "the guards are the options', and a bad one is refused" (`nx-ir-missing-entrypoint`) |
| `a_fragment_that_is_dropped_is_not_evaluated` | `session-audit::dropped`, `session-audit::placedFailing#divides`; `session-audit.test.mjs` under the test's name for the fragment that is never placed, which ordinary evaluation fails |
| `a_member_read_forces_a_fragment` | `session-audit::memberRead#n`, `session-audit::madeAlike#n` |
| `a_function_that_returns_a_fragment_is_instantiated_where_it_is_placed` | `session-audit::threeRows` (three instantiations of one template in its meter report); `rows-function/page` |
| `markup_reads_the_environment_of_its_place` | `session-audit::boxedMarkup`, `boxedPieces`, `boxedText`, `boxedChoice`; `environment-placed-content::viaArgument`, `viaFunction`, `viaValue`, `viaRecord` |
| `a_fragment_passes_through_the_overrides_of_every_body_on_its_way` | `session-audit::throughBodies` |
| `a_record_that_holds_markup_is_data_computed_where_it_is_written` | `session-audit::recordOfMarkup`; `environment-placed-content::viaRecord` |
| `an_operation_that_reads_markup_runs_it_where_the_operation_is` | `environment-placed-content::equal`, `environment-placed-content::typeOnly` |
| `a_record_intrinsic_copies_and_compares_deferred_markup_without_running_it` | `session-audit::viaMember`, `viaApply`, `diffAlike`, `diffUnlike` |
| `deferred_markup_compares_alike_whether_or_not_forcing_captured_it` | `session-audit::diffForced`, `diffDeferred`, `diffOther` |
| `comparisons_agree_with_ordinary_evaluation_for_every_shape_of_markup` | `session-audit.test.mjs` under the test's name: the same 29 shapes, 4 handler shapes and 6 placed copies, the session against `evaluateFunction` and `initializeComponent` of this runtime |
| `a_pattern_compared_by_equality_runs_no_deferred_markup` | `session-audit::patternOverMarkup` |
| `a_state_default_that_holds_markup_is_settled_where_the_component_starts` | `environment-placed-handlers/Page` (`seed` reads "light" under "later") |
| `a_markup_formula_a_host_supplies_is_placed_where_the_component_puts_it` | `session-audit.test.mjs` under the test's name |
| `a_descriptor_inside_data_is_rendered_where_the_data_is_placed` | `session-updates/Tabs`; `session-audit/Records` |
| `a_float_a_host_passes_at_an_int_field_is_an_int_only_within_the_safe_range` | `host-values::typedFields#ints`, `#wholeFloat`, `#negativeZero`, `#safeLimit`, `#negativeSafeLimit`, `#beyondSafe`, `#twoToThe60`, `#beyond64Bits`, `#huge`, `#fraction` |
| `a_computed_int_beyond_the_safe_range_is_a_wrapping_64_bit_int` | Does not apply: Rust wraps at 64 bits and this runtime holds a float, as `docs/nx-ir-format.md` states. The shared range is `host-values::squared#safe` and `negated#zero`; this runtime's own behavior is `session.test.mjs`: "a whole number beyond 2^53 at an int field is the float it is, and never wraps" |
| `a_function_that_renders_itself_ends_at_a_guard` | `session-audit.test.mjs` under the test's name (`maxFuel`, and under the defaults the instance depth or the engine's own stack); `session.test.mjs`: "template nesting is bounded" |
| `a_function_that_renders_itself_ends_at_the_stack_budget_of_a_small_stack` | Does not apply: this runtime has no `maxStackBytes`. A stack the engine runs out of is `nx-ir-resource-limit` with the limit `engine`: `session.test.mjs`: "an unbounded recursion of fragments fails with a resource limit and no value" |
| `runaway_loops_stop_at_the_output_limits` | `session.test.mjs`: "a loop that does not end stops at the output limit", and the same "in a small heap" |
| `a_loop_stops_at_the_fuel_where_it_takes_less` | `session-audit.test.mjs` under the test's name |
| `a_loop_that_makes_no_node_stops_at_the_item_limit` | `session.test.mjs`: "a loop that makes no node stops at the item limit" |
| `a_value_hole_counts_its_items_once` | `session.test.mjs`: "what maxLiveItems counts"; every script entry records `liveItems` |
| `a_range_iterates_in_order_and_a_keyed_range_checks_its_keys_first` | `session-audit::ranged`; `session-audit.test.mjs` under the test's name for the keyed range, which ordinary evaluation does not refuse |
| `an_output_cap_stops_a_build` | `session.test.mjs`: "a build fails at the node that passes maxLiveNodes"; the limit probes of `specs/value-stream/runtime/probes/` |
| `rendering_once_is_not_bound_by_the_batch_size` | `session-audit.test.mjs` under the test's name |
| `nested_components_end_at_the_component_depth` | `session.test.mjs`: "component nesting is bounded" |
| `the_default_component_depth_is_a_hundred_where_the_stack_allows` | `session.test.mjs`: "component nesting is bounded" (99 levels render, 100 fail at the default) |
| `an_svg_subtree_is_typed_in_its_namespace` | `session-audit::namespaced` |
| `an_image_without_templates_is_refused` | `session.test.mjs`: "an image without templates is refused, and still evaluates" |
| `a_top_level_element_reads_the_environment_of_each_place_it_is_read_in` | `session-audit::labelTwice`, `session-audit::labelMixed` |
| `equality_reads_the_elements_a_list_or_a_record_holds` | `session-audit::sameList`, `otherList`, `sameRecord`, `otherRecord` |
| `a_descriptor_a_host_supplies_is_normalized_as_props_are` | `session-audit::hosted#defaulted`, `hosted#titled`; `session-audit.test.mjs` under the test's name for what is refused |
| `output_nested_through_calls_is_bounded_by_the_instance_depth_and_not_the_call_depth` | `session-audit.test.mjs` under the test's name |
| `fuel_counts_derived_runs_bodies_and_overrides` | `session-audit::fuelPlain` (2), `fuelDerived` (4), `fuelGated` (6), `fuelProvided` (5), `fuelInBlock` (6), `fuelInExpression` (5), `fuelUpdated` (5), `fuelFormula` (10), `fuelNested#zero`, `#one`, `#two` (4, 8, 12) |
| `root_environment_values_count_against_the_input_limit` | `session-audit.test.mjs` under the test's name |

## `ir_session_update_tests.rs` (35)

| Test | Covered by |
| --- | --- |
| `appending_keyed_rows_is_one_splice` | `session-audit/Rows`, steps 2 and 3; `rows/Page` |
| `swapping_two_keyed_rows_is_two_moves_and_keeps_their_state` | `session-audit/Rows.wide` |
| `rotating_the_first_keyed_row_to_the_end_is_one_move` | `session-audit/Rows`, steps 6 and 7 |
| `reversing_keyed_rows_moves_all_but_one` | `session-audit/Rows`, steps 8 to 11 |
| `a_keyed_row_of_several_items_moves_item_by_item` | `session-audit/PairRows`; `session-updates/Listing` |
| `a_key_that_is_the_index_matches_rows_as_position_does` | `session-audit/PairRows` and `session-updates/Listing`, whose `key i` rows are written and never moved. The test's comparison with a second program that writes no key is not made |
| `a_repeated_key_fails_the_flush_and_leaves_the_session_as_it_was` | `session-audit/Rows`, steps 12 to 16, for the key of the type; `session-audit.test.mjs` under the test's name for the five kinds of key and what the diagnostic says of each |
| `a_repeated_key_fails_a_build` | `session-audit.test.mjs` under the test's name |
| `matching_a_key_costs_what_comparing_it_with_itself_does` | `session-audit.test.mjs` under the test's name; `session-audit::keyInFunction` for the loop that is no `for` block |
| `markup_handed_to_a_component_reads_its_place_and_follows_it` | `session-audit/PlacedPage`, steps 0 and 1 (one `SET`, fuel 2) |
| `a_handler_in_placed_markup_reads_where_it_was_written_and_runs_against_its_builder` | `session-audit/PlacedPage`, steps 2 to 6 |
| `a_flush_that_reaches_a_guard_writes_nothing_and_drops_its_inputs` | `session-audit/Rows.live-nodes` |
| `a_dispatch_is_taken_in_sequence_and_a_dropped_handler_is_stale` | `session-audit/Rows`, steps 17 to 21 (a token the session never gave, and a reset); `session-api.test.mjs`: "a dispatch batch is checked against the session's epoch and sequence, and bytes and actions mix" |
| `a_string_no_node_holds_any_longer_is_freed` | `session-audit/Rows`, steps 0 and 1: the `.nxcs` file holds the batch, with the string it sends and the one it frees |
| `an_override_around_where_markup_was_written_does_not_run_its_placed_hole` | `session-audit/Written` (fuel 2) |
| `a_top_level_value_placed_under_two_overrides_follows_each_across_a_flush` | `session-audit/Badges` |
| `a_record_follows_the_override_where_it_was_written_and_its_markup_the_place` | `session-audit/Carded` |
| `a_components_props_run_hole_by_hole` | `session-audit/Props` (fuel 7, then 8) |
| `a_host_record_out_of_its_types_order_is_placed_field_by_field` | `session-audit::hosted#outOfOrder` |
| `a_handler_under_an_override_that_changes_reads_the_new_value` | `session-updates/Themed` |
| `a_handler_in_placed_markup_follows_the_override_around_where_it_was_written` | `session-audit/Saving` |
| `a_handler_a_function_makes_in_placed_markup_follows_the_override_around_the_markup` | `session-audit/Called` |
| `an_override_that_changes_runs_only_its_readers` | `session-audit/Readers` (fuel 2) |
| `a_top_level_value_that_holds_markup_is_kept_across_flushes` | `session-audit/KeptPlain` (fuel 3) |
| `a_kept_fragment_is_made_again_when_the_override_around_it_changes` | `session-audit/Kept` (fuel 4) |
| `a_handler_a_prop_default_makes_follows_the_override_around_the_use` | `session-audit/Defaulted` |
| `a_handler_an_environment_default_makes_follows_the_override_around_the_read` | `session-audit/FromEnvironment` |
| `a_top_level_handler_two_components_use_belongs_to_each` | `session-audit/Both` |
| `a_kept_record_that_holds_a_handler_keeps_its_owner_when_a_root_value_changes` | `session-audit/Cards`, `session-audit/Bodies`, `session-audit/Owner` |
| `a_root_default_that_reads_the_environment_follows_set_environment` | `session-audit/greeted`, `session-audit/Root`; `session-updates/localized` |
| `overrides_a_host_enters_reach_their_readers_when_only_they_change` | Does not apply: this session takes its environment as root values by name, and a host has no `$env` entries of its own to enter (design, *As built (part B1)*). A root value that changes alone is `session-updates/Themed`, steps 4 to 7 |
| `a_record_built_from_values_is_replaced_whole_and_one_written_inline_is_not` | `session-audit/Records`; `session-updates/Tabs` |
| `a_handler_in_content_of_a_component_under_an_element_follows_the_override_above` | `session-audit/Shapes`, which holds the test's shapes side by side under one override; `session-updates/Nested` |
| `handlers_under_random_nestings_follow_the_overrides_around_them` | In part. The test draws programs at random and holds the session to Rust's rebuild model, which this runtime does not have; what holds this runtime is Rust's record. `session-audit/Shapes` fixes one nesting of each kind the generator draws from (elements, components with and without state, content, a named prop, provides of the same and of another value, branches with and without an `else`, loops by position and by a key whose order changes), and taps every handler after each change, a root value and a reset. Random programs are not run |
| `handlers_under_kept_rows_branches_and_stateful_components_follow_the_override_above` | `session-audit/Shapes`: the test's eight shapes |

## `ir_session_meter_tests.rs` (5)

| Test | Covered by |
| --- | --- |
| `a_component_body_that_is_an_if_has_a_node_site` | `session-audit/Gated`: the meter report of step 1 |
| `deferred_markup_is_charged_where_it_is_made_and_where_it_is_placed` | `session-audit::fuelProvided`: its meter report |
| `selecting_a_row_is_counted_in_template_terms` | `rows/Page`, steps 0 to 3: the same events over 3 rows, where the test counts them over 1,000 |
| `counts_are_the_same_on_every_run` | `session-scripts.test.mjs` runs every script three times against one record; `session-bundles.test.mjs` |
| `render_once_reports_what_start_reports` | `render-once.test.mjs` holds the start of every session script to `renderOnce`'s value, fuel and meter report |

## Totals

Of the 78 tests, 75 are covered, one of them in part (the random nestings), and three do not
apply: the wrapping 64-bit int, the stack budget, and the overrides a host enters. Of the 75, 16
are covered by what was there before the audit: the other corpus programs, their scripts and the
checks of `session.test.mjs`. The other 59 rest, in whole or in part, on the `session-audit`
program or on `session-audit.test.mjs`.
