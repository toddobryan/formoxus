---
name: cet-crate
description: "OWN REPO since 2026-12-04: github.com/toddobryan/cet, checked out at ../cet, formoxus depends by PATH until publish, CI clones it. DECIDED 2026-11-29 (Todd): value types come from a crate a model can depend on; `cet` (facet + `htmlmail` only, French 'this', end of 'facet') holds Email + Password and later box 10's constraints; `facetous` retired; plan formoxus/CET_PLAN.md"
metadata:
  type: project
---

Todd, 2026-11-29: every value type formoxus gives a field to comes from a
third-party (hopefully tiny) crate the model can depend on, never from
formoxus ([[models-stay-plain]]).

1. **Why not existing crates:** `email_address` 0.2.10 and `tag_password`
   have no `Facet` impl, and the orphan rule means only facet or the type's
   own crate can add one. A type without `Facet` cannot sit in a model at
   all. `secrecy::SecretString` lacks `PartialEq` (a field `Value` needs it).
2. **So we write `cet`**: in this workspace, depends on `facet` and
   `htmlmail` (Todd chose it for `Email`: WHATWG's rule + SMTP limits, 104
   lines, one dep `winnow`; plan decision D),
   holds `Email` and `Password` first. **No feature gate** (Todd, same day):
   formoxus always depends on `cet`, and EVERY `cet` type that can be a
   field's type is a formoxus built-in with its field and widget, so
   `email: cet::Email` in a model just works. A new `cet` type gets its
   formoxus field in the same change. Box 10's neutral
   constraints move into it too (`#[facet(cet::min = 3)]`), so the name
   `facetous` ([[cet-constraints-probe]]) is retired.
3. **The name:** Todd's, after rejecting `facetous` ("something short and
   easy") and considering `fdesc`. Known snags, accepted: CET is also
   Central European Time, and it sounds like "set". "We can change the
   name later if it seems problematic."
4. **Order:** `Email` and `Password` first, nothing else until they are
   settled. facet already implements `url`, `uuid`, `jiff`, `chrono`,
   `time`, `rust_decimal`, `IpAddr`, `Duration` behind its features; those
   come later.

**How to apply:** read `formoxus/CET_PLAN.md`; a new value type means a
type in `cet` (or a facet-implemented crate type), never one in formoxus.

**2026-12-04: its own repo.** Todd asked to split `cet` out (`ithell` will
need it too). `git filter-repo` carried `cet/`, `cet-macros/`, `CET_PLAN.md`,
`MODEL_CONSTRAINTS_PLAN.md` and the three cet memories into
github.com/toddobryan/cet (public), checked out at `~/code/rust/cet`.
formoxus's workspace dependency is `cet = { path = "../cet/cet" }` until
publishing (Todd); each CI job `git clone`s cet's `main` to `../cet`.
MODEL_CONSTRAINTS_PLAN was split: cet keeps the grammar and reader half,
formoxus keeps `formoxus/MODEL_CONSTRAINTS_PLAN.md` (applying them), the two
sharing decision letters. Code comments say "`cet`'s `CET_PLAN.md`".
