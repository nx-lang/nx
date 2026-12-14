//! The templates section (`ir-templates`): its writer, its reader, and the rules the reader checks
//! before it answers any question about an image.
//!
//! <para>The section describes the node table and replaces none of it. A template is a tree of
//! construction nodes; each property entry and content item of a template node is a child template
//! node, a static entry or a hole, and each field the construction leaves out that has a default
//! is a static entry or a default hole. `docs/nx-ir-format.md` documents the layout; this file is
//! its one implementation in Rust.</para>

use crate::construct::{
    component_cells, field_cells, is_float32_value, literal_is_value, FieldDefault, ImageModule,
    ImageSource, LinkedImages, Literal, NodeClass, Resolver, Target, Unresolved, BINDINGS_TAG,
    SPREAD_PROPERTY,
};
use crate::image::{
    read_cell_table, Cells, NxIrImage, NxIrImageError, Table, TemplatesSection, NONE,
};
use crate::model::{
    kinds, IrItem, NxIrElementShape, NxIrHole, NxIrStaticEntry, NxIrTemplate, NxIrTemplateNode,
    NxIrTemplates, NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
};
use kinds::template::{
    ALIAS, CONDITIONAL, DEFAULT, HANDLER_FIELD, ITEMS, MARKS, RESERVED_FIELD_BIT, SCALAR, SPREAD,
    VALUE,
};
use std::collections::{HashMap, HashSet};

/// The cells of one template node, one static entry and one hole.
const TNODE_CELLS: usize = 9;
const STATIC_CELLS: usize = 3;
const HOLE_CELLS: usize = 6;

fn templates_error(message: impl Into<String>) -> NxIrImageError {
    NxIrImageError::Templates(message.into())
}

fn count(len: usize) -> Result<u32, NxIrImageError> {
    u32::try_from(len).map_err(|_| templates_error("a list is too long"))
}

// ------------------------------------------------------------------------------------------------
// Writer
// ------------------------------------------------------------------------------------------------

/// The section's cells: the shape table, then the template table.
pub(crate) fn write_section(templates: &NxIrTemplates) -> Result<Vec<u32>, NxIrImageError> {
    let mut cells = Vec::new();
    let shapes = templates
        .shapes
        .iter()
        .map(|shape| {
            let mut entry = vec![shape.tag, count(shape.names.len())?];
            entry.extend_from_slice(&shape.names);
            Ok(entry)
        })
        .collect::<Result<Vec<_>, NxIrImageError>>()?;
    write_table(&mut cells, &shapes)?;
    let entries = templates
        .templates
        .iter()
        .map(template_cells)
        .collect::<Result<Vec<_>, NxIrImageError>>()?;
    write_table(&mut cells, &entries)?;
    Ok(cells)
}

fn write_table(cells: &mut Vec<u32>, entries: &[Vec<u32>]) -> Result<(), NxIrImageError> {
    cells.push(count(entries.len())?);
    let mut offset = 0usize;
    cells.push(0);
    for entry in entries {
        offset += entry.len();
        cells.push(count(offset)?);
    }
    for entry in entries {
        cells.extend_from_slice(entry);
    }
    Ok(())
}

fn template_cells(template: &NxIrTemplate) -> Result<Vec<u32>, NxIrImageError> {
    let mut cells = vec![
        template.declaration,
        template.case,
        template.handler,
        template.root,
        count(template.nodes.len())?,
    ];
    for tnode in &template.nodes {
        cells.extend_from_slice(&[
            tnode.node,
            tnode.shape,
            tnode.parent,
            tnode.field,
            tnode.position,
            tnode.static_start,
            tnode.static_count,
            tnode.hole_start,
            tnode.hole_count,
        ]);
    }
    cells.push(count(template.statics.len())?);
    for entry in &template.statics {
        cells.extend_from_slice(&[entry.field, entry.position, entry.node]);
    }
    cells.push(count(template.holes.len())?);
    for hole in &template.holes {
        cells.extend_from_slice(&[
            hole.kind,
            hole.tnode,
            hole.field,
            hole.position,
            hole.node,
            hole.extra,
        ]);
    }
    cells.push(count(template.spread_fields.len())?);
    for fields in &template.spread_fields {
        cells.push(count(fields.len())?);
        cells.extend_from_slice(fields);
    }
    Ok(cells)
}

// ------------------------------------------------------------------------------------------------
// Reader
// ------------------------------------------------------------------------------------------------

/// Reads the two offset arrays of the section. Entries are checked by [`decode`].
pub(crate) fn read_section(bytes: &[u8]) -> Result<TemplatesSection<'_>, NxIrImageError> {
    let cells = Cells::from_bytes(bytes);
    let (shapes, end) = read_cell_table(cells, 0, "shape").map_err(templates_error)?;
    let (templates, end) = read_cell_table(cells, end, "template").map_err(templates_error)?;
    if end != cells.len() {
        return Err(templates_error(
            "the section has cells after the template table",
        ));
    }
    Ok(TemplatesSection { shapes, templates })
}

/// A cursor over one entry's cells.
struct Cursor<'a> {
    cells: Cells<'a>,
    at: usize,
    /// The entry, as `("template", 3)`, for messages.
    what: (&'static str, usize),
}

impl<'a> Cursor<'a> {
    fn next(&mut self) -> Result<u32, NxIrImageError> {
        let cell = self.cells.get(self.at).ok_or_else(|| {
            templates_error(format!(
                "{} {} ends before its layout does",
                self.what.0, self.what.1
            ))
        })?;
        self.at += 1;
        Ok(cell)
    }

    /// The next `len` cells, after checking that they fit.
    fn take(&mut self, len: usize) -> Result<Cells<'a>, NxIrImageError> {
        let end = self
            .at
            .checked_add(len)
            .filter(|end| *end <= self.cells.len())
            .ok_or_else(|| {
                templates_error(format!(
                    "{} {} ends before its layout does",
                    self.what.0, self.what.1
                ))
            })?;
        let cells = self.cells.slice(self.at, end).unwrap();
        self.at = end;
        Ok(cells)
    }

    /// A count cell and that many elements of `width` cells.
    fn list(&mut self, width: usize) -> Result<Cells<'a>, NxIrImageError> {
        let len = self.next()? as usize;
        let cells = len.checked_mul(width).ok_or_else(|| {
            templates_error(format!(
                "{} {} has a list too long",
                self.what.0, self.what.1
            ))
        })?;
        self.take(cells)
    }

    fn finish(&self) -> Result<(), NxIrImageError> {
        if self.at == self.cells.len() {
            Ok(())
        } else {
            Err(templates_error(format!(
                "{} {} has {} cell(s) more than its layout",
                self.what.0,
                self.what.1,
                self.cells.len() - self.at
            )))
        }
    }
}

/// Decodes the section into the model, checking that every entry has exactly its layout's cells.
/// Indices are checked by [`validate`].
pub(crate) fn decode(section: TemplatesSection<'_>) -> Result<NxIrTemplates, NxIrImageError> {
    let mut shapes = Vec::with_capacity(section.shapes.count());
    for index in 0..section.shapes.count() {
        let cells = section
            .shapes
            .entry(index)
            .ok_or_else(|| templates_error(format!("shape {index} lies outside its pool")))?;
        let mut cursor = Cursor {
            cells,
            at: 0,
            what: ("shape", index),
        };
        let tag = cursor.next()?;
        let names = cursor.list(1)?.to_vec();
        cursor.finish()?;
        shapes.push(NxIrElementShape { tag, names });
    }
    let mut templates = Vec::with_capacity(section.templates.count());
    for index in 0..section.templates.count() {
        let cells = section
            .templates
            .entry(index)
            .ok_or_else(|| templates_error(format!("template {index} lies outside its pool")))?;
        let mut cursor = Cursor {
            cells,
            at: 0,
            what: ("template", index),
        };
        let declaration = cursor.next()?;
        let case = cursor.next()?;
        let handler = cursor.next()?;
        let root = cursor.next()?;
        let tnodes = cursor.list(TNODE_CELLS)?.to_vec();
        let nodes = tnodes
            .as_chunks::<TNODE_CELLS>()
            .0
            .iter()
            .map(|c| NxIrTemplateNode {
                node: c[0],
                shape: c[1],
                parent: c[2],
                field: c[3],
                position: c[4],
                static_start: c[5],
                static_count: c[6],
                hole_start: c[7],
                hole_count: c[8],
            })
            .collect();
        let statics = cursor
            .list(STATIC_CELLS)?
            .to_vec()
            .as_chunks::<STATIC_CELLS>()
            .0
            .iter()
            .map(|c| NxIrStaticEntry {
                field: c[0],
                position: c[1],
                node: c[2],
            })
            .collect();
        let holes = cursor
            .list(HOLE_CELLS)?
            .to_vec()
            .as_chunks::<HOLE_CELLS>()
            .0
            .iter()
            .map(|c| NxIrHole {
                kind: c[0],
                tnode: c[1],
                field: c[2],
                position: c[3],
                node: c[4],
                extra: c[5],
            })
            .collect();
        let lists = cursor.next()? as usize;
        let mut spread_fields = Vec::new();
        for _ in 0..lists {
            spread_fields.push(cursor.list(1)?.to_vec());
        }
        cursor.finish()?;
        templates.push(NxIrTemplate {
            declaration,
            case,
            handler,
            root,
            nodes,
            statics,
            holes,
            spread_fields,
        });
    }
    Ok(NxIrTemplates { shapes, templates })
}

// ------------------------------------------------------------------------------------------------
// Validation
// ------------------------------------------------------------------------------------------------
//
// The checks read the image's cells in place: a node's kind, reference, property and content lists,
// a declaration's field list and the template's own cells. Nothing is decoded into a model, a
// string is read only when a check names it, and each declaration a construction targets is read
// once. Every check is linear in the cells it reads, or `n log n` where entries are matched by
// node, so an image a stranger supplies cannot make opening it quadratic.

/// A node's class in [`Context::classes`]: the low bits say whether it is a construction, and
/// [`ITEM`] whether it is a property value or content item of one.
const NOT_CONSTRUCTION: u8 = 0;
const CONSTRUCTION: u8 = 1;
/// A `unionCase` node of a linked union, whose constness only the linked declaration knows.
const MAYBE_CONSTRUCTION: u8 = 2;
const CLASS: u8 = 3;
const ITEM: u8 = 4;

/// An element shape, with its names indexed.
struct Shape<'a> {
    tag: u32,
    names: usize,
    by_name: HashMap<&'a [u8], u32>,
}

/// The parts of a construction node, borrowed from its cells.
struct Parts<'a> {
    kind: i64,
    /// The declaration's name, or an element's tag.
    name: u32,
    /// `(name, node)` pairs.
    properties: Cells<'a>,
    content: Cells<'a>,
}

impl Parts<'_> {
    fn property_count(&self) -> usize {
        self.properties.len() / 2
    }

    fn property(&self, index: usize) -> (u32, u32) {
        (
            self.properties.get(index * 2).unwrap_or(NONE),
            self.properties.get(index * 2 + 1).unwrap_or(NONE),
        )
    }
}

/// One template, read from its cells into buffers the next template reuses.
#[derive(Default)]
struct TemplateView<'a> {
    declaration: u32,
    case: u32,
    handler: u32,
    root: u32,
    tnodes: Vec<NxIrTemplateNode>,
    statics: Vec<NxIrStaticEntry>,
    holes: Vec<NxIrHole>,
    lists: Vec<Cells<'a>>,
}

impl<'a> TemplateView<'a> {
    fn load(&mut self, cells: Cells<'a>, index: usize) -> Result<(), NxIrImageError> {
        let mut cursor = Cursor {
            cells,
            at: 0,
            what: ("template", index),
        };
        self.declaration = cursor.next()?;
        self.case = cursor.next()?;
        self.handler = cursor.next()?;
        self.root = cursor.next()?;
        let tnodes = cursor.list(TNODE_CELLS)?;
        let statics = cursor.list(STATIC_CELLS)?;
        let holes = cursor.list(HOLE_CELLS)?;
        let count = cursor.next()? as usize;
        // Each list takes at least its count cell, so a count past the cells left is malformed.
        if count > cells.len() - cursor.at {
            return Err(templates_error(format!(
                "template {index} ends before its layout does"
            )));
        }
        self.lists.clear();
        for _ in 0..count {
            self.lists.push(cursor.list(1)?);
        }
        cursor.finish()?;
        let cell = |cells: &Cells<'_>, at: usize| cells.get(at).unwrap_or(NONE);
        self.tnodes.clear();
        self.tnodes.extend((0..tnodes.len() / TNODE_CELLS).map(|k| {
            let c = |at: usize| cell(&tnodes, k * TNODE_CELLS + at);
            NxIrTemplateNode {
                node: c(0),
                shape: c(1),
                parent: c(2),
                field: c(3),
                position: c(4),
                static_start: c(5),
                static_count: c(6),
                hole_start: c(7),
                hole_count: c(8),
            }
        }));
        self.statics.clear();
        self.statics
            .extend((0..statics.len() / STATIC_CELLS).map(|index| {
                let c = |at: usize| cell(&statics, index * STATIC_CELLS + at);
                NxIrStaticEntry {
                    field: c(0),
                    position: c(1),
                    node: c(2),
                }
            }));
        self.holes.clear();
        self.holes
            .extend((0..holes.len() / HOLE_CELLS).map(|index| {
                let c = |at: usize| cell(&holes, index * HOLE_CELLS + at);
                NxIrHole {
                    kind: c(0),
                    tnode: c(1),
                    field: c(2),
                    position: c(3),
                    node: c(4),
                    extra: c(5),
                }
            }));
        Ok(())
    }

    fn tnode_count(&self) -> usize {
        self.tnodes.len()
    }

    fn tnode(&self, k: usize) -> NxIrTemplateNode {
        self.tnodes[k]
    }

    fn static_entry(&self, index: usize) -> NxIrStaticEntry {
        self.statics[index]
    }

    fn hole(&self, index: usize) -> NxIrHole {
        self.holes[index]
    }
}

/// The image's tables as the checks read them, with what they learn cached.
struct Context<'i, 'a> {
    image: &'i NxIrImage<'a>,
    nodes: usize,
    /// What each construction builds, read through the one resolver.
    resolver: Resolver<'a, ImageSource<'i, 'a>>,
    classes: Vec<u8>,
    /// The nodes a spread's bag walk has visited; a node is visited once in the whole section.
    walked: Vec<bool>,
}

impl<'i, 'a> Context<'i, 'a> {
    /// String `index`'s bytes: the checks compare names, so they need not decode them.
    fn string(&self, index: u32) -> &'a [u8] {
        self.image.string_bytes(index).unwrap_or(&[])
    }

    fn node(&self, index: u32) -> Cells<'a> {
        self.image
            .entry(Table::Nodes, index)
            .unwrap_or(Cells::from_bytes(&[]))
    }

    fn kind(&self, index: u32) -> i64 {
        self.node(index).get(0).map_or(-1, i64::from)
    }

    fn class(&self, index: u32) -> u8 {
        self.classes
            .get(index as usize)
            .map_or(NOT_CONSTRUCTION, |class| class & CLASS)
    }

    fn declaration(&self, index: usize) -> Option<Cells<'a>> {
        self.image
            .entry(Table::Declarations, u32::try_from(index).ok()?)
    }

    /// Whether `number` node `index` holds a value normalization at a `float32` field accepts: an
    /// `int` or `float` constant that is not an integral value inexact as a `float32`.
    fn is_float32_value(&self, index: u32) -> bool {
        let constant = self.node(index).get(1).unwrap_or(NONE);
        let Some(entry) = self.image.entry(Table::Constants, constant) else {
            return false;
        };
        let bits =
            u64::from(entry.get(1).unwrap_or(0)) | (u64::from(entry.get(2).unwrap_or(0)) << 32);
        let wide = match entry.get(0).map(i64::from) {
            Some(kinds::constant::INT) => bits as i64 as f64,
            Some(kinds::constant::FLOAT) => f64::from_bits(bits),
            _ => return false,
        };
        is_float32_value(wide)
    }

    /// Node `index` as a literal, when it is one a static entry may hold.
    fn literal(&mut self, index: u32) -> Option<Literal> {
        let node = self.node(index);
        Some(match node.get(0).map_or(-1, i64::from) {
            kinds::node::BOOL => Literal::Bool,
            kinds::node::STRING => Literal::Str,
            kinds::node::NUMBER => {
                let entry = self
                    .image
                    .entry(Table::Constants, node.get(1).unwrap_or(NONE))?;
                let bits = u64::from(entry.get(1).unwrap_or(0))
                    | (u64::from(entry.get(2).unwrap_or(0)) << 32);
                match entry.get(0).map(i64::from) {
                    Some(kinds::constant::INT) => Literal::Int(bits as i64),
                    Some(kinds::constant::FLOAT) => Literal::Float(f64::from_bits(bits)),
                    _ => Literal::BigInt,
                }
            }
            kinds::node::ARRAY if node.get(1) == Some(0) => Literal::EmptyArray,
            kinds::node::UNION_CASE if self.resolver.is_constant_case(index) => Literal::Case,
            _ => return None,
        })
    }

    fn parts(&self, index: u32) -> Option<Parts<'a>> {
        let node = self.node(index);
        let kind = i64::from(node.get(0)?);
        let at = match kind {
            kinds::node::RECORD | kinds::node::COMPONENT | kinds::node::ELEMENT => 3,
            kinds::node::UNION_CASE => 4,
            _ => return None,
        };
        let count = node.get(at)? as usize;
        let content_at = at + 1 + count.checked_mul(2)?;
        let properties = node.slice(at + 1, content_at)?;
        let items = node.get(content_at)? as usize;
        let content = node.slice(content_at + 1, content_at + 1 + items)?;
        Some(Parts {
            kind,
            name: node.get(2)?,
            properties,
            content,
        })
    }

    /// Whether a template holds a node of a linked declaration: a template node, or a static
    /// entry that is a `unionCase` node.
    fn names_linked(&self, template: &TemplateView<'_>) -> bool {
        let linked = |node: u32| {
            let cells = self.node(node);
            matches!(
                cells.get(0).map(i64::from),
                Some(kinds::node::RECORD | kinds::node::COMPONENT | kinds::node::UNION_CASE)
            ) && cells.get(1).is_some_and(|slot| slot != 0)
        };
        template.tnodes.iter().any(|tnode| linked(tnode.node))
            || template.statics.iter().any(|entry| linked(entry.node))
    }

    /// Whether the module's own declaration named by string `name` is an external component.
    fn is_external_component(&self, name: u32) -> bool {
        let module = self.resolver.source().module();
        module
            .declaration_index(self.string(name))
            .and_then(|index| self.image.entry(Table::Declarations, index))
            .and_then(component_cells)
            .is_some_and(|component| i64::from(component.flags) & kinds::component::EXTERNAL != 0)
    }

    fn classify(&mut self, index: u32) -> u8 {
        match self.resolver.classify(index) {
            NodeClass::NotConstruction => NOT_CONSTRUCTION,
            NodeClass::Construction => CONSTRUCTION,
            NodeClass::Unseen => MAYBE_CONSTRUCTION,
        }
    }

    fn target(&mut self, index: u32) -> Result<Target<'a>, String> {
        self.resolver
            .target(index)
            .map_err(|unresolved| match unresolved {
                Unresolved::NotConstruction => "the node is not a construction".to_string(),
                Unresolved::Undeclared | Unresolved::WrongKind => {
                    format!("node {index} constructs a declaration the module does not declare")
                }
            })
    }

    /// The property names the bags a `$spread` value can apply set, nested spreads included, in
    /// branch order, as the compiler lists them. Each node is walked once in the whole section.
    fn bag_names(&mut self, root: u32, names: &mut Vec<&'a [u8]>) -> Result<(), String> {
        if self.walked.is_empty() {
            self.walked = vec![false; self.nodes];
        }
        let mut stack = vec![root];
        while let Some(index) = stack.pop() {
            let Some(walked) = self.walked.get_mut(index as usize) else {
                continue;
            };
            if std::mem::replace(walked, true) {
                return Err(format!("node {index} is walked twice as a binding bag"));
            }
            let node = self.node(index);
            let cell = |at: usize| node.get(at).unwrap_or(NONE);
            match i64::from(cell(0)) {
                kinds::node::IF => {
                    stack.push(cell(3));
                    stack.push(cell(2));
                }
                kinds::node::IF_IS => {
                    let arms = cell(2) as usize;
                    let mut bodies = Vec::new();
                    let mut at = 3usize;
                    for _ in 0..arms.min(node.len()) {
                        let patterns = cell(at) as usize;
                        let Some(body) = at.checked_add(1).and_then(|at| at.checked_add(patterns))
                        else {
                            break;
                        };
                        bodies.push(cell(body));
                        at = body + 1;
                    }
                    stack.push(cell(at));
                    stack.extend(bodies.into_iter().rev());
                }
                kinds::node::ELEMENT if self.string(cell(2)) == BINDINGS_TAG => {
                    let Some(parts) = self.parts(index) else {
                        continue;
                    };
                    let mut spreads = Vec::new();
                    for property in 0..parts.property_count() {
                        let (name, value) = parts.property(property);
                        let name = self.string(name);
                        if name == SPREAD_PROPERTY {
                            spreads.push(value);
                        } else {
                            names.push(name);
                        }
                    }
                    stack.extend(spreads.into_iter().rev());
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Checks the section against the image, as `ir-templates` requires.
pub(crate) fn validate(
    image: &NxIrImage<'_>,
    section: TemplatesSection<'_>,
) -> Result<(), NxIrImageError> {
    let module = ImageModule::new(*image);
    check(image, section, ImageSource::new(&module), false).map_err(|failure| failure.error)
}

/// A template whose assumptions about a linked declaration do not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedTemplateError {
    /// The template's index in the section, when the failure is in one.
    pub template: Option<usize>,
    /// The declaration the template node that failed constructs, when the failure is in one.
    pub declaration: Option<String>,
    pub message: String,
}

/// Checks what the templates of `module` assume about the declarations of the modules it links,
/// which `linked` finds by slot: the field references into them, the constness of their union
/// cases, whether a literal is a field's value at its type, their content fields, their defaults
/// and their emits. These are the reader's own checks, made again for the templates that hold a
/// node of a linked declaration, with the resolver's answers for the linked modules.
pub fn check_linked_templates<'s, 'a>(
    module: &'s ImageModule<'a>,
    linked: LinkedImages<'s, 'a>,
) -> Result<(), LinkedTemplateError> {
    let image = module.image();
    let Some(section) = image.templates_section() else {
        return Ok(());
    };
    check(
        image,
        section,
        ImageSource::with_linked(module, linked),
        true,
    )
    .map_err(|failure| LinkedTemplateError {
        template: failure.template,
        declaration: failure.node.and_then(|node| {
            let cells = image.entry(Table::Nodes, node)?;
            image.string(cells.get(2)?).map(str::to_string)
        }),
        message: match failure.error {
            NxIrImageError::Templates(message) => message,
            other => other.to_string(),
        },
    })
}

/// A failed check: the template and the node of the template node it failed in, when it failed
/// in one.
struct Failure {
    template: Option<usize>,
    node: Option<u32>,
    error: NxIrImageError,
}

impl From<NxIrImageError> for Failure {
    fn from(error: NxIrImageError) -> Self {
        Failure {
            template: None,
            node: None,
            error,
        }
    }
}

/// The reader's checks over every template; or, when `linking`, over the templates that hold a
/// node of a linked declaration.
fn check<'i, 'a>(
    image: &'i NxIrImage<'a>,
    section: TemplatesSection<'a>,
    source: ImageSource<'i, 'a>,
    linking: bool,
) -> Result<(), Failure> {
    let strings = image.string_count();
    let nodes = image.entry_count(Table::Nodes);
    let mut context = Context {
        image,
        nodes,
        resolver: Resolver::new(source),
        classes: vec![NOT_CONSTRUCTION; nodes],
        walked: Vec::new(),
    };
    let mut shapes = Vec::with_capacity(section.shapes.count());
    let mut tags = HashSet::with_capacity(section.shapes.count());
    for index in 0..section.shapes.count() {
        let cells = section
            .shapes
            .entry(index)
            .ok_or_else(|| templates_error(format!("shape {index} lies outside its pool")))?;
        let mut cursor = Cursor {
            cells,
            at: 0,
            what: ("shape", index),
        };
        let tag = cursor.next()?;
        let names = cursor.list(1)?;
        cursor.finish()?;
        if tag as usize >= strings || names.iter().any(|name| name as usize >= strings) {
            return Err(templates_error(format!(
                "shape {index} names a string outside the string table"
            ))
            .into());
        }
        if !tags.insert(context.string(tag)) {
            return Err(templates_error(format!(
                "shape {index} repeats the tag of an earlier shape"
            ))
            .into());
        }
        let mut by_name = HashMap::with_capacity(names.len());
        for (position, name) in names.iter().enumerate() {
            by_name
                .entry(context.string(name))
                .or_insert(position as u32);
        }
        shapes.push(Shape {
            tag,
            names: names.len(),
            by_name,
        });
    }
    // Which nodes are constructions, and which are property values or content items of one.
    for index in 0..nodes {
        let class = context.classify(index as u32);
        context.classes[index] |= class;
        if class == NOT_CONSTRUCTION {
            continue;
        }
        if let Some(parts) = context.parts(index as u32) {
            let values = (0..parts.property_count()).map(|property| parts.property(property).1);
            for value in values.chain(parts.content.iter()) {
                if let Some(class) = context.classes.get_mut(value as usize) {
                    *class |= ITEM;
                }
            }
        }
    }
    let mut covered = vec![0u8; nodes];
    let mut previous_root = None;
    let mut scratch = Scratch::default();
    let mut template = TemplateView::default();
    let mut aliases = Aliases::default();
    for index in 0..section.templates.count() {
        let cells = section
            .templates
            .entry(index)
            .ok_or_else(|| templates_error(format!("template {index} lies outside its pool")))?;
        template.load(cells, index)?;
        if linking {
            aliases
                .check(&context, &template)
                .map_err(|(node, message)| Failure {
                    template: Some(index),
                    node: Some(node),
                    error: templates_error(format!("template {index}: {message}")),
                })?;
        }
        if linking && !context.names_linked(&template) {
            continue;
        }
        let mut failed = None;
        validate_template(
            &mut context,
            &shapes,
            &template,
            &mut covered,
            &mut scratch,
            &mut failed,
        )
        .map_err(|message| Failure {
            template: Some(index),
            node: failed,
            error: templates_error(format!("template {index}: {message}")),
        })?;
        if previous_root.is_some_and(|previous| previous >= template.root) {
            return Err(templates_error(format!(
                "template {index} is not after the template before it by root"
            ))
            .into());
        }
        previous_root = Some(template.root);
    }
    if linking {
        return Ok(());
    }
    let listed = image
        .required_features()
        .any(|feature| feature == NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
    if scratch.marked != listed {
        return Err(templates_error(if listed {
            format!(
                "the module lists '{NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1}', but no hole \
                 carries a mark"
            )
        } else {
            format!(
                "a hole carries a mark, which requires the feature \
                 '{NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1}' the module does not list"
            )
        })
        .into());
    }
    for (node, count) in covered.iter().enumerate() {
        match (context.classes[node] & CLASS, count) {
            (CONSTRUCTION, 0) => {
                return Err(templates_error(format!(
                    "node {node} is a construction that no template node describes"
                ))
                .into())
            }
            (NOT_CONSTRUCTION, 1..) => {
                return Err(templates_error(format!(
                    "node {node} is described by a template node but is not a construction"
                ))
                .into())
            }
            (_, 2..) => {
                return Err(templates_error(format!(
                    "node {node} is described by more than one template node"
                ))
                .into())
            }
            _ => {}
        }
    }
    Ok(())
}

/// Buffers one template's checks reuse.
#[derive(Default)]
struct Scratch {
    stack: Vec<u32>,
    child_start: Vec<u32>,
    children: Vec<u32>,
    /// The entries of one template node by node: `(node, entry, used)`.
    entries: Vec<(u32, Entry, bool)>,
    /// Each hole's place among the node's property and content entries, `NONE` for a default.
    ordinals: Vec<u32>,
    plain: Vec<u32>,
    seen: Vec<(u32, u32)>,
    spread: Vec<u32>,
    /// A template node's default entries: `(field, node, flags)`, flags `None` for a static.
    defaults: Vec<(u32, u32, Option<u32>)>,
    /// Whether some hole checked so far carries a mark.
    marked: bool,
}

/// One entry of a template node, for matching against the node's properties and content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Entry {
    Static(usize),
    Hole(usize),
    Child(usize),
}

fn validate_template<'a>(
    context: &mut Context<'_, 'a>,
    shapes: &[Shape<'a>],
    template: &TemplateView<'_>,
    covered: &mut [u8],
    scratch: &mut Scratch,
    failed: &mut Option<u32>,
) -> Result<(), String> {
    let nodes = context.nodes;
    let declaration = context
        .declaration(template.declaration as usize)
        .ok_or_else(|| format!("declaration {} is out of range", template.declaration))?;
    if template.case != NONE {
        let is_union = declaration.get(0).map(i64::from) == Some(kinds::declaration::UNION);
        if !is_union || template.case >= declaration.get(2).unwrap_or(0) {
            return Err(format!(
                "case {} is not a case of declaration {}",
                template.case, template.declaration
            ));
        }
    }
    if template.handler != NONE
        && (template.handler as usize >= nodes
            || context.kind(template.handler) != kinds::node::ACTION_HANDLER)
    {
        return Err(format!(
            "handler {} is not an actionHandler node",
            template.handler
        ));
    }
    let count = template.tnode_count();
    if count == 0 {
        return Err("the template has no template nodes".to_string());
    }
    let root = template.tnode(0);
    if root.node != template.root {
        return Err("the root is not template node 0's node".to_string());
    }
    if root.parent != NONE || root.field != NONE || root.position != NONE {
        return Err("template node 0 has a parent".to_string());
    }
    // Pre-order, and each template node's runs follow the ones before it with no gap.
    scratch.stack.clear();
    let (mut statics, mut holes) = (0u32, 0u32);
    for k in 0..count {
        let tnode = template.tnode(k);
        if tnode.node as usize >= nodes {
            return Err(format!(
                "template node {k} names node {} out of range",
                tnode.node
            ));
        }
        if k > 0 {
            if tnode.parent == NONE || tnode.parent as usize >= k || tnode.field == NONE {
                return Err(format!(
                    "template node {k} does not follow a parent before it"
                ));
            }
            while scratch.stack.last() != Some(&tnode.parent) {
                if scratch.stack.pop().is_none() {
                    return Err(format!("template node {k} is not in pre-order"));
                }
            }
        }
        scratch.stack.push(k as u32);
        if tnode.static_start != statics || tnode.hole_start != holes {
            return Err(format!(
                "template node {k}'s runs do not follow the runs before them"
            ));
        }
        statics = statics
            .checked_add(tnode.static_count)
            .ok_or("a run overflows")?;
        holes = holes
            .checked_add(tnode.hole_count)
            .ok_or("a run overflows")?;
    }
    if statics as usize != template.statics.len() || holes as usize != template.holes.len() {
        return Err("the template nodes' runs do not cover the static and hole lists".to_string());
    }
    // Each template node's children, by a counting sort on the parent.
    scratch.child_start.clear();
    scratch.child_start.resize(count + 1, 0);
    for k in 1..count {
        scratch.child_start[template.tnode(k).parent as usize + 1] += 1;
    }
    for k in 0..count {
        scratch.child_start[k + 1] += scratch.child_start[k];
    }
    scratch.children.clear();
    scratch.children.resize(count.saturating_sub(1), 0);
    let mut next = scratch.child_start.clone();
    for k in 1..count {
        let parent = template.tnode(k).parent as usize;
        scratch.children[next[parent] as usize] = k as u32;
        next[parent] += 1;
    }
    for k in 0..count {
        let tnode = template.tnode(k);
        covered[tnode.node as usize] = covered[tnode.node as usize].saturating_add(1);
        *failed = Some(tnode.node);
        validate_tnode(context, shapes, template, k, scratch)
            .map_err(|message| format!("template node {k} (node {}): {message}", tnode.node))?;
    }
    Ok(())
}

fn validate_tnode<'a>(
    context: &mut Context<'_, 'a>,
    shapes: &[Shape<'a>],
    template: &TemplateView<'_>,
    k: usize,
    scratch: &mut Scratch,
) -> Result<(), String> {
    let nodes = context.nodes;
    let tnode = template.tnode(k);
    let parts = context
        .parts(tnode.node)
        .filter(|_| context.class(tnode.node) != NOT_CONSTRUCTION)
        .ok_or("the node is not a construction")?;
    if k == 0 && context.classes[tnode.node as usize] & ITEM != 0 {
        return Err(format!(
            "the root, node {}, is a property value or content item of another construction",
            tnode.node
        ));
    }
    let target = context.target(tnode.node)?;
    let is_element = parts.kind == kinds::node::ELEMENT;
    let is_component = parts.kind == kinds::node::COMPONENT;
    let shape = if is_element {
        let shape = shapes
            .get(tnode.shape as usize)
            .ok_or("an element has no shape")?;
        if context.string(shape.tag) != context.string(parts.name) {
            return Err("the shape is not the shape of the element's tag".to_string());
        }
        Some(shape)
    } else {
        if tnode.shape != NONE {
            return Err("a node that is not an element names a shape".to_string());
        }
        None
    };
    let static_range =
        tnode.static_start as usize..(tnode.static_start as usize + tnode.static_count as usize);
    let hole_range =
        tnode.hole_start as usize..(tnode.hole_start as usize + tnode.hole_count as usize);
    let children =
        &scratch.children[scratch.child_start[k] as usize..scratch.child_start[k + 1] as usize];

    // Field references and entry kinds.
    let check_field = |field: u32| -> Result<(), String> {
        if field & RESERVED_FIELD_BIT != 0 {
            return Err(format!("field reference {field:#x} sets bit 31"));
        }
        let handler = field & HANDLER_FIELD != 0;
        if handler && !is_component {
            return Err(format!(
                "field reference {field:#x} sets the handler bit on a node that is not a component"
            ));
        }
        let index = (field & !HANDLER_FIELD) as usize;
        let within = match (&target, shape) {
            (Target::Element(_), Some(shape)) => index < shape.names,
            (Target::Declared(declared), _) => declared.holds(field),
            _ => true,
        };
        if within {
            Ok(())
        } else {
            Err(format!(
                "field reference {field:#x} is outside the field list"
            ))
        }
    };
    let mut previous: Option<(u32, u32)> = None;
    for index in static_range.clone() {
        let entry = template.static_entry(index);
        check_field(entry.field)?;
        if entry.node as usize >= nodes {
            return Err(format!("static entry {index} names a node out of range"));
        }
        validate_static_node(context, entry.node, entry.position != NONE)
            .map_err(|message| format!("static entry {index}: {message}"))?;
        // A consumer reads a number at a `float32` field rounded to the nearest `float32`; one
        // that normalization refuses instead is no field's value.
        if let Target::Declared(declared) = &target {
            let field = declared.field(entry.field).copied();
            if field.is_some_and(|field| field.ty.is_float32())
                && context.kind(entry.node) == kinds::node::NUMBER
                && !context.is_float32_value(entry.node)
            {
                return Err(format!(
                    "static entry {index}: node {} is not a value a float32 field takes",
                    entry.node
                ));
            }
            // What a module's own image says of its declarations the compiler decided with it.
            // A linked declaration may be another revision, so the literal is checked against it.
            if let (true, Some(field)) = (declared.linked, field) {
                let is_value = context
                    .literal(entry.node)
                    .is_some_and(|literal| literal_is_value(literal, &field.ty));
                if !is_value {
                    return Err(format!(
                        "static entry {index}: node {} is not the value of field {} at its type",
                        entry.node, entry.field
                    ));
                }
            }
        }
        if previous.is_some_and(|previous| previous >= (entry.field, entry.position)) {
            return Err(format!(
                "static entry {index} is not after the one before it by field and position"
            ));
        }
        previous = Some((entry.field, entry.position));
    }
    for index in hole_range.clone() {
        let hole = template.hole(index);
        if hole.tnode as usize != k {
            return Err(format!("hole {index} names another template node"));
        }
        if hole.node != NONE && hole.node as usize >= nodes {
            return Err(format!("hole {index} names a node out of range"));
        }
        match hole.kind {
            VALUE | ITEMS => {
                check_field(hole.field)?;
                if hole.node == NONE || hole.extra & !MARKS != 0 {
                    return Err(format!(
                        "hole {index} has no node or carries a bit that is no mark"
                    ));
                }
                if context.class(hole.node) == CONSTRUCTION {
                    return Err(format!(
                        "hole {index} names node {}, a construction, which belongs in a template \
                         node",
                        hole.node
                    ));
                }
            }
            DEFAULT => {
                check_field(hole.field)?;
                if hole.extra & !CONDITIONAL != 0 || hole.position != NONE {
                    return Err(format!(
                        "default hole {index} has a position or unknown flags"
                    ));
                }
            }
            SPREAD => {
                if hole.field != NONE || hole.node == NONE {
                    return Err(format!("spread hole {index} names a field or no node"));
                }
                let fields = template
                    .lists
                    .get(hole.extra as usize)
                    .ok_or_else(|| format!("spread hole {index}'s field list is out of range"))?;
                for field in fields.iter() {
                    check_field(field)?;
                }
            }
            other => return Err(format!("hole {index} is of kind {other}, which is not one")),
        }
    }

    // Every entry by node; a node is in one entry at most.
    scratch.entries.clear();
    for index in static_range.clone() {
        scratch.entries.push((
            template.static_entry(index).node,
            Entry::Static(index),
            false,
        ));
    }
    for index in hole_range.clone() {
        let node = template.hole(index).node;
        if node != NONE {
            scratch.entries.push((node, Entry::Hole(index), false));
        }
    }
    for child in children {
        let node = template.tnode(*child as usize).node;
        scratch
            .entries
            .push((node, Entry::Child(*child as usize), false));
    }
    scratch.entries.sort_unstable_by_key(|(node, _, _)| *node);
    if let Some(pair) = scratch
        .entries
        .windows(2)
        .find(|pair| pair[0].0 == pair[1].0)
    {
        return Err(format!("node {} is held by two entries", pair[0].0));
    }
    let entries = &mut scratch.entries;
    let lookup = |entries: &[(u32, Entry, bool)], node: u32| -> Option<usize> {
        entries
            .binary_search_by_key(&node, |(node, _, _)| *node)
            .ok()
    };
    let field_position = |entry: Entry| -> (u32, u32) {
        match entry {
            Entry::Static(index) => {
                let entry = template.static_entry(index);
                (entry.field, entry.position)
            }
            Entry::Hole(index) => {
                let hole = template.hole(index);
                (hole.field, hole.position)
            }
            Entry::Child(index) => {
                let child = template.tnode(index);
                (child.field, child.position)
            }
        }
    };
    let ordinals = &mut scratch.ordinals;
    ordinals.clear();
    ordinals.resize(hole_range.len(), NONE);

    // Each property entry and content item is exactly one entry.
    let resolve = |name: &[u8]| -> Option<u32> {
        match (&target, shape) {
            (Target::Element(_), Some(shape)) => shape.by_name.get(name).copied(),
            (Target::Declared(declared), _) => declared.reference(name),
            _ => None,
        }
    };
    // The fields the node sets, every `(field, position)` an entry takes, and the fields a spread
    // can set: collected, then sorted, so a check costs no hashing.
    let plain = &mut scratch.plain;
    let seen = &mut scratch.seen;
    let spread_set = &mut scratch.spread;
    plain.clear();
    seen.clear();
    spread_set.clear();
    let property_count = parts.property_count();
    for position in 0..property_count {
        let (name, value) = parts.property(position);
        let name = context.string(name);
        if name == SPREAD_PROPERTY {
            let found = lookup(entries, value).filter(|at| match entries[*at] {
                (_, Entry::Hole(index), false) => {
                    let hole = template.hole(index);
                    hole.kind == SPREAD && hole.position as usize == position
                }
                _ => false,
            });
            let Some(at) = found else {
                return Err(format!("property {position} is not one spread hole"));
            };
            entries[at].2 = true;
            let Entry::Hole(index) = entries[at].1 else {
                unreachable!("matched a spread hole")
            };
            ordinals[index - hole_range.start] = position as u32;
            let list = template.lists[template.hole(index).extra as usize];
            spread_set.extend(list.iter());
            if !matches!(target, Target::Unseen) {
                let mut names = Vec::new();
                context.bag_names(value, &mut names)?;
                let mut expected = Vec::with_capacity(names.len());
                let mut listed = HashSet::with_capacity(names.len());
                for name in names {
                    let field = resolve(name).ok_or_else(|| {
                        format!(
                            "a bag of property {position} sets '{}', which names no field",
                            String::from_utf8_lossy(name)
                        )
                    })?;
                    if listed.insert(field) {
                        expected.push(field);
                    }
                }
                if !list.iter().eq(expected.iter().copied()) {
                    return Err(format!(
                        "spread hole {index}'s field list is not the fields its bags set"
                    ));
                }
            }
            continue;
        }
        let found = lookup(entries, value).filter(|at| match entries[*at] {
            (_, Entry::Static(_) | Entry::Child(_), false) => true,
            (_, Entry::Hole(index), false) => template.hole(index).kind == VALUE,
            _ => false,
        });
        let Some(at) = found else {
            return Err(format!(
                "property {position} ('{}') is not held by one value entry",
                String::from_utf8_lossy(name)
            ));
        };
        let entry = entries[at].1;
        let (field, entry_position) = field_position(entry);
        if entry_position != NONE {
            return Err(format!("property {position} has a content position"));
        }
        match resolve(name) {
            Some(expected) if expected != field => {
                return Err(format!(
                    "property {position} ('{}') is field {expected:#x}, not {field:#x}",
                    String::from_utf8_lossy(name)
                ))
            }
            None if !matches!(target, Target::Unseen) => {
                return Err(format!(
                    "property {position} ('{}') names no field",
                    String::from_utf8_lossy(name)
                ))
            }
            _ => {}
        }
        plain.push(field);
        seen.push((field, NONE));
        entries[at].2 = true;
        if let Entry::Hole(index) = entry {
            ordinals[index - hole_range.start] = position as u32;
        }
    }
    if !parts.content.is_empty() {
        let content_field = match (&target, shape) {
            (Target::Element(_), Some(shape)) => Some((
                *shape
                    .by_name
                    .get(b"content".as_slice())
                    .ok_or("the element's shape has no content")?,
                true,
            )),
            (Target::Declared(declared), _) => Some(
                declared
                    .content
                    .ok_or("the node has content but its declaration no content field")?,
            ),
            _ => None,
        };
        let single = parts.content.len() == 1;
        let mut content_ref = content_field.map(|(field, _)| field);
        for (position, value) in parts.content.iter().enumerate() {
            let found = lookup(entries, value).filter(|at| match entries[*at] {
                (_, Entry::Static(_) | Entry::Child(_), false) => true,
                (_, Entry::Hole(index), false) => {
                    matches!(template.hole(index).kind, VALUE | ITEMS)
                }
                _ => false,
            });
            let Some(at) = found else {
                return Err(format!(
                    "content item {position} is not held by one content entry"
                ));
            };
            let entry = entries[at].1;
            let (field, entry_position) = field_position(entry);
            let positioned = match content_field {
                Some((_, many)) => many || !single,
                None => entry_position != NONE || !single,
            };
            let expected = if positioned { position as u32 } else { NONE };
            if entry_position != expected {
                return Err(format!("content item {position} is at the wrong position"));
            }
            match entry {
                Entry::Hole(index) => {
                    let kind = template.hole(index).kind;
                    if (kind == ITEMS) != positioned {
                        return Err(format!(
                            "content item {position} is a {} hole where the other kind belongs",
                            if kind == ITEMS { "items" } else { "value" }
                        ));
                    }
                    ordinals[index - hole_range.start] = (property_count + position) as u32;
                }
                Entry::Static(_) | Entry::Child(_) => {}
            }
            if *content_ref.get_or_insert(field) != field {
                return Err(format!(
                    "content item {position} is not in the content field"
                ));
            }
            seen.push((field, entry_position));
            entries[at].2 = true;
        }
        plain.extend(content_ref);
    }
    plain.sort_unstable();
    if let Some(pair) = plain.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!("field {:#x} is set twice", pair[0]));
    }
    spread_set.sort_unstable();
    // The marks, where `ir-templates` allows them. A field is set by one property or content
    // entry at most, and never by a default entry beside one (checked above and below), so the
    // only other hole that can set a marked field is a spread.
    for index in hole_range.clone() {
        let hole = template.hole(index);
        if !matches!(hole.kind, VALUE | ITEMS) || hole.extra & MARKS == 0 {
            continue;
        }
        scratch.marked = true;
        let spread = spread_set.binary_search(&hole.field).is_ok();
        if hole.extra & SCALAR != 0 {
            let many = match &target {
                Target::Declared(declared) => declared
                    .field(hole.field)
                    .is_some_and(|field| field.ty.many),
                _ => false,
            };
            if hole.kind == VALUE && many {
                return Err(format!(
                    "hole {index} is marked scalar on a field that admits many values"
                ));
            }
            if !is_element {
                return Err(format!(
                    "hole {index} is marked scalar on a node that is not an element"
                ));
            }
            if spread {
                return Err(format!(
                    "hole {index} is marked scalar on a field a spread can set"
                ));
            }
            if hole.kind == ITEMS
                && matches!(
                    context.kind(hole.node),
                    kinds::node::IF
                        | kinds::node::IF_IS
                        | kinds::node::FOR
                        | kinds::node::FOR_RANGE
                        | kinds::node::ARRAY
                        | kinds::node::ENV_PROVIDE
                )
            {
                return Err(format!(
                    "items hole {index} is marked scalar, but its node {} forms a block",
                    hole.node
                ));
            }
        }
        if hole.extra & ALIAS != 0 {
            if hole.kind != VALUE || !is_component || hole.field & HANDLER_FIELD != 0 {
                return Err(format!(
                    "hole {index} is marked alias, but it is not a value hole of a component's prop"
                ));
            }
            if spread {
                return Err(format!(
                    "hole {index} is marked alias on a prop a spread can set"
                ));
            }
            if context.kind(hole.node) != kinds::node::SLOT {
                return Err(format!(
                    "hole {index} is marked alias, but its node {} is not a bare read",
                    hole.node
                ));
            }
            if parts.name != NONE
                && context.node(tnode.node).get(1) == Some(0)
                && context.is_external_component(parts.name)
            {
                return Err(format!(
                    "hole {index} is marked alias on an external component"
                ));
            }
        }
    }
    // Every child, value, items and spread hole matched an entry.
    for (_, entry, used) in entries.iter() {
        match entry {
            Entry::Child(child) if !used => {
                return Err(format!(
                    "child template node {child} holds no property or content item"
                ));
            }
            Entry::Hole(index) if !used && template.hole(*index).kind != DEFAULT => {
                return Err(format!("hole {index} holds no property or content item"));
            }
            _ => {}
        }
    }
    // Value, items and spread holes follow their entries' order, then default holes by field.
    let (mut last_ordinal, mut last_default): (Option<u32>, Option<u32>) = (None, None);
    for index in hole_range.clone() {
        let hole = template.hole(index);
        if hole.kind == DEFAULT {
            if last_default.is_some_and(|last| last >= hole.field) {
                return Err(format!(
                    "default hole {index} is not after the default hole before it by field"
                ));
            }
            last_default = Some(hole.field);
        } else {
            let ordinal = ordinals[index - hole_range.start];
            if last_default.is_some() || last_ordinal.is_some_and(|last| last >= ordinal) {
                return Err(format!(
                    "hole {index} is out of the order of the entries the holes hold"
                ));
            }
            last_ordinal = Some(ordinal);
        }
    }
    // The remaining statics and the default holes are the defaults of the fields left out.
    let defaults = &mut scratch.defaults;
    defaults.clear();
    defaults.extend(
        entries
            .iter()
            .filter_map(|(_, entry, used)| match entry {
                Entry::Static(index) if !used => {
                    let entry = template.static_entry(*index);
                    Some((entry.field, entry.node, None))
                }
                _ => None,
            })
            .chain(hole_range.clone().filter_map(|index| {
                let hole = template.hole(index);
                (hole.kind == DEFAULT).then_some((hole.field, hole.node, Some(hole.extra)))
            })),
    );
    for (field, _, flags) in defaults.iter() {
        if plain.binary_search(field).is_ok() {
            return Err(format!(
                "field {field:#x} has a default entry and another entry"
            ));
        }
        seen.push((*field, NONE));
        let conditional = flags.is_some_and(|flags| flags & CONDITIONAL != 0);
        if spread_set.binary_search(field).is_ok() != conditional {
            return Err(format!(
                "the default of field {field:#x} is {}conditional where a spread {} set it",
                if conditional { "" } else { "not " },
                if conditional { "cannot" } else { "can" }
            ));
        }
    }
    seen.sort_unstable();
    if let Some(pair) = seen.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!(
            "field {:#x} at {:#x} has two entries",
            pair[0].0, pair[0].1
        ));
    }
    let linked_defaults = |defaults: &[(u32, u32, Option<u32>)]| -> Result<(), String> {
        if defaults
            .iter()
            .any(|(_, node, flags)| flags.is_none() || *node != NONE)
        {
            return Err(
                "a linked declaration's default is not a default hole with node none".to_string(),
            );
        }
        Ok(())
    };
    match &target {
        Target::Element(_) => {
            if !defaults.is_empty() {
                return Err("an element has a default entry".to_string());
            }
        }
        Target::Unseen => linked_defaults(defaults)?,
        Target::Declared(declared) if declared.update => {
            if !defaults.is_empty() {
                return Err("an update record has a default entry".to_string());
            }
        }
        Target::Declared(declared) => {
            if declared.linked {
                linked_defaults(defaults)?;
            }
            // Each field has at most one default entry, so the entries can be found by field.
            let mut by_field: Vec<(u32, u32)> = defaults
                .iter()
                .map(|(field, node, _)| (*field, *node))
                .collect();
            by_field.sort_unstable();
            let mut expected = 0;
            for field in &declared.defaulted {
                if plain.binary_search(field).is_ok() {
                    continue;
                }
                expected += 1;
                let Ok(at) = by_field.binary_search_by_key(field, |(field, _)| *field) else {
                    return Err(format!(
                        "defaulted field {field} is left out with 0 default entries"
                    ));
                };
                let node = by_field[at].1;
                let declared_default = declared.fields[*field as usize].default;
                if !declared.linked && declared_default != FieldDefault::Local(node) {
                    return Err(format!(
                        "the default entry of field {field} is not its declared default"
                    ));
                }
            }
            if defaults.len() != expected {
                return Err(
                    "a default entry names a field that is set or has no default".to_string(),
                );
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------
// The alias mark, checked when linking
// ------------------------------------------------------------------------------------------------
//
// An alias mark claims that a prop's argument is a bare read whose source's declared type is the
// prop's declared type, so the value needs no normalization. Linking confirms the claim from the
// declared types the images hold: the source is a parameter, prop or state field of the template's
// frame, or the item or index of a `for` whose iterable is a read of one or a member path from
// one; its declared type is the parameter's, prop's or state field's, for a loop item the item
// type of the iterable's declared type or of the declared field the member path ends at, and
// `int` for an index.

/// How deeply two types are compared before the comparison gives up and counts them different.
const MAX_TYPE_DEPTH: u32 = 64;

/// A type: the module whose type table holds it, and its index there.
type TypeAt<'s, 'a> = (&'s ImageModule<'a>, u32);

/// What the alias checks learn, kept across the templates of one module.
#[derive(Default)]
struct Aliases {
    /// For each declaration walked: what binds each slot that a node binds.
    frames: HashMap<u32, HashMap<u32, Binders>>,
}

/// What binds one slot of a frame: the first `for` the walk found that binds it, with whether the
/// slot is that loop's index, and how many nodes bind it (each `for` or `forRange` item or index
/// and each handler's action slot).
#[derive(Clone, Copy)]
struct Binders {
    by_for: Option<(u32, bool)>,
    count: u32,
}

impl Aliases {
    /// Confirms every alias mark of `template`, or names the component node and what failed.
    fn check(
        &mut self,
        context: &Context<'_, '_>,
        template: &TemplateView<'_>,
    ) -> Result<(), (u32, String)> {
        for (index, hole) in template.holes.iter().enumerate() {
            if hole.kind != VALUE || hole.extra & ALIAS == 0 {
                continue;
            }
            let Some(tnode) = template.tnodes.get(hole.tnode as usize) else {
                continue;
            };
            self.confirm(context, template.declaration, tnode.node, hole)
                .map_err(|message| (tnode.node, format!("hole {index}: {message}")))?;
        }
        Ok(())
    }

    fn confirm(
        &mut self,
        context: &Context<'_, '_>,
        declaration: u32,
        component: u32,
        hole: &NxIrHole,
    ) -> Result<(), String> {
        let source = context.resolver.source();
        let module = source.module();
        let image = context.image;
        let node = context.node(component);
        let (slot, name) = (node.get(1).unwrap_or(NONE), node.get(2).unwrap_or(NONE));
        let declaring = source
            .module_from(module, slot)
            .ok_or("the component's module is not linked")?;
        let component_name = String::from_utf8_lossy(module.string(name)).into_owned();
        let cells = declaring
            .declaration_index(module.string(name))
            .and_then(|index| declaring.image().entry(Table::Declarations, index))
            .and_then(component_cells)
            .ok_or_else(|| format!("'{component_name}' is not a component"))?;
        if i64::from(cells.flags) & kinds::component::EXTERNAL != 0 {
            return Err(format!(
                "an alias mark on '{component_name}', which is an external component"
            ));
        }
        let field = hole.field as usize;
        if hole.field & HANDLER_FIELD != 0 || field >= cells.props.len() / 4 {
            return Err(format!("an alias mark on no prop of '{component_name}'"));
        }
        let prop =
            String::from_utf8_lossy(declaring.string(cells.props.get(field * 4).unwrap_or(NONE)))
                .into_owned();
        let prop_type = (declaring, cells.props.get(field * 4 + 1).unwrap_or(NONE));
        let unconfirmed = |why: &str| {
            format!("the alias mark on prop '{prop}' of '{component_name}' does not hold: {why}")
        };
        let read = image
            .entry(Table::Nodes, hole.node)
            .filter(|cells| cells.get(0).map(i64::from) == Some(kinds::node::SLOT))
            .ok_or_else(|| unconfirmed("its node is not a bare read"))?;
        let frame = image
            .entry(Table::Declarations, declaration)
            .ok_or_else(|| unconfirmed("its frame is no declaration"))?;
        let read_slot = read.get(1).unwrap_or(NONE);
        let leading = leading_type(module, frame, read_slot);
        let binders = self
            .frames
            .entry(declaration)
            .or_insert_with(|| frame_bindings(image, frame))
            .get(&read_slot)
            .copied();
        // The engine resolves a slot nearest first, so the claim holds only for a slot with one
        // binder: a leading slot that no node binds again, or the slot of one node.
        if binders.is_some_and(|binders| leading.is_some() || binders.count > 1) {
            return Err(unconfirmed(
                "its slot has more than one binder in the declaration",
            ));
        }
        let found = match leading {
            Some(ty) => Some(ty),
            None => match binders.and_then(|binders| binders.by_for) {
                Some((_, true)) => {
                    return if is_int(prop_type) {
                        Ok(())
                    } else {
                        Err(unconfirmed("a loop index is an int, and the prop is not"))
                    };
                }
                Some((for_node, false)) => {
                    let iterable = image
                        .entry(Table::Nodes, for_node)
                        .and_then(|cells| cells.get(5))
                        .unwrap_or(NONE);
                    path_type(source, module, frame, iterable).map(item_type)
                }
                None => None,
            },
        };
        let source_type = found.ok_or_else(|| {
            unconfirmed(
                "its node reads no parameter, prop, state field, or loop item over a read of one",
            )
        })?;
        if types_equal(source, source_type, prop_type, 0) {
            Ok(())
        } else {
            Err(unconfirmed(
                "the read's declared type is not the prop's declared type",
            ))
        }
    }
}

/// The declared type of leading slot `slot` of a function or component frame: a parameter, or a
/// prop or state field.
fn leading_type<'s, 'a>(
    module: &'s ImageModule<'a>,
    frame: Cells<'a>,
    slot: u32,
) -> Option<TypeAt<'s, 'a>> {
    let slot = slot as usize;
    let at = |fields: Cells<'a>, index: usize| fields.get(index * 4 + 1).map(|ty| (module, ty));
    match frame.get(0).map(i64::from)? {
        kinds::declaration::FUNCTION => {
            let (params, _) = field_cells(frame, 2)?;
            (slot < params.len() / 4)
                .then(|| at(params, slot))
                .flatten()
        }
        kinds::declaration::COMPONENT => {
            let component = component_cells(frame)?;
            let props = component.props.len() / 4;
            if slot < props {
                at(component.props, slot)
            } else if slot - props < component.state.len() / 4 {
                at(component.state, slot - props)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The binders of a function or component frame, by the slots they bind: each slot to its first
/// loop, whether it is that loop's index, and how many nodes bind it. Every node the frame's
/// defaults and body reach is walked once.
fn frame_bindings(image: &NxIrImage<'_>, frame: Cells<'_>) -> HashMap<u32, Binders> {
    let mut roots = Vec::new();
    let mut defaults = |fields: Cells<'_>| {
        for field in 0..fields.len() / 4 {
            roots.extend(fields.get(field * 4 + 2));
        }
    };
    match frame.get(0).map(i64::from) {
        Some(kinds::declaration::FUNCTION) => {
            if let Some((params, end)) = field_cells(frame, 2) {
                defaults(params);
                roots.extend(frame.get(end));
            }
        }
        Some(kinds::declaration::COMPONENT) => {
            if let Some((props, end)) = field_cells(frame, 2) {
                defaults(props);
                if let Some((state, end)) = field_cells(frame, end) {
                    defaults(state);
                    roots.extend(frame.get(end));
                }
            }
        }
        _ => {}
    }
    let mut bindings: HashMap<u32, Binders> = HashMap::new();
    let mut bind = |slot: u32, by_for: Option<(u32, bool)>| {
        let binders = bindings.entry(slot).or_insert(Binders {
            by_for: None,
            count: 0,
        });
        binders.count = binders.count.saturating_add(1);
        binders.by_for = binders.by_for.or(by_for);
    };
    let mut seen = HashSet::new();
    let mut stack: Vec<u32> = roots.into_iter().filter(|root| *root != NONE).collect();
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        let Some(cells) = image.entry(Table::Nodes, node) else {
            continue;
        };
        match cells.get(0).map(i64::from) {
            Some(kinds::node::FOR) => {
                if let Some(item) = cells.get(1).filter(|item| *item != NONE) {
                    bind(item, Some((node, false)));
                }
                if let Some(index) = cells.get(3).filter(|index| *index != NONE) {
                    bind(index, Some((node, true)));
                }
            }
            // A range loop's item and index are no source an alias may read, but they bind.
            Some(kinds::node::FOR_RANGE) => {
                if let Some(item) = cells.get(1).filter(|item| *item != NONE) {
                    bind(item, None);
                }
                if let Some(index) = cells.get(3).filter(|index| *index != NONE) {
                    bind(index, None);
                }
            }
            Some(kinds::node::ACTION_HANDLER) => {
                if let Some(action) = cells.get(6).filter(|action| *action != NONE) {
                    bind(action, None);
                }
            }
            _ => {}
        }
        if let IrItem::List(entry) = crate::image::decode_entry(Table::Nodes, cells) {
            stack.extend(crate::image::node_operands(&entry));
        }
    }
    bindings
}

/// The declared type of a read of a parameter, prop or state field of `frame`, or of a member path
/// from one through records, each step's base exactly one record.
fn path_type<'s, 'a>(
    source: &ImageSource<'s, 'a>,
    module: &'s ImageModule<'a>,
    frame: Cells<'a>,
    node: u32,
) -> Option<TypeAt<'s, 'a>> {
    let image = module.image();
    let mut members = Vec::new();
    let mut at = node;
    let base = loop {
        let cells = image.entry(Table::Nodes, at)?;
        match cells.get(0).map(i64::from)? {
            kinds::node::SLOT => break leading_type(module, frame, cells.get(1)?)?,
            kinds::node::MEMBER => {
                members.push(module.string(cells.get(2)?));
                at = cells.get(1)?;
            }
            _ => return None,
        }
    };
    let mut ty = base;
    for member in members.into_iter().rev() {
        let (holder, index) = ty;
        let entry = holder.image().entry(Table::Types, index)?;
        if entry.get(0).map(i64::from)? != kinds::ty::NOMINAL {
            return None;
        }
        let declaring = source.module_from(holder, entry.get(1)?)?;
        let record = declaring
            .declaration_index(holder.string(entry.get(2)?))
            .and_then(|index| declaring.image().entry(Table::Declarations, index))
            .filter(|cells| cells.get(0).map(i64::from) == Some(kinds::declaration::RECORD))?;
        let (fields, _) = field_cells(record, 2)?;
        let field = (0..fields.len() / 4)
            .find(|field| declaring.string(fields.get(field * 4).unwrap_or(NONE)) == member)?;
        ty = (declaring, fields.get(field * 4 + 1)?);
    }
    Some(ty)
}

/// The item type of a type: a `seq`'s item, or the type itself.
fn item_type<'s, 'a>((module, index): TypeAt<'s, 'a>) -> TypeAt<'s, 'a> {
    match module.image().entry(Table::Types, index) {
        Some(entry) if entry.get(0).map(i64::from) == Some(kinds::ty::SEQ) => {
            (module, entry.get(1).unwrap_or(NONE))
        }
        _ => (module, index),
    }
}

/// Whether a type is the primitive `int`.
fn is_int((module, index): TypeAt<'_, '_>) -> bool {
    module
        .image()
        .entry(Table::Types, index)
        .is_some_and(|entry| {
            entry.get(0).map(i64::from) == Some(kinds::ty::PRIMITIVE)
                && module.string(entry.get(1).unwrap_or(NONE)) == b"int"
        })
}

/// Whether two types, each in its module's type table, are the same type: the same kinds and
/// operands, with primitives compared by name and nominals by declaring module and name.
fn types_equal<'s, 'a>(
    source: &ImageSource<'s, 'a>,
    (a_module, a): TypeAt<'s, 'a>,
    (b_module, b): TypeAt<'s, 'a>,
    depth: u32,
) -> bool {
    if std::ptr::eq(a_module, b_module) && a == b {
        return true;
    }
    if depth > MAX_TYPE_DEPTH {
        return false;
    }
    let (Some(x), Some(y)) = (
        a_module.image().entry(Table::Types, a),
        b_module.image().entry(Table::Types, b),
    ) else {
        return false;
    };
    let cell = |cells: Cells<'_>, at: usize| cells.get(at).unwrap_or(NONE);
    let same = |p: u32, q: u32| types_equal(source, (a_module, p), (b_module, q), depth + 1);
    if cell(x, 0) != cell(y, 0) {
        return false;
    }
    match i64::from(cell(x, 0)) {
        kinds::ty::PRIMITIVE => a_module.string(cell(x, 1)) == b_module.string(cell(y, 1)),
        kinds::ty::NOMINAL => {
            let (p, q) = (
                source.module_from(a_module, cell(x, 1)),
                source.module_from(b_module, cell(y, 1)),
            );
            matches!((p, q), (Some(p), Some(q)) if std::ptr::eq(p, q))
                && a_module.string(cell(x, 2)) == b_module.string(cell(y, 2))
        }
        kinds::ty::SEQ => cell(x, 2) == cell(y, 2) && same(cell(x, 1), cell(y, 1)),
        kinds::ty::ANY_FUNCTION => same(cell(x, 1), cell(y, 1)),
        kinds::ty::FUNCTION => {
            let count = cell(x, 2);
            count == cell(y, 2)
                && x.len() == y.len()
                && same(cell(x, 1), cell(y, 1))
                && (0..count as usize).all(|param| {
                    let at = 3 + param * 3;
                    a_module.string(cell(x, at)) == b_module.string(cell(y, at))
                        && cell(x, at + 2) == cell(y, at + 2)
                        && same(cell(x, at + 1), cell(y, at + 1))
                })
        }
        kinds::ty::CONSTRAINED => {
            let bound = |p: u32, q: u32| match (p, q) {
                (NONE, NONE) => true,
                (NONE, _) | (_, NONE) => false,
                (p, q) => {
                    match (
                        a_module.image().entry(Table::Constants, p),
                        b_module.image().entry(Table::Constants, q),
                    ) {
                        (Some(p), Some(q)) => p.iter().eq(q.iter()),
                        _ => false,
                    }
                }
            };
            cell(x, 4) == cell(y, 4)
                && bound(cell(x, 2), cell(y, 2))
                && bound(cell(x, 3), cell(y, 3))
                && same(cell(x, 1), cell(y, 1))
        }
        _ => false,
    }
}

/// A static entry's node is a `bool`, `string` or `number` literal, an empty `array`, or a
/// `unionCase` of a constant case. An empty `array` yields no item, so it is never positioned.
fn validate_static_node(
    context: &Context<'_, '_>,
    index: u32,
    positioned: bool,
) -> Result<(), String> {
    let node = context.node(index);
    match node.get(0).map_or(-1, i64::from) {
        kinds::node::BOOL | kinds::node::STRING | kinds::node::NUMBER => Ok(()),
        kinds::node::ARRAY if node.get(1) == Some(0) => {
            if positioned {
                Err(format!(
                    "node {index} is an empty array, which yields no item, at a content position"
                ))
            } else {
                Ok(())
            }
        }
        kinds::node::UNION_CASE => match context.class(index) {
            CONSTRUCTION => Err(format!("node {index} is a union case that is not constant")),
            _ => Ok(()),
        },
        _ => Err(format!("node {index} is not a literal")),
    }
}

fn int_at(items: &[IrItem], index: usize) -> i64 {
    items.get(index).and_then(IrItem::as_int).unwrap_or(-1)
}

fn list_at(items: &[IrItem], index: usize) -> &[IrItem] {
    items.get(index).and_then(IrItem::as_list).unwrap_or(&[])
}

// ------------------------------------------------------------------------------------------------
// Statistics
// ------------------------------------------------------------------------------------------------

/// The totals `nxlang ir explain --stats` prints for a module.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NxIrTemplateStats {
    pub templates: usize,
    pub template_nodes: usize,
    pub largest_template: usize,
    pub static_entries: usize,
    /// Value, items, default and spread holes, by kind.
    pub holes: [usize; 4],
    /// Conditional default holes, which `holes[2]` counts too.
    pub conditional_defaults: usize,
    /// The binding bags under spread holes. They are not templates.
    pub bags: usize,
}

impl NxIrTemplateStats {
    /// Counts the section of `templates` against the node table `nodes`.
    pub fn of(templates: &NxIrTemplates, nodes: &[IrItem], strings: &[String]) -> Self {
        let mut stats = Self {
            templates: templates.templates.len(),
            ..Self::default()
        };
        for template in &templates.templates {
            stats.template_nodes += template.nodes.len();
            stats.largest_template = stats.largest_template.max(template.nodes.len());
            stats.static_entries += template.statics.len();
            for hole in &template.holes {
                if let Some(count) = stats.holes.get_mut(hole.kind as usize) {
                    *count += 1;
                }
                if hole.kind == DEFAULT && hole.extra & CONDITIONAL != 0 {
                    stats.conditional_defaults += 1;
                }
                if hole.kind == SPREAD {
                    stats.bags += count_bags(nodes, strings, hole.node);
                }
            }
        }
        stats
    }
}

/// Visits each binding bag a `$spread` value can apply, in branch order, depth first: the
/// `$bindings` elements under its `if` and `ifIs` branches, and the bags their own spreads apply,
/// each after the bag that spreads it. `nodes` and `strings` are an artifact model's tables.
pub fn for_each_binding_bag(
    nodes: &[IrItem],
    strings: &[String],
    root: u32,
    visit: &mut dyn FnMut(&[IrItem]),
) {
    let string = |index: i64| {
        usize::try_from(index)
            .ok()
            .and_then(|index| strings.get(index))
            .map(String::as_str)
    };
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    while let Some(index) = stack.pop() {
        if !seen.insert(index) {
            continue;
        }
        let Some(node) = nodes.get(index as usize).and_then(IrItem::as_list) else {
            continue;
        };
        let push = |stack: &mut Vec<u32>, child: i64| {
            if let Ok(child) = u32::try_from(child) {
                stack.push(child);
            }
        };
        match int_at(node, 0) {
            kinds::node::IF => {
                push(&mut stack, int_at(node, 3));
                push(&mut stack, int_at(node, 2));
            }
            kinds::node::IF_IS => {
                push(&mut stack, int_at(node, 3));
                for arm in list_at(node, 2).iter().rev() {
                    push(&mut stack, int_at(arm.as_list().unwrap_or(&[]), 1));
                }
            }
            kinds::node::ELEMENT if string(int_at(node, 2)) == Some("$bindings") => {
                visit(node);
                for property in list_at(node, 3).iter().rev() {
                    let property = property.as_list().unwrap_or(&[]);
                    if string(int_at(property, 0)) == Some("$spread") {
                        push(&mut stack, int_at(property, 1));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The binding bags a spread's value can apply.
fn count_bags(nodes: &[IrItem], strings: &[String], index: u32) -> usize {
    let mut count = 0;
    for_each_binding_bag(nodes, strings, index, &mut |_| count += 1);
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section() -> Vec<u32> {
        write_section(&NxIrTemplates {
            shapes: vec![NxIrElementShape {
                tag: 0,
                names: vec![1],
            }],
            templates: vec![NxIrTemplate {
                declaration: 0,
                case: NONE,
                handler: NONE,
                root: 3,
                nodes: vec![NxIrTemplateNode {
                    node: 3,
                    shape: 0,
                    parent: NONE,
                    field: NONE,
                    position: NONE,
                    static_start: 0,
                    static_count: 1,
                    hole_start: 0,
                    hole_count: 0,
                }],
                statics: vec![NxIrStaticEntry {
                    field: 0,
                    position: NONE,
                    node: 2,
                }],
                holes: Vec::new(),
                spread_fields: Vec::new(),
            }],
        })
        .expect("a section")
    }

    fn bytes(cells: &[u32]) -> Vec<u8> {
        cells.iter().flat_map(|cell| cell.to_le_bytes()).collect()
    }

    fn message(error: NxIrImageError) -> String {
        match error {
            NxIrImageError::Templates(message) => message,
            other => panic!("expected nx-ir-templates, got {other:?}"),
        }
    }

    #[test]
    fn a_section_reads_back_as_written() {
        let cells = bytes(&section());
        let section = read_section(&cells).expect("a section");
        let mut view = TemplateView::default();
        view.load(section.templates.entry(0).expect("a template"), 0)
            .expect("a template");
        assert_eq!(
            (view.root, view.tnode_count(), view.statics.len()),
            (3, 1, 1)
        );
    }

    #[test]
    fn a_section_with_cells_after_its_tables_is_refused() {
        let mut cells = section();
        cells.push(0);
        let message = message(read_section(&bytes(&cells)).expect_err("trailing cells"));
        assert!(
            message.contains("cells after the template table"),
            "{message}"
        );
    }

    #[test]
    fn a_template_entry_shorter_or_longer_than_its_layout_is_refused() {
        let cells = section();
        let encoded = bytes(&cells);
        let section = read_section(&encoded).expect("a section");
        let entry = section.templates.entry(0).expect("a template");
        let mut view = TemplateView::default();
        let short = entry.slice(0, entry.len() - 1).expect("a shorter entry");
        let refused = message(view.load(short, 0).expect_err("a short entry"));
        assert!(refused.contains("ends before its layout does"), "{refused}");
        // The template's end offset, the cell before its entry, moved one cell on, with a cell
        // added for it: the entry has one cell more than its layout.
        let mut longer = cells.clone();
        let end_offset = cells.len() - entry.len() - 1;
        longer[end_offset] += 1;
        longer.push(0);
        let longer = bytes(&longer);
        let section = read_section(&longer).expect("a section");
        let entry = section.templates.entry(0).expect("a template");
        let refused = message(view.load(entry, 0).expect_err("a long entry"));
        assert!(refused.contains("more than its layout"), "{refused}");
    }
}
