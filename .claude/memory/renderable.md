---
name: renderable
description: "DECIDED 2026-11-29 (box 12, AP/AQ/AR): what 'renderable' means: leaves (built-ins, listed types of any shape), groups of NAMED fields, lists, sets of anything but Option; every unlisted tuple struct refused"
metadata:
  type: project
---

The definition lives in CLAUDE.md ("Vocabulary: renderable"); this is why it
has the shape it does.

**A group needs names** (AP). A struct's fields are labels and path
segments; a tuple's parts have neither (`default_label` gives digits no
label), so walked as a group `Pair(u8, u8)` would be two unlabelled inputs at
`pair.0`/`pair.1`. Hence every tuple struct, newtype included, is renderable
only through a `types!` entry, which makes it a leaf; a plain tuple has no
name to list, so it is not handled at all; a several-field tuple variant is
refused whichever variant is chosen (a user can choose it later, and the
panic would be theirs). A one-field tuple variant is the exception: its
variant name labels the payload. Built 2026-11-29 as `build::refuse_tuple`
and `refuse_tuple_variants`; facet marks a tuple VARIANT's fields
`TupleStruct`, a plain tuple `Tuple`.

**A set may hold lists and sets** (AQ): compared by value through the set's
`sort_by`; `Shown::of_values` drops every item-key structure entry (`#0,#1`)
so an item reads "a, c". An `Option` item stays refused: a set refuses a
blank item, so `None` could never be added. With that, the list in scope no
longer changes `is_list_of_set_items`, which lost its `kinds` parameter.

**`[i]` on a set counts in the validator's order** (AR): the built model's
iteration order, recorded right after the build (`Node::record_iteration_orders`
+ `ItemHandler::positions_of`); without a model (`push_field_error`,
`Form::write`) it still counts in the order shown.

Related: [[transparent-not-followed]], [[lists-and-sets]],
[[compile-time-type-registry-probe]].
