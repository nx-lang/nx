//! The NX IR model, schema 6: the constants, the kind numbers and the tables of one artifact.
//!
//! <para>An artifact carries the module's string, type, constant and node tables and its
//! declaration list, plus a module table naming every module it references. A reference is a
//! module-table slot and a declaration name, never a position, so a module regenerated with a new
//! declaration in the middle still satisfies every artifact compiled against the old one. The
//! layout of every table entry is documented in `docs/nx-ir-format.md`; the kind numbers live in
//! [`kinds`] and are never reused. The model here is what an emitter builds; the bytes a host
//! receives are the image `image` writes from it.</para>

pub const NX_IR_SCHEMA_VERSION: u32 = 6;
pub const NX_IR_RUNTIME_ABI: &str = "nx-ir-runtime-v2";
/// Required by a module containing a compiler-owned standard math body.
pub const NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1: &str = "standard-math-v1";

/// Required by a module that declares a derived update record, so a runtime that predates them
/// refuses the module rather than normalizing a patch as a whole record.
pub const NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1: &str = "update-records-v1";
/// Required by a module that declares a derived property union, so a runtime that predates them
/// rejects the module rather than misreading the declaration.
pub const NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1: &str = "property-unions-v1";
/// Required by a module that calls an update intrinsic, so a runtime that predates them rejects
/// the module rather than failing on an unknown node.
pub const NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1: &str = "update-intrinsics-v1";
/// Required by a module that binds an action handler, so a runtime that predates them refuses the
/// module by name rather than failing on an unknown node.
pub const NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1: &str = "action-handlers-v1";

/// A module carrying a function type, a function referenced as a value, or a call of a
/// function-typed value by name, which a runtime that predates function values cannot run.
pub const NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1: &str = "function-values-v1";

/// Required by a module that iterates a range, so a runtime that predates ranges refuses the module
/// by name rather than failing on an unknown node.
pub const NX_IR_REQUIRED_FEATURE_RANGES_V1: &str = "ranges-v1";

/// Required by a module holding a `for` or `forRange` node with a key, the trailing node a runtime
/// that keeps rows by key evaluates, so a runtime that predates keys refuses the module by name.
pub const NX_IR_REQUIRED_FEATURE_KEYS_V1: &str = "keys-v1";

/// Required by a module holding a record declaration with a trailing key-field list, the fields of
/// the type's key clause, which a session keys realized items by, so a runtime that predates the
/// list refuses the module by name.
pub const NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1: &str = "record-keys-v1";

/// The feature a module lists when its nodes use a presence operator (`x?`, `x?.m`, `x ?? y`) or
/// a match arm carries the `{}` pattern, so a runtime that predates them refuses it by name.
pub const NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1: &str = "occurrence-v1";

/// Required by a module whose type table holds a function reference type, `<function ... />: R`,
/// so a runtime that predates the type refuses the module by name rather than by an unknown type
/// kind.
pub const NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1: &str = "function-reference-type-v1";

/// Required by a module whose type table holds a constrained type, or whose nodes hold a
/// constraint check or an interval pattern, so a runtime that predates value constraints refuses
/// the module by name rather than skipping its checks.
pub const NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1: &str = "constraints-v1";

/// Required by a module that declares an environment value, reads or provides one, or has
/// top-level provides, so a runtime that predates environment values refuses the module by name.
pub const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1: &str = "environment-v1";

/// Required as well by a module that holds a formula override, a bundle applied by an
/// `envProvide`, or an `envUpdate` with a base, so a runtime that evaluates every override where it
/// is written refuses the module by name rather than giving formulas the wrong values.
pub const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2: &str = "environment-v2";

/// Required as well by a module that holds an action handler whose body reads the environment,
/// flagged so that it captures the overrides of the provides around it, so a runtime that runs
/// every handler in its component's environment refuses the module by name.
pub const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3: &str = "environment-v3";

/// Required as well by a module that holds an `envContent` node, a markup formula run where its
/// value is placed, so a runtime that computes every markup node where it is written refuses the
/// module by name.
pub const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4: &str = "environment-v4";

/// Required by a module whose templates section sets a mark, *scalar* or *alias*, on a value or
/// items hole, so a runtime that predates the marks refuses the module by name rather than
/// refusing the section's non-zero `extra` cells as malformed.
pub const NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1: &str = "template-marks-v1";

/// The kind numbers of schema 5. A number, once assigned, is never reused for anything else.
pub mod kinds {
    /// Node kinds: the first element of every `nodes` entry.
    pub mod node {
        /// Retired with schema 5: the language has no null value. The number stays assigned so
        /// no later kind reuses it, and a schema-5 emitter never writes it.
        pub const NULL: i64 = 0;
        pub const BOOL: i64 = 1;
        pub const STRING: i64 = 2;
        pub const NUMBER: i64 = 3;
        pub const SLOT: i64 = 4;
        pub const REFERENCE: i64 = 5;
        pub const BINARY: i64 = 6;
        pub const UNARY: i64 = 7;
        pub const CALL: i64 = 8;
        pub const INTRINSIC: i64 = 9;
        pub const IF: i64 = 10;
        pub const IF_IS: i64 = 11;
        pub const ARRAY: i64 = 12;
        pub const FOR: i64 = 13;
        pub const MEMBER: i64 = 14;
        pub const RECORD: i64 = 15;
        pub const UNION_CASE: i64 = 16;
        pub const ELEMENT: i64 = 17;
        pub const COMPONENT: i64 = 18;
        pub const ACTION_HANDLER: i64 = 19;
        pub const TEXT: i64 = 20;
        pub const NAMED_CALL: i64 = 21;
        pub const FOR_RANGE: i64 = 22;
        /// `x?`: `[23, operand]`.
        pub const EXISTS: i64 = 23;
        /// `x?.m`: `[24, receiver, member]`.
        pub const OPTIONAL_MEMBER: i64 = 24;
        /// `x ?? y`: `[25, left, right]`.
        pub const COALESCE: i64 = 25;
        pub const STANDARD_COLOR: i64 = 27;
        pub const STANDARD_MATH: i64 = 26;
        /// A runtime constraint check, `[28, operand, type, site]`: yields the operand when the
        /// constrained type's interval admits it, item by item over a sequence, and fails
        /// `nx-ir-constraint` otherwise.
        pub const CHECK: i64 = 28;
        /// A numeric pattern in an `ifIs` arm's pattern list, `[29, type]`: matches a scrutinee
        /// in the constrained type's interval. Appears nowhere else.
        pub const INTERVAL: i64 = 29;
        /// An environment read, `[30, ref]`: the value the environment gives the `environment`
        /// declaration the reference names.
        pub const ENV_READ: i64 = 30;
        /// A `provide` block, `[31, overrides, body]`: each override is `[ref, path, value]`,
        /// evaluated outside the block, and the body is evaluated inside them.
        pub const ENV_PROVIDE: i64 = 31;
        /// An `env.Update` bundle, `[32, overrides]`: the overrides, evaluated, as one value.
        pub const ENV_UPDATE: i64 = 32;
        /// A markup formula, `[33, body]`: the `element` or `component` body, captured where it is
        /// written with the locals it reads, and run in the environment of the place its value
        /// ends up in.
        pub const ENV_CONTENT: i64 = 33;

        pub const NAMES: &[(i64, &str)] = &[
            (BOOL, "bool"),
            (STRING, "string"),
            (NUMBER, "number"),
            (SLOT, "slot"),
            (REFERENCE, "reference"),
            (BINARY, "binary"),
            (UNARY, "unary"),
            (CALL, "call"),
            (INTRINSIC, "intrinsic"),
            (IF, "if"),
            (IF_IS, "ifIs"),
            (ARRAY, "array"),
            (FOR, "for"),
            (MEMBER, "member"),
            (RECORD, "record"),
            (UNION_CASE, "unionCase"),
            (ELEMENT, "element"),
            (COMPONENT, "component"),
            (ACTION_HANDLER, "actionHandler"),
            (TEXT, "text"),
            (NAMED_CALL, "namedCall"),
            (FOR_RANGE, "forRange"),
            (EXISTS, "exists"),
            (OPTIONAL_MEMBER, "optionalMember"),
            (COALESCE, "coalesce"),
            (STANDARD_COLOR, "standardColor"),
            (STANDARD_MATH, "standardMath"),
            (CHECK, "check"),
            (INTERVAL, "interval"),
            (ENV_READ, "envRead"),
            (ENV_PROVIDE, "envProvide"),
            (ENV_UPDATE, "envUpdate"),
            (ENV_CONTENT, "envContent"),
        ];
    }

    /// Type kinds: the first element of every `types` entry.
    pub mod ty {
        pub const PRIMITIVE: i64 = 0;
        pub const NOMINAL: i64 = 1;
        /// Retired with schema 5, replaced by `SEQ`. The number stays assigned and is never
        /// emitted; a schema-5 reader reports an entry of this kind as malformed.
        pub const ARRAY: i64 = 2;
        /// Retired with schema 5, replaced by `SEQ`; see `ARRAY`.
        pub const NULLABLE: i64 = 3;
        pub const FUNCTION: i64 = 4;
        /// An exactly-one item type under an occurrence: `[5, item, occurrence]`, where the
        /// occurrence cell is `OCCURRENCE_EMPTY | OCCURRENCE_MANY` bits — `1` for `?`, `2` for
        /// `+`, `3` for `*`.
        pub const SEQ: i64 = 5;
        /// A function type whose parameters are not stated, `<function ... />: R`: `[6, result]`.
        /// A function of any parameters whose result satisfies the result type satisfies it.
        pub const ANY_FUNCTION: i64 = 6;
        /// A numeric primitive narrowed to an interval: `[7, base, low, high, flags]`. `base` is
        /// an unconstrained primitive type entry; `low` and `high` index the constant table, or
        /// are `-1` for an open end; `flags` marks an exclusive end. An integer base's ends are
        /// always inclusive.
        pub const CONSTRAINED: i64 = 7;
        /// Bit 0 of a `CONSTRAINED` type's flags cell: the low end is excluded.
        pub const CONSTRAINED_LOW_EXCLUSIVE: i64 = 1;
        /// Bit 1 of a `CONSTRAINED` type's flags cell: the high end is excluded.
        pub const CONSTRAINED_HIGH_EXCLUSIVE: i64 = 2;

        /// Bit 0 of a function type parameter's flags cell: the parameter takes body content.
        pub const FUNCTION_PARAM_CONTENT: i64 = 1;
        /// Bit 1 of a function type parameter's flags cell: the parameter is optional (`p?:T`).
        pub const FUNCTION_PARAM_OPTIONAL: i64 = 2;

        /// Bit 0 of a `SEQ` type's occurrence cell: the type admits no value.
        pub const OCCURRENCE_EMPTY: i64 = 1;
        /// Bit 1 of a `SEQ` type's occurrence cell: the type admits more than one value.
        pub const OCCURRENCE_MANY: i64 = 2;

        pub const NAMES: &[(i64, &str)] = &[
            (PRIMITIVE, "primitive"),
            (NOMINAL, "nominal"),
            (FUNCTION, "function"),
            (SEQ, "seq"),
            (ANY_FUNCTION, "anyFunction"),
            (CONSTRAINED, "constrained"),
        ];

        /// How many values a `SEQ` type admits: the two bits of its occurrence cell.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct Occurrence {
            /// The type admits no value: `?` or `*`.
            pub may_be_empty: bool,
            /// The type admits more than one value: `+` or `*`.
            pub may_be_many: bool,
        }

        impl Occurrence {
            /// The suffix that spells this occurrence: `"?"`, `"+"` or `"*"`.
            pub fn suffix(self) -> &'static str {
                match (self.may_be_empty, self.may_be_many) {
                    (false, false) => "",
                    (true, false) => "?",
                    (false, true) => "+",
                    (true, true) => "*",
                }
            }
        }

        impl std::fmt::Display for Occurrence {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.suffix())
            }
        }

        /// The occurrence cell of a `SEQ` type entry.
        pub fn occurrence_cell(may_be_empty: bool, may_be_many: bool) -> i64 {
            i64::from(may_be_empty) * OCCURRENCE_EMPTY + i64::from(may_be_many) * OCCURRENCE_MANY
        }

        /// The occurrence a `SEQ` type entry's cell encodes, or `None` for a cell no suffix
        /// spells (exactly one is never written as a `SEQ`).
        pub fn occurrence_from_cell(cell: i64) -> Option<Occurrence> {
            let occ = Occurrence {
                may_be_empty: cell & OCCURRENCE_EMPTY != 0,
                may_be_many: cell & OCCURRENCE_MANY != 0,
            };
            let spelled = occ.may_be_empty || occ.may_be_many;
            (cell & !(OCCURRENCE_EMPTY | OCCURRENCE_MANY) == 0 && spelled).then_some(occ)
        }
    }

    /// Constant kinds: the first element of every `constants` entry.
    pub mod constant {
        pub const INT: i64 = 0;
        pub const BIGINT: i64 = 1;
        pub const FLOAT: i64 = 2;

        pub const NAMES: &[(i64, &str)] = &[(INT, "int"), (BIGINT, "bigint"), (FLOAT, "float")];
    }

    /// Declaration kinds: the first element of every `declarations` entry.
    pub mod declaration {
        pub const FUNCTION: i64 = 0;
        pub const VALUE: i64 = 1;
        pub const RECORD: i64 = 2;
        pub const COMPONENT: i64 = 3;
        pub const UNION: i64 = 4;
        pub const TYPE_ALIAS: i64 = 5;
        /// An environment value, `[6, name, default, type]`. The name is `env.` and the value's
        /// name, so it never collides with a `let` value of the same name.
        pub const ENVIRONMENT: i64 = 6;
        /// The module's top-level provides, `[7, name, provides]`, at most one per module and
        /// named `$provides`. Each provide is `[target, path, value]`: an optional reference to an
        /// `environment` declaration, absent for a bundle, a list of field names, and a node.
        pub const PROVIDES: i64 = 7;

        /// Bit 0 of a function declaration's result flags: the result type, declared or inferred,
        /// is a standalone `T?`, so an entry call returns an empty result to the host as `null`.
        pub const RESULT_OPTIONAL: i64 = 1;

        pub const NAMES: &[(i64, &str)] = &[
            (FUNCTION, "function"),
            (VALUE, "value"),
            (RECORD, "record"),
            (COMPONENT, "component"),
            (UNION, "union"),
            (TYPE_ALIAS, "typeAlias"),
            (ENVIRONMENT, "environment"),
            (PROVIDES, "provides"),
        ];
    }

    /// Binary operators: the second element of a `binary` node.
    pub mod binary {
        pub const ADD: i64 = 0;
        pub const SUB: i64 = 1;
        pub const MUL: i64 = 2;
        pub const DIV: i64 = 3;
        pub const IDIV: i64 = 4;
        pub const MOD: i64 = 5;
        pub const IMOD: i64 = 6;
        pub const CONCAT: i64 = 7;
        pub const EQ: i64 = 8;
        pub const NE: i64 = 9;
        pub const LT: i64 = 10;
        pub const LE: i64 = 11;
        pub const GT: i64 = 12;
        pub const GE: i64 = 13;
        pub const AND: i64 = 14;
        pub const OR: i64 = 15;
        pub const FADD32: i64 = 16;
        pub const FSUB32: i64 = 17;
        pub const FMUL32: i64 = 18;
        pub const FDIV32: i64 = 19;

        pub const NAMES: &[(i64, &str)] = &[
            (ADD, "add"),
            (SUB, "sub"),
            (MUL, "mul"),
            (DIV, "div"),
            (IDIV, "idiv"),
            (MOD, "mod"),
            (IMOD, "imod"),
            (CONCAT, "concat"),
            (EQ, "eq"),
            (NE, "ne"),
            (LT, "lt"),
            (LE, "le"),
            (GT, "gt"),
            (GE, "ge"),
            (AND, "and"),
            (OR, "or"),
            (FADD32, "fadd32"),
            (FSUB32, "fsub32"),
            (FMUL32, "fmul32"),
            (FDIV32, "fdiv32"),
        ];
    }

    /// Unary operators: the second element of a `unary` node.
    pub mod unary {
        pub const NEG: i64 = 0;
        pub const NOT: i64 = 1;

        pub const NAMES: &[(i64, &str)] = &[(NEG, "neg"), (NOT, "not")];
    }

    /// Closed numerical operation IDs: the second cell of a `standardMath` node.
    pub mod standard_math {
        pub const ARITIES: &[u32] = &[
            1, 1, 1, 1, 1, 1, 2, 1, 2, 1, 1, 2, 2, 3, 1, 1, 1, 1, 1, 1, 1, 3,
        ];
        pub const NAMES: &[(i64, &str)] = &[
            (0, "sin"),
            (1, "cos"),
            (2, "tan"),
            (3, "asin"),
            (4, "acos"),
            (5, "atan"),
            (6, "atan2"),
            (7, "sqrt"),
            (8, "hypot"),
            (9, "abs"),
            (10, "sign"),
            (11, "min"),
            (12, "max"),
            (13, "clamp"),
            (14, "floor"),
            (15, "ceil"),
            (16, "round"),
            (17, "roundTiesToEven"),
            (18, "trunc"),
            (19, "degreesToRadians"),
            (20, "radiansToDegrees"),
            (21, "lerp"),
        ];
    }

    /// Update intrinsics: the second element of an `intrinsic` node.
    pub mod intrinsic {
        pub const APPLY: i64 = 0;
        pub const MERGE: i64 = 1;
        pub const DIFF: i64 = 2;
        pub const CHANGED: i64 = 3;

        pub const NAMES: &[(i64, &str)] = &[
            (APPLY, "apply"),
            (MERGE, "merge"),
            (DIFF, "diff"),
            (CHANGED, "changed"),
        ];
    }

    /// Field flags: bits of the last element of a field entry.
    pub mod field {
        pub const CONTENT: i64 = 1;
        pub const REQUIRED: i64 = 2;
    }

    /// Component flags: bits of the last element of a component declaration.
    pub mod component {
        pub const ABSTRACT: i64 = 1;
        pub const EXTERNAL: i64 = 2;
    }

    /// The templates section: hole kinds, the handler bit of a field reference and the flag of a
    /// conditional default hole.
    pub mod template {
        /// A hole that fills one field.
        pub const VALUE: u32 = 0;
        /// A hole that puts zero or more items into a content list.
        pub const ITEMS: u32 = 1;
        /// A hole that computes the default of a field the construction leaves out.
        pub const DEFAULT: u32 = 2;
        /// A hole that applies a `$spread` binding bag.
        pub const SPREAD: u32 = 3;

        /// Bit 30 of a field reference on a component node: the reference indexes the
        /// declaration's emit list, so the property is a handler.
        pub const HANDLER_FIELD: u32 = 1 << 30;
        /// Bit 31 of a field reference, which is never set; `0xFFFFFFFF` stays `none`.
        pub const RESERVED_FIELD_BIT: u32 = 1 << 31;

        /// Bit 0 of a default hole's `extra` cell: the default applies only when no spread on the
        /// node set the field.
        pub const CONDITIONAL: u32 = 1;

        /// Bit 0 of a value or items hole's `extra` cell, the *scalar* mark: the hole's value is
        /// one scalar and never placed content (`template-marks-v1`).
        pub const SCALAR: u32 = 1;
        /// Bit 1 of a value hole's `extra` cell, the *alias* mark: the hole is a bare read whose
        /// source's declared type is the prop's declared type (`template-marks-v1`).
        pub const ALIAS: u32 = 2;
        /// Every mark a value or items hole may carry.
        pub const MARKS: u32 = SCALAR | ALIAS;

        pub const NAMES: &[(i64, &str)] = &[
            (VALUE as i64, "value"),
            (ITEMS as i64, "items"),
            (DEFAULT as i64, "default"),
            (SPREAD as i64, "spread"),
        ];
    }

    /// The name a kind table gives a number, or `None` for a number it does not assign.
    pub fn name(table: &[(i64, &'static str)], kind: i64) -> Option<&'static str> {
        table
            .iter()
            .find(|(number, _)| *number == kind)
            .map(|(_, name)| *name)
    }
}

/// One operand of a table entry: an integer, a float constant's value, or a nested list.
///
/// Every table entry is a list whose first element is its kind; the layouts are in
/// `docs/nx-ir-format.md`. Keeping the operands untyped in Rust is deliberate: the artifact is
/// defined by the document, and this crate's readers walk the lists the same way the image's
/// layouts are written.
#[derive(Debug, Clone, PartialEq)]
pub enum IrItem {
    Int(i64),
    Float(f64),
    List(Vec<IrItem>),
}

impl IrItem {
    pub fn list(items: impl IntoIterator<Item = IrItem>) -> Self {
        Self::List(items.into_iter().collect())
    }

    pub fn ints(items: impl IntoIterator<Item = i64>) -> Self {
        Self::List(items.into_iter().map(IrItem::Int).collect())
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[IrItem]> {
        match self {
            Self::List(items) => Some(items),
            _ => None,
        }
    }
}

/// One NX IR artifact: one module and the tables that encode it.
#[derive(Debug, Clone, PartialEq)]
pub struct NxIrArtifact {
    pub schema_version: u32,
    pub runtime_abi: String,
    pub required_features: Vec<String>,
    /// Slot 0 is the artifact's own module; the rest are the modules it references directly.
    pub modules: Vec<NxIrModuleEntry>,
    /// Declaration indices of the module's top-level functions, in declaration order.
    pub function_entrypoints: Vec<u32>,
    /// Declaration indices of the module's top-level components, in declaration order.
    pub component_entrypoints: Vec<u32>,
    pub strings: Vec<String>,
    pub types: Vec<IrItem>,
    pub constants: Vec<IrItem>,
    pub nodes: Vec<IrItem>,
    pub declarations: Vec<IrItem>,
    pub debug: Option<NxIrDebug>,
    /// The templates section, which describes the constructions of the node table. The compiler
    /// always writes it; an image without it still opens.
    pub templates: Option<NxIrTemplates>,
}

/// One entry of the module table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxIrModuleEntry {
    pub identity: String,
    /// The version string the build was given for the module, or empty.
    pub version: String,
    /// A hash of the module's identity and source text.
    pub fingerprint: u64,
}

/// The optional debug section: spans parallel to the declaration list and node table, and the
/// module's source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxIrDebug {
    pub spans: NxIrDebugSpans,
    pub source: String,
}

/// Byte offsets into the source; `[-1, -1]` for a node written in another module's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxIrDebugSpans {
    pub declarations: Vec<[i64; 2]>,
    pub nodes: Vec<[i64; 2]>,
}

/// The templates section (`ir-templates`): one element shape per tag the module uses, and one
/// template per tree of constructions.
///
/// <para>A template describes the node table and copies nothing out of it: template nodes, static
/// entries and holes all name nodes by index. Every optional cell is `NONE` (`0xFFFFFFFF`) when
/// absent, as it is in the image. `docs/nx-ir-format.md` documents the layout and the rules the
/// reader checks.</para>
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NxIrTemplates {
    /// One shape per tag, in the order the tags are first used.
    pub shapes: Vec<NxIrElementShape>,
    /// Sorted by root node index.
    pub templates: Vec<NxIrTemplate>,
}

/// An element shape: a tag and the property names the module uses on it, in first-use order. An
/// element template node addresses a property by its index in `names`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxIrElementShape {
    /// String index of the tag.
    pub tag: u32,
    /// String indices of the property names.
    pub names: Vec<u32>,
}

/// One template: a tree of construction nodes and the frame its holes run in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxIrTemplate {
    /// The declaration whose frame the holes run in.
    pub declaration: u32,
    /// The union case whose fields' defaults hold the template, or `NONE`.
    pub case: u32,
    /// The `actionHandler` node whose body holds the template, or `NONE`.
    pub handler: u32,
    /// Template node `0`'s node.
    pub root: u32,
    /// In pre-order.
    pub nodes: Vec<NxIrTemplateNode>,
    pub statics: Vec<NxIrStaticEntry>,
    pub holes: Vec<NxIrHole>,
    /// Each spread hole's field references, indexed by the hole's `extra` cell.
    pub spread_fields: Vec<Vec<u32>>,
}

/// One construction node of a template: nine cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NxIrTemplateNode {
    pub node: u32,
    /// The element shape, present exactly on an element.
    pub shape: u32,
    /// The parent template node, `NONE` for the root.
    pub parent: u32,
    /// The parent's field holding this node, `NONE` for the root.
    pub field: u32,
    /// The content position, present only for a child in an element's content or a content
    /// list.
    pub position: u32,
    pub static_start: u32,
    pub static_count: u32,
    pub hole_start: u32,
    pub hole_count: u32,
}

/// A literal that is already the field's value: three cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NxIrStaticEntry {
    pub field: u32,
    pub position: u32,
    pub node: u32,
}

/// A hole: six cells. `kind` is one of [`kinds::template`]'s hole kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NxIrHole {
    pub kind: u32,
    pub tnode: u32,
    /// `NONE` for a spread hole.
    pub field: u32,
    /// A content position; a spread hole's property-list index.
    pub position: u32,
    /// `NONE` for the default of a linked declaration.
    pub node: u32,
    /// A default hole's flags, or a spread hole's index into the template's spread field lists.
    pub extra: u32,
}

/// What to emit from a program.
impl NxIrArtifact {
    /// The name of the declaration at `index`, if the entry is well formed.
    pub fn declaration_name(&self, index: u32) -> Option<&str> {
        let entry = self.declarations.get(index as usize)?.as_list()?;
        let name = entry.get(1)?.as_int()?;
        self.strings
            .get(usize::try_from(name).ok()?)
            .map(String::as_str)
    }
}

/// Property lists may lazily spread an intrinsic binding bag.
pub const NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1: &str = "conditional-properties-v1";
