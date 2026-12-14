//! A prepared module: one image, validated, with its declarations indexed by name.
//!
//! <para>Preparation validates the whole image once, through the reader in `nx-ir`, and decodes
//! the type table and the declaration list, which is what linking and the host boundary need. The
//! node table is decoded a node at a time, the first time evaluation reaches the node, so a
//! snippet linked against a large catalog pays for the controls it uses.</para>

use crate::error::{Diagnostic, NxIrRuntimeError, Result};
use crate::value::Value;
use nx_ir::{
    kinds, Cells, NxIrImage, NxIrImageBuf, NxIrImageError, Table, NONE,
    NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1, NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1, NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
    NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1, NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
    NX_IR_REQUIRED_FEATURE_RANGES_V1, NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1, NX_IR_RUNTIME_ABI, NX_IR_SCHEMA_VERSION,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

const KNOWN_FEATURES: [&str; 19] = [
    nx_ir::NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
    "standard-color-v2",
    nx_ir::NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
    NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
    NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
    NX_IR_REQUIRED_FEATURE_RANGES_V1,
    nx_ir::NX_IR_REQUIRED_FEATURE_KEYS_V1,
    NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
    NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
    nx_ir::NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
    nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
    nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
    nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
    nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
    nx_ir::NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
];

/// How deeply one type may nest others. A type is a tree of shared nodes that is dropped
/// recursively, so an image whose types chain without end is refused rather than prepared.
const MAX_TYPE_DEPTH: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Primitive {
    Int,
    Int32,
    Int64,
    Float32,
    Float64,
    String,
    Boolean,
    Object,
}

/// One end of an [`Interval`]: a bound, exact in an `f64`, and whether it is excluded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bound {
    pub value: f64,
    pub exclusive: bool,
}

/// The values a constrained type admits, compared at its base. `None` is an open end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Interval {
    pub low: Option<Bound>,
    pub high: Option<Bound>,
    /// Whether the base is an integer type, which is how the bounds are spelled.
    pub integer: bool,
    /// Whether the base is `float32`, whose bounds are spelled with the shortest `float32` digits.
    pub float32: bool,
}

impl Interval {
    /// Whether `value` lies in the interval. `NaN` lies in none.
    pub(crate) fn admits(&self, value: f64) -> bool {
        if value.is_nan() {
            return false;
        }
        let above = match self.low {
            None => true,
            Some(Bound {
                value: low,
                exclusive: true,
            }) => value > low,
            Some(Bound {
                value: low,
                exclusive: false,
            }) => value >= low,
        };
        let below = match self.high {
            None => true,
            Some(Bound {
                value: high,
                exclusive: true,
            }) => value < high,
            Some(Bound {
                value: high,
                exclusive: false,
            }) => value <= high,
        };
        above && below
    }

    /// A number at the base: a `float32` in its shortest digits, `0.1` rather than the widening's
    /// `0.10000000149011612`.
    pub(crate) fn number_text(&self, value: f64) -> String {
        if self.float32 {
            crate::text::float32_text(value)
        } else {
            crate::text::float64_text(value)
        }
    }

    fn bound_text(&self, value: f64) -> String {
        if self.integer {
            format!("{}", value as i64)
        } else {
            let text = self.number_text(value);
            if text.contains(['.', 'e', 'N', 'I']) {
                text
            } else {
                format!("{text}.0")
            }
        }
    }
}

/// The interval as a constraint spells it: `1..=10`, `0.0..1.0`, `>= 0`, `> 0.0 && <= 1.0`.
impl std::fmt::Display for Interval {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.low, self.high) {
            (Some(low), Some(high)) if !low.exclusive => write!(
                formatter,
                "{}{}{}",
                self.bound_text(low.value),
                if high.exclusive { ".." } else { "..=" },
                self.bound_text(high.value)
            ),
            (Some(low), Some(high)) => write!(
                formatter,
                "> {} && {} {}",
                self.bound_text(low.value),
                if high.exclusive { "<" } else { "<=" },
                self.bound_text(high.value)
            ),
            (Some(low), None) => write!(
                formatter,
                "{} {}",
                if low.exclusive { ">" } else { ">=" },
                self.bound_text(low.value)
            ),
            (None, Some(high)) => write!(
                formatter,
                "{} {}",
                if high.exclusive { "<" } else { "<=" },
                self.bound_text(high.value)
            ),
            (None, None) => formatter.write_str("any value"),
        }
    }
}

/// A type as the image spells it. A `Seq` carries an occurrence over an exactly-one item type.
#[derive(Debug)]
pub(crate) enum Type {
    Primitive(Primitive),
    /// A numeric primitive narrowed to an interval. Everywhere but a check it behaves as its base.
    Constrained {
        base: Primitive,
        interval: Interval,
    },
    /// A primitive name this runtime does not know, which fails where a value meets it.
    UnknownPrimitive(Arc<str>),
    Nominal(Ref),
    Seq {
        item: Arc<Type>,
        may_be_empty: bool,
        may_be_many: bool,
    },
    /// A function type, with its stated parameters, or `None` for a function reference type,
    /// whose parameters are not stated.
    Function(Option<Arc<[FunctionTypeParam]>>),
}

/// One parameter of a function type: its name, its type and whether it takes body content or
/// is optional.
#[derive(Debug)]
pub(crate) struct FunctionTypeParam {
    pub name: Arc<str>,
    pub ty: Arc<Type>,
    pub is_content: bool,
    pub is_optional: bool,
}

impl Type {
    /// Whether a site of this type admits the empty value: a `?` or `*` occurrence.
    pub(crate) fn admits_empty(&self) -> bool {
        matches!(
            self,
            Type::Seq {
                may_be_empty: true,
                ..
            }
        )
    }

    /// Whether a site of this type holds a list: a `+` or `*` occurrence.
    pub(crate) fn admits_many(&self) -> bool {
        matches!(
            self,
            Type::Seq {
                may_be_many: true,
                ..
            }
        )
    }
}

/// A reference to a declaration: a slot of the module table and a name.
///
/// <para>The name is looked up once: `found` holds the module the reference was first resolved
/// in, by [`ModuleData::uid`], and the declaration's index there. Programs that link the same
/// prepared module at the slot find it without hashing the name again.</para>
#[derive(Debug, Clone)]
pub(crate) struct Ref {
    pub slot: u32,
    pub name: Arc<str>,
    found: OnceLock<(u64, u32)>,
}

impl PartialEq for Ref {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot && self.name == other.name
    }
}

impl Eq for Ref {}

impl Ref {
    pub(crate) fn new(slot: u32, name: Arc<str>) -> Self {
        Self {
            slot,
            name,
            found: OnceLock::new(),
        }
    }

    /// The declaration the reference names in `module`, the module its slot is linked to.
    pub(crate) fn find_in<'m>(&self, module: &'m ModuleData) -> Option<(u32, &'m Declaration)> {
        if let Some((uid, index)) = self.found.get() {
            if *uid == module.uid {
                return Some((*index, module.declarations.get(*index as usize)?));
            }
        }
        let (index, declaration) = module.find(&self.name)?;
        let _ = self.found.set((module.uid, index));
        Some((index, declaration))
    }
}

#[derive(Debug)]
pub(crate) struct Field {
    pub name: Arc<str>,
    pub ty: Arc<Type>,
    pub default: Option<u32>,
    pub is_content: bool,
    pub is_required: bool,
}

#[derive(Debug)]
pub(crate) struct Param {
    pub name: Arc<str>,
    /// The parameter's read type: `T?` for one declared `p?:T`.
    pub ty: Arc<Type>,
    pub default: Option<u32>,
    pub is_content: bool,
    pub is_optional: bool,
}

#[derive(Debug)]
pub(crate) struct UnionCase {
    pub name: Arc<str>,
    pub fields: Arc<[Field]>,
    pub is_constant: bool,
}

/// One action a component emits: the local name a parent binds as `on<Name>`, and its record.
#[derive(Debug)]
pub(crate) struct Emit {
    pub name: Arc<str>,
    pub action: Ref,
}

#[derive(Debug)]
pub(crate) struct FunctionDecl {
    pub params: Vec<Param>,
    pub body: u32,
    pub result: Option<Arc<Type>>,
    /// The result type, declared or inferred, is a standalone `T?`.
    pub is_optional_result: bool,
}

#[derive(Debug)]
pub(crate) struct RecordDecl {
    pub fields: Arc<[Field]>,
    pub bases: Arc<[Ref]>,
    pub is_abstract: bool,
    pub update_target: Option<Ref>,
    /// The indexes of the fields of the type's key clause, its own or inherited, in written
    /// order. Empty for a type without one.
    pub key_fields: Arc<[u32]>,
}

#[derive(Debug)]
pub(crate) struct ComponentDecl {
    pub props: Arc<[Field]>,
    pub state: Arc<[Field]>,
    pub body: Option<u32>,
    pub is_abstract: bool,
    /// The effective emits, inherited included, in declaration order.
    pub emits: Vec<Emit>,
    /// The component's `<Component>.State` record, when the image emits it. A handler result
    /// whose update target is this record patches the component's state.
    pub state_record: Option<Ref>,
}

#[derive(Debug)]
pub(crate) struct UnionDecl {
    pub cases: Vec<UnionCase>,
    pub bases: Arc<[Ref]>,
}

#[derive(Debug)]
pub(crate) enum DeclarationKind {
    Function(FunctionDecl),
    Value {
        value: u32,
        ty: Option<Arc<Type>>,
    },
    Record(RecordDecl),
    Component(ComponentDecl),
    Union(UnionDecl),
    TypeAlias,
    /// An environment value: its default node, evaluated at a read that uses it unless the call
    /// reuses an earlier result, and its type.
    Environment {
        default: u32,
        ty: Arc<Type>,
    },
    /// The module's top-level provides, in source order.
    Provides(Box<[Provide]>),
}

/// One override of an `envProvide` or `envUpdate` node, or with no target a bundle whose entries
/// it contributes.
#[derive(Debug)]
pub(crate) struct Override {
    pub target: Option<Ref>,
    pub path: Box<[Arc<str>]>,
    pub value: u32,
    /// The value reads the environment, so it is captured and computed where the value is read.
    pub formula: bool,
}

/// One top-level provide: an override, or with no target a bundle.
#[derive(Debug)]
pub(crate) struct Provide {
    pub target: Option<Ref>,
    pub path: Box<[Arc<str>]>,
    pub value: u32,
}

#[derive(Debug)]
pub(crate) struct Declaration {
    pub name: Arc<str>,
    pub kind: DeclarationKind,
}

/// One record or union case of a module, by the `$type` a value of it carries.
#[derive(Debug)]
pub(crate) struct Shape {
    pub fields: Arc<[Field]>,
    pub bases: Arc<[Ref]>,
    pub is_abstract: bool,
    /// The declaration that declares the shape: the record, or the case's union.
    pub declaration: u32,
    /// For an update record, the record it patches.
    pub update_target: Option<Ref>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Idiv,
    Mod,
    Imod,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Fadd32,
    Fsub32,
    Fmul32,
    Fdiv32,
}

impl BinaryOp {
    pub(crate) fn name(self) -> &'static str {
        kinds::name(kinds::binary::NAMES, self as i64).unwrap_or("binary")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Intrinsic {
    Apply,
    Merge,
    Diff,
    Changed,
}

impl Intrinsic {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Intrinsic::Apply => "apply",
            Intrinsic::Merge => "merge",
            Intrinsic::Diff => "diff",
            Intrinsic::Changed => "changed",
        }
    }
}

/// The primitive types a `text` node can name: the ones with a canonical text form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextType {
    Int,
    Float32,
    Float64,
    Boolean,
}

fn text_type(name: &str) -> Option<TextType> {
    Some(match name {
        "int" | "int32" | "int64" => TextType::Int,
        "float32" => TextType::Float32,
        "float64" => TextType::Float64,
        "boolean" => TextType::Boolean,
        _ => return None,
    })
}

pub(crate) type Properties = Box<[(Option<Arc<str>>, u32)]>;

#[derive(Debug)]
pub(crate) struct Arm {
    pub patterns: Box<[u32]>,
    pub body: u32,
}

/// A record or component construction: the target, the written properties and the body content.
#[derive(Debug)]
pub(crate) struct Construct {
    pub target: Ref,
    pub properties: Properties,
    pub content: Box<[u32]>,
}

#[derive(Debug)]
pub(crate) struct CaseConstruct {
    pub union: Ref,
    pub case: Arc<str>,
    pub properties: Properties,
    pub content: Box<[u32]>,
}

#[derive(Debug)]
pub(crate) struct ElementNode {
    pub tag: Arc<str>,
    pub properties: Properties,
    pub content: Box<[u32]>,
}

#[derive(Debug)]
pub(crate) struct HandlerNode {
    pub component: Ref,
    pub emit: Arc<str>,
    pub action: Ref,
    pub action_slot: u32,
    pub owner: Option<Ref>,
    pub body: u32,
    /// Whether the body reads the environment, so the handler captures the overrides of the
    /// provides around it.
    pub reads_environment: bool,
}

#[derive(Debug)]
pub(crate) struct ForNode {
    pub is_range: bool,
    pub item_slot: u32,
    pub index_slot: Option<u32>,
    pub iterable: u32,
    pub body: u32,
    /// The loop's key, when it has one. It is a child for every walk but evaluation: this
    /// runtime evaluates a `for` only for its value, which the key does not change.
    pub key: Option<u32>,
}

/// One node of the node table, decoded. A child is an index into the same table.
#[derive(Debug)]
pub(crate) enum Node {
    Bool(bool),
    String(Arc<str>),
    Number(Value),
    Slot {
        slot: u32,
        name: Arc<str>,
    },
    Reference(Ref),
    Binary {
        op: BinaryOp,
        lhs: u32,
        rhs: u32,
    },
    Unary {
        op: UnaryOp,
        operand: u32,
    },
    Text {
        operand: u32,
        ty: TextType,
    },
    Call {
        callee: u32,
        args: Box<[Option<u32>]>,
    },
    NamedCall {
        callee: u32,
        args: Properties,
    },
    StandardColor {
        op: u32,
        args: Box<[u32]>,
    },
    StandardMath {
        op: nx_value::math::MathOp,
        args: Box<[u32]>,
    },
    Intrinsic {
        intrinsic: Intrinsic,
        args: Box<[u32]>,
        names: Box<[Arc<str>]>,
    },
    If {
        condition: u32,
        then: u32,
        otherwise: Option<u32>,
    },
    IfIs {
        scrutinee: u32,
        arms: Box<[Arm]>,
        otherwise: Option<u32>,
    },
    Array(Box<[u32]>),
    For(ForNode),
    Member {
        optional: bool,
        base: u32,
        name: Arc<str>,
    },
    Exists(u32),
    Coalesce(u32, u32),
    /// `[28, operand, type, site]`: a constraint check against the type at index `ty`.
    Check {
        operand: u32,
        ty: u32,
        site: Arc<str>,
    },
    /// `[29, type]`: a pattern-list entry that matches a scrutinee in the type's interval.
    Interval(u32),
    Record(Construct),
    Component(Construct),
    UnionCase(Box<CaseConstruct>),
    Element(ElementNode),
    ActionHandler(Box<HandlerNode>),
    /// `[30, ref]`: the value the environment gives an `environment` declaration.
    EnvRead(Ref),
    /// `[31, overrides, body]`.
    EnvProvide {
        overrides: Box<[Override]>,
        body: u32,
    },
    /// `[32, overrides, base?]`: a bundle, after the entries of `base` when there is one.
    EnvUpdate {
        overrides: Box<[Override]>,
        base: Option<u32>,
    },
    /// `[33, body]`: a markup formula, the `element` or `component` node `body`, captured where it
    /// is written and run where its value is placed.
    EnvContent(u32),
}

impl Node {
    /// Every node this node names, for a walk over a declaration's nodes.
    pub(crate) fn children(&self, visit: &mut dyn FnMut(u32)) {
        let properties = |properties: &Properties, visit: &mut dyn FnMut(u32)| {
            properties.iter().for_each(|(_, node)| visit(*node));
        };
        match self {
            Node::Bool(_)
            | Node::String(_)
            | Node::Number(_)
            | Node::Slot { .. }
            | Node::Reference(_)
            | Node::Interval(_) => {}
            Node::Check { operand, .. } => visit(*operand),
            Node::Binary { lhs, rhs, .. } | Node::Coalesce(lhs, rhs) => {
                visit(*lhs);
                visit(*rhs);
            }
            Node::Unary { operand, .. } | Node::Text { operand, .. } | Node::Exists(operand) => {
                visit(*operand)
            }
            Node::Member { base, .. } => visit(*base),
            Node::Call { callee, args } => {
                visit(*callee);
                args.iter().flatten().for_each(|node| visit(*node));
            }
            Node::NamedCall { callee, args } => {
                visit(*callee);
                properties(args, visit);
            }
            Node::StandardColor { args, .. }
            | Node::StandardMath { args, .. }
            | Node::Intrinsic { args, .. } => args.iter().for_each(|node| visit(*node)),
            Node::If {
                condition,
                then,
                otherwise,
            } => {
                visit(*condition);
                visit(*then);
                otherwise.iter().for_each(|node| visit(*node));
            }
            Node::IfIs {
                scrutinee,
                arms,
                otherwise,
            } => {
                visit(*scrutinee);
                for arm in arms.iter() {
                    arm.patterns.iter().for_each(|node| visit(*node));
                    visit(arm.body);
                }
                otherwise.iter().for_each(|node| visit(*node));
            }
            Node::Array(items) => items.iter().for_each(|node| visit(*node)),
            Node::For(node) => {
                visit(node.iterable);
                visit(node.body);
                node.key.iter().for_each(|node| visit(*node));
            }
            Node::Record(construct) | Node::Component(construct) => {
                properties(&construct.properties, visit);
                construct.content.iter().for_each(|node| visit(*node));
            }
            Node::UnionCase(construct) => {
                properties(&construct.properties, visit);
                construct.content.iter().for_each(|node| visit(*node));
            }
            Node::Element(element) => {
                properties(&element.properties, visit);
                element.content.iter().for_each(|node| visit(*node));
            }
            Node::ActionHandler(handler) => visit(handler.body),
            Node::EnvRead(_) => {}
            Node::EnvProvide { overrides, body } => {
                overrides.iter().for_each(|entry| visit(entry.value));
                visit(*body);
            }
            Node::EnvUpdate { overrides, base } => {
                if let Some(base) = base {
                    visit(*base);
                }
                overrides.iter().for_each(|entry| visit(entry.value));
            }
            Node::EnvContent(body) => visit(*body),
        }
    }
}

/// One entry of a module's module table.
#[derive(Debug, Clone)]
pub(crate) struct TableEntry {
    pub identity: Arc<str>,
    pub version: Arc<str>,
}

#[derive(Debug)]
pub(crate) struct ModuleData {
    image: NxIrImageBuf,
    pub identity: Arc<str>,
    pub version: Arc<str>,
    pub fingerprint: u64,
    /// A number no other prepared module of the process has: what a reference remembers the
    /// module it was resolved in by.
    pub uid: u64,
    /// A hash of the image's bytes: what ties a stored component instance to the very images
    /// that rendered it, since its handlers name nodes and slots by index.
    pub image_hash: u64,
    /// Whether the module lists `environment-v4`, so it can make markup formulas.
    pub has_content: bool,
    /// The module table; slot `0` is this module.
    pub table: Vec<TableEntry>,
    pub declarations: Vec<Declaration>,
    pub by_name: HashMap<Arc<str>, u32>,
    pub function_entrypoints: Vec<u32>,
    pub component_entrypoints: Vec<u32>,
    /// The declaration names this module references in each other module of its table, by slot.
    pub external_references: Vec<BTreeSet<Arc<str>>>,
    pub shapes: HashMap<Arc<str>, Vec<Shape>>,
    /// The type table, decoded.
    pub types: Vec<Arc<Type>>,
    strings: Vec<OnceLock<Arc<str>>>,
    nodes: Vec<OnceLock<Option<Box<Node>>>>,
}

/// One image, validated and indexed.
///
/// <para>Cloning shares the module; linking never copies it. A host prepares a large module once
/// and links any number of programs against it, on any number of threads.</para>
#[derive(Debug, Clone)]
pub struct PreparedModule {
    pub(crate) data: Arc<ModuleData>,
}

/// A decoding failure: the image is not what validation promised. A message, since the caller
/// knows which declaration to name.
pub(crate) type Malformed = String;

struct Reader<'a> {
    cells: Cells<'a>,
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(cells: Cells<'a>) -> Self {
        Self { cells, position: 0 }
    }

    fn next(&mut self) -> std::result::Result<u32, Malformed> {
        let cell = self
            .cells
            .get(self.position)
            .ok_or_else(|| "an entry ends before its layout does".to_string())?;
        self.position = self.position.saturating_add(1);
        Ok(cell)
    }

    fn finished(&self) -> bool {
        self.position >= self.cells.len()
    }

    fn optional(&mut self) -> std::result::Result<Option<u32>, Malformed> {
        Ok(Some(self.next()?).filter(|cell| *cell != NONE))
    }

    fn list<T>(
        &mut self,
        mut element: impl FnMut(&mut Self) -> std::result::Result<T, Malformed>,
    ) -> std::result::Result<Vec<T>, Malformed> {
        let count = self.next()? as usize;
        // An element takes at least one cell, so a count the entry cannot hold is refused before
        // anything is allocated for it.
        if count > self.cells.len().saturating_sub(self.position) {
            return Err("a list is longer than its entry".to_string());
        }
        let mut output = Vec::with_capacity(count);
        for _ in 0..count {
            output.push(element(self)?);
        }
        Ok(output)
    }
}

struct Decoder<'a> {
    image: NxIrImage<'a>,
    strings: &'a [OnceLock<Arc<str>>],
}

impl<'a> Decoder<'a> {
    fn string(&self, index: u32) -> std::result::Result<Arc<str>, Malformed> {
        let slot = self
            .strings
            .get(index as usize)
            .ok_or_else(|| format!("string index {index} is out of range"))?;
        if let Some(text) = slot.get() {
            return Ok(Arc::clone(text));
        }
        let text = self
            .image
            .string(index)
            .ok_or_else(|| format!("string index {index} is out of range"))?;
        Ok(Arc::clone(slot.get_or_init(|| Arc::from(text))))
    }

    fn reference(&self, reader: &mut Reader<'_>) -> std::result::Result<Ref, Malformed> {
        let slot = reader.next()?;
        Ok(Ref::new(slot, self.string(reader.next()?)?))
    }

    fn optional_reference(
        &self,
        reader: &mut Reader<'_>,
    ) -> std::result::Result<Option<Ref>, Malformed> {
        let slot = reader.next()?;
        let name = reader.next()?;
        if slot == NONE {
            return Ok(None);
        }
        Ok(Some(Ref::new(slot, self.string(name)?)))
    }

    fn properties(&self, reader: &mut Reader<'_>) -> std::result::Result<Properties, Malformed> {
        Ok(reader
            .list(|reader| {
                let name = self.string(reader.next()?)?;
                let name = (name.as_ref() != "$spread").then_some(name);
                Ok((name, reader.next()?))
            })?
            .into_boxed_slice())
    }

    fn path(&self, reader: &mut Reader<'_>) -> std::result::Result<Box<[Arc<str>]>, Malformed> {
        Ok(reader
            .list(|reader| self.string(reader.next()?))?
            .into_boxed_slice())
    }

    fn overrides(
        &self,
        reader: &mut Reader<'_>,
    ) -> std::result::Result<Box<[Override]>, Malformed> {
        // The count cell's top bit says each override is followed by its formula flag.
        let count = reader.next()?;
        let flagged = count & nx_ir::FLAGGED != 0;
        let count = (count & !nx_ir::FLAGGED) as usize;
        if count > reader.cells.len().saturating_sub(reader.position) {
            return Err("a list is longer than its entry".to_string());
        }
        let mut overrides = Vec::with_capacity(count);
        for _ in 0..count {
            let target = self.optional_reference(reader)?;
            let path = self.path(reader)?;
            let value = reader.next()?;
            let formula = flagged && reader.next()? != 0;
            if formula && target.is_none() {
                return Err("a bundle override is flagged as a formula".to_string());
            }
            overrides.push(Override {
                target,
                path,
                value,
                formula,
            });
        }
        Ok(overrides.into_boxed_slice())
    }

    fn nodes(&self, reader: &mut Reader<'_>) -> std::result::Result<Box<[u32]>, Malformed> {
        Ok(reader.list(Reader::next)?.into_boxed_slice())
    }

    fn constant(&self, index: u32) -> std::result::Result<Value, Malformed> {
        let entry = self
            .image
            .entry(Table::Constants, index)
            .ok_or_else(|| format!("constant index {index} is out of range"))?;
        let mut reader = Reader::new(entry);
        let kind = i64::from(reader.next()?);
        Ok(match kind {
            kinds::constant::INT => {
                let low = u64::from(reader.next()?);
                let high = u64::from(reader.next()?);
                Value::Int((low | (high << 32)) as i64)
            }
            kinds::constant::FLOAT => {
                let low = u64::from(reader.next()?);
                let high = u64::from(reader.next()?);
                Value::Float(f64::from_bits(low | (high << 32)))
            }
            kinds::constant::BIGINT => {
                let digits = self.string(reader.next()?)?;
                Value::Int(
                    digits.parse::<i64>().map_err(|_| {
                        format!("the integer constant '{digits}' does not fit 64 bits")
                    })?,
                )
            }
            other => return Err(format!("unknown constant kind {other}")),
        })
    }

    fn node(&self, index: u32) -> std::result::Result<Node, Malformed> {
        use kinds::node;
        let entry = self
            .image
            .entry(Table::Nodes, index)
            .ok_or_else(|| format!("node index {index} is out of range"))?;
        let mut reader = Reader::new(entry);
        let kind = i64::from(reader.next()?);
        Ok(match kind {
            node::BOOL => Node::Bool(reader.next()? != 0),
            node::STRING => Node::String(self.string(reader.next()?)?),
            node::NUMBER => Node::Number(self.constant(reader.next()?)?),
            node::SLOT => Node::Slot {
                slot: reader.next()?,
                name: self.string(reader.next()?)?,
            },
            node::REFERENCE => Node::Reference(self.reference(&mut reader)?),
            node::BINARY => {
                let code = reader.next()?;
                Node::Binary {
                    op: binary_op(code).ok_or_else(|| format!("unknown binary operator {code}"))?,
                    lhs: reader.next()?,
                    rhs: reader.next()?,
                }
            }
            node::UNARY => {
                let code = i64::from(reader.next()?);
                let op = match code {
                    kinds::unary::NEG => UnaryOp::Neg,
                    kinds::unary::NOT => UnaryOp::Not,
                    other => return Err(format!("unknown unary operator {other}")),
                };
                Node::Unary {
                    op,
                    operand: reader.next()?,
                }
            }
            node::TEXT => {
                let operand = reader.next()?;
                let name = self.string(reader.next()?)?;
                Node::Text {
                    operand,
                    ty: text_type(&name).ok_or_else(|| {
                        format!("'{name}' is not a primitive type with a text form")
                    })?,
                }
            }
            node::CALL => Node::Call {
                callee: reader.next()?,
                args: reader.list(Reader::optional)?.into_boxed_slice(),
            },
            node::NAMED_CALL => Node::NamedCall {
                callee: reader.next()?,
                args: self.properties(&mut reader)?,
            },
            node::STANDARD_COLOR => {
                let op = reader.next()?;
                let args = self.nodes(&mut reader)?;
                if nx_value::color::ARITIES.get(op as usize).copied() != Some(args.len()) {
                    return Err("wrong standard color operation/arity".into());
                }
                Node::StandardColor { op, args }
            }
            node::STANDARD_MATH => {
                let op = nx_value::math::MathOp::from_code(reader.next()?)
                    .ok_or("unknown standard math operation")?;
                let args = self.nodes(&mut reader)?;
                if args.len() != op.arity() {
                    return Err("wrong standard math arity".into());
                }
                Node::StandardMath { op, args }
            }
            node::INTRINSIC => {
                let code = reader.next()?;
                let intrinsic = match code {
                    0 => Intrinsic::Apply,
                    1 => Intrinsic::Merge,
                    2 => Intrinsic::Diff,
                    3 => Intrinsic::Changed,
                    other => return Err(format!("unknown intrinsic {other}")),
                };
                Node::Intrinsic {
                    intrinsic,
                    args: self.nodes(&mut reader)?,
                    names: reader
                        .list(|reader| self.string(reader.next()?))?
                        .into_boxed_slice(),
                }
            }
            node::IF => Node::If {
                condition: reader.next()?,
                then: reader.next()?,
                otherwise: reader.optional()?,
            },
            node::IF_IS => Node::IfIs {
                scrutinee: reader.next()?,
                arms: reader
                    .list(|reader| {
                        Ok(Arm {
                            patterns: reader.list(Reader::next)?.into_boxed_slice(),
                            body: reader.next()?,
                        })
                    })?
                    .into_boxed_slice(),
                otherwise: reader.optional()?,
            },
            node::ARRAY => Node::Array(self.nodes(&mut reader)?),
            node::FOR | node::FOR_RANGE => {
                let item_slot = reader.next()?;
                let _item_name = reader.next()?;
                let index_slot = reader.optional()?;
                let _index_name = reader.next()?;
                Node::For(ForNode {
                    is_range: kind == node::FOR_RANGE,
                    item_slot,
                    index_slot,
                    iterable: reader.next()?,
                    body: reader.next()?,
                    key: if reader.finished() {
                        None
                    } else {
                        Some(reader.next()?)
                    },
                })
            }
            node::MEMBER | node::OPTIONAL_MEMBER => Node::Member {
                optional: kind == node::OPTIONAL_MEMBER,
                base: reader.next()?,
                name: self.string(reader.next()?)?,
            },
            node::EXISTS => Node::Exists(reader.next()?),
            node::CHECK => Node::Check {
                operand: reader.next()?,
                ty: reader.next()?,
                site: self.string(reader.next()?)?,
            },
            node::INTERVAL => Node::Interval(reader.next()?),
            node::COALESCE => Node::Coalesce(reader.next()?, reader.next()?),
            node::RECORD | node::COMPONENT => {
                let construct = Construct {
                    target: self.reference(&mut reader)?,
                    properties: self.properties(&mut reader)?,
                    content: self.nodes(&mut reader)?,
                };
                if kind == node::RECORD {
                    Node::Record(construct)
                } else {
                    Node::Component(construct)
                }
            }
            node::UNION_CASE => Node::UnionCase(Box::new(CaseConstruct {
                union: self.reference(&mut reader)?,
                case: self.string(reader.next()?)?,
                properties: self.properties(&mut reader)?,
                content: self.nodes(&mut reader)?,
            })),
            node::ELEMENT => {
                let _id = reader.next()?;
                Node::Element(ElementNode {
                    tag: self.string(reader.next()?)?,
                    properties: self.properties(&mut reader)?,
                    content: self.nodes(&mut reader)?,
                })
            }
            node::ACTION_HANDLER => Node::ActionHandler(Box::new(HandlerNode {
                component: self.reference(&mut reader)?,
                emit: self.string(reader.next()?)?,
                action: self.reference(&mut reader)?,
                action_slot: reader.next()?,
                owner: self.optional_reference(&mut reader)?,
                body: reader.next()?,
                reads_environment: if reader.finished() {
                    false
                } else {
                    match reader.next()? {
                        1 => true,
                        _ => return Err("an actionHandler's environment flag is not 1".to_string()),
                    }
                },
            })),
            node::ENV_READ => Node::EnvRead(self.reference(&mut reader)?),
            node::ENV_PROVIDE => Node::EnvProvide {
                overrides: self.overrides(&mut reader)?,
                body: reader.next()?,
            },
            node::ENV_UPDATE => {
                let overrides = self.overrides(&mut reader)?;
                let base = if reader.finished() {
                    None
                } else {
                    Some(reader.next()?)
                };
                Node::EnvUpdate { overrides, base }
            }
            node::ENV_CONTENT => Node::EnvContent(reader.next()?),
            other => return Err(format!("unknown node kind {other}")),
        })
    }

    /// Decodes the type table in order. An entry names only earlier entries, so one pass
    /// resolves every type without recursion.
    fn types(&self) -> std::result::Result<Vec<Arc<Type>>, Malformed> {
        let count = self.image.entry_count(Table::Types);
        let mut types: Vec<(Arc<Type>, u32)> = Vec::with_capacity(count);
        for index in 0..count {
            let entry = self
                .image
                .entry(Table::Types, index as u32)
                .ok_or_else(|| format!("type index {index} is out of range"))?;
            let mut reader = Reader::new(entry);
            let earlier = |cell: u32| -> std::result::Result<(Arc<Type>, u32), Malformed> {
                types
                    .get(cell as usize)
                    .map(|(ty, depth)| (Arc::clone(ty), *depth))
                    .ok_or_else(|| {
                        format!("type {index} names type {cell}, which does not precede it")
                    })
            };
            let kind = i64::from(reader.next()?);
            let (ty, depth) = match kind {
                kinds::ty::PRIMITIVE => {
                    let name = self.string(reader.next()?)?;
                    let ty = match &*name {
                        "int" => Type::Primitive(Primitive::Int),
                        "int32" => Type::Primitive(Primitive::Int32),
                        "int64" => Type::Primitive(Primitive::Int64),
                        "float32" => Type::Primitive(Primitive::Float32),
                        "float64" => Type::Primitive(Primitive::Float64),
                        "string" => Type::Primitive(Primitive::String),
                        "boolean" => Type::Primitive(Primitive::Boolean),
                        "object" => Type::Primitive(Primitive::Object),
                        _ => Type::UnknownPrimitive(name),
                    };
                    (ty, 0)
                }
                kinds::ty::NOMINAL => (Type::Nominal(self.reference(&mut reader)?), 0),
                kinds::ty::SEQ => {
                    let (item, depth) = earlier(reader.next()?)?;
                    let occurrence = i64::from(reader.next()?);
                    (
                        Type::Seq {
                            item,
                            may_be_empty: occurrence & kinds::ty::OCCURRENCE_EMPTY != 0,
                            may_be_many: occurrence & kinds::ty::OCCURRENCE_MANY != 0,
                        },
                        depth.saturating_add(1),
                    )
                }
                // The checker related a function value to its type by name, so the runtime
                // checks nothing of a function type at a boundary. A session binds a realized
                // item's parameters by the names the type states, so those are kept.
                kinds::ty::FUNCTION => {
                    earlier(reader.next()?)?;
                    let params = reader.list(|reader| {
                        let name = self.string(reader.next()?)?;
                        let (ty, _) = earlier(reader.next()?)?;
                        let flags = i64::from(reader.next()?);
                        Ok(FunctionTypeParam {
                            name,
                            ty,
                            is_content: flags & 1 != 0,
                            is_optional: flags & 2 != 0,
                        })
                    })?;
                    (Type::Function(Some(params.into())), 0)
                }
                // A function reference type, `<function ... />: R`: its one operand is the
                // result type, which has to name a type of the table. The boundary accepts any
                // function of the linked program there, as it does at a function type, and
                // compares no part of a signature, so the result is validated and not kept.
                kinds::ty::ANY_FUNCTION => {
                    earlier(reader.next()?)?;
                    (Type::Function(None), 0)
                }
                // `[7, base, low, high, flags]`: a numeric primitive and its bounds.
                kinds::ty::CONSTRAINED => {
                    let (base, _) = earlier(reader.next()?)?;
                    let base = match &*base {
                        Type::Primitive(
                            primitive @ (Primitive::Int
                            | Primitive::Int32
                            | Primitive::Int64
                            | Primitive::Float32
                            | Primitive::Float64),
                        ) => *primitive,
                        _ => {
                            return Err(format!(
                                "type {index} constrains a type that is not a numeric primitive"
                            ))
                        }
                    };
                    let bound =
                        |reader: &mut Reader<'_>| -> std::result::Result<Option<f64>, Malformed> {
                            match reader.optional()? {
                                None => Ok(None),
                                Some(constant) => match self.constant(constant)? {
                                    Value::Int(value) => Ok(Some(value as f64)),
                                    Value::Float(value) => Ok(Some(value)),
                                    _ => Err(format!(
                                        "type {index} has a bound that is not a number"
                                    )),
                                },
                            }
                        };
                    let low = bound(&mut reader)?;
                    let high = bound(&mut reader)?;
                    let flags = i64::from(reader.next()?);
                    let interval = Interval {
                        low: low.map(|value| Bound {
                            value,
                            exclusive: flags & kinds::ty::CONSTRAINED_LOW_EXCLUSIVE != 0,
                        }),
                        high: high.map(|value| Bound {
                            value,
                            exclusive: flags & kinds::ty::CONSTRAINED_HIGH_EXCLUSIVE != 0,
                        }),
                        integer: matches!(
                            base,
                            Primitive::Int | Primitive::Int32 | Primitive::Int64
                        ),
                        float32: base == Primitive::Float32,
                    };
                    (Type::Constrained { base, interval }, 0)
                }
                other => return Err(format!("unknown type kind {other} at type {index}")),
            };
            if depth > MAX_TYPE_DEPTH {
                return Err(format!(
                    "type {index} nests more than {MAX_TYPE_DEPTH} types"
                ));
            }
            types.push((Arc::new(ty), depth));
        }
        Ok(types.into_iter().map(|(ty, _)| ty).collect())
    }

    fn fields(
        &self,
        reader: &mut Reader<'_>,
        types: &[Arc<Type>],
    ) -> std::result::Result<Arc<[Field]>, Malformed> {
        Ok(Arc::from(reader.list(|reader| {
            let name = self.string(reader.next()?)?;
            let ty = type_at(types, reader.next()?)?;
            let default = reader.optional()?;
            let flags = reader.next()?;
            Ok(Field {
                name,
                ty,
                default,
                is_content: flags & 1 != 0,
                is_required: flags & 2 != 0,
            })
        })?))
    }

    fn references(&self, reader: &mut Reader<'_>) -> std::result::Result<Arc<[Ref]>, Malformed> {
        Ok(Arc::from(reader.list(|reader| self.reference(reader))?))
    }

    fn declaration(
        &self,
        index: u32,
        types: &[Arc<Type>],
    ) -> std::result::Result<Declaration, Malformed> {
        use kinds::declaration;
        let entry = self
            .image
            .entry(Table::Declarations, index)
            .ok_or_else(|| format!("declaration index {index} is out of range"))?;
        let mut reader = Reader::new(entry);
        let kind = i64::from(reader.next()?);
        let name = self.string(reader.next()?)?;
        let kind = match kind {
            declaration::FUNCTION => {
                let params = reader.list(|reader| {
                    let name = self.string(reader.next()?)?;
                    let ty = type_at(types, reader.next()?)?;
                    let default = reader.optional()?;
                    let flags = i64::from(reader.next()?);
                    Ok(Param {
                        name,
                        ty,
                        default,
                        is_content: flags & kinds::ty::FUNCTION_PARAM_CONTENT != 0,
                        is_optional: flags & kinds::ty::FUNCTION_PARAM_OPTIONAL != 0,
                    })
                })?;
                let body = reader.next()?;
                let result = reader
                    .optional()?
                    .map(|cell| type_at(types, cell))
                    .transpose()?;
                let flags = i64::from(reader.next()?);
                DeclarationKind::Function(FunctionDecl {
                    params,
                    body,
                    result,
                    is_optional_result: flags & declaration::RESULT_OPTIONAL != 0,
                })
            }
            declaration::VALUE => DeclarationKind::Value {
                value: reader.next()?,
                ty: reader
                    .optional()?
                    .map(|cell| type_at(types, cell))
                    .transpose()?,
            },
            declaration::RECORD => DeclarationKind::Record(RecordDecl {
                fields: self.fields(&mut reader, types)?,
                bases: self.references(&mut reader)?,
                is_abstract: reader.next()? != 0,
                update_target: self.optional_reference(&mut reader)?,
                // The image validated the list when it was opened.
                key_fields: if reader.finished() {
                    Arc::from([])
                } else {
                    Arc::from(reader.list(|reader| reader.next())?)
                },
            }),
            declaration::COMPONENT => {
                let props = self.fields(&mut reader, types)?;
                let state = self.fields(&mut reader, types)?;
                let body = reader.optional()?;
                let flags = reader.next()?;
                let emits = reader.list(|reader| {
                    Ok(Emit {
                        name: self.string(reader.next()?)?,
                        action: self.reference(reader)?,
                    })
                })?;
                let state_record = self.optional_reference(&mut reader)?;
                DeclarationKind::Component(ComponentDecl {
                    props,
                    state,
                    body,
                    is_abstract: flags & 1 != 0,
                    emits,
                    state_record,
                })
            }
            declaration::UNION => {
                let cases = reader.list(|reader| {
                    Ok(UnionCase {
                        name: self.string(reader.next()?)?,
                        fields: self.fields(reader, types)?,
                        is_constant: reader.next()? != 0,
                    })
                })?;
                let bases = self.references(&mut reader)?;
                let _property_target = self.optional_reference(&mut reader)?;
                DeclarationKind::Union(UnionDecl { cases, bases })
            }
            declaration::ENVIRONMENT => DeclarationKind::Environment {
                default: reader.next()?,
                ty: type_at(types, reader.next()?)?,
            },
            declaration::PROVIDES => DeclarationKind::Provides(
                reader
                    .list(|reader| {
                        Ok(Provide {
                            target: self.optional_reference(reader)?,
                            path: self.path(reader)?,
                            value: reader.next()?,
                        })
                    })?
                    .into_boxed_slice(),
            ),
            _ => DeclarationKind::TypeAlias,
        };
        Ok(Declaration { name, kind })
    }
}

fn type_at(types: &[Arc<Type>], cell: u32) -> std::result::Result<Arc<Type>, Malformed> {
    types
        .get(cell as usize)
        .cloned()
        .ok_or_else(|| format!("type index {cell} is out of range"))
}

fn binary_op(code: u32) -> Option<BinaryOp> {
    use kinds::binary;
    Some(match i64::from(code) {
        binary::ADD => BinaryOp::Add,
        binary::SUB => BinaryOp::Sub,
        binary::MUL => BinaryOp::Mul,
        binary::DIV => BinaryOp::Div,
        binary::IDIV => BinaryOp::Idiv,
        binary::MOD => BinaryOp::Mod,
        binary::IMOD => BinaryOp::Imod,
        binary::CONCAT => BinaryOp::Concat,
        binary::EQ => BinaryOp::Eq,
        binary::NE => BinaryOp::Ne,
        binary::LT => BinaryOp::Lt,
        binary::LE => BinaryOp::Le,
        binary::GT => BinaryOp::Gt,
        binary::GE => BinaryOp::Ge,
        binary::AND => BinaryOp::And,
        binary::OR => BinaryOp::Or,
        binary::FADD32 => BinaryOp::Fadd32,
        binary::FSUB32 => BinaryOp::Fsub32,
        binary::FMUL32 => BinaryOp::Fmul32,
        binary::FDIV32 => BinaryOp::Fdiv32,
        _ => return None,
    })
}

fn malformed(message: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::new(
        "nx-ir-malformed",
        format!("NX IR image is malformed: {message}."),
    )
}

impl PreparedModule {
    /// Validates an image and indexes its module.
    ///
    /// <para>Everything `docs/nx-ir-format.md` requires a reader to check is checked here, before
    /// anything else is read: the header, every section, offset and index, the runtime ABI and
    /// the required features. The bytes are kept and read in place.</para>
    pub fn prepare(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let buffer = NxIrImageBuf::open(bytes).map_err(|error| NxIrRuntimeError {
            diagnostics: vec![match error {
                NxIrImageError::NotAnImage => Diagnostic::new("nx-ir-format", "The input is not an NX IR image."),
                NxIrImageError::SchemaVersion { found, .. } => Diagnostic::new(
                    "nx-ir-schema-version",
                    format!(
                        "NX IR schema version {found} is not supported; this runtime reads schema version {NX_IR_SCHEMA_VERSION}."
                    ),
                ),
                NxIrImageError::Malformed(message) => malformed(message),
                NxIrImageError::Templates(message) => Diagnostic::new(
                    "nx-ir-templates",
                    format!("NX IR image's templates section is malformed: {message}."),
                ),
            }],
        })?;
        let image = buffer.image();
        let mut diagnostics = Vec::new();

        if image.runtime_abi() != NX_IR_RUNTIME_ABI {
            diagnostics.push(Diagnostic::new(
                "nx-ir-runtime-abi",
                format!(
                    "NX IR runtime ABI '{}' is not supported; this runtime implements '{NX_IR_RUNTIME_ABI}'.",
                    image.runtime_abi()
                ),
            ));
        }
        for feature in image.required_features() {
            if !KNOWN_FEATURES.contains(&feature) {
                diagnostics.push(Diagnostic::new(
                    "nx-ir-required-feature",
                    format!("Unsupported NX IR required feature '{feature}'."),
                ));
            }
        }
        if !diagnostics.is_empty() {
            return Err(NxIrRuntimeError { diagnostics });
        }

        check_nodes(&image, &mut diagnostics);
        check_constraint_nodes(&image, &mut diagnostics);
        check_environment_entries(&image, &mut diagnostics);
        check_environment_v2_entries(&image, &mut diagnostics);
        check_environment_v3_entries(&image, &mut diagnostics);
        check_environment_v4_entries(&image, &mut diagnostics);

        let strings: Vec<OnceLock<Arc<str>>> =
            (0..image.string_count()).map(|_| OnceLock::new()).collect();
        let decoder = Decoder {
            image,
            strings: &strings,
        };
        let failed = |message: Malformed| NxIrRuntimeError {
            diagnostics: vec![malformed(message)],
        };
        let table: Vec<TableEntry> = image
            .modules()
            .map(|module| TableEntry {
                identity: Arc::from(module.identity),
                version: Arc::from(module.version),
            })
            .collect();
        let (identity, version) = match table.first() {
            Some(own) => (Arc::clone(&own.identity), Arc::clone(&own.version)),
            None => return Err(failed("the module table is empty".to_string())),
        };
        let fingerprint = image
            .modules()
            .next()
            .map(|own| own.fingerprint)
            .unwrap_or(0);

        let types = decoder.types().map_err(failed)?;
        let mut declarations = Vec::with_capacity(image.entry_count(Table::Declarations));
        let mut by_name: HashMap<Arc<str>, u32> = HashMap::new();
        for index in 0..image.entry_count(Table::Declarations) as u32 {
            let declaration = decoder.declaration(index, &types).map_err(failed)?;
            if by_name
                .insert(Arc::clone(&declaration.name), index)
                .is_some()
            {
                diagnostics.push(Diagnostic::new(
                    "nx-ir-duplicate-declaration",
                    format!("Module '{identity}' declares '{}' twice.", declaration.name),
                ));
            }
            declarations.push(declaration);
        }

        let mut external_references: Vec<BTreeSet<Arc<str>>> =
            table.iter().map(|_| BTreeSet::new()).collect();
        let mut reference_error = None;
        image.for_each_reference(|slot, name| {
            match (
                decoder.string(name),
                external_references.get_mut(slot as usize),
            ) {
                (Ok(name), Some(names)) => {
                    names.insert(name);
                }
                (Err(message), _) => reference_error = Some(message),
                (_, None) => reference_error = Some(format!("module slot {slot} is out of range")),
            }
        });
        if let Some(message) = reference_error {
            return Err(failed(message));
        }
        if let Some(local) = external_references.first_mut() {
            for name in std::mem::take(local) {
                if !by_name.contains_key(&name) {
                    diagnostics.push(Diagnostic::new(
                        "nx-ir-reference",
                        format!("Module '{identity}' references its own declaration '{name}', which it does not declare."),
                    ));
                }
            }
        }

        let mut entrypoints =
            |indices: Cells<'_>, what: &str, wanted: fn(&DeclarationKind) -> bool| -> Vec<u32> {
                let mut output = Vec::with_capacity(indices.len());
                for index in indices.iter() {
                    match declarations.get(index as usize) {
                        Some(declaration) if wanted(&declaration.kind) => output.push(index),
                        _ => diagnostics.push(Diagnostic::new(
                            "nx-ir-entrypoint",
                            format!("{what} entrypoint {index} is invalid."),
                        )),
                    }
                }
                output
            };
        let function_entrypoints = entrypoints(image.function_entrypoints(), "function", |kind| {
            matches!(kind, DeclarationKind::Function(_))
        });
        let component_entrypoints =
            entrypoints(image.component_entrypoints(), "component", |kind| {
                matches!(kind, DeclarationKind::Component(_))
            });

        if !diagnostics.is_empty() {
            return Err(NxIrRuntimeError { diagnostics });
        }

        let shapes = index_shapes(&declarations);
        let image_hash = fnv1a(buffer.bytes());
        let has_content = image
            .required_features()
            .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4);
        let nodes = (0..image.entry_count(Table::Nodes))
            .map(|_| OnceLock::new())
            .collect();
        Ok(Self {
            data: Arc::new(ModuleData {
                image: buffer,
                identity,
                version,
                fingerprint,
                image_hash,
                uid: {
                    static NEXT: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                },
                has_content,
                table,
                declarations,
                by_name,
                function_entrypoints,
                component_entrypoints,
                external_references,
                shapes,
                types,
                strings,
                nodes,
            }),
        })
    }

    /// The module's identity: the name other modules reference it by.
    pub fn identity(&self) -> &str {
        &self.data.identity
    }

    /// The version the module was built with, which linking compares.
    pub fn version(&self) -> &str {
        &self.data.version
    }

    /// A hash of the module's identity and source text.
    pub fn fingerprint(&self) -> u64 {
        self.data.fingerprint
    }

    /// The validated image the module is read from.
    pub fn image(&self) -> NxIrImage<'_> {
        self.data.image.image()
    }

    /// The identities of the modules this module's table names, itself excepted.
    pub fn referenced_modules(&self) -> impl Iterator<Item = &str> {
        self.data.table.iter().skip(1).map(|entry| &*entry.identity)
    }

    /// The public names of the module's function entrypoints, in declaration order.
    pub fn function_entrypoints(&self) -> impl Iterator<Item = &str> {
        self.data.entrypoint_names(&self.data.function_entrypoints)
    }

    /// The public names of the module's component entrypoints, in declaration order.
    pub fn component_entrypoints(&self) -> impl Iterator<Item = &str> {
        self.data.entrypoint_names(&self.data.component_entrypoints)
    }
}

impl ModuleData {
    fn entrypoint_names<'a>(&'a self, indices: &'a [u32]) -> impl Iterator<Item = &'a str> {
        indices
            .iter()
            .filter_map(|index| self.declarations.get(*index as usize))
            .map(|declaration| &*declaration.name)
    }

    pub(crate) fn image(&self) -> NxIrImage<'_> {
        self.image.image()
    }

    pub(crate) fn declaration(&self, index: u32) -> Option<&Declaration> {
        self.declarations.get(index as usize)
    }

    pub(crate) fn find(&self, name: &str) -> Option<(u32, &Declaration)> {
        crate::session::probe::name_hash();
        let index = *self.by_name.get(name)?;
        Some((index, self.declarations.get(index as usize)?))
    }

    /// The entrypoint of one of the two lists that `name` names.
    pub(crate) fn entrypoint(&self, indices: &[u32], name: &str) -> Option<(u32, &Declaration)> {
        let (index, declaration) = self.find(name)?;
        indices.contains(&index).then_some((index, declaration))
    }

    pub(crate) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Node `index`, decoded the first time it is asked for.
    #[inline]
    pub(crate) fn node(&self, index: u32) -> std::result::Result<&Node, Malformed> {
        // Every evaluation step asks for its node, so the decoded case is kept small enough to
        // inline and everything else is out of line.
        match self.nodes.get(index as usize).and_then(OnceLock::get) {
            Some(Some(node)) => Ok(node),
            _ => self.node_slow(index),
        }
    }

    /// Node `index` when it is not decoded yet, or is malformed or out of range.
    #[cold]
    #[inline(never)]
    fn node_slow(&self, index: u32) -> std::result::Result<&Node, Malformed> {
        let slot = self
            .nodes
            .get(index as usize)
            .ok_or_else(|| format!("node index {index} is out of range"))?;
        if let Some(node) = slot.get() {
            return node
                .as_deref()
                .ok_or_else(|| format!("node {index} is malformed"));
        }
        let decoder = Decoder {
            image: self.image.image(),
            strings: &self.strings,
        };
        let decoded = decoder.node(index);
        let message = decoded.as_ref().err().cloned();
        let stored = slot.get_or_init(|| decoded.ok().map(Box::new));
        match (stored.as_deref(), message) {
            (Some(node), _) => Ok(node),
            (None, Some(message)) => Err(format!("node {index}: {message}")),
            (None, None) => Err(format!("node {index} is malformed")),
        }
    }
}

/// What the reader's layouts do not say about nodes: a `text` node names a type with a text
/// form, and a presence operator or a `{}` pattern appears only in a module that lists
/// `occurrence-v1`.
fn check_nodes(image: &NxIrImage<'_>, diagnostics: &mut Vec<Diagnostic>) {
    use kinds::node;
    let lists_occurrence = image
        .required_features()
        .any(|feature| feature == NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1);
    let missing = |what: &str| {
        malformed(format!(
            "{what}, which requires the feature '{NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list"
        ))
    };
    for index in 0..image.entry_count(Table::Nodes) as u32 {
        let Some(entry) = image.entry(Table::Nodes, index) else {
            continue;
        };
        let kind = entry.get(0).map(i64::from).unwrap_or(node::NULL);
        let properties_at = match kind {
            node::RECORD | node::COMPONENT | node::ELEMENT => Some(3),
            node::UNION_CASE => Some(4),
            node::NAMED_CALL => Some(2),
            _ => None,
        };
        if let Some(at) = properties_at {
            let count = entry.get(at).unwrap_or(0) as usize;
            if entry
                .iter()
                .skip(at.saturating_add(1))
                .step_by(2)
                .take(count)
                .any(|name| image.string(name) == Some("$spread"))
                && !image.required_features().any(|feature| {
                    feature == nx_ir::NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1
                })
            {
                diagnostics.push(malformed(
                    "property spread requires feature 'conditional-properties-v1'",
                ));
            }
        }

        if kind == node::TEXT {
            let name = entry
                .get(2)
                .and_then(|cell| image.string(cell))
                .unwrap_or("");
            if text_type(name).is_none() {
                diagnostics.push(malformed(format!(
                    "node {index} names '{name}', which is not a primitive type with a text form"
                )));
            }
            continue;
        }
        if lists_occurrence {
            continue;
        }
        let operator = match kind {
            node::EXISTS => Some("exists"),
            node::OPTIONAL_MEMBER => Some("optionalMember"),
            node::COALESCE => Some("coalesce"),
            _ => None,
        };
        if let Some(operator) = operator {
            diagnostics.push(missing(&format!("node {index} is an '{operator}' node")));
            continue;
        }
        if kind != node::IF_IS {
            continue;
        }
        // `[11, node, [[[node...], node]...], node?]`: each arm's patterns, looking for an empty
        // `array` node, which is the `{}` pattern.
        let mut reader = Reader::new(entry);
        let patterns = (|| -> std::result::Result<Vec<u32>, Malformed> {
            reader.next()?;
            reader.next()?;
            let arms = reader.list(|reader| {
                let patterns = reader.list(Reader::next)?;
                reader.next()?;
                Ok(patterns)
            })?;
            Ok(arms.into_iter().flatten().collect())
        })()
        .unwrap_or_default();
        let is_empty_pattern = |pattern: &u32| {
            image.entry(Table::Nodes, *pattern).is_some_and(|node| {
                node.len() == 2
                    && node.get(0).map(i64::from) == Some(node::ARRAY)
                    && node.get(1) == Some(0)
            })
        };
        if patterns.iter().any(is_empty_pattern) {
            diagnostics.push(missing(&format!("node {index} matches the '{{}}' pattern")));
        }
    }
}

/// An environment node or declaration needs the feature `environment-v1`, so a module that has one
/// without listing it is refused rather than run by a runtime that would read it as something else.
fn check_environment_entries(image: &NxIrImage<'_>, diagnostics: &mut Vec<Diagnostic>) {
    use kinds::{declaration, node};
    if image
        .required_features()
        .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1)
    {
        return;
    }
    let kind_of = |table: Table, index: u32| {
        image
            .entry(table, index)
            .and_then(|entry| entry.get(0))
            .map(i64::from)
    };
    let has_node = (0..image.entry_count(Table::Nodes) as u32).any(|index| {
        matches!(
            kind_of(Table::Nodes, index),
            Some(node::ENV_READ | node::ENV_PROVIDE | node::ENV_UPDATE)
        )
    });
    let has_declaration = (0..image.entry_count(Table::Declarations) as u32).any(|index| {
        matches!(
            kind_of(Table::Declarations, index),
            Some(declaration::ENVIRONMENT | declaration::PROVIDES)
        )
    });
    if has_node || has_declaration {
        diagnostics.push(malformed(format!(
            "the module uses environment values, which requires the feature '{}' the module does not list",
            nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1
        )));
    }
}

/// A formula, a bundle in an `envProvide` or an `envUpdate` with a base needs `environment-v2`,
/// so a module that has one without listing it is refused rather than evaluated where written.
fn check_environment_v2_entries(image: &NxIrImage<'_>, diagnostics: &mut Vec<Diagnostic>) {
    use kinds::node;
    if image
        .required_features()
        .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2)
    {
        return;
    }
    let uses = (0..image.entry_count(Table::Nodes) as u32).any(|index| {
        let Some(entry) = image.entry(Table::Nodes, index) else {
            return false;
        };
        let kind = entry.get(0).map(i64::from);
        if !matches!(kind, Some(node::ENV_PROVIDE | node::ENV_UPDATE)) {
            return false;
        }
        let Some(count) = entry.get(1) else {
            return false;
        };
        if count & nx_ir::FLAGGED != 0 {
            return true;
        }
        // Walk the overrides: a bundle names no declaration.
        let mut position = 2;
        for _ in 0..count {
            if entry.get(position) == Some(NONE) {
                return true;
            }
            let path = entry.get(position.saturating_add(2)).unwrap_or(0) as usize;
            position = position.saturating_add(4).saturating_add(path);
        }
        kind == Some(node::ENV_UPDATE) && entry.len() > position
    });
    if uses {
        diagnostics.push(malformed(format!(
            "the module holds a formula, a bundle in a provide or a bundle built on another, which requires the feature '{}' the module does not list",
            nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2
        )));
    }
}

/// An action handler that carries the environment flag needs `environment-v3`, so a module that has
/// one without listing it is refused rather than run with the handler's overrides dropped.
fn check_environment_v3_entries(image: &NxIrImage<'_>, diagnostics: &mut Vec<Diagnostic>) {
    use kinds::node;
    // The handler's cells: the kind, the component (2), the emit, the action (2), the slot, the
    // owner (2) and the body; a flag is the cell after them.
    const FLAG: usize = 10;
    let mut flagged = false;
    for index in 0..image.entry_count(Table::Nodes) as u32 {
        let Some(entry) = image.entry(Table::Nodes, index) else {
            continue;
        };
        if entry.get(0).map(i64::from) != Some(node::ACTION_HANDLER) {
            continue;
        }
        match entry.get(FLAG) {
            None => {}
            Some(1) => flagged = true,
            Some(_) => diagnostics.push(malformed(format!(
                "node {index} is an action handler whose environment flag is not 1"
            ))),
        }
    }
    let listed = image
        .required_features()
        .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3);
    if flagged && !listed {
        diagnostics.push(malformed(format!(
            "the module holds an action handler that reads the environment, which requires the feature '{}' the module does not list",
            nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3
        )));
    }
}

/// An `envContent` node needs `environment-v4`, and its body is an `element` or `component` node,
/// so a module that breaks either is refused rather than run with markup computed where written.
fn check_environment_v4_entries(image: &NxIrImage<'_>, diagnostics: &mut Vec<Diagnostic>) {
    use kinds::node;
    let kind_of = |index: u32| {
        image
            .entry(Table::Nodes, index)
            .and_then(|entry| entry.get(0))
            .map(i64::from)
    };
    let mut found = false;
    for index in 0..image.entry_count(Table::Nodes) as u32 {
        let Some(entry) = image.entry(Table::Nodes, index) else {
            continue;
        };
        if entry.get(0).map(i64::from) != Some(node::ENV_CONTENT) {
            continue;
        }
        found = true;
        let body = entry.get(1);
        if !body.is_some_and(|body| matches!(kind_of(body), Some(node::ELEMENT | node::COMPONENT)))
        {
            diagnostics.push(malformed(format!(
                "node {index} is an envContent node whose body is not an element or component node"
            )));
        }
    }
    let listed = image
        .required_features()
        .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4);
    if found && !listed {
        diagnostics.push(malformed(format!(
            "the module holds a markup formula, which requires the feature '{}' the module does not list",
            nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4
        )));
    }
}

/// What the reader's layouts do not say about constraint nodes: a `check` or `interval` node names
/// a constrained type, and an `interval` node appears only in an `ifIs` arm's pattern list.
fn check_constraint_nodes(image: &NxIrImage<'_>, diagnostics: &mut Vec<Diagnostic>) {
    use kinds::node;
    let count = image.entry_count(Table::Nodes) as u32;
    let kind_of = |table: Table, index: u32| {
        image
            .entry(table, index)
            .and_then(|entry| entry.get(0))
            .map(i64::from)
    };
    let mut patterns = BTreeSet::new();
    let mut intervals = Vec::new();
    for index in 0..count {
        let Some(entry) = image.entry(Table::Nodes, index) else {
            continue;
        };
        let kind = entry.get(0).map(i64::from).unwrap_or(node::NULL);
        let named_type = match kind {
            node::CHECK => entry.get(2),
            node::INTERVAL => {
                intervals.push(index);
                entry.get(1)
            }
            node::IF_IS => {
                let mut reader = Reader::new(entry);
                let arms = (|| -> std::result::Result<Vec<Vec<u32>>, Malformed> {
                    reader.next()?;
                    reader.next()?;
                    reader.list(|reader| {
                        let patterns = reader.list(Reader::next)?;
                        reader.next()?;
                        Ok(patterns)
                    })
                })()
                .unwrap_or_default();
                patterns.extend(arms.into_iter().flatten());
                continue;
            }
            _ => continue,
        };
        if named_type.and_then(|ty| kind_of(Table::Types, ty)) != Some(kinds::ty::CONSTRAINED) {
            diagnostics.push(malformed(format!(
                "node {index} names a type that is not a constrained type"
            )));
        }
    }
    for index in intervals {
        if !patterns.contains(&index) {
            diagnostics.push(malformed(format!(
                "node {index} is an 'interval' node outside an 'ifIs' pattern list"
            )));
        }
    }
}

/// Indexes every nominal shape a module declares by the `$type` its values carry.
///
/// <para>An abstract record is indexed too, even though nothing may be an instance of one: a
/// value that names one is a value to reject, and rejecting it by name reads better than
/// reporting a type the program does not have. A union contributes one entry per non-constant
/// case, under `Union.case`; a constant case is a bare name with no schema to normalize.</para>
/// FNV-1a over `bytes`, the hash the format already uses for a module's fingerprint.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn index_shapes(declarations: &[Declaration]) -> HashMap<Arc<str>, Vec<Shape>> {
    let mut shapes: HashMap<Arc<str>, Vec<Shape>> = HashMap::new();
    for (index, declaration) in declarations.iter().enumerate() {
        let index = index as u32;
        match &declaration.kind {
            DeclarationKind::Record(record) => {
                shapes
                    .entry(Arc::clone(&declaration.name))
                    .or_default()
                    .push(Shape {
                        fields: Arc::clone(&record.fields),
                        bases: Arc::clone(&record.bases),
                        is_abstract: record.is_abstract,
                        declaration: index,
                        update_target: record.update_target.clone(),
                    });
            }
            DeclarationKind::Union(union) => {
                for case in union.cases.iter().filter(|case| !case.is_constant) {
                    shapes
                        .entry(Arc::from(format!("{}.{}", declaration.name, case.name)))
                        .or_default()
                        .push(Shape {
                            fields: Arc::clone(&case.fields),
                            bases: Arc::clone(&union.bases),
                            is_abstract: false,
                            declaration: index,
                            update_target: None,
                        });
                }
            }
            _ => {}
        }
    }
    shapes
}
