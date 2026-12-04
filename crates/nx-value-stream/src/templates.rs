//! Stream templates derived from IR templates, by the rule of the `value-stream` capability.
//!
//! <para>The input is a template of a module's `nx-ir` templates section (`ir-templates`). Each of
//! its tnodes is resolved against the module and the schema: what it constructs, its static entries
//! read as values, and its holes. Authored components become holes, since hosts see rendered
//! output, and their content subtrees become templates of their own. Spreads become one value hole
//! per field they can set, defaults become value holes, and a field with several sources gets one
//! value hole. Inline records fold into their parent's field. Each namespace context of an IR
//! template is its own stream template.</para>

use std::collections::{BTreeMap, HashMap};

use nx_ir::construct::{
    model_node_head, CaseFacts, ConstructionSource, DeclarationFacts, FieldDefault, FieldFacts,
    ItemFacts, NodeHead, Resolver, Target, TypeFacts, Unresolved,
};
use nx_ir::{kinds, IrItem, NxIrArtifact, NxIrTemplate, NONE};
use nx_value::NxValue;

use crate::schema::{Declared, Schema, TypeKey};
use crate::wire::{hole_kind, namespace, occurrence, type_kind, value_kind};

/// Bit 30 of a component field reference: the field is a handler, indexing the emit list.
pub const HANDLER_FIELD: u32 = kinds::template::HANDLER_FIELD;

/// What an IR template node constructs, resolved against the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Construct {
    /// An element, whose field references index its module's shape for the tag: these names.
    Element { tag: String, names: Vec<String> },
    /// A record or a union case with fields.
    Record(TypeKey),
    /// An external or authored component.
    Component(TypeKey),
    /// A constant case of a linked union, which the section may hold as a tnode: its name.
    ConstantCase(String),
    /// A record or a union case of a module the schema does not hold, such as a prelude `Range`.
    /// It is sent as an open record, so it is always one hole that the producer fills with the
    /// whole value.
    Foreign,
}

/// The kind of an IR template hole.
#[derive(Debug, Clone, PartialEq, Eq)]
enum HoleKind {
    Value,
    Items,
    Default,
    /// The field references its binding bags can set.
    Spread(Vec<u32>),
}

/// An IR template hole. `field` is `None` only for a spread.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hole {
    kind: HoleKind,
    field: Option<u32>,
    position: Option<u32>,
    /// Its index in the IR template's hole list.
    index: usize,
}

/// An IR template node, resolved.
#[derive(Debug, Clone, PartialEq)]
struct Tnode {
    construct: Construct,
    parent: Option<usize>,
    field: Option<u32>,
    position: Option<u32>,
    /// `(field, position, value)`, the static entries read as values.
    statics: Vec<(u32, Option<u32>, NxValue)>,
    holes: Vec<Hole>,
    /// Its index in the IR template.
    origin: usize,
}

/// An IR template resolved against its module and the schema, or a subtree of one.
#[derive(Debug, Clone, PartialEq)]
struct View {
    tnodes: Vec<Tnode>,
}

fn opt(cell: u32) -> Option<u32> {
    (cell != NONE).then_some(cell)
}

fn item_int(entry: &[IrItem], index: usize) -> Option<i64> {
    entry.get(index).and_then(IrItem::as_int)
}

/// A module's nodes and the schema's declarations, as the construction resolver reads them.
///
/// <para>The schema holds what a host is told of a declaration: its fields in order, its content
/// field, a component's handlers and a union's cases. It does not hold declared defaults or
/// literal types, which a derivation never asks for, so every field here has no default and an
/// item type of `Other`.</para>
struct SchemaSource<'s> {
    schema: &'s Schema,
    module: &'s NxIrArtifact,
}

impl<'s> SchemaSource<'s> {
    fn identity(&self, slot: u32) -> Option<&'s str> {
        self.module
            .modules
            .get(slot as usize)
            .map(|entry| entry.identity.as_str())
    }

    fn fields(&self, key: TypeKey) -> Vec<FieldFacts<'s>> {
        self.schema
            .get(key)
            .fields
            .iter()
            .filter(|field| field.value_kind != value_kind::HANDLER)
            .map(|field| FieldFacts {
                name: field.name.as_bytes(),
                ty: TypeFacts {
                    many: matches!(
                        field.occurrence,
                        occurrence::ZERO_OR_MORE | occurrence::ONE_OR_MORE
                    ),
                    empty: matches!(
                        field.occurrence,
                        occurrence::ZERO_OR_MORE | occurrence::OPTIONAL
                    ),
                    item: ItemFacts::Other,
                },
                default: FieldDefault::None,
                content: field.content,
            })
            .collect()
    }
}

impl<'s> ConstructionSource<'s> for SchemaSource<'s> {
    fn node_head(&self, node: u32) -> Option<NodeHead<'s>> {
        model_node_head(self.module, node)
    }

    fn sees(&self, slot: u32) -> bool {
        self.identity(slot).is_some()
    }

    fn declaration(&self, slot: u32, name: &'s [u8]) -> Option<DeclarationFacts<'s>> {
        let identity = self.identity(slot)?;
        let name = std::str::from_utf8(name).ok()?;
        let key = self.schema.by_module_name(identity, name)?;
        let ty = self.schema.get(key);
        Some(match ty.kind {
            type_kind::RECORD => DeclarationFacts::Record {
                fields: self.fields(key),
                update: ty.update,
            },
            type_kind::EXTERNAL_COMPONENT | type_kind::AUTHORED_COMPONENT => {
                DeclarationFacts::Component {
                    props: self.fields(key),
                    emits: ty
                        .fields
                        .iter()
                        .filter(|field| field.value_kind == value_kind::HANDLER)
                        .map(|field| {
                            field
                                .name
                                .strip_prefix("on")
                                .unwrap_or(&field.name)
                                .as_bytes()
                        })
                        .collect(),
                }
            }
            type_kind::UNION => DeclarationFacts::Union {
                cases: ty
                    .cases
                    .iter()
                    .zip(&ty.constant_cases)
                    .map(|(case, constant)| CaseFacts {
                        name: case.as_bytes(),
                        constant: *constant,
                        fields: self
                            .schema
                            .by_module_name(identity, &format!("{name}.{case}"))
                            .map(|key| self.fields(key))
                            .unwrap_or_default(),
                    })
                    .collect(),
            },
            _ => DeclarationFacts::Other,
        })
    }
}

/// Resolves a template of `module`'s templates section.
fn resolve(
    schema: &Schema,
    module: &NxIrArtifact,
    template: &NxIrTemplate,
) -> Result<View, TemplateError> {
    let shapes = module
        .templates
        .as_ref()
        .map_or(&[][..], |section| section.shapes.as_slice());
    let string = |index: i64| -> Result<String, TemplateError> {
        usize::try_from(index)
            .ok()
            .and_then(|index| module.strings.get(index))
            .cloned()
            .ok_or_else(|| TemplateError(format!("string {index} is out of range")))
    };
    let node = |index: u32| -> Result<&[IrItem], TemplateError> {
        module
            .nodes
            .get(index as usize)
            .and_then(IrItem::as_list)
            .ok_or_else(|| TemplateError(format!("node {index} is out of range")))
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let declared = |identity: &str, name: &str| -> Result<TypeKey, TemplateError> {
        schema
            .by_module_name(identity, name)
            .ok_or_else(|| TemplateError(format!("{identity}: {name} is not in the schema")))
    };
    let mut resolver = Resolver::new(SchemaSource { schema, module });
    let mut tnodes = Vec::with_capacity(template.nodes.len());
    for (index, tnode) in template.nodes.iter().enumerate() {
        node(tnode.node)?;
        let no_construction = || {
            TemplateError(format!(
                "tnode {index}: node {} is no construction",
                tnode.node
            ))
        };
        let head = resolver
            .source()
            .node_head(tnode.node)
            .ok_or_else(no_construction)?;
        let identity = || -> Result<&str, TemplateError> {
            module
                .modules
                .get(head.slot as usize)
                .map(|entry| entry.identity.as_str())
                .ok_or_else(|| TemplateError(format!("module slot {} is out of range", head.slot)))
        };
        let construct = match resolver.target(tnode.node) {
            Ok(Target::Element(_)) => {
                let shape = shapes.get(tnode.shape as usize).ok_or_else(|| {
                    TemplateError(format!(
                        "tnode {index}: shape {} is out of range",
                        tnode.shape
                    ))
                })?;
                Construct::Element {
                    tag: string(i64::from(shape.tag))?,
                    names: shape
                        .names
                        .iter()
                        .map(|name| string(i64::from(*name)))
                        .collect::<Result<_, _>>()?,
                }
            }
            Ok(Target::Unseen) => {
                return Err(TemplateError(format!(
                    "module slot {} is out of range",
                    head.slot
                )))
            }
            Ok(Target::Declared(found)) => {
                let name = text(head.name);
                match (head.kind, head.case) {
                    (kinds::node::COMPONENT, _) => {
                        Construct::Component(declared(identity()?, &name)?)
                    }
                    (kinds::node::UNION_CASE, Some(case)) if found.constant => {
                        Construct::ConstantCase(text(case))
                    }
                    (kinds::node::UNION_CASE, Some(case)) => {
                        Construct::Record(declared(identity()?, &format!("{name}.{}", text(case)))?)
                    }
                    _ => Construct::Record(declared(identity()?, &name)?),
                }
            }
            Err(Unresolved::NotConstruction) => return Err(no_construction()),
            // A record or a union the schema does not hold: one hole.
            Err(Unresolved::Undeclared) if head.kind != kinds::node::COMPONENT => {
                Construct::Foreign
            }
            Err(Unresolved::Undeclared) => {
                return Err(TemplateError(format!(
                    "{}: {} is not in the schema",
                    identity()?,
                    text(head.name)
                )))
            }
            Err(Unresolved::WrongKind) => {
                return fail(match head.case {
                    Some(case) if head.kind == kinds::node::UNION_CASE => format!(
                        "tnode {index}: {} has no case {}",
                        text(head.name),
                        text(case)
                    ),
                    _ => format!(
                        "tnode {index}: {} is not what node {} constructs",
                        text(head.name),
                        tnode.node
                    ),
                })
            }
        };
        // The declared item type of each field, for reading a static entry.
        let field_type = |field: u32| -> Declared {
            match &construct {
                Construct::Record(key) | Construct::Component(key) => schema
                    .get(*key)
                    .fields
                    .get(field as usize)
                    .map_or(Declared::Any, |f| f.declared),
                _ => Declared::Any,
            }
        };
        let statics = template
            .statics
            .get(
                tnode.static_start as usize
                    ..tnode.static_start as usize + tnode.static_count as usize,
            )
            .ok_or_else(|| TemplateError(format!("tnode {index}: its statics are out of range")))?
            .iter()
            .map(|entry| {
                let value = static_value(module, node(entry.node)?, field_type(entry.field))?;
                Ok((entry.field, opt(entry.position), value))
            })
            .collect::<Result<Vec<_>, TemplateError>>()?;
        let start = tnode.hole_start as usize;
        let holes = template
            .holes
            .get(start..start + tnode.hole_count as usize)
            .ok_or_else(|| TemplateError(format!("tnode {index}: its holes are out of range")))?
            .iter()
            .enumerate()
            .map(|(offset, hole)| {
                let kind = match hole.kind {
                    kinds::template::VALUE => HoleKind::Value,
                    kinds::template::ITEMS => HoleKind::Items,
                    kinds::template::DEFAULT => HoleKind::Default,
                    kinds::template::SPREAD => HoleKind::Spread(
                        template
                            .spread_fields
                            .get(hole.extra as usize)
                            .cloned()
                            .ok_or_else(|| {
                                TemplateError(format!(
                                    "tnode {index}: a spread's fields are out of range"
                                ))
                            })?,
                    ),
                    other => return fail(format!("tnode {index}: unknown hole kind {other}")),
                };
                Ok(Hole {
                    kind,
                    field: opt(hole.field),
                    position: opt(hole.position),
                    index: start + offset,
                })
            })
            .collect::<Result<Vec<_>, TemplateError>>()?;
        tnodes.push(Tnode {
            construct,
            parent: opt(tnode.parent).map(|p| p as usize),
            field: opt(tnode.field),
            position: opt(tnode.position),
            statics,
            holes,
            origin: index,
        });
    }
    Ok(View { tnodes })
}

/// A static entry's literal as the field's value: a number at a `float32` field rounded to the
/// nearest `float32`, and an integer at a float field a float.
fn static_value(
    module: &NxIrArtifact,
    entry: &[IrItem],
    declared: Declared,
) -> Result<NxValue, TemplateError> {
    let malformed = || TemplateError("a static entry's node is malformed".into());
    Ok(match item_int(entry, 0) {
        Some(kinds::node::BOOL) => NxValue::Bool(item_int(entry, 1).ok_or_else(malformed)? != 0),
        Some(kinds::node::STRING) => NxValue::String(
            usize::try_from(item_int(entry, 1).ok_or_else(malformed)?)
                .ok()
                .and_then(|index| module.strings.get(index))
                .cloned()
                .ok_or_else(malformed)?,
        ),
        Some(kinds::node::NUMBER) => {
            let constant = usize::try_from(item_int(entry, 1).ok_or_else(malformed)?)
                .ok()
                .and_then(|index| module.constants.get(index))
                .and_then(IrItem::as_list)
                .ok_or_else(malformed)?;
            let number = match (item_int(constant, 0), constant.get(1)) {
                (Some(kinds::constant::INT), Some(IrItem::Int(value))) => Number::Int(*value),
                (Some(kinds::constant::FLOAT), Some(IrItem::Float(value))) => Number::Float(*value),
                _ => return fail("a static number is not an int or float constant"),
            };
            match (declared, number) {
                (Declared::Float32, Number::Int(value)) => NxValue::Float32(value as f32),
                (Declared::Float32, Number::Float(value)) => NxValue::Float32(value as f32),
                (Declared::Float, Number::Int(value)) => NxValue::Float(value as f64),
                (_, Number::Int(value)) => NxValue::Int(value),
                (_, Number::Float(value)) => NxValue::Float(value),
            }
        }
        Some(kinds::node::ARRAY) => {
            if !entry
                .get(1)
                .and_then(IrItem::as_list)
                .ok_or_else(malformed)?
                .is_empty()
            {
                return fail("a static array is not empty");
            }
            NxValue::Array(Vec::new())
        }
        Some(kinds::node::UNION_CASE) => {
            let case = item_int(entry, 3).ok_or_else(malformed)?;
            NxValue::String(
                usize::try_from(case)
                    .ok()
                    .and_then(|index| module.strings.get(index))
                    .cloned()
                    .ok_or_else(malformed)?,
            )
        }
        _ => return fail("a static entry's node is not a literal"),
    })
}

enum Number {
    Int(i64),
    Float(f64),
}

/// Where a stream hole's value comes from, for the producer that fills it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoleSource {
    /// An IR value, items or default hole: the IR template's tnode and its index in the
    /// template's hole list.
    Hole { tnode: usize, hole: usize },
    /// One field of a spread hole, `absent` when no bag set it.
    SpreadField {
        tnode: usize,
        hole: usize,
        field: u32,
    },
    /// A static entry overridden by another source of the same field.
    Static { tnode: usize, field: u32 },
    /// Several sources of one field, computed in evaluation order.
    Merged(Vec<HoleSource>),
    /// The rendered output of an authored component.
    Component { tnode: usize },
    /// A whole inline record that holds a hole.
    InlineRecord { tnode: usize },
}

/// A stream template node.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamTnode {
    pub ty: TypeKey,
    pub addressable: bool,
    pub parent: Option<u32>,
    pub field: Option<u32>,
    pub position: Option<u32>,
    /// `(field, position, value)`, sorted by field and then position, `None` first.
    pub statics: Vec<(u32, Option<u32>, NxValue)>,
    /// The IR template's tnode it came from.
    pub ir_tnode: usize,
}

/// A stream template hole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamHole {
    pub tnode: u32,
    pub field: u32,
    pub position: Option<u32>,
    pub kind: u32,
    pub source: HoleSource,
}

/// A stream template, before the session gives it an id.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamTemplate {
    pub ns: u32,
    pub tnodes: Vec<StreamTnode>,
    pub holes: Vec<StreamHole>,
}

/// What an IR template derives to in one namespace context.
#[derive(Debug, Clone, PartialEq)]
pub enum Derivation {
    Template(StreamTemplate),
    /// All its tnodes are inline records: the value is sent inline.
    Inline,
    /// Its root is an authored component: the component's body templates go in its place.
    ComponentBody {
        component: TypeKey,
    },
}

/// A derivation, with the templates of the authored components' content subtrees.
#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    pub root: Derivation,
    /// `(the IR template's tnode at the subtree's root, its derivation)`.
    pub content: Vec<(usize, Derived)>,
}

/// An error in an IR template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError(pub String);

fn fail<T>(message: impl Into<String>) -> Result<T, TemplateError> {
    Err(TemplateError(message.into()))
}

fn position_key(position: Option<u32>) -> i64 {
    position.map_or(-1, i64::from)
}

struct Context<'a> {
    schema: &'a mut Schema,
    ir: &'a View,
    children: Vec<Vec<usize>>,
}

impl Context<'_> {
    fn is_authored(&self, t: usize) -> bool {
        matches!(&self.ir.tnodes[t].construct, Construct::Component(k)
            if self.schema.get(*k).kind == type_kind::AUTHORED_COMPONENT)
    }

    /// True when a tnode's value is a node: an element or component, or a record holding one.
    fn is_node(&self, t: usize) -> bool {
        match &self.ir.tnodes[t].construct {
            Construct::Element { .. } | Construct::Component(_) => true,
            Construct::Record(_) => self.children[t].iter().any(|c| self.is_node(*c)),
            Construct::ConstantCase(_) | Construct::Foreign => false,
        }
    }

    /// True when a subtree holds a hole or an authored component at any depth.
    fn has_holes(&self, t: usize) -> bool {
        !self.ir.tnodes[t].holes.is_empty()
            || self.is_authored(t)
            || self.ir.tnodes[t].construct == Construct::Foreign
            || self.children[t].iter().any(|c| self.has_holes(*c))
    }

    fn field_name_and_index(
        &mut self,
        t: usize,
        ty: TypeKey,
        field: u32,
    ) -> Result<u32, TemplateError> {
        match &self.ir.tnodes[t].construct {
            Construct::Element { names, .. } => {
                let name = names.get(field as usize).cloned().ok_or_else(|| {
                    TemplateError(format!(
                        "tnode {t}: element field {field} is not in the shape"
                    ))
                })?;
                Ok(self.schema.element_field(ty, &name))
            }
            Construct::Component(_) if field & HANDLER_FIELD != 0 => {
                let emit = (field & !HANDLER_FIELD) as usize;
                self.schema
                    .get(ty)
                    .fields
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.value_kind == value_kind::HANDLER)
                    .nth(emit)
                    .map(|(index, _)| index as u32)
                    .ok_or_else(|| TemplateError(format!("tnode {t}: emit {emit} is out of range")))
            }
            _ => {
                if field as usize >= self.schema.get(ty).fields.len() {
                    return fail(format!("tnode {t}: field {field} is out of range"));
                }
                Ok(field)
            }
        }
    }

    /// The static value of an inline record with no holes.
    fn inline_value(&mut self, t: usize) -> Result<NxValue, TemplateError> {
        let key = match &self.ir.tnodes[t].construct {
            Construct::Record(key) => *key,
            Construct::ConstantCase(name) => return Ok(NxValue::String(name.clone())),
            _ => return fail(format!("tnode {t} is not a record")),
        };
        let ty = self.schema.get(key).clone();
        let mut properties: BTreeMap<String, Vec<(Option<u32>, NxValue)>> = BTreeMap::new();
        let field_name = |field: Option<u32>| -> Result<String, TemplateError> {
            match field.and_then(|f| ty.fields.get(f as usize)) {
                Some(def) => Ok(def.name.clone()),
                None => fail(format!(
                    "tnode {t}: field {field:?} of {} is out of range",
                    ty.name
                )),
            }
        };
        for (field, position, value) in &self.ir.tnodes[t].statics {
            let name = field_name(Some(*field))?;
            properties
                .entry(name)
                .or_default()
                .push((*position, value.clone()));
        }
        for child in self.children[t].clone() {
            let tnode = &self.ir.tnodes[child];
            let name = field_name(tnode.field)?;
            let position = tnode.position;
            let value = self.inline_value(child)?;
            properties.entry(name).or_default().push((position, value));
        }
        let properties = properties
            .into_iter()
            .map(|(name, mut entries)| {
                let value = if entries.len() == 1 && entries[0].0.is_none() {
                    entries.pop().unwrap().1
                } else {
                    entries.sort_by_key(|(p, _)| *p);
                    NxValue::Array(entries.into_iter().map(|(_, v)| v).collect())
                };
                (name, value)
            })
            .collect();
        Ok(NxValue::Record {
            type_name: Some(ty.name),
            properties,
        })
    }
}

/// One field's sources while a stream tnode is built.
#[derive(Default)]
struct FieldSources {
    single: Vec<Single>,
    positioned: Vec<(u32, Item)>,
}

enum Single {
    Static(NxValue),
    Child(usize),
    Hole(HoleSource),
}

enum Item {
    Static(NxValue),
    Child,
    Hole(HoleSource),
}

/// Derives the stream templates of a template of `module`'s templates section in a namespace
/// context. The schema must hold the module's types and shapes.
pub fn derive(
    schema: &mut Schema,
    module: &NxIrArtifact,
    template: &NxIrTemplate,
    ns: u32,
) -> Result<Derived, TemplateError> {
    let view = resolve(schema, module, template)?;
    derive_view(schema, &view, ns)
}

fn derive_view(schema: &mut Schema, ir: &View, ns: u32) -> Result<Derived, TemplateError> {
    if ir.tnodes.is_empty() {
        return fail("an IR template has no tnodes");
    }
    let mut children = vec![Vec::new(); ir.tnodes.len()];
    for (index, tnode) in ir.tnodes.iter().enumerate() {
        match (index, tnode.parent) {
            (0, None) => {}
            (0, Some(_)) => return fail("the root has a parent"),
            (_, Some(parent)) if parent < index => children[parent].push(index),
            _ => return fail(format!("tnode {index} needs an earlier parent")),
        }
    }
    let mut cx = Context {
        schema,
        ir,
        children,
    };
    let mut content = Vec::new();
    if cx.is_authored(0) {
        let Construct::Component(component) = ir.tnodes[0].construct else {
            unreachable!()
        };
        collect_content(&mut cx, 0, ns, &mut content)?;
        return Ok(Derived {
            root: Derivation::ComponentBody { component },
            content,
        });
    }
    if !cx.is_node(0) {
        return Ok(Derived {
            root: Derivation::Inline,
            content,
        });
    }
    // Stream tnodes: pre-order over the IR tnodes that are elements, external components or
    // node records under included parents.
    let mut stream_index: Vec<Option<u32>> = vec![None; ir.tnodes.len()];
    let mut context_ns = vec![ns; ir.tnodes.len()];
    let mut tnodes: Vec<StreamTnode> = Vec::new();
    // Each stream tnode's index in the view.
    let mut view_index: Vec<usize> = Vec::new();
    let mut holes: Vec<StreamHole> = Vec::new();
    for t in 0..ir.tnodes.len() {
        let tnode = &ir.tnodes[t];
        let parent_ns = tnode.parent.map_or(ns, |p| context_ns[p]);
        let included = match tnode.parent {
            None => true,
            Some(parent) => stream_index[parent].is_some() && cx.is_node(t) && !cx.is_authored(t),
        };
        let (own_ns, child_ns) = match &tnode.construct {
            Construct::Element { tag, .. } => {
                let own = match tag.as_str() {
                    "svg" => namespace::SVG,
                    "math" => namespace::MATHML,
                    _ => parent_ns,
                };
                let child = if own == namespace::SVG && tag == "foreignObject" {
                    namespace::HTML
                } else {
                    own
                };
                (own, child)
            }
            _ => (parent_ns, parent_ns),
        };
        context_ns[t] = child_ns;
        if !included {
            continue;
        }
        let ty = match &tnode.construct {
            Construct::Element { tag, .. } => cx.schema.element_type(own_ns, tag),
            Construct::Record(key) | Construct::Component(key) => *key,
            Construct::ConstantCase(_) | Construct::Foreign => {
                unreachable!("a constant case or a foreign record is never a node")
            }
        };
        stream_index[t] = Some(tnodes.len() as u32);
        view_index.push(t);
        let parent = tnode.parent.and_then(|p| stream_index[p]);
        let field = match (tnode.parent, tnode.field) {
            (Some(p), Some(f)) => {
                Some(cx.field_name_and_index(p, tnodes[parent.unwrap() as usize].ty, f)?)
            }
            _ => None,
        };
        tnodes.push(StreamTnode {
            ty,
            addressable: false,
            parent,
            field,
            position: tnode.position,
            statics: Vec::new(),
            ir_tnode: tnode.origin,
        });
    }
    // Fill each stream tnode's statics and holes.
    #[allow(clippy::needless_range_loop)]
    for s in 0..tnodes.len() {
        let t = view_index[s];
        let origin = ir.tnodes[t].origin;
        let ty = tnodes[s].ty;
        let mut fields: BTreeMap<u32, FieldSources> = BTreeMap::new();
        let tnode = &ir.tnodes[t];
        for (field, position, value) in &tnode.statics {
            let field = cx.field_name_and_index(t, ty, *field)?;
            let sources = fields.entry(field).or_default();
            match position {
                None => sources.single.push(Single::Static(value.clone())),
                Some(p) => sources.positioned.push((*p, Item::Static(value.clone()))),
            }
        }
        for hole in &tnode.holes {
            let source = HoleSource::Hole {
                tnode: origin,
                hole: hole.index,
            };
            match &hole.kind {
                HoleKind::Spread(spread) => {
                    for field in spread {
                        let mapped = cx.field_name_and_index(t, ty, *field)?;
                        fields.entry(mapped).or_default().single.push(Single::Hole(
                            HoleSource::SpreadField {
                                tnode: origin,
                                hole: hole.index,
                                field: mapped,
                            },
                        ));
                    }
                }
                kind => {
                    let Some(field) = hole.field else {
                        return fail(format!("tnode {t}: a hole has no field"));
                    };
                    let field = cx.field_name_and_index(t, ty, field)?;
                    let sources = fields.entry(field).or_default();
                    match (kind, hole.position) {
                        (HoleKind::Items, Some(p)) => {
                            sources.positioned.push((p, Item::Hole(source)))
                        }
                        (HoleKind::Items, None) => {
                            return fail(format!("tnode {t}: an items hole has no position"))
                        }
                        _ => sources.single.push(Single::Hole(source)),
                    }
                }
            }
        }
        for child in cx.children[t].clone() {
            let tc = &ir.tnodes[child];
            let field = cx.field_name_and_index(t, ty, tc.field.unwrap())?;
            let child_origin = tc.origin;
            let item = if stream_index[child].is_some() {
                Single::Child(child)
            } else if cx.is_authored(child) {
                collect_content(&mut cx, child, context_ns[t], &mut content)?;
                Single::Hole(HoleSource::Component {
                    tnode: child_origin,
                })
            } else if cx.has_holes(child) {
                Single::Hole(HoleSource::InlineRecord {
                    tnode: child_origin,
                })
            } else {
                Single::Static(cx.inline_value(child)?)
            };
            let sources = fields.entry(field).or_default();
            match tc.position {
                None => sources.single.push(item),
                Some(p) => sources.positioned.push((
                    p,
                    match item {
                        Single::Static(v) => Item::Static(v),
                        Single::Child(_) => Item::Child,
                        Single::Hole(h) => Item::Hole(h),
                    },
                )),
            }
        }
        for (field, mut sources) in fields {
            if sources.single.len() == 1 {
                match sources.single.pop().unwrap() {
                    Single::Static(value) => tnodes[s].statics.push((field, None, value)),
                    Single::Child(_) => {}
                    Single::Hole(source) => holes.push(StreamHole {
                        tnode: s as u32,
                        field,
                        position: None,
                        kind: hole_kind::VALUE,
                        source,
                    }),
                }
            } else if sources.single.len() > 1 {
                // Several sources of one field: one value hole, computed in evaluation order.
                let merged = sources
                    .single
                    .into_iter()
                    .map(|single| match single {
                        Single::Static(_) => Ok(HoleSource::Static {
                            tnode: origin,
                            field,
                        }),
                        Single::Hole(source) => Ok(source),
                        Single::Child(c) => fail(format!(
                            "tnode {} shares field {field} with another source",
                            ir.tnodes[c].origin
                        )),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                holes.push(StreamHole {
                    tnode: s as u32,
                    field,
                    position: None,
                    kind: hole_kind::VALUE,
                    source: HoleSource::Merged(merged),
                });
            }
            sources.positioned.sort_by_key(|(p, _)| *p);
            for (position, item) in sources.positioned {
                match item {
                    Item::Static(value) => tnodes[s].statics.push((field, Some(position), value)),
                    Item::Child => {}
                    Item::Hole(source) => holes.push(StreamHole {
                        tnode: s as u32,
                        field,
                        position: Some(position),
                        kind: hole_kind::ITEMS,
                        source,
                    }),
                }
            }
        }
        tnodes[s]
            .statics
            .sort_by_key(|(field, position, _)| (*field, position_key(*position)));
    }
    holes.sort_by_key(|h| (h.tnode, h.field, position_key(h.position)));
    for (s, tnode) in tnodes.iter_mut().enumerate() {
        tnode.addressable = s == 0 || holes.iter().any(|h| h.tnode as usize == s);
    }
    Ok(Derived {
        root: Derivation::Template(StreamTemplate { ns, tnodes, holes }),
        content,
    })
}

/// Derives each content subtree of an authored component as its own template.
fn collect_content(
    cx: &mut Context<'_>,
    component: usize,
    ns: u32,
    out: &mut Vec<(usize, Derived)>,
) -> Result<(), TemplateError> {
    let Construct::Component(key) = cx.ir.tnodes[component].construct else {
        return Ok(());
    };
    let content_field = cx
        .schema
        .get(key)
        .fields
        .iter()
        .position(|f| f.content)
        .map(|index| index as u32);
    for child in cx.children[component].clone() {
        if cx.ir.tnodes[child].field != content_field || content_field.is_none() {
            // A construction in a prop is not stream structure.
            continue;
        }
        let sub = subtree(cx.ir, child);
        let derived = derive_view(cx.schema, &sub, ns)?;
        out.push((cx.ir.tnodes[child].origin, derived));
    }
    Ok(())
}

/// The subtree rooted at a tnode, as a template of its own.
fn subtree(ir: &View, root: usize) -> View {
    let mut map: HashMap<usize, usize> = HashMap::new();
    let mut tnodes = Vec::new();
    map.insert(root, 0);
    let mut first = ir.tnodes[root].clone();
    first.parent = None;
    first.field = None;
    first.position = None;
    tnodes.push(first);
    for index in root + 1..ir.tnodes.len() {
        let Some(parent) = ir.tnodes[index].parent else {
            break;
        };
        let Some(mapped) = map.get(&parent).copied() else {
            break;
        };
        map.insert(index, tnodes.len());
        let mut tnode = ir.tnodes[index].clone();
        tnode.parent = Some(mapped);
        tnodes.push(tnode);
    }
    View { tnodes }
}

/// Template ids in order of first instantiation, one per IR template and namespace context. An IR
/// template is named by its module's identity and its index in that module's templates section.
#[derive(Debug, Clone, Default)]
pub struct TemplateIds {
    ids: HashMap<(String, usize, u32), u32>,
}

impl TemplateIds {
    /// The id of a module's IR template in a namespace context, given on its first instantiation,
    /// and whether this call gave it.
    pub fn id(&mut self, module: &str, ir_template: usize, ns: u32) -> (u32, bool) {
        let key = (module.to_string(), ir_template, ns);
        if let Some(id) = self.ids.get(&key) {
            return (*id, false);
        }
        let next = self.ids.len() as u32;
        self.ids.insert(key, next);
        (next, true)
    }
}
