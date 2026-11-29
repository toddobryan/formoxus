//! The SHAPE walk: turn a `&'static Shape` (plus an optional value to populate
//! from) into a tree of `Node`s. One `*_node` helper per kind of thing
//! a shape can be.

use facet::{
    Def, EnumType, Field as FacetField, OptionDef, Peek, PeekEnum, Shape, StructKind, StructType,
    Type, UserType, Variant,
};
use formoxus_spec::FieldType;

use crate::fields::saved_choices_gone;
use crate::form::FieldSpec;
use crate::nodes::LeafArgs;
use crate::nodes::{
    FileNode, Items, ListNode, Node, OptionNode, SetNode, SetOrder, SpecsByPath, StructNode,
    VariantChoice, VariantNode, is_file_upload,
};
use crate::path::{ITEM_SIGIL, NodePath, item_segment};
use crate::stores::ErrorsByPath;
use crate::type_registry::TypeRegistry;

/// Which mode the whole walk is in — fixed at the root by which constructor the
/// caller reached for, then threaded down unchanged.
///
/// **Never recompute this from a local peek.** It was a `seeding: bool` derived
/// from `peek.is_some()`, which was tautological the moment `option_node`
/// started peeling one `Option` layer per recursion: the peek it asked about was
/// the very one it was meant to disambiguate.
///
/// Note that [`Populated`](Self::Populated) with no peek at some node is not a
/// contradiction — it is the whole point. It means "there is a value, and at
/// this node that value is absent," which is an answer. That is also why the
/// tempting tightening (`Populated(Peek<'_, 'static>)`) is wrong: it would
/// outlaw a legal state and re-conflate "nothing here" with "nothing anywhere."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormMode {
    /// `empty_form*`: no value anywhere. A missing peek means "nothing to populate
    /// from," and variant choices come from the caller's map.
    Blank,
    /// `form_for(&value)`: a missing peek means the value's own `Option` really
    /// was `None` — absent, and no choice needed. This is what makes edit mode
    /// infallible even for optional enums.
    Populated,
}

/// What the whole walk carries, fixed at the root.
///
/// One value rather than another parameter on every function below: the mode
/// and the spec are both decided once, by the caller, and threaded unchanged.
///
/// **The walk applies the spec as it builds.** Each node looks itself up by
/// its path when it is constructed, so it is right the first time: there is
/// no second pass that visits the tree and mutates it, and a structural edit
/// (`AddItem`, `ChooseVariant`) builds its new nodes through this same walk, so
/// they come out the same way as the rest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Walk<'s> {
    pub(crate) mode: FormMode,
    pub(crate) specs: &'s SpecsByPath,
    pub(crate) types: Option<&'static TypeRegistry>,
}

impl<'s> Walk<'s> {
    /// The spec that names the node at `path`, if any.
    fn spec_for(&self, path: &NodePath) -> Option<&'s FieldSpec> {
        self.specs.get(&path.spec_key())
    }
}

/// Returns the `Shape` a spec key names as `Ok`, or an `Err` explaining why, if it doesn't.
///
/// What keeps a typo in `with_widget("venue.ctiy", …)` from storing a spec
/// that is never looked up. It walks the shape the way the walk below
/// builds nodes: an `Option` is transparent, a newtype is one leaf, `name[]`
/// is every item of a list, and `$Variant` enters a variant of the enum before
/// it. A top-level enum's fields have no `$Variant` in front (see
/// `fields_from_enum`), so at the root a name may be any variant's field.
pub(crate) fn spec_key_shape(
    types: Option<&'static TypeRegistry>,
    root: &'static Shape,
    key: &str,
) -> Result<&'static Shape, String> {
    let mut at = At::Shape(root);
    let mut walked = String::new();
    for segment in key.split('.') {
        if segment.starts_with(ITEM_SIGIL) {
            return Err(format!(
                "`{segment}` is one item's key — a spec names every item at once, with `[]` \
                 (`{walked}[]`)"
            ));
        }
        let next = if let Some(variant_name) = segment.strip_prefix('$') {
            variant_named(at, variant_name, &walked).map(At::Variant)
        } else {
            let name = segment.trim_end_matches("[]");
            let brackets = (segment.len() - name.len()) / 2;
            field_named(types, at, name, &walked)
                .and_then(|field| items_of(field.shape(), name, brackets))
        };
        at = next?;
        // A spec key, not a `NodePath`: `answers[]` names every item at once.
        if !walked.is_empty() {
            walked.push('.');
        }
        walked.push_str(segment);
    }
    match at {
        At::Variant(_) => Err(format!(
            "`{key}` is a variant, which has no node of its own — name a field inside it, or \
             put this on the enum field before it"
        )),
        At::Shape(shape) => Ok(shape),
    }
}

/// Where [`spec_key_shape`]'s walk is: at a value of some shape, or inside a
/// variant.
#[derive(Clone, Copy)]
enum At {
    Shape(&'static Shape),
    Variant(&'static Variant),
}

/// `shape` with every `Option` around it taken off, which the node walk does
/// without adding a segment.
pub(crate) fn peel(mut shape: &'static Shape) -> &'static Shape {
    while let Ok(option_def) = shape.def.into_option() {
        shape = option_def.t;
    }
    shape
}

fn field_names(fields: &[FacetField]) -> String {
    fields.iter().map(|f| f.name).collect::<Vec<_>>().join(", ")
}

/// The variant `name` of the enum at `at`, for a `$name` segment after
/// `walked`.
fn variant_named(at: At, name: &str, walked: &str) -> Result<&'static Variant, String> {
    let At::Shape(shape) = at else {
        return Err(format!(
            "`{walked}` is a variant, so `${name}` cannot follow it — name one of its fields \
             first"
        ));
    };
    let shape = peel(shape);
    if is_file_upload(shape) {
        return Err(format!(
            "`{walked}` is a `FileUpload`, one input, so it has no variant `{name}`"
        ));
    }
    let Type::User(UserType::Enum(enum_type)) = &shape.ty else {
        return Err(format!(
            "`{walked}` is a `{shape}`, not an enum, so it has no variant `{name}`"
        ));
    };
    enum_type
        .variants
        .iter()
        .find(|v| v.name == name)
        .ok_or_else(|| {
            let all = enum_type
                .variants
                .iter()
                .map(|v| v.name)
                .collect::<Vec<_>>()
                .join(", ");
            format!("`{shape}` has no variant `{name}` (its variants: {all})")
        })
}

/// The field `name` of whatever is at `at`, for a segment after `walked`.
fn field_named(
    types: Option<&'static TypeRegistry>,
    at: At,
    name: &str,
    walked: &str,
) -> Result<&'static FacetField, String> {
    let shape = match at {
        At::Variant(variant) => {
            return variant
                .data
                .fields
                .iter()
                .find(|f| f.name == name)
                .ok_or_else(|| {
                    format!(
                        "variant `{}` has no field `{name}` (its fields: {})",
                        variant.name,
                        field_names(variant.data.fields)
                    )
                });
        }
        At::Shape(shape) => peel(shape),
    };
    match &shape.ty {
        _ if is_file_upload(shape) || TypeRegistry::field_in(types, shape).is_some() => Err(
            format!("`{walked}` is a `{shape}`, one input, which has no field `{name}`"),
        ),
        // Never walked as a group (`refuse_tuple`), so a part names a node
        // that is never built: refused here rather than silently lost.
        Type::User(UserType::Struct(st))
            if matches!(st.kind, StructKind::TupleStruct | StructKind::Tuple) =>
        {
            Err(format!(
                "`{walked}` is a `{shape}`, a tuple, which a form builds only as one value, \
                 through a field from a list, so it has no part `{name}` to name. Put this on \
                 `{walked}` itself"
            ))
        }
        Type::User(UserType::Struct(st)) => {
            st.fields.iter().find(|f| f.name == name).ok_or_else(|| {
                format!(
                    "`{shape}` has no field `{name}` (its fields: {})",
                    field_names(st.fields)
                )
            })
        }
        // A top-level enum's fields carry no `$Variant` (see `fields_from_enum`).
        Type::User(UserType::Enum(enum_type)) if walked.is_empty() => enum_type
            .variants
            .iter()
            .find_map(|v| v.data.fields.iter().find(|f| f.name == name))
            .ok_or_else(|| format!("no variant of `{shape}` has a field `{name}`")),
        Type::User(UserType::Enum(_)) => Err(format!(
            "`{walked}` is an enum, so a field inside it is reached through its variant: \
             `{walked}.$Variant.{name}`"
        )),
        _ => Err(format!(
            "`{walked}` is a `{shape}`, which has no field `{name}`"
        )),
    }
}

/// The element shape `items` lists deep inside `shape`, for `name` written
/// with that many `[]`.
fn items_of(mut shape: &'static Shape, name: &str, items: usize) -> Result<At, String> {
    for _ in 0..items {
        match peel(shape).def {
            Def::List(list_def) => shape = list_def.t,
            Def::Set(set_def) => shape = set_def.t,
            _ => {
                return Err(format!(
                    "`{name}` is a `{shape}`, not a collection, so `[]` names nothing"
                ));
            }
        }
    }
    Ok(At::Shape(shape))
}

/// One node per declared field of `shape`. `peek` is the value being populated
/// from, if any — it must describe the same shape.
pub(crate) fn nodes_for(
    shape: &'static Shape,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Vec<Box<dyn Node>> {
    match &shape.ty {
        Type::User(UserType::Struct(struct_type)) => {
            fields_from_struct(struct_type, peek, walk, prefix, optional, errors)
        }
        Type::User(UserType::Enum(enum_type)) => {
            refuse_tuple_variants(shape, enum_type, prefix);
            fields_from_enum(enum_type, peek, walk, prefix, optional, errors)
        }
        _ => panic!("form_for only handles structs and enums, got {shape}"),
    }
}

fn fields_from_struct(
    struct_type: &StructType,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Vec<Box<dyn Node>> {
    let peek_struct = peek.map(|p| {
        p.into_struct()
            .expect("shape said struct, so the value peeks as one")
    });

    struct_type
        .fields
        .iter()
        .map(|field| {
            let field_peek = peek_struct.map(|ps| {
                ps.field_by_name(field.name)
                    .expect("field came from this shape, so it exists on the value")
            });
            node_for(
                field,
                field_peek,
                walk,
                &prefix.join(field.name),
                optional,
                errors,
            )
        })
        .collect()
}

/// The variant to build for an enum shape. Edit mode reads it off the value
/// (the value pins it); create mode takes it from the caller's chosen-variant
/// map, keyed by this enum's qualified path. Shared by the top-level
/// `fields_from_enum` and `node_for`'s enum-field arm (which also needs the
/// variant's *name*), so the selection logic lives in exactly one place.
/// `None` means [`VariantChoice::Unchosen`] — an `Option<Enum>` with no value.
///
/// [`FormMode`] is what disambiguates a `peek_enum` of `None`: under
/// `Populated` it means the value's `Option` really was `None` (absent, no
/// choice needed); under `Blank` it just means there is no value at all and the
/// answer comes from the caller's map.
fn chosen_variant(
    enum_type: &EnumType,
    peek_enum: Option<PeekEnum<'_, 'static>>,
    walk: Walk<'_>,
    _prefix: &NodePath,
) -> Option<&'static Variant> {
    if walk.mode == FormMode::Populated {
        // `?` is the `None` case: populating from a value whose optional enum
        // is itself `None`, so there is no active variant to read.
        let variant_name = peek_enum?
            .variant_name_active()
            .expect("an enum value always has an active variant")
            .to_string();
        Some(
            enum_type
                .variants
            .iter()
            .find(|v| v.name == variant_name)
            .unwrap_or_else(|| {
                panic!("{variant_name:?} is not a variant of this enum — missing_variants should have caught this")
            }
            )
        )
    } else {
        None
    }
}

/// One node per field of the chosen `variant`, populated from that variant's
/// fields on the value in edit mode. Paths accumulate under this enum's path
/// just like a struct's fields — the variant name is NOT part of the path
/// (it's locked; `write_into` replays it via `select_variant_named`).
pub(crate) fn variant_nodes(
    variant: &'static Variant,
    peek_enum: Option<PeekEnum<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Vec<Box<dyn Node>> {
    variant
        .data
        .fields
        .iter()
        .map(|field| {
            let field_peek = peek_enum.and_then(|pe| {
                pe.field_by_name(field.name)
                    .expect("field belongs to the active variant, so access can't error")
            });
            node_for(
                field,
                field_peek,
                walk,
                &prefix.join(field.name),
                optional,
                errors,
            )
        })
        .collect()
}

/// Nodes for a top-level enum model (the whole `FormState<T>` is an enum). Enum
/// *fields* don't come through here — `node_for` builds a `VariantNode` for
/// those; this is only the `nodes_for` dispatch for a bare-enum `T`.
fn fields_from_enum(
    enum_type: &EnumType,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Vec<Box<dyn Node>> {
    let peek_enum = peek.map(|p| {
        p.into_enum()
            .expect("shape said enum, so the value peeks as one")
    });
    let variant = chosen_variant(enum_type, peek_enum, walk, prefix)
        .expect("Variant should not be Unchosen here.");
    variant_nodes(variant, peek_enum, walk, prefix, optional, errors)
}

/// The node for one declared *field* — the common case, where the name and
/// shape both come from the field itself.
fn node_for(
    field: &'static FacetField,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    node_for_shape(
        field.shape(),
        field.name,
        peek,
        walk,
        prefix,
        optional,
        errors,
    )
}

/// The node for a shape that is *named separately* from where it came from.
///
/// Split out of [`node_for`] because a list element has no [`Field`](FacetField) and so no
/// `field.name` — its name is its index (`"0"`, `"1"`, …), supplied by the
/// enclosing `ListNode`. Everything below is shape-driven and never looked at the
/// `Field` for anything but those two things, so the split is pure motion.
pub(crate) fn node_for_shape(
    shape: &'static Shape,
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    let spec = walk.spec_for(prefix);
    // Every leaf is built from one of these. `prefix` is already the leaf's own
    // full path, with `name` qualified on.
    let leaf = |peek, shape, errors| LeafArgs {
        name,
        path: prefix,
        peek,
        optional,
        spec,
        shape,
        errors,
        types: walk.types,
    };
    if let Ok(option_def) = shape.def.into_option() {
        return option_node(option_def, name, peek, walk, prefix, errors);
    } else if let Some(ctor) = spec
        .and_then(|s| s.node.as_ref())
        .or_else(|| TypeRegistry::field_in(walk.types, shape).map(|f| &f.node_ctor))
    {
        // A spec that names this leaf with a constructor builds it, in place of the
        // default for its type. That is how `min: 3` reaches a typed field, and how
        // `field: X` changes the node's type, with nothing mutated afterwards.
        //
        // Failing that, the type's field builds it, from the installed overrides,
        // then the form's list, or the built-ins when the form has none
        // (`TypeRegistry::field_in`). The spec comes first because a path is more
        // specific than a type (decision H), so a `field:` on one `TimeLimit` path
        // beats the list's field for every `TimeLimit`. Every built-in (`String`,
        // `bool`, the numbers) comes through here too, from the list; no list can
        // give one a field of its own (decision AF), so a `String` reads the same
        // in every form.
        //
        // Both must come AFTER the `Option` arm, never before. `option_node` peels
        // the `Option` and comes back here with the same path, the inner shape and
        // the inner peek, so a field on an `Option<Span>` path holds a `Span`, as
        // its `Value` says. Checked first, it would be handed the `Option`'s peek.
        return ctor.build(leaf(peek, shape, errors));
    } else if is_file_upload(shape) {
        return Box::new(file_node(name, peek, walk, prefix, optional, errors));
    }

    match shape.def {
        Def::Set(set_def) => set_node(set_def.t, name, peek, walk, prefix, optional, errors),
        Def::List(list_def) if spec.is_some_and(|spec| spec.treat_as_set) => {
            set_node(list_def.t, name, peek, walk, prefix, optional, errors)
        }
        Def::List(list_def) => list_node(list_def.t, name, peek, walk, prefix, optional, errors),
        _ => match &shape.ty {
            Type::User(UserType::Struct(st)) => {
                refuse_tuple(walk.types, shape, st, prefix);
                struct_node(shape, name, peek, walk, prefix, optional, errors)
            }
            Type::User(UserType::Enum(enum_type)) => {
                refuse_tuple_variants(shape, enum_type, prefix);
                enum_node(enum_type, name, peek, walk, prefix, errors)
            }
            _ => panic!(
                "{prefix}: formoxus has no field for a `{shape}`, and no list gives it one. \
                 List it in the `formoxus::types!` this form reads through `FormoxusTypes` \
                 (`{shape} => field YourField,`), or, for this path alone, name a field whose \
                 `Value` is `{shape}` with `field:` in `form!`."
            ),
        },
    }
}

/// Panics for a tuple, of either kind, that reached the struct arm, which
/// means nothing gave it a field: no `field:` on the path and none in the
/// lists (decision AP). A struct is walked as a group of its NAMED fields,
/// each name a label and a path segment; a tuple's parts have neither, so
/// walked as a group, `Pair(u8, u8)` would be two unlabelled inputs at
/// `pair.0` and `pair.1`. Formoxus does not guess at a type of the app's
/// own (decisions N and W), so every tuple struct needs a list entry, whatever
/// it wraps and however many parts it has, and a plain tuple, which has no
/// name to list, is refused outright.
///
/// A unit struct (`struct Marker;`) is not a tuple, and is left to the
/// struct arm, as an ordinary struct with named fields is.
fn refuse_tuple(
    types: Option<&'static TypeRegistry>,
    shape: &'static Shape,
    st: &StructType,
    prefix: &NodePath,
) {
    let parts = || {
        st.fields
            .iter()
            .map(|field| field.shape().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match st.kind {
        StructKind::Tuple => panic!(
            "{prefix}: `{shape}` is a plain tuple, which formoxus does not build: its parts \
             have no names to label them, and it has no name to list. Declare a tuple \
             struct, `struct Point({parts});`, use it here in its place, and list it in the \
             `formoxus::types!` this form reads through `FormoxusTypes`: \
             `Point => field PointField,`.",
            parts = parts(),
        ),
        StructKind::TupleStruct => {}
        StructKind::Unit | StructKind::Struct => return,
    }
    // A dev who wrote `#[facet(transparent)]` has told facet the type IS its
    // inner value, and will expect formoxus to read it that way.
    let transparent = if shape.inner.is_some() {
        format!(
            " `#[facet(transparent)]` does not change this: formoxus ignores it, so a \
             transparent `{shape}` needs a field like any other."
        )
    } else {
        String::new()
    };
    // One part that has a field of its own: the newtype idiom, which a
    // `newtype` line reads and writes as that part.
    if let [only] = st.fields
        && TypeRegistry::field_in(types, only.shape()).is_some()
    {
        let inner = only.shape();
        panic!(
            "{prefix}: `{shape}` wraps a `{inner}`, and no list gives it a field. List it in \
             the `formoxus::types!` this form reads through `FormoxusTypes`: \
             `{shape} => newtype {inner},` reads and writes it as its `{inner}`, and \
             `{shape} => field YourField,` gives it a field of your own. Or, for this path \
             alone, name a field whose `Value` is `{shape}` with `field:` in `form!`.{transparent}"
        );
    }
    panic!(
        "{prefix}: `{shape}` is a tuple struct, `{shape}({parts})`, and no list gives it a \
         field. Formoxus does not walk a tuple struct as a group, since its parts have no \
         names to label them. List it in the `formoxus::types!` this form reads through \
         `FormoxusTypes`, with a field of your own that reads and writes it as one value: \
         `{shape} => field YourField,`. Or, for this path alone, name a field whose `Value` \
         is `{shape}` with `field:` in `form!`.{transparent}",
        parts = parts(),
    )
}

/// Panics for an enum with a tuple variant of several fields, whichever
/// variant the value holds (decision AP.3): a user can choose any variant in
/// the browser, so refusing only the chosen one would leave a panic for the
/// user to find. A one-field tuple variant (`Mood::Bold(Shade)`) builds, since
/// its variant name labels its payload (AP.2).
fn refuse_tuple_variants(shape: &'static Shape, enum_type: &EnumType, prefix: &NodePath) {
    let Some(variant) = enum_type
        .variants
        .iter()
        // facet marks a tuple variant's fields `TupleStruct`, as it does a
        // tuple struct's; `Tuple` is a plain tuple's.
        .find(|v| v.data.kind == StructKind::TupleStruct && v.data.fields.len() > 1)
    else {
        return;
    };
    let name = variant.name;
    let parts = variant
        .data
        .fields
        .iter()
        .map(|field| field.shape().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    panic!(
        "{prefix}: `{shape}::{name}` is a tuple variant with several fields, `{name}({parts})`, \
         which formoxus does not build: its parts have no names to label them. Make it a \
         struct variant, `{name} {{ … }}`, which names each part; or give it one payload, a \
         tuple struct of your own listed in the `formoxus::types!` this form reads through \
         `FormoxusTypes` with a field that reads and writes it: `{name}(YourType)`, with \
         `YourType => field YourField,`."
    )
}

fn option_node(
    option_def: OptionDef,
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    let inner_peek = peek.and_then(|p| {
        p.into_option()
            .expect("shape said Option, so the value should peek as one")
            .value()
    });
    let inner = node_for_shape(
        option_def.t,
        name,
        inner_peek,
        walk,
        prefix,
        /* optional */ true,
        errors,
    );
    Box::new(OptionNode { inner })
}

/// A list-typed field: a [`ListNode`] whose items are named by a `#`-prefixed key,
/// so the leaf paths (`answer_choices.#0.text`) fall out of the same `join`
/// nesting a struct's fields use — no special casing anywhere downstream.
///
/// `shape` is the *element* shape (`ListDef::t`), not the `Vec`'s, and the
/// `ListNode` keeps it: `Edit::AddItem` has to build a node for an item that has
/// no value to peek at, and this is the only thing that says what kind.
///
/// Edit mode takes the item count from the value. Create mode has no value to
/// count and so starts empty — which is now an answer rather than a gap, since
/// `AddItem` is how a blank list gets its items.
fn list_node(
    shape: &'static Shape,
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    let items: Vec<Box<dyn Node>> = peek
        .map(|p| {
            let list = p
                .into_list()
                .expect("shape said list, so the value peeks as one");
            list.iter()
                .enumerate()
                .map(|(i, element)| {
                    // An item's KEY is its name — not its index. At construction
                    // the two coincide, but they part company the moment an item
                    // is inserted or removed; see `item_segment`. And unlike
                    // `struct_node`, which passes `prefix` straight through,
                    // nothing upstream has qualified this on yet, so do it here.
                    // Keeping this in step with `collect_values` is what keeps
                    // the leaf paths and the store keys the same strings.
                    let item = item_segment(i);
                    node_for_shape(
                        shape,
                        &item,
                        Some(element),
                        walk,
                        &prefix.join_item(i),
                        /* optional */ false,
                        errors,
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let spec = walk.spec_for(prefix);
    // A blank list with a minimum starts with that many blank items, as
    // Django's `min_num` does, so the user sees the fields to fill rather
    // than Add and an error (#14). Only a BLANK one: a list read from a
    // model keeps what the model has, and says so if it is short.
    let min_items = spec.and_then(|s| s.min_items);
    let max_items = spec.and_then(|s| s.max_items);
    refuse_at_most_one(prefix, "list", shape, min_items, max_items);
    let items = if peek.is_none() && walk.mode == FormMode::Blank {
        (0..min_items.unwrap_or(0))
            .map(|i| {
                let item = item_segment(i);
                node_for_shape(
                    shape,
                    &item,
                    None,
                    walk,
                    &prefix.join_item(i),
                    false,
                    errors,
                )
            })
            .collect()
    } else {
        items
    };
    if let Some(spec) = spec {
        assert!(
            spec.widget.is_none(),
            "{prefix} is a list, which has no single widget to override — \
             write `{name}[]` to give every ITEM a widget, or did you mean `label`?",
        );
    }
    Box::new(ListNode {
        name: name.to_string(),
        label: spec.and_then(|s| s.label.clone()),
        help_text: spec.and_then(|s| s.help_text.clone()),
        validator: spec.and_then(|s| s.validator.clone()),
        optional,
        adder: spec.and_then(|s| s.adder).unwrap_or_default(),
        items: Items::new(shape, items)
            .with_limits(min_items, max_items)
            .with_types(walk.types),
    })
}

/// Keep the first of any items `same` calls equal, wherever they sit.
/// Pairwise; see 5c for why nothing cheaper works.
pub(crate) fn retain_first<T>(items: &mut Vec<T>, same: impl Fn(&T, &T) -> bool) {
    let mut kept: Vec<T> = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        if !kept.iter().any(|k| same(k, &item)) {
            kept.push(item);
        }
    }
    *items = kept;
}

/// A list or set (`what`) that may hold at most one item is not one: exactly
/// one is a `T`, and none or one is an `Option<T>`. A `T` is picked by a
/// `select` or `radio_group` where a set took a `select_multiple` or
/// `checkbox_multiple`, and a list of structs becomes the struct's own fields.
/// `form!` refuses a literal `max_items: 1` at compile time; this is the
/// backstop for a hand-built spec and for limits that are not literals.
fn refuse_at_most_one(
    prefix: &NodePath,
    what: &str,
    item: &Shape,
    min_items: Option<usize>,
    max_items: Option<usize>,
) {
    if max_items != Some(1) {
        return;
    }
    let picker = if what == "set" {
        ", which a `select` or `radio_group` picks"
    } else {
        ""
    };
    match min_items {
        None | Some(0) => panic!(
            "{prefix}: a {what} of at most one `{item}` is an optional value, not a {what}: \
             make the field an `Option<{item}>`{picker}"
        ),
        Some(_) => panic!(
            "{prefix}: a {what} of exactly one `{item}` is one value, not a {what}: make the \
             field a `{item}`{picker}"
        ),
    }
}

fn set_node(
    shape: &'static Shape,
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    let spec = walk.spec_for(prefix);
    let comparator = spec
        .and_then(|s| s.sort_by.clone())
        .unwrap_or_else(|| SetOrder::default_for(shape, prefix));

    let items: Vec<Box<dyn Node>> = peek
        .map(|p| {
            let mut items: Vec<Peek<'_, 'static>> = match p.shape().def {
                // Only a list: a set cannot hold a duplicate. Before the sort
                // and the keys, so the keys have no gaps and the first render
                // shows what will be saved (`SETS_PLAN.md` 5c).
                Def::List(_) => {
                    let mut items: Vec<Peek<'_, 'static>> =
                        p.into_list().expect("just matched").iter().collect();
                    retain_first(&mut items, |a, b| a == b);
                    items
                }
                Def::Set(_) => p.into_set().expect("just matched").iter().collect(),
                _ => panic!(
                    "{prefix}: `set_node` should only be called on a set or list, not `{}`",
                    p.shape()
                ),
            };
            comparator.item_order.sort_peeks(&mut items);
            let mut kept: Vec<Box<dyn Node>> = Vec::with_capacity(items.len());
            let mut dropped = 0;
            for element in items {
                // An item's KEY is its name — not its index. At construction
                // the two coincide, but they part company the moment an item
                // is added or removed; see `item_segment`. And unlike
                // `struct_node`, which passes `prefix` straight through,
                // nothing upstream has qualified this on yet, so do it here.
                // Keeping this in step with `collect_values` is what keeps
                // the leaf paths and the store keys the same strings.
                //
                // Counted from the items KEPT, not from the element's place,
                // so one dropped below leaves no gap in the keys and the first
                // render still shows what will be saved.
                let key = kept.len();
                let item_path = prefix.join_item(key);
                let node = node_for_shape(
                    shape,
                    &item_segment(key),
                    Some(element),
                    walk,
                    &item_path,
                    /* optional */ false,
                    errors,
                );
                // A notice at the item's OWN path means the item is a choice
                // its list no longer offers (`LeafArgs::node`, decision AW.1):
                // drop it, and say so once, on the set. A notice deeper down,
                // at a field of a struct item, stays on that field, and the
                // item stays.
                if errors.shift_remove(&item_path).is_some() {
                    dropped += 1;
                } else {
                    kept.push(node);
                }
            }
            if dropped > 0 {
                errors.insert(prefix.clone(), vec![saved_choices_gone(dropped)]);
            }
            kept
        })
        .unwrap_or_default();

    if let Some(spec) = spec {
        assert!(
            spec.widget.is_none(),
            "{prefix} is a set, which takes a SET widget, not one that renders a \
             single value — give it one with `with_set_widget`, or write \
             `{name}[]` to give every item a widget",
        );
    }
    let min_items = spec.and_then(|s| s.min_items);
    let max_items = spec.and_then(|s| s.max_items);
    refuse_at_most_one(prefix, "set", shape, min_items, max_items);
    // Never pre-built from `min_items`: blank items in a set would be
    // duplicates of each other. Its draft is the way in.
    let mut items = Items::new(shape, items)
        .with_limits(min_items, max_items)
        .with_types(walk.types);
    let draft = items.new_draft(prefix, walk.specs);
    Box::new(SetNode {
        name: name.to_string(),
        widget: spec.and_then(|s| s.set_widget.clone()),
        label: spec.and_then(|s| s.label.clone()),
        help_text: spec.and_then(|s| s.help_text.clone()),
        validator: spec.and_then(|s| s.validator.clone()),
        optional,
        // A set's own default, not a list's: a set has no use for a blank
        // item, so its Add commits the draft (`SETS_PLAN.md` 7d).
        adder: spec
            .and_then(|s| s.adder)
            .unwrap_or(crate::widgets::ItemAdder(crate::widgets::DraftAdder)),
        items,
        draft,
        editing: None,
        item_view: spec.and_then(|s| s.item_view).unwrap_or_default(),
        comparator,
        message: None,
        feedback: spec.and_then(|s| s.feedback.clone()),
    })
}

/// A struct-typed field: a [`StructNode`] over that struct's own fields, whose
/// paths accumulate under this field's name.
fn struct_node(
    shape: &'static Shape,
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    let spec = walk.spec_for(prefix);
    if let Some(spec) = spec {
        assert!(
            spec.widget.is_none() && spec.attrs.is_empty(),
            "{prefix} is a struct (`{shape}`) that no list gives a field, so it has no single \
             widget or attributes to take. To read it as one value, list it in the \
             `formoxus::types!` this form reads (`{shape} => field YourField,`), or name a \
             field for this path with `field:`. To title it as a group of fields, did you \
             mean `label`?"
        );
    }
    Box::new(StructNode {
        name: name.to_string(),
        optional,
        label: spec.and_then(|s| s.label.clone()),
        help_text: spec.and_then(|s| s.help_text.clone()),
        validator: spec.and_then(|s| s.validator.clone()),
        nodes: nodes_for(shape, peek, walk, prefix, /* optional */ false, errors),
    })
}

/// An enum-typed field: a [`VariantNode`] locked to one already-decided variant.
///
/// [`FormMode`] comes from the root, not from `peek` — see its docs for why
/// deriving it here was the bug that made absent optional enums panic.
fn enum_node(
    enum_type: &'static EnumType,
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    errors: &mut ErrorsByPath,
) -> Box<dyn Node> {
    let peek_enum = peek.map(|p| {
        p.into_enum()
            .expect("shape said enum, so the value peeks as one")
    });
    let variant = chosen_variant(enum_type, peek_enum, walk, prefix);
    let spec = walk.spec_for(prefix);
    Box::new(VariantNode {
        field_attrs: spec.map(|s| s.attrs.clone()).unwrap_or_default(),
        name: name.to_string(),
        label: spec.and_then(|s| s.label.clone()),
        help_text: spec.and_then(|s| s.help_text.clone()),
        validator: spec.and_then(|s| s.validator.clone()),
        enum_type,
        // `None` from `chosen_variant` is exactly `Unchosen` — the caller chose it
        choice: match variant {
            Some(v) => VariantChoice::Named(v.name.to_string()),
            None => VariantChoice::Unchosen,
        },
        // No variant means no fields to build.
        nodes: variant
            // Under the variant's own segment, the path these fields really live
            // at (`shape.$Circle.radius`), as `set_variant` and `child_prefix`
            // have it. The spec is looked up by that path.
            .map(|v| {
                variant_nodes(
                    v,
                    peek_enum,
                    walk,
                    &prefix.join_variant(v.name),
                    /* optional */ false,
                    errors,
                )
            })
            .unwrap_or_default(),
        types: walk.types,
    })
}

/// The leaf for a `FileUpload`, whatever its `S` (`WIDGETS_PLAN.md` 11d-11e).
///
/// Populated from a model, it holds only the file's name, whichever variant
/// the model has, and no `meta`: a model has no file to hand, so an untouched
/// upload in an edit form writes back as `Existing` (11e.5).
fn file_node(
    name: &str,
    peek: Option<Peek<'_, 'static>>,
    walk: Walk<'_>,
    prefix: &NodePath,
    optional: bool,
    _errors: &mut ErrorsByPath,
) -> FileNode {
    let spec = walk.spec_for(prefix);
    // Every variant has a `name`, so the active one's is read the same way.
    // No peek (an empty form) is no file, which `FileNode` holds as "".
    let file_name = peek.map_or_else(String::new, |p| {
        p.into_enum()
            .expect("shape is FileUpload's, so the value peeks as an enum")
            .field_by_name("name")
            .expect("field belongs to the active variant, so access can't error")
            .expect("every FileUpload variant has a `name`")
            .get::<String>()
            .expect("FileUpload's `name` is a String")
            .clone()
    });
    // `FileInput` unless the spec names another, which must take files.
    // `form!` refuses any other widget at compile time (`field_kind::renders`);
    // a hand-built `FormSpec` reaches this instead (WIDGETS_PLAN 11f.8). Any
    // widget whose `ACCEPTS` has `File` will do, not only `FileInput`, so a
    // dev's own file widget passes here as it passes `form!`.
    let widget = spec
        .and_then(|s| s.widget.clone())
        .unwrap_or_else(|| crate::widgets::AnyWidget::new(crate::widgets::file_input::FileInput));
    assert!(
        widget.accepts().contains(FieldType::File),
        "{prefix}: a `FileUpload` field needs a widget that takes files, such as \
         `file`, not `{}`",
        widget.name()
    );
    FileNode {
        name: name.to_string(),
        label: spec.and_then(|s| s.label.clone()),
        help_text: spec.and_then(|s| s.help_text.clone()),
        validator: spec.and_then(|s| s.validator.clone()),
        optional,
        widget,
        attrs: spec.map(|s| s.attrs.clone()).unwrap_or_default(),
        file_name,
        // From `form!`'s `max_size:` and `accept:`, or a hand-built spec's
        // `with_max_size` and `with_accept`.
        max_size: spec.and_then(|s| s.max_size),
        accept: spec.map_or_else(Vec::new, |s| s.accept.clone()),
        meta: None,
    }
}

#[cfg(test)]
mod tests {
    use facet::Facet;
    use googletest::prelude::*;

    use super::spec_key_shape;
    use crate::file::FileUpload;

    // A `FileUpload` is one input (`WIDGETS_PLAN.md` 11d), so a spec key stops
    // at it, as at a newtype. It is an enum underneath, and without the check a
    // key could walk into a variant and name a field no node ever looks up.
    #[derive(Facet)]
    struct Coursework {
        essay: Option<FileUpload>,
        drafts: Vec<FileUpload>,
        /// A dev's own `S`: the check must hold for every `FileUpload<S>`.
        report: FileUpload<String>,
    }

    fn key(key: &str) -> std::result::Result<(), String> {
        spec_key_shape(None, Coursework::SHAPE, key).map(|_| ())
    }

    #[gtest]
    fn a_file_is_a_spec_key_of_its_own() {
        expect_that!(key("essay"), ok(anything()));
        expect_that!(key("drafts[]"), ok(anything()));
        expect_that!(key("report"), ok(anything()));
    }

    #[gtest]
    fn a_files_fields_are_not_spec_keys() {
        for path in ["essay.name", "drafts[].name", "report.stored"] {
            expect_that!(
                key(path),
                err(contains_substring("one input, which has no field")),
                "{path}"
            );
        }
    }

    #[gtest]
    fn a_files_variants_are_not_spec_keys() {
        // `essay.$Chosen.name` is the one that got through before 11d: both
        // steps succeeded, and the spec was stored where nothing reads it.
        for path in [
            "essay.$Chosen",
            "essay.$Chosen.name",
            "report.$Received.stored",
        ] {
            expect_that!(
                key(path),
                err(contains_substring("one input, so it has no variant")),
                "{path}"
            );
        }
    }
}
