> Renames to read through in older entries: 2026-09-19 `formoxus::reflect::X` → `formoxus::X` ([derive-path removal](derive_path_removal.md)); 2026-09-29 `SelectChoice`→`Choice`, `ValuesByPath`→`ValuesStore`, `ButtonType::Button`→`Action`, all CSS classes `fx-`-prefixed ([CSS vocabulary](css_class_vocabulary.md)). 2026-10-10 crate `formoxus-attrs` → `formoxus-spec`. 2026-10-16 module `members` → `nodes`, `FormMember` → `Node`, `RenderCtx` → `NodeContext`, `OptionMember` → `OptionNode`, `*_member` builders → `*_node`, `FormField` → `Field`. 2026-10-20 `formoxus_spec::Element` → `HtmlElement`; component `Input` → `InputView`. 2026-10-31 (branch `sets`) `ListSet` → `ListNode`, `VariantSet` → `VariantNode` (`nodes/list_node.rs`, `variant_node.rs`); `FixedKey::ListSet`/`VariantSet`(+`Legend`) → `List`/`Variant`(+`Legend`), `classes_plus:` names `list`/`variant`(`_legend`); classes `fx-list-set` → `fx-list`, `fx-variant-set` → `fx-variant`. Same day `FieldSet` → `StructNode` (`nodes/struct_node.rs`), `FixedKey::FieldSet`(+`Legend`) → `Struct`(+`Legend`), written `struct`/`struct_legend`, class `fx-field-set` → `fx-struct`. 2026-11-03 (box 11) rows → items: `FixedKey::ListRow(s)`/`AddRowButton`/`RemoveRowButton`/`MoveRow*` → `ListItem(s)`/`AddItemButton`/…, classes `fx-list-row(s)`/`fx-button-add-row`/`-remove-row` → `fx-list-item(s)`/`fx-button-add-item`/`-remove-item`, `field_kind::row` → `item`. 2026-11-08 `formoxus::Path<T>` → `ModelPath<T>` (`path!` and the `path` module unchanged; issue #21), `nodes::model_path` → `path_without_variants`. 2026-11-10 (#21, branch `paths`) live paths `String`/`&str` → `formoxus::path::NodePath`, and the free fns on them → methods: `qualify` → `join`/`join_item`, `variant_segment` → `join_variant`, `owns(nested, p)` → `p.starts_with(&nested)` (ARGUMENT ORDER FLIPS, true on the root), `ensure_owned` → `ensure_starts_with`, `path_without_variants` → `NodePath::without_variants`, `resolve_indices` → `ModelPath::resolve`; `FormSpec` builders take `&ModelPath<T>`, not `&str` ([indexed paths](indexed_paths.md)). 2026-11-11 `Widget` split: `ACCEPTS`/`ACCEPTS_OPTIONAL`/`TAKES_CHOICES`/`render`/`value_when_empty` → `LeafWidget` ([widget trait family](widget_trait_family.md)). 2026-11-22 (#22/#23, branch `bound`, [bound field](bound_field.md)) `widgets::FieldHandle` → `formoxus::bound_field::BoundField<K>`, `WidgetCommon` folded into it, `props.field_handle()` → `props.field()`, `WidgetProps::new` → `detached`; `ValuesStore`/`ErrorsStore` handed out as `stores::{ValuesView, ErrorsView}`, `ErrorsStoreExt` → `ErrorsView` methods, `use_form_values` gone; `ValuesByPath`/`FilesByPath` (from `nodes::`) and `ErrorsByPath` (from `form::`) → `formoxus::stores::`.

**Index rule: one line per entry, under ~200 chars. Detail goes in the topic file, never here** — this file is truncated past ~24KB.

## Start here / how Todd works
- [**START HERE: next session**](next_session.md) — **2026-12-13**: renamed-enum fix + rust-version 1.100 (uncommitted); **2026-12-04**: `cet` merged (not pushed); MODEL_CONSTRAINTS_PLAN on `constraints`: all decided but A (trait impl list); #18 startup walk is the next plan
- [User role](user_role.md) — Todd writes core library code; I write tests, plans, memory, investigate; he edits the same files concurrently — re-read first
- [Todd owns the runtime](feedback_todd_owns_the_runtime.md) — plans give what, why, traps; no finished code unless he asks; tests ahead: NO implementation; docs + dev-facing messages are MINE
- [Straight double quotes](feedback_straight_quotes.md) — emitted text quotes values as `Remove "x"`, never curly or single; HTML tests see `&#34;`
- [Show scope before writing code](feedback_show_scope_before_writing_code.md) — RECURRING: a "yeah" is not approval to write code; say what would change, then wait
- [Reply format](feedback_numbered_not_bulleted.md) — replies: NUMBERS for him to act on, LETTERS to respond to, no bullets
- [Plan task-list format](feedback_plan_task_list_format.md) — plans render in VS Code preview: `- [ ] **N.** …` + blank line before lists; `N. [ ]` hides numbers
- [Dev vs user](dev_vs_user_vocabulary.md) — "dev" builds an app with formoxus, "user" uses that app, "Formoxus dev" changes formoxus; correct Todd when he slips
- [Radical refactors on a branch](feedback_radical_refactors_on_a_branch.md) — big refactor on a branch: one breaking change beats many green steps; compiler errors are the to-do list
- [Macro first](feedback_macro_first.md) — optimize for `form!`; a hand-built `FormSpec` must call builders in order and gets a clear panic, not an order-free redesign
- [One function, not two](feedback_one_function_not_two.md) — extend an existing function (tag/param/enum) over adding a near-duplicate; migration cost alone does not win
- [Hard to misuse, then docs](feedback_hard_to_misuse.md) — a wrong use that compiles: reshape the API so it takes effort (pub(crate) + one method doing every step); docs are the fallback
- [Raise parked gaps when built on](feedback_raise_parked_gaps_when_built_on.md) — new code on a path a known-limitation comment/`*_yet` test warns about: say so; #13 came from one
- [Models stay plain](models_stay_plain.md) — no consumer-named attributes (formoxus::, ithell::) on models, even dependency-free ones; vocabulary crates naming no consumer (cet::, cet_storage::) may (revised 2026-12-07)
- [Renderable](renderable.md) — DECIDED 2026-11-29 (box 12): leaves, groups of NAMED fields, lists, sets of anything but Option; unlisted tuple structs refused; why
- [cet crate](cet_crate.md) — OWN REPO since 2026-12-04 (github.com/toddobryan/cet at ../cet, path dep until publish); value types + model constraints; NO feature gate
- [Model constraints split](model_constraints_split.md) — DECIDED 2026-12-04: which constraints go on the model (cet::min…; cet_storage::unique, readonly, computed since 2026-12-07), which the type says (empty text = None), which in table!/form!
- [Transparent not followed](transparent_not_followed.md) — DECIDED 2026-11-26 (W): no newtype is special; register via `fields::Newtype<T, F>`; fallback only if obnoxious
- [Compile-time type registry](compile_time_type_registry_probe.md) — BUILT 2026-11-27 (plan AB; guide = `type_registry.rs` module docs): `types!` lists, libraries by replay, per-form lists, app list installed as overrides; probe evidence
- [No PR per change](no_pr_per_change.md) — commit/push only when told; memory rides along mid-work, but at END of a session commit+push it by default; `just hooks` once per machine for the fmt pre-commit hook

## Plan
- [MVP scope](mvp_scope.md) — road to publish, 2026-11-24: custom fields (#28) → grammar docs (A1) → re-export audit → doc pass (A2) → `wasm-opt`; #26 after publishing
- [Pre-publish checklist](pre_publish_checklist.md) — RAISE WHEN PUBLISHING COMES UP: wasm-opt, the doc pass, facet version, macro-side `regress`, the public-API + import-ergonomics pass, a dead-link scan of the built docs, logging dropped upload errors and duplicate choice labels, consistent `use` style
- [Parked: validate_values](parked_validate_values.md) — Todd wants these back: `validate_values`, `collect_values`→`ValuesByPath`, typed path keys (BREAKING, so pre-publish)
- [Formoxus feature parity](formoxus_feature_parity.md) — vs Django + leptos_form; **#6 DONE 2026-10-01: `required: true` on a non-optional bool = must be ticked**
- [Lint config](lint_config.md) — RAISE PERIODICALLY: why `unused_qualifications` is off (rsx! false positives), how to sweep; run `just clippy-web` now and then (not in ci)
- [private_intra_doc_links](private_intra_doc_links_question.md) — RESOLVED 2026-11-09: fires in both modes, public `docs` run dropped; hidden-item and hand-written HTML links go unchecked
- [Formoxus roadmap](formoxus_roadmap.md) — STALE, superseded by mvp_scope; kept for derive-path history
- [Running to-do queue](next_up_two_todos.md) — 2026-09-18 wire rework (leaves over the wire, `Submission<T>`); mostly historical

## Core design
- [Django parallel design](django_parallel_design.md) — 2026-10-16 GOAL = FEWER CONCEPTS; DECIDED: Field + Widget traits, typed ChoiceField, field registry, async server validation: Django mapped onto formoxus; name inventory; FormDef/XForm/Context to hide FormSpec+FormState; open A–F
- [Facet form design decisions](facet_form_design_decisions.md) — the big one: vtables not FromStr, "" IS absence, Form vs FormState, `[]` row selectors, buttons, Option peeling
- [Indexed paths](indexed_paths.md) — BUILT 2026-11-03: `path!(M.list[i])` one Vec item, `path!(M.set[= v])` one set item by value, for an error; resolved to the item key; `Path` no longer `Copy`
- [Structure on the wire](structure_on_the_wire.md) — #13 DESIGN: variant name + row keys cross at the container's path; state owns them, store holds leaves; `RawValue`
- [Trim by default](trim_by_default.md) — #16 DECIDED, not built: trim at parse (raw kept), `trim: false` opts out, password defaults to no-trim; check numbers
- [Lists and sets](lists_and_sets.md) — BUILT 2026-11-03 (decided 10-31): replaces `allow_reordering`; `Vec` = list (`<ol>` + ↑/↓), `Def::Set` = set (`<ul>`, sorted, no dups); `formoxus/SETS_PLAN.md`
- [Variant paths in form!](variant_paths_in_form_macro.md) — #15: `$Enum::Variant` (enum named for the `match`), REQUIRED `?` on Options, `.0` tuple fields, nested blocks, FormSpec panics on bad paths
- [Facet form spike](facet_form_spike.md) — origin of the reflection path: RenderCtx, one component per leaf, `$Variant` segments, retiring the derive path
- [Derive-path removal](derive_path_removal.md) — 2026-09-19: derive path deleted, `reflect` flattened to the crate root; three traps hit doing it
- [Bound field](bound_field.md) — BUILT 2026-11-22: `BoundField<K>` per node kind, read-only views; why not one type, sealed `NodeKind`, `Items`, `Editing`; keys-only reads use store `iter()`
- [Prelude is the one list](prelude_is_the_one_list.md) — the prelude is the only export list; internal code uses full module paths; 2026-11-09: NO new re-exports until publish (exception: `FormoxusTypes`, AC)
- [No shared string type](no_shared_string_type.md) — DECIDED 2026-11-12: no imstr/Arc<str> swap, it would leak into the public API; only `NodePath`'s private field could change
- [Widget is the umbrella word](widget_is_the_umbrella_word.md) — "widget", never "control"; why the 2026-09-19 rename was reversed
- [WidgetSlot dispatch](widget_slot_dispatch.md) — how `form!` picks leaf vs set widget builder by the field's shape: const-generic `WidgetSlot<IS_SET>`, failure codes
- [Error model design](error_model_design.md) — `ValidationError<T>`/`ValidationMessage` BUILT 2026-09-30, C4 BUILT 2026-11-03; its `ErrorsStore` section is SUPERSEDED by `formoxus/ERRORS_PLAN.md` (errors leave the nodes)
- [Errors here vs within](errors_here_vs_within.md) — 2026-10-09: `has_errors_here` (own, for rendering) vs `has_errors_within` (subtree, for validate); they can never agree
- [Config cascade](config_cascade.md) — app → form → field via Dioxus context; RULE: resolve at the `Form` boundary, never call `defaults()` while rendering
- [File table: Signal, not Store](files_table_signal_not_store.md) — DECIDED 2026-11-16: store `remove`/`clear` don't wake a key's readers, so per-widget isolation needs `Option` + `None`
- [IndexMap store: not worth it](indexmap_store_not_worth_it.md) — ASKED TWICE: feasible (~150 lines, extension trait) but `ordered_values` stays; upstream PR if ever
- [Const shape walk blocked](const_shape_walk_blocked.md) — compile-time checks are FREE `const _` items with `shape_of`, not `const {}` in a generic fn; a type error stops them, so use `on_unimplemented`
- [Facet newtypes & custom widgets](facet_newtypes_and_custom_widgets.md) — newtypes are leaves; `WidgetType::Custom` is a fn pointer; `wrapper` side-channel
- [facet re-export needs a direct dep](facet_reexport_needs_direct_dep.md) — users still need `facet` directly; the derive hard-codes `::facet` (facet#2662)
- [Storage separate from models](storage_separate_from_models.md) — 2026-11-23: own repo `ithell`, split out after custom fields; models derive only Facet, `table!` does SurrealDB; orphan rule forces a facet walk
- [facet proxy hook](facet_proxy_hook.md) — REJECTED for formoxus 2026-11-25 (models stay plain). PROVEN 2026-11-23: `#[facet(formoxus::proxy = String)]` + TryFrom = own text form; own `formoxus::field` attr works too; launch contexts miss server fns
- [facet 0.50 compatibility](facet_050_compatibility.md) — 0.50.0-rc.7 is a drop-in; stay on 0.46.5 until stable
- [facet-validate crate](facet_validate_crate.md) — facet 0.50-only consumer-agnostic field constraints (min/max i64, lengths, regex, custom); fields only, not types; formoxus could read them
- [cet constraints probe](cet_constraints_probe.md) — PROVEN 2026-11-25, RE-PROBED 2026-12-04: `__attr!` protocol (value `| 1`, no `=`), unique_together, generics, cet-macros; 0.50-rc.7 same

## Widgets, choices, attributes
- [Widget table & what a Choice is](widget_table_and_choice.md) — unrenderable (kind, widget) pairs are compile errors; shape choice vs value choice
- [Choice fields design](choice_fields_design.md) — 2026-11-27 AS+AT: `(key, label)`; non-built-ins via `field:` + `ChoiceField` trait (coerce/key); runtime = form built per side; `""` never a value
- [Chooser ideas](chooser_ideas.md) — QUEUED: select-vs-radio by choice count, per-choice hint text
- [Enum as a value choice](enum_as_a_value_choice.md) — GAP: a unit enum can't take a widget (no radio group over an enum)
- [Constraint attributes gap](constraint_attributes_gap.md) — BUILT 2026-09-27 + e2e-proven; validity is issue #4; don't re-anchor `pattern`; `step` never emitted, but a dev may write one (2026-10-19)
- [Shrink FieldProps idea](shrink_fieldprops_idea.md) — HISTORY: `FieldProps` gone 2026-10-21, into one `WidgetProps`. 2026-10-08: `required`/`aria_invalid` DO move into the typed map (3d); `path`/`choices`/`errors` stay props; RadioGroup hard-places aria-invalid
- [CSS class vocabulary](css_class_vocabulary.md) — DECIDED 2026-09-29: `fx-` prefix, `fx-control` exception, the full class list
- [Widgets declare parts, presets own classes](widgets_declare_parts_presets_own_classes.md) — DECIDED 2026-10-22: `PARTS: &[Tag]`, no `default_classes()`, slots keyed `(W::NAME, Tag)`, generic lookups only
- [Emitted classes and strings](emitted_classes_and_strings.md) — QUEUED: classes and English into `Formoxus`; error text runs server-side, can't read `defaults()`
- [Widget registry idea](widget_registry_idea.md) — PAUSED: type-keyed default widgets; superseded in part by the config cascade; widened into issue #28 (widget + text form + checks) 2026-11-22
- [Attribute rules design](attribute_rules_design.md) — build order in `formoxus/ATTRIBUTES_PLAN.md`; ONE table in `formoxus-attrs`; custom widgets are a trait declaring ATTRS + default classes (2026-10-08, fn vs const open); DECIDED 2026-10-10: widget PARTS named by element
- [HTML attributes reference](html_attributes_reference.md) — 2026-10-02, from the WHATWG spec: valid attributes per form element and `<input>` type, where each widget spreads, vs dioxus-html; for C6 and #4
- [Formoxus widget survey](formoxus_widget_survey.md) — Django's Field/Widget split (constraints follow the value type); why a proc macro beat facet attrs

## Gotchas
- [Multipart upload behaviour](multipart_upload_behaviour.md) — measured: 413 mid-stream (reply still arrives), early answer loses the reply (visible only with ~20 MB), buffering = file size in RSS
- [Server fn futures need not be Send](server_fn_futures_need_not_be_send.md) — dioxus-server runs them via `spawn_pinned`; `FormState`/`Submission` are !Send and that is fine
- [Mutation restore keeps the mutant](mutation_restore_mtime.md) — restoring by moving a backup back leaves an old mtime: cargo/dx keep the MUTATED build; `os.utime` on restore
- [`optional` is payload-only](optional_flag_is_payload_only.md) — the walk's `optional` = "this node IS an Option's payload"; never pass a container's down to rebuilt children; test with `bool`, not `String`
- [Toolchain pin & goldens](toolchain_pin_and_goldens.md) — 1.100.1 + rust-src pinned (bumped 2026-12-05, with apcsp); a golden flips on another stable OR missing rust-src; check both before re-blessing
- [Test-only impls need a feature](test_only_impls_need_a_feature.md) — suite-only impls: `cfg(any(test, feature = "__test-util"))` + self dev-dep; not `cfg(test)` (off for tests/), not in the suite (orphan rule)
- [Hand-written rsx gotchas](hand_written_rsx_gotchas.md) — no statements in an rsx `for`; missing `rsx!` reads as struct literals; spread goes LAST; `extends` names an element; a `key` counts only on an iterator child or a `{…}` block's root
- [Formoxus/darling gotchas](formoxus_darling_gotchas.md) — darling field defaults, `SpannedValue`, quote!/rsx! nesting traps
- [facet: Option is an enum](facet_option_is_an_enum.md) — `Option<T>`'s `shape.ty` is `UserType::Enum`; classify via `field_kind::kind`, which peels it
- [Dioxus Signal is not Sync](dioxus_signal_not_sync.md) — a spec-held hook is `Send + Sync`: capture `use_signal_sync`, not `use_signal`; `let _ = s;` captures nothing
- [E2E harness](e2e_harness.md) — `just e2e`; `get_by_role` with a name, not exact `get_by_label`; one file is `-E "'binary(x)'"`; upload pages + server fns; per-load server state; SSR HTML via goto's response; playwright-rs 0.22 (2026-12-13): native `to_be_focused` again (strict), focus.rs deleted, browser via `npx playwright@1.65.2`
- [Scratch copies need their own target](scratch_copies_need_their_own_target.md) — a `git archive` copy on the repo's `target` reads stale builds as fresh, both ways
- [Plans spell out the why](feedback_plans_spell_out_the_why.md) — steps Todd implements get full plain sentences, not telegraphic shorthand
- [Widget trait family](widget_trait_family.md) — DECIDED 2026-11-11: `Widget` = NAME/PARTS/EXTENDS only; `LeafWidget: Widget` renders one value; `SetWidget: Widget` next; why not one trait
