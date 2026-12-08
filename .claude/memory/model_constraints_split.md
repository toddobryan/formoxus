---
name: model-constraints-split
description: "DECIDED 2026-12-04 (Todd), CET_PLAN K-Q: on the model as cet:: = min/max, lengths, pattern, min/max_items, check; as cet_storage:: (moved 2026-12-07) = unique(+_together), readonly, computed; the TYPE says required, int range, Email, Ref, empty text = None; table! = storage types, SurQL exprs, index, rename, on_delete (Ref<T> only); form! = presentation"
metadata:
  type: project
---

Where each constraint lives, decided by Todd 2026-12-04 from a read of every
`#[surreal_table(…)]` apcsp uses and every `form!` key. Full text:
`formoxus/CET_PLAN.md` decisions K to Q. Built in a later plan.

The test (K): on the model when true of the value wherever it lives AND a
dev or more than one kind of consumer acts on it; otherwise in that layer's
macro ([[models-stay-plain]]).

Non-obvious calls, each Todd's:
1. **`unique` on the model** (Claude had said `table!`): it tells a dev the
   field finds one record. `unique_together` follows.
2. **`readonly` on the model**, SurrealDB's meaning (set at creation, never
   changed): editable in `empty_form`, disabled or left out in `form_for`.
3. **`computed`** (Todd's word): `table!` must give the expression, `form!`
   refuses naming it, the form fills it with `Default` (no `Default` =
   compile error); `table!` may just not send it, since it converts through
   facet.
4. **Empty text is `None`**: a text field that can be empty is an `Option`;
   formoxus already does this; `table!` ENFORCES it with an ASSERT.
5. **`on_delete` in `table!`, only on a `Ref<T>`.**

**How to apply:** a new constraint is placed by the test in K; `form!`'s own
`min`/`max`/… keys stay for what the model does not state, and repeating one
the model states is a compile error (CUSTOM_FIELDS_PLAN decision S).
Relates to [[storage-separate-from-models]], [[cet-crate]].

**2026-12-07:** calls 1 to 3 still stand (they stay on the model), but the
keys moved from `cet::` to `cet_storage::`, in the `cet-storage` crate, read
with `StorageDescriptor` ([[models-stay-plain]], `CET_STORAGE_DECISIONS.md`).
