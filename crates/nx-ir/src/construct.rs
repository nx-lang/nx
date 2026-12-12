//! The construction resolver: what a construction node of a module constructs, and how its fields
//! are addressed (`ir-templates`, "One helper says what a node constructs").
//!
//! <para>The rules are written once, over [`ConstructionSource`], a small interface that answers
//! what the resolver asks of a module: a node's kind and reference, and a declaration's fields,
//! props, emits, defaults and cases. An image's cells implement it ([`ImageSource`]) for every
//! consumer that reads an image; the decoded model implements it ([`ArtifactSource`]); and the
//! compiler's model implements it for the template extractor, whose module is not yet an image and
//! whose linked declarations come from the checked program. No consumer keeps a copy of the
//! rules: which nodes are constructions, which union cases are constant, how a property name
//! becomes a field or handler reference, which field is the content field and whether it admits
//! many items, which fields have a default, and whether a literal is a field's value at its
//! type.</para>

use crate::image::{Cells, NxIrImage, Table, NONE};
use crate::model::{kinds, IrItem, NxIrArtifact};
use kinds::template::HANDLER_FIELD;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The tag of a `$spread` binding bag, which is an element node and no construction.
pub const BINDINGS_TAG: &[u8] = b"$bindings";
/// The property name of a spread.
pub const SPREAD_PROPERTY: &[u8] = b"$spread";

/// A construction-shaped node's head: its kind and what it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeHead<'a> {
    /// One of `kinds::node::{RECORD, COMPONENT, ELEMENT, UNION_CASE}`.
    pub kind: i64,
    /// The module slot of a record, component or union case; unused for an element.
    pub slot: u32,
    /// The declaration's name, or an element's tag.
    pub name: &'a [u8],
    /// A union case's case name.
    pub case: Option<&'a [u8]>,
}

/// A field's item type, as far as a literal's eligibility needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemFacts<'a> {
    /// A primitive, or a constrained primitive's base: its name.
    Primitive(&'a [u8]),
    /// A nominal type: the module slot, relative to the module that declares the field, and the
    /// name. Whether it is a union is the declaration's to say.
    Nominal {
        union: bool,
    },
    Other,
}

/// A field's type: its occurrence and its item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeFacts<'a> {
    pub many: bool,
    pub empty: bool,
    pub item: ItemFacts<'a>,
}

impl TypeFacts<'_> {
    /// Whether the type is `float32`, constrained or not, or a sequence of it: the field types
    /// whose static numbers a consumer reads rounded to the nearest `float32`.
    pub fn is_float32(&self) -> bool {
        self.item == ItemFacts::Primitive(b"float32")
    }
}

/// Where a left-out field's default comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldDefault {
    None,
    /// A default node of the module being resolved.
    Local(u32),
    /// A linked declaration's, which a runtime resolves in the declaring module.
    Linked,
}

/// One field or prop of a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldFacts<'a> {
    pub name: &'a [u8],
    pub ty: TypeFacts<'a>,
    pub default: FieldDefault,
    pub content: bool,
}

/// One case of a union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseFacts<'a> {
    pub name: &'a [u8],
    pub constant: bool,
    pub fields: Vec<FieldFacts<'a>>,
}

/// A declaration, as a module model describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclarationFacts<'a> {
    Record {
        fields: Vec<FieldFacts<'a>>,
        update: bool,
    },
    Component {
        props: Vec<FieldFacts<'a>>,
        emits: Vec<&'a [u8]>,
    },
    Union {
        cases: Vec<CaseFacts<'a>>,
    },
    /// Any other declaration: no construction names it.
    Other,
}

/// What the resolver asks of a module. `'a` is how long the names it hands out live.
pub trait ConstructionSource<'a> {
    /// The head of node `node` when its kind is `record`, `component`, `element` or `unionCase`.
    fn node_head(&self, node: u32) -> Option<NodeHead<'a>>;

    /// The declaration `name` of the module in `slot` (`0` is the module itself), or `None` when
    /// the module does not declare it or the source cannot see that module.
    fn declaration(&self, slot: u32, name: &'a [u8]) -> Option<DeclarationFacts<'a>>;

    /// Whether the source can see the module in `slot`. A reader that holds one image cannot see
    /// the modules it links.
    fn sees(&self, slot: u32) -> bool;
}

/// The fields a construction addresses: a record's or a union case's fields, or a component's
/// props and emits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constructed<'a> {
    pub fields: Vec<FieldFacts<'a>>,
    by_name: HashMap<&'a [u8], u32>,
    /// A component's emit names, in emit order; `None` for a record or union case.
    pub emits: Option<Vec<&'a [u8]>>,
    emit_by_name: HashMap<&'a [u8], u32>,
    /// Whether the record is an update record.
    pub update: bool,
    /// Whether the union case is constant: it has no fields and is no construction.
    pub constant: bool,
    /// Whether the declaration is of a linked module.
    pub linked: bool,
    /// The content field and whether it admits many items.
    pub content: Option<(u32, bool)>,
    /// The fields with a declared default, in field order.
    pub defaulted: Vec<u32>,
}

impl<'a> Constructed<'a> {
    fn new(
        fields: Vec<FieldFacts<'a>>,
        emits: Option<Vec<&'a [u8]>>,
        update: bool,
        constant: bool,
        linked: bool,
    ) -> Self {
        let mut by_name = HashMap::with_capacity(fields.len());
        let mut defaulted = Vec::new();
        let mut content = None;
        for (index, field) in fields.iter().enumerate() {
            by_name.entry(field.name).or_insert(index as u32);
            if field.default != FieldDefault::None {
                defaulted.push(index as u32);
            }
            if content.is_none() && field.content {
                content = Some((index as u32, field.ty.many));
            }
        }
        let mut emit_by_name = HashMap::new();
        for (index, emit) in emits.iter().flatten().enumerate() {
            emit_by_name.entry(*emit).or_insert(index as u32);
        }
        Self {
            fields,
            by_name,
            emits,
            emit_by_name,
            update,
            constant,
            linked,
            content,
            defaulted,
        }
    }

    /// The field reference a property name addresses: a handler reference, bit 30 over the emit's
    /// index, when a component's property is `on` followed by one of its emits, and the field's
    /// index otherwise.
    pub fn reference(&self, name: &[u8]) -> Option<u32> {
        let emit = name
            .strip_prefix(b"on")
            .and_then(|emit| self.emit_by_name.get(emit).copied());
        match emit {
            Some(emit) => Some(HANDLER_FIELD | emit),
            None => self.by_name.get(name).copied(),
        }
    }

    /// Whether a field reference is inside the declaration's lists.
    pub fn holds(&self, reference: u32) -> bool {
        let index = (reference & !HANDLER_FIELD) as usize;
        match &self.emits {
            Some(emits) if reference & HANDLER_FIELD != 0 => index < emits.len(),
            _ => index < self.fields.len(),
        }
    }

    /// The field a plain reference names.
    pub fn field(&self, reference: u32) -> Option<&FieldFacts<'a>> {
        if reference & HANDLER_FIELD != 0 {
            return None;
        }
        self.fields.get(reference as usize)
    }
}

/// What a construction node builds.
#[derive(Debug, Clone)]
pub enum Target<'a> {
    /// An element: its tag. Its fields are addressed through the module's shape for the tag.
    Element(&'a [u8]),
    /// A record, a union case with fields or a component.
    Declared(Rc<Constructed<'a>>),
    /// A declaration of a module the source cannot see.
    Unseen,
}

/// Whether a node is a construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeClass {
    NotConstruction,
    Construction,
    /// A `unionCase` node of a union the source cannot see, whose constness only the linked
    /// declaration knows.
    Unseen,
}

/// Why a construction node does not resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unresolved {
    /// The node is of no construction kind.
    NotConstruction,
    /// No module the source sees declares what the node names.
    Undeclared,
    /// The declaration is not of the kind the node constructs, or has no such case.
    WrongKind,
}

#[derive(Debug)]
enum Described<'a> {
    Record(Rc<Constructed<'a>>),
    Component(Rc<Constructed<'a>>),
    Union(HashMap<&'a [u8], Rc<Constructed<'a>>>),
    Other,
}

/// The resolver over one module. It reads each declaration once.
pub struct Resolver<'a, S> {
    source: S,
    described: HashMap<(u32, &'a [u8]), Option<Rc<Described<'a>>>>,
}

impl<'a, S: ConstructionSource<'a>> Resolver<'a, S> {
    pub fn new(source: S) -> Self {
        Self {
            source,
            described: HashMap::new(),
        }
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    fn described(&mut self, slot: u32, name: &'a [u8]) -> Option<Rc<Described<'a>>> {
        if let Some(found) = self.described.get(&(slot, name)) {
            return found.clone();
        }
        let linked = slot != 0;
        let found = self.source.declaration(slot, name).map(|facts| {
            Rc::new(match facts {
                DeclarationFacts::Record { fields, update } => Described::Record(Rc::new(
                    Constructed::new(fields, None, update, false, linked),
                )),
                DeclarationFacts::Component { props, emits } => Described::Component(Rc::new(
                    Constructed::new(props, Some(emits), false, false, linked),
                )),
                DeclarationFacts::Union { cases } => {
                    let mut by_case = HashMap::with_capacity(cases.len());
                    for case in cases {
                        by_case.entry(case.name).or_insert_with(|| {
                            Rc::new(Constructed::new(
                                case.fields,
                                None,
                                false,
                                case.constant,
                                linked,
                            ))
                        });
                    }
                    Described::Union(by_case)
                }
                DeclarationFacts::Other => Described::Other,
            })
        });
        self.described.insert((slot, name), found.clone());
        found
    }

    /// Whether `node` is a construction: a `record` or `component` node, an `element` node that
    /// is no binding bag, or a `unionCase` node of a case that is not constant.
    pub fn classify(&mut self, node: u32) -> NodeClass {
        let Some(head) = self.source.node_head(node) else {
            return NodeClass::NotConstruction;
        };
        match head.kind {
            kinds::node::RECORD | kinds::node::COMPONENT => NodeClass::Construction,
            kinds::node::ELEMENT if head.name == BINDINGS_TAG => NodeClass::NotConstruction,
            kinds::node::ELEMENT => NodeClass::Construction,
            kinds::node::UNION_CASE => {
                if !self.source.sees(head.slot) {
                    return NodeClass::Unseen;
                }
                match self.case(head) {
                    Some(case) if case.constant => NodeClass::NotConstruction,
                    _ => NodeClass::Construction,
                }
            }
            _ => NodeClass::NotConstruction,
        }
    }

    fn case(&mut self, head: NodeHead<'a>) -> Option<Rc<Constructed<'a>>> {
        match &*self.described(head.slot, head.name)? {
            Described::Union(cases) => cases.get(head.case?).cloned(),
            _ => None,
        }
    }

    /// Whether a `unionCase` node names a constant case of a union the source sees.
    pub fn is_constant_case(&mut self, node: u32) -> bool {
        match self.source.node_head(node) {
            Some(head) if head.kind == kinds::node::UNION_CASE => {
                self.case(head).is_some_and(|case| case.constant)
            }
            _ => false,
        }
    }

    /// What construction node `node` builds.
    pub fn target(&mut self, node: u32) -> Result<Target<'a>, Unresolved> {
        let head = self
            .source
            .node_head(node)
            .ok_or(Unresolved::NotConstruction)?;
        if head.kind == kinds::node::ELEMENT {
            return Ok(Target::Element(head.name));
        }
        if !self.source.sees(head.slot) {
            return Ok(Target::Unseen);
        }
        let described = self
            .described(head.slot, head.name)
            .ok_or(Unresolved::Undeclared)?;
        match (head.kind, &*described) {
            (kinds::node::RECORD, Described::Record(found))
            | (kinds::node::COMPONENT, Described::Component(found)) => {
                Ok(Target::Declared(Rc::clone(found)))
            }
            (kinds::node::UNION_CASE, Described::Union(cases)) => head
                .case
                .and_then(|case| cases.get(case))
                .map(|found| Target::Declared(Rc::clone(found)))
                .ok_or(Unresolved::WrongKind),
            _ => Err(Unresolved::WrongKind),
        }
    }
}

/// A literal node, as a static entry's eligibility needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Literal {
    Bool,
    Str,
    Int(i64),
    BigInt,
    Float(f64),
    EmptyArray,
    /// A constant union case.
    Case,
}

/// Whether a literal's value at `ty` is the literal itself, or at a `float32` the literal rounded
/// to the nearest `float32`, so a consumer can use it without normalizing it.
///
/// <para>A constrained field is its base here: a literal bound to it was checked when the program
/// compiled and has no `check` node. A `float32` field takes any number literal except an integral
/// value that is not exactly a `float32`, which normalization refuses rather than rounds.</para>
pub fn literal_is_value(literal: Literal, ty: &TypeFacts<'_>) -> bool {
    if ty.many {
        return false;
    }
    let primitive =
        |names: &[&[u8]]| matches!(ty.item, ItemFacts::Primitive(name) if names.contains(&name));
    match literal {
        // `{}` at an optional field is omitted by normalization.
        Literal::EmptyArray => !ty.empty && primitive(&[b"object"]),
        Literal::Bool => primitive(&[b"boolean", b"object"]),
        Literal::Str => primitive(&[b"string", b"object"]),
        Literal::Int(value) => {
            primitive(&[b"int", b"int64", b"float64", b"object"])
                || (primitive(&[b"int32"]) && i32::try_from(value).is_ok())
                || (primitive(&[b"float32"]) && is_float32_value(value as f64))
        }
        Literal::BigInt => false,
        Literal::Float(value) => {
            primitive(&[b"float64", b"object"])
                || (primitive(&[b"float32"]) && is_float32_value(value))
        }
        Literal::Case => {
            matches!(ty.item, ItemFacts::Nominal { union: true })
                || primitive(&[b"string", b"object"])
        }
    }
}

/// Whether a number is a value normalization at a `float32` field accepts: one that is not an
/// integral value inexact as a `float32`.
pub fn is_float32_value(wide: f64) -> bool {
    wide.fract() != 0.0 || f64::from(wide as f32) == wide
}

/// What the resolver answers for every node of a module, one line a node, for comparing two
/// module models: the node's class, and for a construction its target with every field's name,
/// type, default and content flag, its emits, and its update, constant and linked flags.
pub fn describe<'a, S: ConstructionSource<'a>>(
    resolver: &mut Resolver<'a, S>,
    nodes: u32,
) -> Vec<String> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (0..nodes)
        .map(|node| {
            let class = resolver.classify(node);
            let target = match resolver.target(node) {
                Err(unresolved) => format!("{unresolved:?}"),
                Ok(Target::Element(tag)) => format!("element {}", text(tag)),
                Ok(Target::Unseen) => "unseen".to_string(),
                Ok(Target::Declared(found)) => {
                    let fields: Vec<String> = found
                        .fields
                        .iter()
                        .map(|field| {
                            let item = match field.ty.item {
                                ItemFacts::Primitive(name) => text(name),
                                ItemFacts::Nominal { union: true } => "union".to_string(),
                                ItemFacts::Nominal { union: false } => "nominal".to_string(),
                                ItemFacts::Other => "other".to_string(),
                            };
                            format!(
                                "{}:{item}{}{}{}{}",
                                text(field.name),
                                if field.ty.many { "+" } else { "" },
                                if field.ty.empty { "?" } else { "" },
                                match field.default {
                                    FieldDefault::None => String::new(),
                                    FieldDefault::Local(node) => format!("=@{node}"),
                                    FieldDefault::Linked => "=linked".to_string(),
                                },
                                if field.content { " content" } else { "" },
                            )
                        })
                        .collect();
                    let emits = found.emits.as_ref().map(|emits| {
                        emits
                            .iter()
                            .map(|emit| text(emit))
                            .collect::<Vec<_>>()
                            .join(",")
                    });
                    format!(
                        "declared [{}] emits {emits:?} update {} constant {} linked {} content \
                         {:?} defaulted {:?}",
                        fields.join(", "),
                        found.update,
                        found.constant,
                        found.linked,
                        found.content,
                        found.defaulted,
                    )
                }
            };
            format!(
                "@{node} {class:?} constant-case {} {target}",
                resolver.is_constant_case(node)
            )
        })
        .collect()
}

// ------------------------------------------------------------------------------------ image

/// One image, with its declarations indexed by name on first use.
pub struct ImageModule<'a> {
    image: NxIrImage<'a>,
    names: OnceCell<HashMap<&'a [u8], u32>>,
}

impl<'a> ImageModule<'a> {
    pub fn new(image: NxIrImage<'a>) -> Self {
        Self {
            image,
            names: OnceCell::new(),
        }
    }

    pub fn image(&self) -> &NxIrImage<'a> {
        &self.image
    }

    pub(crate) fn string(&self, index: u32) -> &'a [u8] {
        self.image.string_bytes(index).unwrap_or(&[])
    }

    /// The index of the declaration named `name`, the first of that name.
    pub fn declaration_index(&self, name: &[u8]) -> Option<u32> {
        self.names
            .get_or_init(|| {
                let count = self.image.entry_count(Table::Declarations);
                let mut names = HashMap::with_capacity(count);
                for index in 0..count as u32 {
                    let name = self
                        .image
                        .entry(Table::Declarations, index)
                        .and_then(|cells| cells.get(1))
                        .unwrap_or(NONE);
                    names.entry(self.string(name)).or_insert(index);
                }
                names
            })
            .get(name)
            .copied()
    }
}

/// The modules an image links, by slot, for a source that can see them.
pub type LinkedImages<'s, 'a> = &'s dyn Fn(&'s ImageModule<'a>, u32) -> Option<&'s ImageModule<'a>>;

/// A module as its image's cells describe it, and the modules it links when the caller has them.
pub struct ImageSource<'s, 'a> {
    module: &'s ImageModule<'a>,
    linked: Option<LinkedImages<'s, 'a>>,
}

impl<'s, 'a> ImageSource<'s, 'a> {
    /// A source that sees the image alone.
    pub fn new(module: &'s ImageModule<'a>) -> Self {
        Self {
            module,
            linked: None,
        }
    }

    /// A source that sees the image and the modules `linked` finds for its slots.
    pub fn with_linked(module: &'s ImageModule<'a>, linked: LinkedImages<'s, 'a>) -> Self {
        Self {
            module,
            linked: Some(linked),
        }
    }

    fn module_at(&self, slot: u32) -> Option<&'s ImageModule<'a>> {
        if slot == 0 {
            return Some(self.module);
        }
        self.linked.and_then(|linked| linked(self.module, slot))
    }

    /// The module the source describes.
    pub(crate) fn module(&self) -> &'s ImageModule<'a> {
        self.module
    }

    /// The module in `slot` of `module`'s own table, which is where a type of one of its
    /// declarations names a nominal.
    pub(crate) fn module_from(
        &self,
        module: &'s ImageModule<'a>,
        slot: u32,
    ) -> Option<&'s ImageModule<'a>> {
        if slot == 0 {
            return Some(module);
        }
        self.linked.and_then(|linked| linked(module, slot))
    }

    /// Whether the nominal `name` in `slot` of `module`'s table is a union the source sees.
    fn is_union(&self, module: &'s ImageModule<'a>, slot: u32, name: &[u8]) -> bool {
        self.module_from(module, slot).is_some_and(|declaring| {
            declaring
                .declaration_index(name)
                .and_then(|index| declaring.image.entry(Table::Declarations, index))
                .and_then(|cells| cells.get(0))
                .map(i64::from)
                == Some(kinds::declaration::UNION)
        })
    }
}

/// A component declaration's cells: its props and its state fields, four cells each, and its
/// flags.
pub(crate) struct ComponentCells<'a> {
    pub props: Cells<'a>,
    pub state: Cells<'a>,
    pub flags: u32,
}

/// The parts of a component declaration entry `[3, str, [field...], [field...], node?, flags,
/// ...]`, or `None` when `cells` is no component's.
pub(crate) fn component_cells(cells: Cells<'_>) -> Option<ComponentCells<'_>> {
    if cells.get(0).map(i64::from) != Some(kinds::declaration::COMPONENT) {
        return None;
    }
    let (props, end) = field_cells(cells, 2)?;
    let (state, end) = field_cells(cells, end)?;
    Some(ComponentCells {
        props,
        state,
        flags: cells.get(end.checked_add(1)?)?,
    })
}

/// A counted field list at `at`: its fields, four cells each, and the cell after them.
pub(crate) fn field_cells<'a>(cells: Cells<'a>, at: usize) -> Option<(Cells<'a>, usize)> {
    let count = cells.get(at)? as usize;
    let end = at.checked_add(1)?.checked_add(count.checked_mul(4)?)?;
    Some((cells.slice(at.checked_add(1)?, end)?, end))
}

fn image_type<'a>(
    module: &ImageModule<'a>,
    index: u32,
    is_union: &dyn Fn(u32, &[u8]) -> bool,
) -> TypeFacts<'a> {
    let image = &module.image;
    let item = |mut index: u32| -> ItemFacts<'a> {
        // A constraint's base, then the primitive.
        for _ in 0..2 {
            let Some(entry) = image.entry(Table::Types, index) else {
                return ItemFacts::Other;
            };
            match entry.get(0).map(i64::from) {
                Some(kinds::ty::CONSTRAINED) => index = entry.get(1).unwrap_or(NONE),
                Some(kinds::ty::PRIMITIVE) => {
                    return ItemFacts::Primitive(module.string(entry.get(1).unwrap_or(NONE)))
                }
                Some(kinds::ty::NOMINAL) => {
                    // The slot is relative to this module.
                    let union = is_union(
                        entry.get(1).unwrap_or(NONE),
                        module.string(entry.get(2).unwrap_or(NONE)),
                    );
                    return ItemFacts::Nominal { union };
                }
                _ => return ItemFacts::Other,
            }
        }
        ItemFacts::Other
    };
    match image.entry(Table::Types, index) {
        Some(entry) if entry.get(0).map(i64::from) == Some(kinds::ty::SEQ) => {
            let occurrence = entry.get(2).map_or(0, i64::from);
            TypeFacts {
                many: occurrence & kinds::ty::OCCURRENCE_MANY != 0,
                empty: occurrence & kinds::ty::OCCURRENCE_EMPTY != 0,
                item: item(entry.get(1).unwrap_or(NONE)),
            }
        }
        _ => TypeFacts {
            many: false,
            empty: false,
            item: item(index),
        },
    }
}

fn image_fields<'a>(
    module: &ImageModule<'a>,
    fields: Cells<'a>,
    local: bool,
    is_union: &dyn Fn(u32, &[u8]) -> bool,
) -> Vec<FieldFacts<'a>> {
    (0..fields.len() / 4)
        .map(|field| {
            let cell = |at: usize| fields.get(field * 4 + at).unwrap_or(NONE);
            FieldFacts {
                name: module.string(cell(0)),
                ty: image_type(module, cell(1), is_union),
                default: match cell(2) {
                    NONE => FieldDefault::None,
                    node if local => FieldDefault::Local(node),
                    _ => FieldDefault::Linked,
                },
                content: i64::from(cell(3)) & kinds::field::CONTENT != 0,
            }
        })
        .collect()
}

impl<'s, 'a> ConstructionSource<'a> for ImageSource<'s, 'a> {
    fn node_head(&self, node: u32) -> Option<NodeHead<'a>> {
        let cells = self.module.image.entry(Table::Nodes, node)?;
        let kind = i64::from(cells.get(0)?);
        match kind {
            kinds::node::RECORD | kinds::node::COMPONENT | kinds::node::ELEMENT => Some(NodeHead {
                kind,
                slot: cells.get(1)?,
                name: self.module.string(cells.get(2)?),
                case: None,
            }),
            kinds::node::UNION_CASE => Some(NodeHead {
                kind,
                slot: cells.get(1)?,
                name: self.module.string(cells.get(2)?),
                case: Some(self.module.string(cells.get(3)?)),
            }),
            _ => None,
        }
    }

    fn sees(&self, slot: u32) -> bool {
        self.module_at(slot).is_some()
    }

    fn declaration(&self, slot: u32, name: &'a [u8]) -> Option<DeclarationFacts<'a>> {
        let module = self.module_at(slot)?;
        let local = slot == 0;
        let is_union = |slot: u32, name: &[u8]| self.is_union(module, slot, name);
        let index = module.declaration_index(name)?;
        let cells = module.image.entry(Table::Declarations, index)?;
        Some(match i64::from(cells.get(0)?) {
            kinds::declaration::RECORD => {
                let (fields, end) = field_cells(cells, 2)?;
                let refs = cells.get(end)? as usize;
                let update = cells.get(end.checked_add(2)?.checked_add(refs.checked_mul(2)?)?)?;
                DeclarationFacts::Record {
                    fields: image_fields(module, fields, local, &is_union),
                    update: update != NONE,
                }
            }
            kinds::declaration::COMPONENT => {
                let (props, end) = field_cells(cells, 2)?;
                let (_, end) = field_cells(cells, end)?;
                let at = end.checked_add(2)?;
                let count = cells.get(at)? as usize;
                let emits = cells.slice(at + 1, (at + 1).checked_add(count.checked_mul(3)?)?)?;
                DeclarationFacts::Component {
                    props: image_fields(module, props, local, &is_union),
                    emits: (0..count)
                        .map(|emit| module.string(emits.get(emit * 3).unwrap_or(NONE)))
                        .collect(),
                }
            }
            kinds::declaration::UNION => {
                let count = cells.get(2).unwrap_or(0) as usize;
                let mut cases = Vec::with_capacity(count.min(cells.len()));
                let mut at = 3usize;
                for _ in 0..count.min(cells.len()) {
                    let Some(name) = cells.get(at) else { break };
                    let Some((fields, end)) = field_cells(cells, at + 1) else {
                        break;
                    };
                    cases.push(CaseFacts {
                        name: module.string(name),
                        constant: cells.get(end).unwrap_or(0) != 0,
                        fields: image_fields(module, fields, local, &is_union),
                    });
                    at = end + 1;
                }
                DeclarationFacts::Union { cases }
            }
            _ => DeclarationFacts::Other,
        })
    }
}

// ----------------------------------------------------------------------------------- model

fn int_at(items: &[IrItem], index: usize) -> i64 {
    items.get(index).and_then(IrItem::as_int).unwrap_or(-1)
}

fn list_at(items: &[IrItem], index: usize) -> &[IrItem] {
    items.get(index).and_then(IrItem::as_list).unwrap_or(&[])
}

fn model_string(module: &NxIrArtifact, index: i64) -> &[u8] {
    usize::try_from(index)
        .ok()
        .and_then(|index| module.strings.get(index))
        .map_or(&[], |value| value.as_bytes())
}

/// The head of a node of the decoded model, which every source over the model shares.
pub fn model_node_head(module: &NxIrArtifact, node: u32) -> Option<NodeHead<'_>> {
    let entry = module.nodes.get(node as usize)?.as_list()?;
    let kind = int_at(entry, 0);
    let case = match kind {
        kinds::node::RECORD | kinds::node::COMPONENT | kinds::node::ELEMENT => None,
        kinds::node::UNION_CASE => Some(model_string(module, int_at(entry, 3))),
        _ => return None,
    };
    Some(NodeHead {
        kind,
        slot: u32::try_from(int_at(entry, 1)).ok()?,
        name: model_string(module, int_at(entry, 2)),
        case,
    })
}

/// Finds the model in a slot of a module's table: the module, then the slot.
pub type LinkedModels<'s> = &'s dyn Fn(&'s NxIrArtifact, u32) -> Option<&'s NxIrArtifact>;

/// A module as its decoded model describes it, and the modules it links when the caller has them.
pub struct ArtifactSource<'s> {
    module: &'s NxIrArtifact,
    linked: Option<LinkedModels<'s>>,
}

impl<'s> ArtifactSource<'s> {
    pub fn new(module: &'s NxIrArtifact) -> Self {
        Self {
            module,
            linked: None,
        }
    }

    pub fn with_linked(module: &'s NxIrArtifact, linked: LinkedModels<'s>) -> Self {
        Self {
            module,
            linked: Some(linked),
        }
    }

    fn module_at(&self, slot: u32) -> Option<&'s NxIrArtifact> {
        if slot == 0 {
            return Some(self.module);
        }
        self.linked.and_then(|linked| linked(self.module, slot))
    }
}

fn model_declaration<'s>(module: &'s NxIrArtifact, name: &[u8]) -> Option<&'s [IrItem]> {
    module
        .declarations
        .iter()
        .filter_map(IrItem::as_list)
        .find(|entry| model_string(module, int_at(entry, 1)) == name)
}

fn model_type<'s>(
    module: &'s NxIrArtifact,
    index: i64,
    is_union: &dyn Fn(i64, &[u8]) -> bool,
) -> TypeFacts<'s> {
    let entry_at = |index: i64| -> &'s [IrItem] {
        usize::try_from(index)
            .ok()
            .and_then(|index| module.types.get(index))
            .and_then(IrItem::as_list)
            .unwrap_or(&[])
    };
    let item = |mut index: i64| -> ItemFacts<'s> {
        for _ in 0..2 {
            let entry = entry_at(index);
            match int_at(entry, 0) {
                kinds::ty::CONSTRAINED => index = int_at(entry, 1),
                kinds::ty::PRIMITIVE => {
                    return ItemFacts::Primitive(model_string(module, int_at(entry, 1)))
                }
                kinds::ty::NOMINAL => {
                    let union = is_union(int_at(entry, 1), model_string(module, int_at(entry, 2)));
                    return ItemFacts::Nominal { union };
                }
                _ => return ItemFacts::Other,
            }
        }
        ItemFacts::Other
    };
    let entry = entry_at(index);
    if int_at(entry, 0) == kinds::ty::SEQ {
        let occurrence = int_at(entry, 2);
        TypeFacts {
            many: occurrence & kinds::ty::OCCURRENCE_MANY != 0,
            empty: occurrence & kinds::ty::OCCURRENCE_EMPTY != 0,
            item: item(int_at(entry, 1)),
        }
    } else {
        TypeFacts {
            many: false,
            empty: false,
            item: item(index),
        }
    }
}

fn model_fields<'s>(
    module: &'s NxIrArtifact,
    fields: &'s [IrItem],
    local: bool,
    is_union: &dyn Fn(i64, &[u8]) -> bool,
) -> Vec<FieldFacts<'s>> {
    fields
        .iter()
        .filter_map(IrItem::as_list)
        .map(|field| FieldFacts {
            name: model_string(module, int_at(field, 0)),
            ty: model_type(module, int_at(field, 1), is_union),
            default: match int_at(field, 2) {
                node if node < 0 => FieldDefault::None,
                node if local => FieldDefault::Local(node as u32),
                _ => FieldDefault::Linked,
            },
            content: int_at(field, 3) & kinds::field::CONTENT != 0,
        })
        .collect()
}

/// The facts of a declaration entry of the decoded model.
fn model_declaration_facts<'s>(
    module: &'s NxIrArtifact,
    name: &[u8],
    local: bool,
    is_union: &dyn Fn(i64, &[u8]) -> bool,
) -> Option<DeclarationFacts<'s>> {
    let entry = model_declaration(module, name)?;
    Some(match int_at(entry, 0) {
        kinds::declaration::RECORD => DeclarationFacts::Record {
            fields: model_fields(module, list_at(entry, 2), local, is_union),
            update: !list_at(entry, 5).is_empty(),
        },
        kinds::declaration::COMPONENT => DeclarationFacts::Component {
            props: model_fields(module, list_at(entry, 2), local, is_union),
            emits: list_at(entry, 6)
                .iter()
                .filter_map(IrItem::as_list)
                .map(|emit| model_string(module, int_at(emit, 0)))
                .collect(),
        },
        kinds::declaration::UNION => DeclarationFacts::Union {
            cases: list_at(entry, 2)
                .iter()
                .filter_map(IrItem::as_list)
                .map(|case| CaseFacts {
                    name: model_string(module, int_at(case, 0)),
                    constant: int_at(case, 2) != 0,
                    fields: model_fields(module, list_at(case, 1), local, is_union),
                })
                .collect(),
        },
        _ => DeclarationFacts::Other,
    })
}

impl<'s> ConstructionSource<'s> for ArtifactSource<'s> {
    fn node_head(&self, node: u32) -> Option<NodeHead<'s>> {
        model_node_head(self.module, node)
    }

    fn sees(&self, slot: u32) -> bool {
        self.module_at(slot).is_some()
    }

    fn declaration(&self, slot: u32, name: &'s [u8]) -> Option<DeclarationFacts<'s>> {
        let module = self.module_at(slot)?;
        let is_union = |slot: i64, name: &[u8]| {
            let declaring = match u32::try_from(slot) {
                Ok(0) => Some(module),
                Ok(slot) => self.linked.and_then(|linked| linked(module, slot)),
                Err(_) => None,
            };
            declaring
                .and_then(|declaring| model_declaration(declaring, name))
                .is_some_and(|entry| int_at(entry, 0) == kinds::declaration::UNION)
        };
        model_declaration_facts(module, name, slot == 0, &is_union)
    }
}
