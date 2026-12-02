//! Stream templates derived from IR templates, by the rule of the `change-stream` capability.
//!
//! <para>Authored components become holes, since hosts see rendered output, and their content
//! subtrees become templates of their own. Spreads become one value hole per field they can set,
//! defaults become value holes, and a field with several sources gets one value hole. Inline
//! records fold into their parent's field. Each namespace context of an IR template is its own
//! stream template.</para>
//!
//! <para>TODO(add-template-ir): the input here is a minimal IR-template-like model of this crate's
//! own. Once #90 merges into the feature branch, read the templates from the `nx-ir` templates
//! section instead.</para>

use std::collections::{BTreeMap, HashMap};

use nx_value::NxValue;

use crate::schema::{Schema, TypeKey};
use crate::wire::{hole_kind, namespace, type_kind, value_kind};

/// Bit 30 of a component field reference: the field is a handler, indexing the emit list.
pub const HANDLER_FIELD: u32 = 1 << 30;

/// What an IR template node constructs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrConstruct {
    /// An element, whose field references index the module's element shape for the tag.
    Element { module: String, tag: String },
    /// A record or a union case with fields.
    Record(TypeKey),
    /// An external or authored component.
    Component(TypeKey),
}

/// The kind of an IR template hole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrHoleKind {
    Value,
    Items,
    Default {
        conditional: bool,
    },
    /// The field references its binding bags can set.
    Spread {
        fields: Vec<u32>,
    },
}

/// An IR template hole. `field` is `None` only for a spread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrHole {
    pub kind: IrHoleKind,
    pub field: Option<u32>,
    pub position: Option<u32>,
}

/// An IR static entry: a literal that is the field's value.
#[derive(Debug, Clone, PartialEq)]
pub struct IrStatic {
    pub field: u32,
    pub position: Option<u32>,
    pub value: NxValue,
}

/// An IR template node.
#[derive(Debug, Clone, PartialEq)]
pub struct IrTnode {
    pub construct: IrConstruct,
    pub parent: Option<usize>,
    pub field: Option<u32>,
    pub position: Option<u32>,
    pub statics: Vec<IrStatic>,
    pub holes: Vec<IrHole>,
}

/// An IR template: tnodes in pre-order, root first.
#[derive(Debug, Clone, PartialEq)]
pub struct IrTemplate {
    pub tnodes: Vec<IrTnode>,
}

/// Where a stream hole's value comes from, for the producer that fills it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoleSource {
    /// An IR value, items or default hole: `(IR tnode, index in its holes)`.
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
    /// The IR tnode it came from.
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
    /// `(IR tnode of the subtree's root, its derivation)`.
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
    ir: &'a IrTemplate,
    children: Vec<Vec<usize>>,
}

impl Context<'_> {
    fn is_authored(&self, t: usize) -> bool {
        matches!(&self.ir.tnodes[t].construct, IrConstruct::Component(k)
            if self.schema.get(*k).kind == type_kind::AUTHORED_COMPONENT)
    }

    /// True when a tnode's value is a node: an element or component, or a record holding one.
    fn is_node(&self, t: usize) -> bool {
        match &self.ir.tnodes[t].construct {
            IrConstruct::Element { .. } | IrConstruct::Component(_) => true,
            IrConstruct::Record(_) => self.children[t].iter().any(|c| self.is_node(*c)),
        }
    }

    /// True when a subtree holds a hole or an authored component at any depth.
    fn has_holes(&self, t: usize) -> bool {
        !self.ir.tnodes[t].holes.is_empty()
            || self.is_authored(t)
            || self.children[t].iter().any(|c| self.has_holes(*c))
    }

    fn field_name_and_index(
        &mut self,
        t: usize,
        ty: TypeKey,
        field: u32,
    ) -> Result<u32, TemplateError> {
        match &self.ir.tnodes[t].construct {
            IrConstruct::Element { module, tag } => {
                let name = self
                    .schema
                    .module_shape(module, tag)
                    .and_then(|shape| shape.get(field as usize))
                    .cloned()
                    .ok_or_else(|| {
                        TemplateError(format!(
                            "tnode {t}: element field {field} is not in the shape"
                        ))
                    })?;
                Ok(self.schema.element_field(ty, &name))
            }
            IrConstruct::Component(_) if field & HANDLER_FIELD != 0 => {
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
        let IrConstruct::Record(key) = self.ir.tnodes[t].construct.clone() else {
            return fail(format!("tnode {t} is not a record"));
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
        for entry in &self.ir.tnodes[t].statics {
            let name = field_name(Some(entry.field))?;
            properties
                .entry(name)
                .or_default()
                .push((entry.position, entry.value.clone()));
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

/// Derives the stream templates of an IR template in a namespace context.
pub fn derive(schema: &mut Schema, ir: &IrTemplate, ns: u32) -> Result<Derived, TemplateError> {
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
        let IrConstruct::Component(component) = ir.tnodes[0].construct else {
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
    let mut holes: Vec<StreamHole> = Vec::new();
    for t in 0..ir.tnodes.len() {
        let tnode = &ir.tnodes[t];
        let parent_ns = tnode.parent.map_or(ns, |p| context_ns[p]);
        let included = match tnode.parent {
            None => true,
            Some(parent) => stream_index[parent].is_some() && cx.is_node(t) && !cx.is_authored(t),
        };
        let (own_ns, child_ns) = match &tnode.construct {
            IrConstruct::Element { tag, .. } => {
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
            IrConstruct::Element { tag, .. } => cx.schema.element_type(own_ns, tag),
            IrConstruct::Record(key) | IrConstruct::Component(key) => *key,
        };
        stream_index[t] = Some(tnodes.len() as u32);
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
            ir_tnode: t,
        });
    }
    // Fill each stream tnode's statics and holes.
    #[allow(clippy::needless_range_loop)]
    for s in 0..tnodes.len() {
        let t = tnodes[s].ir_tnode;
        let ty = tnodes[s].ty;
        let mut fields: BTreeMap<u32, FieldSources> = BTreeMap::new();
        let tnode = &ir.tnodes[t];
        for entry in &tnode.statics {
            let field = cx.field_name_and_index(t, ty, entry.field)?;
            let sources = fields.entry(field).or_default();
            match entry.position {
                None => sources.single.push(Single::Static(entry.value.clone())),
                Some(p) => sources
                    .positioned
                    .push((p, Item::Static(entry.value.clone()))),
            }
        }
        for (index, hole) in tnode.holes.iter().enumerate() {
            let source = HoleSource::Hole {
                tnode: t,
                hole: index,
            };
            match &hole.kind {
                IrHoleKind::Spread { fields: spread } => {
                    for field in spread {
                        let mapped = cx.field_name_and_index(t, ty, *field)?;
                        fields.entry(mapped).or_default().single.push(Single::Hole(
                            HoleSource::SpreadField {
                                tnode: t,
                                hole: index,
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
                        (IrHoleKind::Items, Some(p)) => {
                            sources.positioned.push((p, Item::Hole(source)))
                        }
                        (IrHoleKind::Items, None) => {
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
            let item = if stream_index[child].is_some() {
                Single::Child(child)
            } else if cx.is_authored(child) {
                collect_content(&mut cx, child, context_ns[t], &mut content)?;
                Single::Hole(HoleSource::Component { tnode: child })
            } else if cx.has_holes(child) {
                Single::Hole(HoleSource::InlineRecord { tnode: child })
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
                        Single::Static(_) => Ok(HoleSource::Static { tnode: t, field }),
                        Single::Hole(source) => Ok(source),
                        Single::Child(c) => fail(format!(
                            "tnode {c} shares field {field} with another source"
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
    let IrConstruct::Component(key) = cx.ir.tnodes[component].construct else {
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
        let derived = derive(cx.schema, &sub, ns)?;
        out.push((child, derived));
    }
    Ok(())
}

/// The subtree rooted at a tnode, as a template of its own.
fn subtree(ir: &IrTemplate, root: usize) -> IrTemplate {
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
    IrTemplate { tnodes }
}

/// Template ids in order of first instantiation, one per IR template and namespace context.
#[derive(Debug, Clone, Default)]
pub struct TemplateIds {
    ids: HashMap<(usize, u32), u32>,
}

impl TemplateIds {
    /// The id of an IR template in a namespace context, given on its first instantiation.
    pub fn id(&mut self, ir_template: usize, ns: u32) -> (u32, bool) {
        let next = self.ids.len() as u32;
        match self.ids.get(&(ir_template, ns)) {
            Some(id) => (*id, false),
            None => {
                self.ids.insert((ir_template, ns), next);
                (next, true)
            }
        }
    }
}
