//! The templates section (`ir-templates`): its writer, its reader, and the rules the reader checks
//! before it answers any question about an image.
//!
//! <para>The section describes the node table and replaces none of it. A template is a tree of
//! construction nodes; each property entry and content item of a template node is a child template
//! node, a static entry or a hole, and each field the construction leaves out that has a default
//! is a static entry or a default hole. `docs/nx-ir-format.md` documents the layout; this file is
//! its one implementation in Rust.</para>

use crate::image::{
    decode_entry, read_cell_table, Cells, NxIrImage, NxIrImageError, Table, TemplatesSection, NONE,
};
use crate::model::{
    kinds, IrItem, NxIrElementShape, NxIrHole, NxIrStaticEntry, NxIrTemplate, NxIrTemplateNode,
    NxIrTemplates,
};
use kinds::template::{
    CONDITIONAL, DEFAULT, HANDLER_FIELD, ITEMS, RESERVED_FIELD_BIT, SPREAD, VALUE,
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
    what: String,
}

impl<'a> Cursor<'a> {
    fn next(&mut self) -> Result<u32, NxIrImageError> {
        let cell = self
            .cells
            .get(self.at)
            .ok_or_else(|| templates_error(format!("{} ends before its layout does", self.what)))?;
        self.at += 1;
        Ok(cell)
    }

    /// The next `len` cells, after checking that they fit.
    fn take(&mut self, len: usize) -> Result<Cells<'a>, NxIrImageError> {
        let end = self
            .at
            .checked_add(len)
            .filter(|end| *end <= self.cells.len())
            .ok_or_else(|| templates_error(format!("{} ends before its layout does", self.what)))?;
        let cells = self.cells.slice(self.at, end).unwrap();
        self.at = end;
        Ok(cells)
    }

    /// A count cell and that many elements of `width` cells.
    fn list(&mut self, width: usize) -> Result<Cells<'a>, NxIrImageError> {
        let len = self.next()? as usize;
        let cells = len
            .checked_mul(width)
            .ok_or_else(|| templates_error(format!("{} has a list too long", self.what)))?;
        self.take(cells)
    }

    fn finish(&self) -> Result<(), NxIrImageError> {
        if self.at == self.cells.len() {
            Ok(())
        } else {
            Err(templates_error(format!(
                "{} has {} cell(s) more than its layout",
                self.what,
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
        let what = format!("shape {index}");
        let cells = section
            .shapes
            .entry(index)
            .ok_or_else(|| templates_error(format!("{what} lies outside its pool")))?;
        let mut cursor = Cursor { cells, at: 0, what };
        let tag = cursor.next()?;
        let names = cursor.list(1)?.to_vec();
        cursor.finish()?;
        shapes.push(NxIrElementShape { tag, names });
    }
    let mut templates = Vec::with_capacity(section.templates.count());
    for index in 0..section.templates.count() {
        let what = format!("template {index}");
        let cells = section
            .templates
            .entry(index)
            .ok_or_else(|| templates_error(format!("{what} lies outside its pool")))?;
        let mut cursor = Cursor { cells, at: 0, what };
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

/// The tables of an image a check reads, decoded once.
struct Context<'a> {
    strings: Vec<&'a str>,
    types: Vec<IrItem>,
    nodes: Vec<IrItem>,
    declarations: Vec<IrItem>,
    /// The module's declarations by name.
    by_name: HashMap<&'a str, usize>,
}

/// Whether a node is a construction: a record, component or element that is not a binding bag,
/// or a union case that is not constant. A linked union's case is `Maybe`, since only the linked
/// declaration knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Construction {
    Yes,
    No,
    Maybe,
}

/// What a construction node builds, as far as this image says.
enum Target<'c> {
    Element,
    /// A record or union case of this module: its fields, and whether it is an update record.
    Fields {
        fields: &'c [IrItem],
        update: bool,
    },
    /// A component of this module: its props and emits.
    Component {
        props: &'c [IrItem],
        emits: &'c [IrItem],
    },
    /// A declaration of a linked module, which only the test suite checks references into.
    Linked,
}

/// The parts of a construction node: properties as `(name, node)` and content items.
struct Parts<'c> {
    kind: i64,
    properties: Vec<(&'c str, u32)>,
    content: Vec<u32>,
}

fn int_at(items: &[IrItem], index: usize) -> i64 {
    items.get(index).and_then(IrItem::as_int).unwrap_or(-1)
}

fn list_at(items: &[IrItem], index: usize) -> &[IrItem] {
    items.get(index).and_then(IrItem::as_list).unwrap_or(&[])
}

impl<'a> Context<'a> {
    fn new(image: &NxIrImage<'a>) -> Self {
        let table = |table: Table| -> Vec<IrItem> {
            (0..image.entry_count(table))
                .map(|index| {
                    decode_entry(
                        table,
                        image.entry(table, index as u32).expect("validated entry"),
                    )
                })
                .collect()
        };
        let strings: Vec<&'a str> = (0..image.string_count())
            .map(|index| image.string(index as u32).unwrap_or(""))
            .collect();
        let declarations = table(Table::Declarations);
        let mut by_name = HashMap::new();
        for (index, declaration) in declarations.iter().enumerate() {
            let name = int_at(declaration.as_list().unwrap_or(&[]), 1);
            if let Some(name) = usize::try_from(name).ok().and_then(|n| strings.get(n)) {
                by_name.entry(*name).or_insert(index);
            }
        }
        Self {
            strings,
            types: table(Table::Types),
            nodes: table(Table::Nodes),
            declarations,
            by_name,
        }
    }

    fn string(&self, index: i64) -> &'a str {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.strings.get(index))
            .copied()
            .unwrap_or("")
    }

    fn node(&self, index: u32) -> &[IrItem] {
        self.nodes
            .get(index as usize)
            .and_then(IrItem::as_list)
            .unwrap_or(&[])
    }

    fn kind(&self, index: u32) -> i64 {
        int_at(self.node(index), 0)
    }

    fn declaration(&self, index: usize) -> &[IrItem] {
        self.declarations
            .get(index)
            .and_then(IrItem::as_list)
            .unwrap_or(&[])
    }

    /// The local declaration a reference names, when its slot is this module's.
    fn local(&self, slot: i64, name: i64) -> Option<&[IrItem]> {
        if slot != 0 {
            return None;
        }
        let index = *self.by_name.get(self.string(name))?;
        Some(self.declaration(index))
    }

    /// The case named `case` of the local union `union`, as `[name, fields, constant]`.
    fn local_case(&self, slot: i64, union: i64, case: i64) -> Option<&[IrItem]> {
        let declaration = self.local(slot, union)?;
        if int_at(declaration, 0) != kinds::declaration::UNION {
            return None;
        }
        let case = self.string(case);
        list_at(declaration, 2)
            .iter()
            .filter_map(IrItem::as_list)
            .find(|entry| self.string(int_at(entry, 0)) == case)
    }

    fn parts(&self, index: u32) -> Option<Parts<'a>> {
        let node = self.node(index);
        let kind = int_at(node, 0);
        let (properties, content) = match kind {
            kinds::node::RECORD | kinds::node::COMPONENT | kinds::node::ELEMENT => {
                (list_at(node, 3), list_at(node, 4))
            }
            kinds::node::UNION_CASE => (list_at(node, 4), list_at(node, 5)),
            _ => return None,
        };
        Some(Parts {
            kind,
            properties: properties
                .iter()
                .filter_map(IrItem::as_list)
                .map(|entry| (self.string(int_at(entry, 0)), int_at(entry, 1) as u32))
                .collect(),
            content: content
                .iter()
                .filter_map(IrItem::as_int)
                .map(|node| node as u32)
                .collect(),
        })
    }

    fn construction(&self, index: u32) -> Construction {
        let node = self.node(index);
        match int_at(node, 0) {
            kinds::node::RECORD | kinds::node::COMPONENT => Construction::Yes,
            kinds::node::ELEMENT if self.string(int_at(node, 2)) == "$bindings" => Construction::No,
            kinds::node::ELEMENT => Construction::Yes,
            kinds::node::UNION_CASE if int_at(node, 1) != 0 => Construction::Maybe,
            kinds::node::UNION_CASE => {
                match self.local_case(int_at(node, 1), int_at(node, 2), int_at(node, 3)) {
                    Some(case) if int_at(case, 2) != 0 => Construction::No,
                    _ => Construction::Yes,
                }
            }
            _ => Construction::No,
        }
    }

    fn target(&self, index: u32) -> Result<Target<'_>, String> {
        let node = self.node(index);
        let kind = int_at(node, 0);
        if kind == kinds::node::ELEMENT {
            return Ok(Target::Element);
        }
        let (slot, name) = (int_at(node, 1), int_at(node, 2));
        if slot != 0 {
            return Ok(Target::Linked);
        }
        let missing =
            || format!("node {index} constructs a declaration the module does not declare");
        let declaration = self.local(slot, name).ok_or_else(missing)?;
        match (kind, int_at(declaration, 0)) {
            (kinds::node::RECORD, kinds::declaration::RECORD) => Ok(Target::Fields {
                fields: list_at(declaration, 2),
                update: !list_at(declaration, 5).is_empty(),
            }),
            (kinds::node::UNION_CASE, kinds::declaration::UNION) => {
                let case = self
                    .local_case(slot, name, int_at(node, 3))
                    .ok_or_else(missing)?;
                Ok(Target::Fields {
                    fields: list_at(case, 1),
                    update: false,
                })
            }
            (kinds::node::COMPONENT, kinds::declaration::COMPONENT) => Ok(Target::Component {
                props: list_at(declaration, 2),
                emits: list_at(declaration, 6),
            }),
            _ => Err(missing()),
        }
    }

    /// Whether the type at `index` admits many values: a `+` or `*` sequence.
    fn admits_many(&self, index: i64) -> bool {
        let entry = usize::try_from(index)
            .ok()
            .and_then(|index| self.types.get(index))
            .and_then(IrItem::as_list)
            .unwrap_or(&[]);
        int_at(entry, 0) == kinds::ty::SEQ && int_at(entry, 2) & kinds::ty::OCCURRENCE_MANY != 0
    }
}

impl Target<'_> {
    /// The declared fields of a local record, union case or component.
    fn fields(&self) -> Option<&[IrItem]> {
        match self {
            Target::Fields { fields, .. } => Some(fields),
            Target::Component { props, .. } => Some(props),
            _ => None,
        }
    }
}

/// Checks the section against the image, as `ir-templates` requires. A message on failure.
pub(crate) fn validate(image: &NxIrImage<'_>, templates: &NxIrTemplates) -> Result<(), String> {
    let context = Context::new(image);
    let strings = context.strings.len();
    let mut tags = HashSet::new();
    for (index, shape) in templates.shapes.iter().enumerate() {
        if shape.tag as usize >= strings || shape.names.iter().any(|n| *n as usize >= strings) {
            return Err(format!(
                "shape {index} names a string outside the string table"
            ));
        }
        if !tags.insert(context.string(i64::from(shape.tag))) {
            return Err(format!("shape {index} repeats the tag of an earlier shape"));
        }
    }
    let mut covered = vec![0u32; context.nodes.len()];
    let mut previous_root = None;
    for (index, template) in templates.templates.iter().enumerate() {
        validate_template(&context, templates, template, &mut covered)
            .map_err(|message| format!("template {index}: {message}"))?;
        if previous_root.is_some_and(|previous| previous >= template.root) {
            return Err(format!(
                "template {index} is not after the template before it by root"
            ));
        }
        previous_root = Some(template.root);
    }
    for (node, count) in covered.iter().enumerate() {
        let construction = context.construction(node as u32);
        match (construction, count) {
            (Construction::Yes, 0) => {
                return Err(format!(
                    "node {node} is a construction that no template node describes"
                ))
            }
            (Construction::No, 1..) => {
                return Err(format!(
                    "node {node} is described by a template node but is not a construction"
                ))
            }
            (_, 2..) => {
                return Err(format!(
                    "node {node} is described by {count} template nodes"
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_template(
    context: &Context<'_>,
    templates: &NxIrTemplates,
    template: &NxIrTemplate,
    covered: &mut [u32],
) -> Result<(), String> {
    let nodes = context.nodes.len();
    let declaration = context.declaration(template.declaration as usize);
    if declaration.is_empty() {
        return Err(format!(
            "declaration {} is out of range",
            template.declaration
        ));
    }
    if template.case != NONE {
        let is_union = int_at(declaration, 0) == kinds::declaration::UNION;
        if !is_union || template.case as usize >= list_at(declaration, 2).len() {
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
    let Some(root) = template.nodes.first() else {
        return Err("the template has no template nodes".to_string());
    };
    if root.node != template.root {
        return Err("the root is not template node 0's node".to_string());
    }
    if root.parent != NONE || root.field != NONE || root.position != NONE {
        return Err("template node 0 has a parent".to_string());
    }
    // Runs: each template node's statics and holes follow the one before it's, with no gap.
    let (mut statics, mut holes) = (0u32, 0u32);
    for (k, tnode) in template.nodes.iter().enumerate() {
        if tnode.node as usize >= nodes {
            return Err(format!(
                "template node {k} names node {} out of range",
                tnode.node
            ));
        }
        if k > 0 && (tnode.parent == NONE || tnode.parent as usize >= k || tnode.field == NONE) {
            return Err(format!(
                "template node {k} does not follow a parent before it"
            ));
        }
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
    for (k, tnode) in template.nodes.iter().enumerate() {
        covered[tnode.node as usize] += 1;
        validate_tnode(context, templates, template, k, tnode)
            .map_err(|message| format!("template node {k} (node {}): {message}", tnode.node))?;
    }
    Ok(())
}

/// One entry of a template node, for matching against the node's properties and content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Entry {
    Static(usize),
    Hole(usize),
    Child(usize),
}

fn validate_tnode(
    context: &Context<'_>,
    templates: &NxIrTemplates,
    template: &NxIrTemplate,
    k: usize,
    tnode: &NxIrTemplateNode,
) -> Result<(), String> {
    let nodes = context.nodes.len();
    let parts = context
        .parts(tnode.node)
        .ok_or("the node is not a construction")?;
    if context.construction(tnode.node) == Construction::No {
        return Err("the node is not a construction".to_string());
    }
    let target = context.target(tnode.node)?;
    let is_element = parts.kind == kinds::node::ELEMENT;
    let is_component = parts.kind == kinds::node::COMPONENT;
    let shape = if is_element {
        let shape = templates
            .shapes
            .get(tnode.shape as usize)
            .ok_or("an element has no shape")?;
        let tag = context.string(int_at(context.node(tnode.node), 2));
        if context.string(i64::from(shape.tag)) != tag {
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
        tnode.static_start as usize..(tnode.static_start + tnode.static_count) as usize;
    let hole_range = tnode.hole_start as usize..(tnode.hole_start + tnode.hole_count) as usize;
    let children: Vec<usize> = (k + 1..template.nodes.len())
        .filter(|child| template.nodes[*child].parent as usize == k)
        .collect();

    // Field references and entry kinds.
    let check_field = |field: u32| -> Result<(), String> {
        if field & RESERVED_FIELD_BIT != 0 {
            return Err(format!("field reference {field:#x} sets bit 31"));
        }
        if field & HANDLER_FIELD != 0 && !is_component {
            return Err(format!(
                "field reference {field:#x} sets the handler bit on a node that is not a component"
            ));
        }
        let index = (field & !HANDLER_FIELD) as usize;
        let within = match (&target, shape) {
            (Target::Element, Some(shape)) => index < shape.names.len(),
            (Target::Fields { fields, .. }, _) => index < fields.len(),
            (Target::Component { props, emits }, _) if field & HANDLER_FIELD != 0 => {
                index < emits.len()
            }
            (Target::Component { props, .. }, _) => index < props.len(),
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
    for index in static_range.clone() {
        let entry = template.statics[index];
        check_field(entry.field)?;
        if entry.node as usize >= nodes {
            return Err(format!("static entry {index} names a node out of range"));
        }
        validate_static_node(context, entry.node)
            .map_err(|message| format!("static entry {index}: {message}"))?;
    }
    for index in hole_range.clone() {
        let hole = template.holes[index];
        if hole.tnode as usize != k {
            return Err(format!("hole {index} names another template node"));
        }
        if hole.node != NONE && hole.node as usize >= nodes {
            return Err(format!("hole {index} names a node out of range"));
        }
        match hole.kind {
            VALUE | ITEMS => {
                check_field(hole.field)?;
                if hole.node == NONE || hole.extra != 0 {
                    return Err(format!("hole {index} has no node or carries flags"));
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
                    .spread_fields
                    .get(hole.extra as usize)
                    .ok_or_else(|| format!("spread hole {index}'s field list is out of range"))?;
                for field in fields {
                    check_field(*field)?;
                }
            }
            other => return Err(format!("hole {index} is of kind {other}, which is not one")),
        }
    }

    // Each property entry and content item is exactly one entry.
    let mut used: HashSet<Entry> = HashSet::new();
    let mut plain: HashSet<u32> = HashSet::new();
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let resolve = |name: &str| -> Option<u32> {
        match (&target, shape) {
            (Target::Element, Some(shape)) => shape
                .names
                .iter()
                .position(|n| context.string(i64::from(*n)) == name)
                .map(|index| index as u32),
            (Target::Fields { fields, .. }, _) => field_index(context, fields, name),
            (Target::Component { props, emits }, _) => {
                let emit = name.strip_prefix("on").and_then(|emit| {
                    emits.iter().position(|entry| {
                        context.string(int_at(entry.as_list().unwrap_or(&[]), 0)) == emit
                    })
                });
                match emit {
                    Some(emit) => Some(HANDLER_FIELD | emit as u32),
                    None => field_index(context, props, name),
                }
            }
            _ => None,
        }
    };
    let entries_of = |node: u32, used: &HashSet<Entry>, kinds: &[u32]| -> Vec<Entry> {
        let mut found = Vec::new();
        for index in static_range.clone() {
            if template.statics[index].node == node && !used.contains(&Entry::Static(index)) {
                found.push(Entry::Static(index));
            }
        }
        for index in hole_range.clone() {
            let hole = template.holes[index];
            if hole.node == node && kinds.contains(&hole.kind) {
                found.push(Entry::Hole(index));
            }
        }
        for child in &children {
            if template.nodes[*child].node == node {
                found.push(Entry::Child(*child));
            }
        }
        found
    };
    let field_position = |entry: Entry| -> (u32, u32) {
        match entry {
            Entry::Static(index) => (
                template.statics[index].field,
                template.statics[index].position,
            ),
            Entry::Hole(index) => (template.holes[index].field, template.holes[index].position),
            Entry::Child(index) => (template.nodes[index].field, template.nodes[index].position),
        }
    };
    let mut spread_set: HashSet<u32> = HashSet::new();
    for (position, (name, value)) in parts.properties.iter().enumerate() {
        if *name == "$spread" {
            let spreads: Vec<usize> = hole_range
                .clone()
                .filter(|index| {
                    let hole = template.holes[*index];
                    hole.kind == SPREAD && hole.position as usize == position
                })
                .collect();
            let [spread] = spreads[..] else {
                return Err(format!("property {position} is not one spread hole"));
            };
            if template.holes[spread].node != *value {
                return Err(format!(
                    "spread hole {spread} names another node than property {position}"
                ));
            }
            used.insert(Entry::Hole(spread));
            spread_set.extend(template.spread_fields[template.holes[spread].extra as usize].iter());
            continue;
        }
        let found = entries_of(*value, &used, &[VALUE]);
        let [entry] = found[..] else {
            return Err(format!(
                "property {position} ('{name}') is accounted for {} times",
                found.len()
            ));
        };
        let (field, entry_position) = field_position(entry);
        if entry_position != NONE {
            return Err(format!("property {position} has a content position"));
        }
        match resolve(name) {
            Some(expected) if expected != field => {
                return Err(format!(
                    "property {position} ('{name}') is field {expected:#x}, not {field:#x}"
                ))
            }
            None if !matches!(target, Target::Linked) => {
                return Err(format!("property {position} ('{name}') names no field"))
            }
            _ => {}
        }
        if !plain.insert(field) || !seen.insert((field, NONE)) {
            return Err(format!("field {field:#x} is set twice"));
        }
        used.insert(entry);
    }
    if !parts.content.is_empty() {
        let content_field = match (&target, shape) {
            (Target::Element, Some(shape)) => Some((
                shape
                    .names
                    .iter()
                    .position(|n| context.string(i64::from(*n)) == "content")
                    .ok_or("the element's shape has no content")? as u32,
                true,
            )),
            (Target::Linked, _) => None,
            _ => {
                let fields = target.fields().unwrap_or(&[]);
                let index = fields
                    .iter()
                    .position(|field| {
                        int_at(field.as_list().unwrap_or(&[]), 3) & kinds::field::CONTENT != 0
                    })
                    .ok_or("the node has content but its declaration no content field")?;
                let many = context.admits_many(int_at(fields[index].as_list().unwrap_or(&[]), 1));
                Some((index as u32, many))
            }
        };
        let single = parts.content.len() == 1;
        let mut content_ref = content_field.map(|(field, _)| field);
        for (position, value) in parts.content.iter().enumerate() {
            let found = entries_of(*value, &used, &[VALUE, ITEMS]);
            let [entry] = found[..] else {
                return Err(format!(
                    "content item {position} is accounted for {} times",
                    found.len()
                ));
            };
            let (field, entry_position) = field_position(entry);
            let positioned = match content_field {
                Some((_, many)) => many || !single,
                None => entry_position != NONE || !single,
            };
            let expected = if positioned { position as u32 } else { NONE };
            if entry_position != expected {
                return Err(format!("content item {position} is at the wrong position"));
            }
            if let Entry::Hole(index) = entry {
                let kind = template.holes[index].kind;
                if (kind == ITEMS) != positioned {
                    return Err(format!(
                        "content item {position} is a {} hole where the other kind belongs",
                        if kind == ITEMS { "items" } else { "value" }
                    ));
                }
            }
            if *content_ref.get_or_insert(field) != field {
                return Err(format!(
                    "content item {position} is not in the content field"
                ));
            }
            if !seen.insert((field, entry_position)) {
                return Err(format!(
                    "field {field:#x} at {entry_position:#x} is set twice"
                ));
            }
            used.insert(entry);
        }
        if let Some(field) = content_ref {
            if !plain.insert(field) {
                return Err(format!(
                    "field {field:#x} is set as a property and as content"
                ));
            }
        }
    }
    // Every child, value, items and spread hole matched an entry.
    for child in &children {
        if !used.contains(&Entry::Child(*child)) {
            return Err(format!(
                "child template node {child} holds no property or content item"
            ));
        }
    }
    for index in hole_range.clone() {
        if template.holes[index].kind != DEFAULT && !used.contains(&Entry::Hole(index)) {
            return Err(format!("hole {index} holds no property or content item"));
        }
    }
    // The remaining statics and the default holes are the defaults of the fields left out.
    let defaults: Vec<(u32, u32, Option<u32>)> = static_range
        .clone()
        .filter(|index| !used.contains(&Entry::Static(*index)))
        .map(|index| {
            let entry = template.statics[index];
            (entry.field, entry.node, None)
        })
        .chain(hole_range.clone().filter_map(|index| {
            let hole = template.holes[index];
            (hole.kind == DEFAULT).then_some((hole.field, hole.node, Some(hole.extra)))
        }))
        .collect();
    for (field, _, flags) in &defaults {
        if plain.contains(field) || !seen.insert((*field, NONE)) {
            return Err(format!(
                "field {field:#x} has a default entry and another entry"
            ));
        }
        let conditional = flags.is_some_and(|flags| flags & CONDITIONAL != 0);
        if spread_set.contains(field) != conditional {
            return Err(format!(
                "the default of field {field:#x} is {}conditional where a spread {} set it",
                if conditional { "" } else { "not " },
                if conditional { "cannot" } else { "can" }
            ));
        }
    }
    match &target {
        Target::Element => {
            if !defaults.is_empty() {
                return Err("an element has a default entry".to_string());
            }
        }
        Target::Linked => {
            if defaults
                .iter()
                .any(|(_, node, flags)| flags.is_none() || *node != NONE)
            {
                return Err(
                    "a linked declaration's default is not a default hole with node none"
                        .to_string(),
                );
            }
        }
        Target::Fields { update: true, .. } => {
            if !defaults.is_empty() {
                return Err("an update record has a default entry".to_string());
            }
        }
        _ => {
            let fields = target.fields().unwrap_or(&[]);
            let mut expected = 0;
            for (index, field) in fields.iter().enumerate() {
                let default = int_at(field.as_list().unwrap_or(&[]), 2);
                if default < 0 || plain.contains(&(index as u32)) {
                    continue;
                }
                expected += 1;
                let entries: Vec<_> = defaults
                    .iter()
                    .filter(|(field, _, _)| *field == index as u32)
                    .collect();
                let [(_, node, _)] = entries[..] else {
                    return Err(format!(
                        "defaulted field {index} is left out with {} default entries",
                        entries.len()
                    ));
                };
                if i64::from(*node) != default || *node == NONE {
                    return Err(format!(
                        "the default entry of field {index} is not its declared default"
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

fn field_index(context: &Context<'_>, fields: &[IrItem], name: &str) -> Option<u32> {
    fields
        .iter()
        .position(|field| context.string(int_at(field.as_list().unwrap_or(&[]), 0)) == name)
        .map(|index| index as u32)
}

/// A static entry's node is a `bool`, `string` or `number` literal, an empty `array`, or a
/// `unionCase` of a constant case.
fn validate_static_node(context: &Context<'_>, index: u32) -> Result<(), String> {
    let node = context.node(index);
    match int_at(node, 0) {
        kinds::node::BOOL | kinds::node::STRING | kinds::node::NUMBER => Ok(()),
        kinds::node::ARRAY if list_at(node, 1).is_empty() => Ok(()),
        kinds::node::UNION_CASE => match context.construction(index) {
            Construction::Yes => Err(format!("node {index} is a union case that is not constant")),
            _ => Ok(()),
        },
        _ => Err(format!("node {index} is not a literal")),
    }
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

/// The binding bags a spread's value can apply: the `$bindings` elements under its `if` and
/// `ifIs` branches, nested spreads included.
fn count_bags(nodes: &[IrItem], strings: &[String], index: u32) -> usize {
    let node = nodes
        .get(index as usize)
        .and_then(IrItem::as_list)
        .unwrap_or(&[]);
    let branch = |at: usize| {
        let child = int_at(node, at);
        if child < 0 {
            0
        } else {
            count_bags(nodes, strings, child as u32)
        }
    };
    match int_at(node, 0) {
        kinds::node::IF => branch(2) + branch(3),
        kinds::node::IF_IS => {
            list_at(node, 2)
                .iter()
                .map(|arm| {
                    let body = int_at(arm.as_list().unwrap_or(&[]), 1);
                    if body < 0 {
                        0
                    } else {
                        count_bags(nodes, strings, body as u32)
                    }
                })
                .sum::<usize>()
                + branch(3)
        }
        kinds::node::ELEMENT
            if usize::try_from(int_at(node, 2))
                .ok()
                .and_then(|tag| strings.get(tag))
                .is_some_and(|tag| tag == "$bindings") =>
        {
            1 + list_at(node, 3)
                .iter()
                .filter_map(IrItem::as_list)
                .filter(|entry| {
                    usize::try_from(int_at(entry, 0))
                        .ok()
                        .and_then(|name| strings.get(name))
                        .is_some_and(|name| name == "$spread")
                })
                .map(|entry| count_bags(nodes, strings, int_at(entry, 1) as u32))
                .sum::<usize>()
        }
        _ => 0,
    }
}
