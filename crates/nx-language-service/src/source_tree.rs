//! The source tree: every piece of one document as a typed node, with the declarations the nodes
//! refer to beside them.
//!
//! <para>Hover answers what one position is. A tool that renders or compares a whole document — the
//! NX visualizer, a change view, an outline — needs that answer for every piece of the source at
//! once, from the same analysis, so it does not issue a query per token or disagree with the editor
//! by running an analysis of its own. This is that answer.</para>
//!
//! <para>The walk follows the syntax tree, because coverage is a property of the source text and
//! the syntax tree is what keeps every token, comments included. Each construct is then matched to
//! the expression lowering recorded at the same span, which is where its type and the declaration
//! it reaches are read from — the same lookup hover makes, so the two agree. A construct with no
//! lowered counterpart (an import, a comment, a region that did not parse) is still a node; it
//! simply carries no type.</para>
//!
//! <para>The shape is unstable: it is published for the visualizer and the change view to build on,
//! and a later change commits to it.</para>

use crate::source_edit::SourceEditValue;
pub use suggestions::{
    SourcePreview, SourcePreviewKind, SourceSuggestion, SourceSuggestionGroup,
    SourceSuggestionGroupKind,
};

#[path = "suggestions.rs"]
mod suggestions;

#[cfg(test)]
pub(crate) fn relative_path_for_tests(from: &str, target: &str) -> String {
    suggestions::relative_path(from, target)
}
use crate::visualizers::{ProgramVisualizers, ResolvedVisualizer};
use crate::{
    is_unresolved_type, type_ref_display, DeclarationOrigin, DocumentScope, DocumentUri,
    DocumentVersion, EditorRange, LineIndex, ModuleAnalysis, NxIdentity, SnapshotError,
    WorkspaceDeclarations, WorkspaceSnapshot,
};
use nx_hir::{
    ast::Expr, Doc, ExprId, FunctionForm, Item, LocalDefinitionId, RecordField, RecordKind,
    UnionCaseDef, UnionCaseField, PROPS_VALUE_NAME,
};
use nx_program::{VisualizerAttribute, VisualizerChoice};
use nx_syntax::{parse_str, split_suffixed_literal, SyntaxKind, SyntaxNode};
use nx_types::{
    Construction, ConstructionTarget, Decimal, FieldPresence, SpreadField, SpreadSite, UnitLiteral,
    UnitMeaning,
};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use text_size::TextRange as ByteTextRange;

/// The source tree of one document: its nodes in source order and the declarations they refer
/// to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTree {
    /// Client URI.
    pub uri: DocumentUri,
    /// NX identity.
    pub identity: NxIdentity,
    /// Document version used for the result.
    pub version: Option<DocumentVersion>,
    /// Every piece of the document, in order of start offset, each parent before its children.
    pub nodes: Vec<SourceNode>,
    /// Each declaration a node refers to, listed once, from this module or any other.
    pub declarations: Vec<SourceDeclaration>,
    /// The host visualizer modules the request named that the snapshot does not hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_visualizer_modules: Vec<String>,
    /// The named values the document can reach that fit a suggestion key of the answer, when the
    /// request asked for suggestions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<SourceSuggestion>,
}

/// What a source-tree request asks for beyond the tree itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTreeOptions {
    /// Resolve the visualizer declarations that apply to the document's program, and attach each
    /// declaration's resolved visualizer to its table entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visualizers: Option<SourceTreeVisualizers>,
    /// List the named values the document can reach, and give each property and value
    /// declaration of the table the key that selects its suggestions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suggestions: bool,
}

/// The visualizer declarations a source-tree request asks to have resolved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTreeVisualizers {
    /// Also list loaded visualizer targets that the document does not reference directly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_unreferenced_declarations: bool,
    /// Further visualizer modules the host supplies, by module identity, applied after the
    /// program's own visualizer declarations in the order named.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
}

/// One piece of the source: a construct a reader recognizes, with the range it covers.
///
/// <para>Every token of the document belongs to exactly one node, the smallest whose range holds
/// it, and the only tokens a node owns directly are its role's punctuation and keywords and what
/// the node carries as `name`, `value` or `textType`.</para>
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceNode {
    /// What the construct is.
    pub role: SourceRole,
    /// The range the construct covers, children included.
    pub range: EditorRange,
    /// The index of the enclosing node; absent for a top-level node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    /// The node's path within the document, stable under edits elsewhere: the enclosing top-level
    /// declaration's name, then the names of the attributes, members, arms and slots on the way,
    /// and a position in brackets for an item of a sequence, of element content or of a branch.
    ///
    /// <para>A key is an identifier to compare for equality, not a path to split: an arm is named
    /// by its patterns or test as written and an import by its path, and either may hold a dot.
    /// The tree's structure is in `parent`.</para>
    pub key: String,
    /// The name the construct declares or names: a declaration's, a member's, an attribute's, an
    /// element's tag, a case, a referenced name, an accessed member, a loop binding, an import's
    /// alias, the case a literal's unit selects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the construct says as written: a literal, an operator's token, a type's spelling, a
    /// text run, a comment, an unparsed region, the alias of an imported name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// A statically known canonical color, formatted for a host swatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A validation failure for a statically recognized color constructor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_error: Option<String>,
    /// Whether the color in `color` is outside sRGB, so an sRGB screen shows it differently.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub color_outside_srgb: bool,
    /// The unit a number is written with: `%`, `px`, `s`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    /// How many of the number its type holds one `suffix` is: 1000 for `s` at a type in
    /// milliseconds, 0.01 for a percentage read as a fraction. At a union it is how many of the
    /// case's field. Absent when the suffix means nothing at its site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor: Option<SourceNumber>,
    /// The implicit case a literal is read as, `Length.px` for `120` where a `Length` is expected.
    /// A suffix may give the literal a meaning of its own at the case's field: `20px` there can be
    /// a case of another union, which `name` and `declaration` then say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implicit_case: Option<SourceImplicitCase>,
    /// The number type with units that is expected of an attribute's value, or of the items of its
    /// list, where no declaration that the tree refers to lists the property: at `env.radius.md`, in
    /// an `env.Update` and in the braces of a `with`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<SourcePlace>,
    /// The text type of a typed body, as `markdown` in `<Note:markdown>`, on the element and on
    /// each run of its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_type: Option<String>,
    /// The construct's type spelled in NX, wherever the type checker gave it one.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// The index in the declaration table of the declaration the construct refers to; for a
    /// declaration, its own entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declaration: Option<u32>,
    /// The properties a spread always sets, in the order of its operand's fields. A property that a
    /// later entry of the element always sets is in neither list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<String>,
    /// The properties a spread sets for some values of its operand: those that an update record
    /// holds, or all of them when the operand may be empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub may_set: Vec<String>,
    /// The properties a spread would always set, had a later entry of the element not set them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overridden: Vec<String>,
    /// Variations that matter to a renderer and not to the role.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<SourceFlag>,
}

/// What a node is: a construct a reader recognizes rather than a grammar production.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceRole {
    /// An import statement.
    Import,
    /// A `let`, `type`, `action`, `component`, `visualizer` or function declaration, with its name;
    /// a `visualizer` declaration's name is its target as written.
    Declaration,
    /// A parameter of a function or a property of a component.
    Parameter,
    /// A `state` field of a component.
    StateField,
    /// A field of a record, an action, a union case or an inline emitted action.
    Field,
    /// A case of a union.
    UnionCase,
    /// An entry of a component's `emits`.
    Emit,
    /// A record's key clause, with a reference to each field it names, keyed `$key`.
    KeyClause,
    /// The `units` clause of an alias or a union case, with its text, keyed `$units`.
    Units,
    /// A type written in the source, with the type spelled in NX.
    TypeReference,
    /// An element construction, with the declaration of its kind when it resolves.
    Element,
    /// A `name=value` attribute, or the run of element content bound to a content property.
    Attribute,
    /// A spread in a property list, `...look`, with its operand and the names of the properties it
    /// sets, keyed `$spread[0]` by its position among the element's spreads.
    Spread,
    /// A run of element text.
    Text,
    /// An `@{…}` inside text.
    Embed,
    /// A string, number or boolean, with its value as written. A number with a unit also has its
    /// suffix and factor and, at a union, the case the unit selects and the union's declaration.
    Literal,
    /// `{}`.
    Empty,
    /// A union case, written bare or qualified, with the case name and the union's declaration.
    Case,
    /// A name that refers to a declaration, a parameter, a state field or a local binding.
    Reference,
    /// A member access, with the member name and the object as its child.
    Member,
    /// A prefix, binary or postfix operator, with its token as written and its operands.
    Operator,
    /// A call, with the callee and the arguments as children.
    Call,
    /// A braced list of values, with its items as children.
    Sequence,
    /// An `if`, with its test and branches, or its arms, as children.
    Condition,
    /// An `is` expression, with the scrutinee and its arms.
    Match,
    /// One arm of an `is` expression or of a condition list, with its patterns or test and its
    /// result.
    MatchArm,
    /// A `for`, with its bindings, its iterable, its key when it writes one, and its body.
    Loop,
    /// A name a `for` binds: its item or its index.
    Binding,
    /// A `provide` block, with its `env.` overrides as attributes and its body.
    Provide,
    /// A comment, with its text.
    Comment,
    /// A `///` doc comment, with its text.
    DocComment,
    /// A region the parser could not read.
    Unparsed,
}

/// A variation of a construct that matters to a renderer and not to its role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceFlag {
    /// The value is written in braces, as `{true}`.
    Braced,
    /// The value is written in parentheses.
    Parenthesized,
    /// The attribute is element content bound to a content property, or the member is one.
    Content,
    /// The attribute binds a handler for an emitted action.
    Handler,
    /// The element is an update of the enclosing component's state.
    StateUpdate,
    /// The property is inherited from a base.
    Inherited,
    /// The member carries the `?` mark, or the member access is `?.`.
    Optional,
    /// The element's body is raw text.
    Raw,
    /// The declaration is `abstract`.
    Abstract,
    /// The component is `external`.
    External,
    /// The union's case is `implicit`: a plain value at the union is read as it.
    Implicit,
    /// The declaration is `export`.
    Export,
    /// The declaration is `private`.
    Private,
    /// The declaration is a `visualizer` declaration, named by its target.
    Visualizer,
    /// The element is written by position, as `(10, 20)` or `rotate(45)`, or the attribute is one of
    /// its values.
    Positional,
}

/// One declaration a node refers to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDeclaration {
    /// The identity of the declaring module.
    pub module: String,
    /// The declared name.
    pub name: String,
    /// What is declared.
    pub kind: SourceDeclarationKind,
    /// The whole declaration, when this document declares it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<EditorRange>,
    /// The doc comment, rendered as hover renders it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// A record's, action's, component's or function's properties in declaration order,
    /// inherited ones first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<SourceProperty>,
    /// A component's state fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub state: Vec<SourceProperty>,
    /// The table indices of the declaration's bases, nearest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bases: Vec<u32>,
    /// Present and `true` only for a record that can be constructed by position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positional: Option<bool>,
    /// A union's cases.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<SourceCase>,
    /// The type an alias names, or a value's type, spelled in NX.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
    /// The range of a value declaration's value, when this document declares it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_range: Option<EditorRange>,
    /// How a viewer presents the declaration, resolved from every visualizer declaration that
    /// applies to it; present only when the request asked for visualizers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visualizer: Option<SourceVisualizer>,
    /// The interval an alias's or a value's constrained type admits, through aliases too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<SourceBounds>,
    /// The units an alias's or a value's numeric type declares, through aliases too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<SourceUnit>,
    /// Present and `true` only where those units are optional, so that a plain number may be written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units_optional: Option<bool>,
    /// For a parameterless `let` this document declares, the key of the suggestions that fit its
    /// value; present only when the request asked for suggestions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion_key: Option<String>,
}

/// A unit a numeric type or a union case takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceUnit {
    /// The suffix: `%` or letters.
    pub name: String,
    /// How many of the number the type holds one of the unit is.
    pub factor: SourceNumber,
}

/// The interval a constrained numeric type admits. An integer's exclusive ends are given as the
/// inclusive ends next to them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceBounds {
    /// The low end, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<SourceNumber>,
    /// The high end, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<SourceNumber>,
    /// Present and `true` only when the low end is excluded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_exclusive: Option<bool>,
    /// Present and `true` only when the high end is excluded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_exclusive: Option<bool>,
}

/// A declaration's resolved visualizer.
///
/// <para>For a record, an action or a component it holds the title, the id and where it reads, the
/// icon and every property once, with its format; for an alias of a primitive type, the
/// format.</para>
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceVisualizer {
    /// The property whose value is the element's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The property whose value identifies the element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// `start` or `end`: where the element's id reads, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_position: Option<String>,
    /// The name of the Lucide icon that marks the element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The name the element's kind reads by, set by a visualizer declaration of that kind itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whether an element value reads its set properties on its field's line, when the visualizer
    /// says; otherwise a viewer decides by the value's size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline: Option<bool>,
    /// Whether an element starts collapsed to its line and opens while it is selected, when the
    /// visualizer says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed: Option<bool>,
    /// Optional rendered presentation, supplied by a host implementation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<SourcePreviewVisualizer>,
    /// Every property, those the visualizer names first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<SourcePropertyVisualizer>,
    /// How an alias's string values are shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// How an alias's values are edited: its resolved editor hints that fit its type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor: Option<SourceEditorHints>,
    /// The cases of a union a `CaseVisualizer` gives a description, in the union's case order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<SourceCaseVisualizer>,
}

/// How one case of a union reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCaseVisualizer {
    /// The case's name.
    pub name: String,
    /// A few words that say what the case means where its name does not.
    pub description: String,
}

/// The library's requested renderer; implementation availability is a host decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePreviewVisualizer {
    pub renderer: String,
}

/// How one property of a declaration reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcePropertyVisualizer {
    /// The property's name.
    pub name: String,
    /// The name a viewer shows for the property.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How the property's string value is shown: from its property visualizer, or else from the
    /// visualizer of the alias its type names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// How the property's value is edited: its resolved editor hints that fit its type, each from
    /// its property visualizer, or else from the visualizer of the alias its type names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor: Option<SourceEditorHints>,
}

/// The editor hints that apply to a value, each present only when set. A hint changes how a viewer
/// edits the value, never what the value is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceEditorHints {
    /// The editor asked for: `field` or `dropdown`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The smallest number the editor offers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<SourceNumber>,
    /// The largest number the editor offers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<SourceNumber>,
    /// How far one step moves a number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<SourceNumber>,
    /// Whether a string's field takes line breaks; present only when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiline: Option<bool>,
    /// Text shown in an empty field, never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The values offered to pick, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<SourceChoice>,
}

/// A value an editor offers to pick: the value, typed as `setValue` takes it, and its label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceChoice {
    /// The value picking the choice writes: a number or a string.
    pub value: SourceEditValue,
    /// The name the choice reads by, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A number in the source tree's JSON, compared by its bits so the tree stays `Eq`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceNumber(pub f64);

impl PartialEq for SourceNumber {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for SourceNumber {}

/// The kinds of declaration the table describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceDeclarationKind {
    /// `type Name = { … }`.
    Record,
    /// `action Name = { … }`.
    Action,
    /// `type Name = a | b`.
    Union,
    /// `type Name = Type`.
    Alias,
    /// `component <Name … />`.
    Component,
    /// `let name(…)` or `let <Name … />`.
    Function,
    /// `let name = …`.
    Value,
}

/// One property of a declaration, or one field of a union case or of a component's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceProperty {
    /// The property's name.
    pub name: String,
    /// The declared type spelled in NX.
    #[serde(rename = "type")]
    pub ty: String,
    /// The source text of the default, when the property has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The doc comment, rendered as hover renders it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// The property's position, from 0, in a construction by position; absent when it has none, as
    /// an inherited property doesn't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    /// `optional`, `content` and `inherited`, where they apply.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<SourceFlag>,
    /// The interval the property's constrained type admits, or its item type's for a sequence or
    /// an optional; absent when the type is not constrained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<SourceBounds>,
    /// The units the property's numeric type declares, or its item type's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<SourceUnit>,
    /// Present and `true` only where those units are optional, so that a plain number may be written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units_optional: Option<bool>,
    /// The key of the suggestions that fit the property; present only when the request asked for
    /// suggestions and the type has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion_key: Option<String>,
}

/// The number type with units that a value is expected to have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcePlace {
    /// The type spelled in NX.
    #[serde(rename = "type")]
    pub ty: String,
    /// The bounds of the type's constraint, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<SourceBounds>,
    /// The type's units.
    pub units: Vec<SourceUnit>,
    /// Present and `true` only where those units are optional, so that a plain number may be written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units_optional: Option<bool>,
}

/// The implicit case a plain value is read as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImplicitCase {
    /// The case's name.
    pub name: String,
    /// The index in the declaration table of the case's union.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declaration: Option<u32>,
}

/// One case of a union.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCase {
    /// The case's name.
    pub name: String,
    /// The doc comment, rendered as hover renders it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// Present and `true` only for a case that can be constructed by position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positional: Option<bool>,
    /// The case's payload fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<SourceProperty>,
    /// The units that select the case, each giving a number for its one field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<SourceUnit>,
    /// For the union's implicit case, the field a plain value fills, which may be inherited. The
    /// suffixes its type takes are read at the union too, unless one of the cases lists them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implicit: Option<SourceProperty>,
}

impl SourceNode {
    /// The number a numeric literal stands for at its site: 1500 for `1.5s` in milliseconds.
    fn number(&self) -> Option<f64> {
        let text = self.value.as_deref()?;
        let Some(suffix) = &self.suffix else {
            return text.parse().ok();
        };
        let number = text.strip_suffix(suffix.as_str())?;
        let factor = Decimal::parse(&self.factor?.0.to_string())?;
        Some(Decimal::parse(number)?.times(&factor).to_f64())
    }
}

impl WorkspaceSnapshot {
    /// Returns every piece of the requested document as a typed node, and the declarations the
    /// nodes refer to.
    ///
    /// <para>The answer is read from the analysis hover and diagnostics read, so a node's type and
    /// declaration are what hover reports inside it. A document that does not fully parse still
    /// has a tree; what did not parse is an `unparsed` node.</para>
    pub fn source_tree(&self, uri: &DocumentUri) -> Result<SourceTree, SnapshotError> {
        self.source_tree_with_options(uri, &SourceTreeOptions::default())
    }

    /// Returns the source tree of the requested document, with what `options` asks for besides.
    ///
    /// <para>With `visualizers`, each declaration entry with a resolved visualizer carries it, and
    /// the table also lists each alias with a visualizer that types a listed property, so a reader
    /// needs no second query. Without it the answer is the plain source tree.</para>
    pub fn source_tree_with_options(
        &self,
        uri: &DocumentUri,
        options: &SourceTreeOptions,
    ) -> Result<SourceTree, SnapshotError> {
        let document = self
            .document(uri)
            .ok_or_else(|| SnapshotError::UnknownDocument(uri.to_string()))?;
        let identity = document.identity.as_str();
        let mut builder = TreeBuilder::new(
            document.source(),
            identity,
            self.document_scope(identity),
            self.module_analysis(uri),
        );
        if let Some(tree) = parse_str(document.source(), identity).tree {
            builder.module(tree.root());
        }
        let mut missing_visualizer_modules = Vec::new();
        if let Some(request) = &options.visualizers {
            let workspace = Arc::clone(&builder.scope.workspace);
            let visualizers = ProgramVisualizers::gather(
                &workspace,
                identity,
                |identity| self.has_identity(identity),
                self.build_context(),
                &request.modules,
            );
            if request.include_unreferenced_declarations {
                for target in visualizers.targets(&workspace) {
                    builder.entry(&target);
                }
            }
            builder.attach_visualizers(&visualizers);
            missing_visualizer_modules = visualizers.missing;
        }
        let suggestions = if options.suggestions {
            builder.attach_suggestions()
        } else {
            Vec::new()
        };
        let (mut nodes, declarations) = builder.finish();
        for at in 0..nodes.len() {
            let canonical = nodes[at]
                .declaration
                .and_then(|id| declarations.get(id as usize))
                .is_some_and(|declaration| {
                    matches!(
                        declaration.module.as_str(),
                        "@nx/color/color.nx" | "@nx/graphics/graphics.nx"
                    ) && declaration.name == "Color"
                });
            if !canonical || nodes[at].role != SourceRole::Element {
                continue;
            }
            // A `Color` element names its space as the union case: `<c.Color.oklch … />`.
            let Some(space) = nodes[at]
                .name
                .as_deref()
                .and_then(|name| name.rsplit_once('.'))
                .and_then(|(_, case)| nx_value::color::Space::from_case(case))
            else {
                continue;
            };
            let keys = space.keys();
            let mut channels = [0.0, 0.0, 0.0, 1.0];
            let mut seen = [false, false, false, true];
            for attribute in 0..nodes.len() {
                if nodes[attribute].parent != Some(at as u32)
                    || nodes[attribute].role != SourceRole::Attribute
                {
                    continue;
                }
                let Some(channel) = keys
                    .iter()
                    .position(|name| Some(*name) == nodes[attribute].name.as_deref())
                else {
                    continue;
                };
                let value = nodes
                    .iter()
                    .find(|node| {
                        node.parent == Some(attribute as u32) && node.role == SourceRole::Literal
                    })
                    .and_then(SourceNode::number);
                if let Some(value) = value {
                    channels[channel] = value;
                    seen[channel] = true;
                } else {
                    seen[channel] = false;
                }
            }
            if seen.iter().all(|seen| *seen) {
                set_swatch(&mut nodes[at], nx_value::color::make_in(space, channels));
            }
        }

        Ok(SourceTree {
            uri: document.uri.clone(),
            identity: document.identity.clone(),
            version: document.version,
            nodes,
            declarations,
            missing_visualizer_modules,
            suggestions,
        })
    }
}

/// Builds the node list and the declaration table of one document in one walk.
struct TreeBuilder<'a> {
    identity: &'a str,
    index: LineIndex<'a>,
    scope: DocumentScope,
    analysis: Option<ModuleAnalysis>,
    /// The first expression lowering recorded at each span, in arena order: the one hover's
    /// innermost-expression search settles on when several share a span.
    exprs: FxHashMap<ByteTextRange, ExprId>,
    /// The identifier expressions that name a parameter, a `state` field or a local binding.
    locals: FxHashSet<ExprId>,
    /// What each spread sets, by its span.
    spreads: FxHashMap<ByteTextRange, SpreadSite>,
    /// The index of the item lowered from each top-level declaration, by the declaration's span.
    items: FxHashMap<ByteTextRange, usize>,
    nodes: Vec<SourceNode>,
    /// The key segment each node takes under its parent, joined into keys by `finish`.
    segments: Vec<String>,
    table: Vec<SourceDeclaration>,
    table_index: FxHashMap<DeclarationOrigin, u32>,
    /// The component whose declaration the walk is inside, whose own updates are state updates.
    component: Option<String>,
    /// The text type of the typed body the walk is inside.
    text_type: Option<String>,
    /// Whether the walk is inside a raw body.
    raw: bool,
    /// How many spreads of the element the walk is inside it has passed.
    spread_count: usize,
}

/// One child of a body or a braced list: an item, or a comment or unparsed region between items.
enum Part<'t> {
    Item(SyntaxNode<'t>),
    Trivia(SyntaxNode<'t>),
}

impl<'a> TreeBuilder<'a> {
    fn new(
        source: &'a str,
        identity: &'a str,
        scope: DocumentScope,
        analysis: Option<ModuleAnalysis>,
    ) -> Self {
        let mut exprs = FxHashMap::default();
        let mut locals = FxHashSet::default();
        let mut spreads = FxHashMap::default();
        let mut items = FxHashMap::default();
        if let Some(analysis) = &analysis {
            let module = analysis.lowered_module();
            for (id, _) in module.exprs().filter(|(id, _)| !module.is_implied(*id)) {
                if let Some(span) = module.known_expr_span(id).filter(|span| !span.is_empty()) {
                    exprs.entry(span).or_insert(id);
                }
            }
            for (item_index, item) in module.items().iter().enumerate() {
                items.entry(item.span()).or_insert(item_index);
            }
            if let Some(prepared) = analysis.artifact().prepared_module.as_deref() {
                locals = nx_hir::local_references(prepared);
            }
            spreads = (analysis.artifact().spreads.values())
                .map(|site| (site.span, site.clone()))
                .collect();
        }

        Self {
            identity,
            index: LineIndex::new(source),
            scope,
            analysis,
            exprs,
            locals,
            spreads,
            items,
            nodes: Vec::new(),
            segments: Vec::new(),
            table: Vec::new(),
            table_index: FxHashMap::default(),
            component: None,
            text_type: None,
            raw: false,
            spread_count: 0,
        }
    }

    // -----------------------------------------------------------------------------------------
    // Nodes and keys
    // -----------------------------------------------------------------------------------------

    fn push(
        &mut self,
        role: SourceRole,
        span: ByteTextRange,
        parent: Option<usize>,
        segment: impl Into<String>,
    ) -> usize {
        self.nodes.push(SourceNode {
            role,
            range: self.index.range_from_bytes(span),
            parent: parent.map(|parent| parent as u32),
            key: String::new(),
            name: None,
            value: None,
            color: None,
            color_error: None,
            color_outside_srgb: false,
            suffix: None,
            factor: None,
            implicit_case: None,
            place: None,
            text_type: None,
            ty: None,
            declaration: None,
            sets: Vec::new(),
            may_set: Vec::new(),
            overridden: Vec::new(),
            flags: Vec::new(),
        });
        self.segments.push(segment.into());
        self.nodes.len() - 1
    }

    /// Pushes a node for an expression, with the type and the flags its position gives it.
    fn push_expression(
        &mut self,
        role: SourceRole,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) -> usize {
        let index = self.push(role, node.span(), parent, segment);
        self.nodes[index].ty = self.type_at(node.span());
        if self.is_unlisted_value(parent) {
            self.nodes[index].place = self.unit_place(node.span());
        }
        self.nodes[index].flags.extend_from_slice(flags);
        index
    }

    /// Whether an expression under `parent` is the value of an attribute that no declaration lists as
    /// a property: one of an environment value, or in the braces of a `with`.
    fn is_unlisted_value(&self, parent: Option<usize>) -> bool {
        let Some(attribute) = parent
            .map(|parent| &self.nodes[parent])
            .filter(|node| node.role == SourceRole::Attribute)
        else {
            return false;
        };
        if (attribute.name.as_deref()).is_some_and(|name| name.contains('.')) {
            return true;
        }
        let mut owner = attribute.parent;
        while let Some(node) = owner.map(|owner| &self.nodes[owner as usize]) {
            match node.role {
                SourceRole::Condition | SourceRole::Match | SourceRole::MatchArm => {
                    owner = node.parent;
                }
                SourceRole::Element => return node.declaration.is_none(),
                _ => break,
            }
        }
        true
    }

    /// The number type with units that the value written at exactly `span` is expected to have.
    fn unit_place(&self, span: ByteTextRange) -> Option<SourcePlace> {
        let analysis = self.analysis.as_ref()?;
        let ty = analysis.unit_site(self.expr_at(span)?)?;
        let units = ty.units();
        Some(SourcePlace {
            ty: ty.to_string(),
            bounds: ty.constraint().map(|(_, interval)| source_bounds(interval)),
            units: (units.iter())
                .map(|unit| SourceUnit {
                    name: unit.name.to_string(),
                    factor: SourceNumber(unit.factor.to_f64()),
                })
                .collect(),
            units_optional: (!units.is_required()).then_some(true),
        })
    }

    /// Joins the segments into keys and returns the nodes and the table.
    ///
    /// <para>A comment and an unparsed region name nothing, so each is keyed by the sibling it
    /// precedes, which an edit elsewhere does not move. A key two nodes would share — two
    /// declarations of one name in a document that does not compile — takes a `#2`, `#3` suffix,
    /// so no two nodes share one.</para>
    fn finish(mut self) -> (Vec<SourceNode>, Vec<SourceDeclaration>) {
        let mut siblings: FxHashMap<Option<u32>, Vec<usize>> = FxHashMap::default();
        for (index, node) in self.nodes.iter().enumerate() {
            siblings.entry(node.parent).or_default().push(index);
        }
        for children in siblings.values() {
            let mut pending: Vec<usize> = Vec::new();
            for &child in children.iter().chain(std::iter::once(&usize::MAX)) {
                let anchor = match self.nodes.get(child) {
                    Some(node) if is_anonymous(node.role) => {
                        pending.push(child);
                        continue;
                    }
                    Some(_) => self.segments[child].clone(),
                    None => "end".to_string(),
                };
                let mut counts: FxHashMap<SourceRole, usize> = FxHashMap::default();
                for anonymous in pending.drain(..) {
                    let role = self.nodes[anonymous].role;
                    let count = counts.entry(role).or_default();
                    self.segments[anonymous] = format!("{anchor}:{}[{count}]", role_name(role));
                    *count += 1;
                }
            }
        }

        let mut taken = FxHashSet::default();
        for index in 0..self.nodes.len() {
            let segment = &self.segments[index];
            let key = match self.nodes[index].parent {
                None => segment.clone(),
                Some(parent) if segment.starts_with('[') => {
                    format!("{}{segment}", self.nodes[parent as usize].key)
                }
                Some(parent) => format!("{}.{segment}", self.nodes[parent as usize].key),
            };
            let mut unique = key.clone();
            let mut ordinal = 2;
            while !taken.insert(unique.clone()) {
                unique = format!("{key}#{ordinal}");
                ordinal += 1;
            }
            self.nodes[index].key = unique;
        }

        (self.nodes, self.table)
    }

    // -----------------------------------------------------------------------------------------
    // Module, imports and declarations
    // -----------------------------------------------------------------------------------------

    fn module(&mut self, root: SyntaxNode<'_>) {
        // A document nothing of which parsed as a module is an error node at the root. Its
        // children are still read, so whatever did parse inside it keeps its nodes, and each run
        // of what did not is one unparsed region.
        let mut stray: Option<ByteTextRange> = None;
        for child in root.children_with_tokens() {
            if child.raw().is_missing() || child.span().is_empty() {
                continue;
            }
            let kind = child.kind();
            let error = child.raw().is_error();
            let declaration = matches!(
                kind,
                SyntaxKind::RECORD_DEFINITION
                    | SyntaxKind::ACTION_DEFINITION
                    | SyntaxKind::UNION_DEFINITION
                    | SyntaxKind::TYPE_DEFINITION
                    | SyntaxKind::VALUE_DEFINITION
                    | SyntaxKind::FUNCTION_DEFINITION
                    | SyntaxKind::COMPONENT_DEFINITION
                    | SyntaxKind::VISUALIZER_DEFINITION
            );
            let part = !error
                && (declaration
                    || kind.is_comment()
                    || matches!(kind, SyntaxKind::IMPORT_STATEMENT | SyntaxKind::ELEMENT));
            if !part && !(error && root.kind() != SyntaxKind::ERROR) {
                stray = Some(match stray {
                    Some(span) => span.cover(child.span()),
                    None => child.span(),
                });
                continue;
            }
            if let Some(span) = stray.take() {
                self.unparsed_span(span, None);
            }
            match kind {
                SyntaxKind::IMPORT_STATEMENT if !error => self.import(child),
                SyntaxKind::ELEMENT if !error => self.element(child, None, "root".to_string(), &[]),
                _ if declaration && !error => self.declaration(child),
                _ => {
                    self.trivia(child, None);
                }
            }
        }
        if let Some(span) = stray {
            self.unparsed_span(span, None);
        }
    }

    fn import(&mut self, node: SyntaxNode<'_>) {
        let path = descendant(node, SyntaxKind::LIBRARY_PATH);
        let segment = format!(
            "import {}",
            path.map(|path| path.text()).unwrap_or_default()
        );
        let index = self.push(SourceRole::Import, node.span(), None, segment);
        self.import_parts(node, index);
    }

    fn import_parts(&mut self, node: SyntaxNode<'_>, import: usize) {
        for (field, child) in fields(node) {
            if self.trivia(child, Some(import)) || !child.raw().is_named() {
                continue;
            }
            match (field, child.kind()) {
                // A path or a name the parser invented to recover is not written.
                (_, SyntaxKind::LIBRARY_PATH | SyntaxKind::SELECTIVE_IMPORT)
                    if child.span().is_empty() => {}
                (_, SyntaxKind::LIBRARY_PATH) => {
                    let literal =
                        self.push(SourceRole::Literal, child.span(), Some(import), "path");
                    self.nodes[literal].value = Some(child.text().to_string());
                    self.nested_trivia(child, literal);
                }
                (Some("alias"), _) => self.nodes[import].name = Some(child.text().to_string()),
                (_, SyntaxKind::SELECTIVE_IMPORT) => {
                    let name = field_text(child, "name").unwrap_or_default();
                    let alias = child.child_by_field("alias").map(spell);
                    let reference =
                        self.push(SourceRole::Reference, child.span(), Some(import), &*name);
                    let visible = alias.as_deref().unwrap_or(&name);
                    self.nodes[reference].declaration = self.visible_declaration(visible);
                    self.nodes[reference].name = Some(name);
                    self.nodes[reference].value = alias;
                    self.nested_trivia(child, reference);
                }
                _ => self.import_parts(child, import),
            }
        }
    }

    fn declaration(&mut self, node: SyntaxNode<'_>) {
        if node.kind() == SyntaxKind::VISUALIZER_DEFINITION {
            self.visualizer_declaration(node);
            return;
        }
        let name_node = node.child_by_field("name").or_else(|| {
            node.child_by_field("signature")
                .and_then(|signature| signature.child_by_field("name"))
        });
        let name = name_node.map(spell).unwrap_or_default();
        let index = self.push(SourceRole::Declaration, node.span(), None, &*name);

        let mut flags = Vec::new();
        if let Some(visibility) = node.child_by_field("visibility") {
            flags.push(match visibility.text() {
                "private" => SourceFlag::Private,
                _ => SourceFlag::Export,
            });
        }
        if node.child_by_field("abstract").is_some() {
            flags.push(SourceFlag::Abstract);
        }
        if node.child_by_field("external").is_some() {
            flags.push(SourceFlag::External);
        }
        self.nodes[index].flags = flags;
        self.nodes[index].declaration = self.items.get(&node.span()).copied().and_then(|item| {
            let origin = (
                self.identity.to_string(),
                LocalDefinitionId::new(item as u32),
            );
            self.entry(&origin)
        });
        self.nodes[index].name = written(name.clone());

        let member = match node.kind() {
            SyntaxKind::RECORD_DEFINITION
            | SyntaxKind::ACTION_DEFINITION
            | SyntaxKind::UNION_DEFINITION => SourceRole::Field,
            _ => SourceRole::Parameter,
        };
        let enclosing = match node.kind() {
            SyntaxKind::COMPONENT_DEFINITION => self.component.replace(name),
            _ => self.component.take(),
        };
        self.declaration_parts(node, index, member);
        self.component = enclosing;
    }

    /// A `visualizer Target = Value` declaration: named by its target as written, keyed apart from
    /// the target's own declaration, and referring to the target's entry.
    fn visualizer_declaration(&mut self, node: SyntaxNode<'_>) {
        let target = node.child_by_field("target").map(spell).unwrap_or_default();
        let index = self.push(
            SourceRole::Declaration,
            node.span(),
            None,
            format!("visualizer {target}"),
        );
        self.nodes[index].flags.push(SourceFlag::Visualizer);
        if let Some(visibility) = node.child_by_field("visibility") {
            self.unparsed(visibility, Some(index));
        }
        self.nodes[index].declaration = self
            .visible_declaration(&target)
            .or_else(|| self.type_declaration(&target));
        self.nodes[index].name = written(target);
        let enclosing = self.component.take();
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            if field == Some("value") {
                self.expression(child, Some(index), "value".to_string(), &[]);
            }
        }
        self.component = enclosing;
    }

    /// The members, types and values of a declaration, read through the wrappers that group them
    /// (a component's signature and body, its `emits` and `state`, a union's case list).
    fn declaration_parts(&mut self, node: SyntaxNode<'_>, owner: usize, member: SourceRole) {
        for (field, child) in fields(node) {
            if self.trivia(child, Some(owner)) || !child.raw().is_named() {
                continue;
            }
            match (field, child.kind()) {
                (Some("name" | "visibility"), _) => {}
                (_, SyntaxKind::PROPERTY_DEFINITION) => self.member(child, owner, member),
                (_, SyntaxKind::UNION_CASE) => self.union_case(child, owner),
                (_, SyntaxKind::EMIT_DEFINITION) => self.emit_definition(child, owner),
                (_, SyntaxKind::EMIT_REFERENCE) => self.emit_reference(child, owner),
                (_, SyntaxKind::KEY_CLAUSE) => self.key_clause(node, child, owner),
                (_, SyntaxKind::UNITS_CLAUSE) => {
                    let index = self.push(SourceRole::Units, child.span(), Some(owner), "$units");
                    self.nodes[index].value = Some(child.text().to_string());
                    self.nested_trivia(child, index);
                }
                (_, SyntaxKind::STATE_GROUP) => {
                    self.declaration_parts(child, owner, SourceRole::StateField)
                }
                (
                    _,
                    SyntaxKind::COMPONENT_SIGNATURE
                    | SyntaxKind::COMPONENT_BODY
                    | SyntaxKind::EMITS_GROUP
                    | SyntaxKind::UNION_CASE_LIST,
                ) => self.declaration_parts(child, owner, member),
                (Some("type" | "return_type"), _) => {
                    self.type_reference(child, Some(owner), "type");
                }
                (Some("base"), _) => {
                    self.type_reference(child, Some(owner), "extends");
                }
                (Some(slot @ ("value" | "body")), _) => {
                    self.expression(child, Some(owner), slot.to_string(), &[])
                }
                _ => {}
            }
        }
    }

    fn member(&mut self, node: SyntaxNode<'_>, owner: usize, role: SourceRole) {
        let name = field_text(node, "name").unwrap_or_default();
        let index = self.push(role, node.span(), Some(owner), &*name);
        self.nodes[index].name = written(name);
        if node.child_by_field("optional").is_some() {
            self.nodes[index].flags.push(SourceFlag::Optional);
        }
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) {
                continue;
            }
            match field {
                Some("modifier") if child.text() == "content" => {
                    self.nodes[index].flags.push(SourceFlag::Content);
                }
                // The parser reads any name before a member's name as a modifier, as a stray word
                // mid-edit is, and lowering reports every modifier but `content` as an error.
                Some("modifier") => self.unparsed(child, Some(index)),
                // `type` itself, the type of a type parameter, is a type as much as `int` is.
                Some("type") => {
                    self.type_reference(child, Some(index), "type");
                }
                Some("default") => self.expression(child, Some(index), "default".to_string(), &[]),
                _ => {}
            }
        }
    }

    fn union_case(&mut self, node: SyntaxNode<'_>, owner: usize) {
        let name = field_text(node, "name").unwrap_or_default();
        let index = self.push(SourceRole::UnionCase, node.span(), Some(owner), &*name);
        self.nodes[index].name = written(name);
        if node.child_by_field("implicit").is_some() {
            self.nodes[index].flags.push(SourceFlag::Implicit);
        }
        self.declaration_parts(node, index, SourceRole::Field);
    }

    fn emit_definition(&mut self, node: SyntaxNode<'_>, owner: usize) {
        let name = field_text(node, "name").unwrap_or_default();
        let index = self.push(SourceRole::Emit, node.span(), Some(owner), &*name);
        self.nodes[index].name = written(name);
        self.declaration_parts(node, index, SourceRole::Field);
    }

    /// A key clause, keyed `$key`, which no name spells, so a field named `key` keeps its own key.
    /// Each field it names is a reference keyed by its position, to the record that declares the
    /// field: the record itself, or the base it inherits the field from.
    fn key_clause(&mut self, definition: SyntaxNode<'_>, node: SyntaxNode<'_>, owner: usize) {
        let index = self.push(SourceRole::KeyClause, node.span(), Some(owner), "$key");
        let origin = self.items.get(&definition.span()).map(|item| {
            (
                self.identity.to_string(),
                LocalDefinitionId::new(*item as u32),
            )
        });
        let mut position = 0;
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || field != Some("fields") {
                continue;
            }
            let name = spell(child);
            let reference = self.push(
                SourceRole::Reference,
                child.span(),
                Some(index),
                format!("[{position}]"),
            );
            position += 1;
            let workspace = Arc::clone(&self.scope.workspace);
            self.nodes[reference].declaration = origin
                .as_ref()
                .and_then(|origin| workspace.field_declaration(origin, &name))
                .and_then(|(declarer, _)| self.entry(&declarer.origin));
            self.nodes[reference].name = written(name);
        }
    }

    fn emit_reference(&mut self, node: SyntaxNode<'_>, owner: usize) {
        // A name the parser invented to recover is not written.
        if node.span().is_empty() {
            return;
        }
        let name = node.child_by_field("name").map(spell).unwrap_or_default();
        let index = self.push(SourceRole::Emit, node.span(), Some(owner), &*name);
        self.nodes[index].declaration = self.type_declaration(&name);
        self.nodes[index].name = Some(name);
        self.nested_trivia(node, index);
    }

    /// A type as written: one node, whatever its structure, spelled the way the source spells it.
    /// A type the parser invented to recover is not written, so it has no node.
    fn type_reference(&mut self, node: SyntaxNode<'_>, parent: Option<usize>, segment: &str) {
        if node.span().is_empty() {
            return;
        }
        let index = self.push(SourceRole::TypeReference, node.span(), parent, segment);
        self.nodes[index].value = Some(spell(node));
        self.nodes[index].declaration =
            type_name(node).and_then(|name| self.type_declaration(&name));
        self.nested_trivia(node, index);
    }

    // -----------------------------------------------------------------------------------------
    // Expressions
    // -----------------------------------------------------------------------------------------

    fn expression(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        if node.raw().is_error() {
            self.unparsed(node, parent);
            return;
        }
        // A name or a value the parser invented to recover is not written, so it has no node.
        if node.span().is_empty() {
            return;
        }
        match node.kind() {
            SyntaxKind::LITERAL
            | SyntaxKind::SIGNED_NUMERIC_LITERAL
            | SyntaxKind::SUFFIXED_LITERAL
            | SyntaxKind::UNIT_LITERAL
            | SyntaxKind::COLOR_LITERAL => {
                let index = self.push_expression(SourceRole::Literal, node, parent, segment, flags);
                self.nodes[index].value = Some(node.text().to_string());
                self.unit_literal(node, index);
                self.nodes[index].implicit_case = self.implicit_case_at(node.span());
            }
            // A bundle after `env with` is written as a name, `brand.theme`, not an expression.
            SyntaxKind::IDENTIFIER_EXPRESSION | SyntaxKind::QUALIFIED_NAME => {
                let name = node.text().to_string();
                // A name that no visible value has can be a case of the union expected there.
                if self.is_resolved_case(node.span()) {
                    let index =
                        self.push_expression(SourceRole::Case, node, parent, segment, flags);
                    self.nodes[index].declaration = self.case_declaration(node.span());
                    self.nodes[index].name = Some(name);
                    return;
                }
                let index =
                    self.push_expression(SourceRole::Reference, node, parent, segment, flags);
                let local = self
                    .expr_at(node.span())
                    .is_some_and(|id| self.locals.contains(&id));
                let props_owner = (name == PROPS_VALUE_NAME)
                    .then(|| self.props_owner(index))
                    .flatten();
                if props_owner.is_some() {
                    self.nodes[index].declaration = props_owner;
                } else if !local {
                    self.nodes[index].declaration = self.visible_declaration(&name);
                }
                self.nodes[index].name = Some(name);
            }
            SyntaxKind::CONTEXTUAL_NAME => {
                let name = field_kind_text(node, SyntaxKind::IDENTIFIER).unwrap_or_default();
                let index = self.push_expression(SourceRole::Case, node, parent, segment, flags);
                self.nodes[index].declaration = self.case_declaration(node.span());
                self.nodes[index].name = Some(name);
                // An occurrence suffix is a type's, as in `T=int?`, which `attribute` reads as a
                // type; on a case, validation and the checker report it.
                for (field, child) in fields(node) {
                    if field == Some("suffix") {
                        self.unparsed(child, Some(index));
                    }
                }
            }
            SyntaxKind::VALUES_BRACED_EXPRESSION | SyntaxKind::ELEMENTS_BRACED_EXPRESSION => {
                self.braced(node, parent, segment, flags)
            }
            SyntaxKind::PARENTHESIZED_EXPRESSION => {
                let mut flags = flags.to_vec();
                flags.push(SourceFlag::Parenthesized);
                self.wrapper(node, parent, segment, &flags);
            }
            // A `?` the parser invented to recover is not written, so there is no operator.
            SyntaxKind::EXISTS_EXPRESSION
                if node
                    .children_with_tokens()
                    .any(|child| child.raw().is_missing()) =>
            {
                self.wrapper(node, parent, segment, flags)
            }
            SyntaxKind::BINARY_EXPRESSION
            | SyntaxKind::PREFIX_UNARY_EXPRESSION
            | SyntaxKind::EXISTS_EXPRESSION => self.operator(node, parent, segment, flags),
            SyntaxKind::WITH_EXPRESSION => self.with_expression(node, parent, segment, flags),
            SyntaxKind::CALL_EXPRESSION if self.construction_at(node.span()).is_none() => {
                self.call(node, parent, segment, flags)
            }
            SyntaxKind::CALL_EXPRESSION
            | SyntaxKind::CONTEXTUAL_CONSTRUCTION
            | SyntaxKind::CONSTRUCTION_EXPRESSION => {
                self.construction(node, parent, segment, flags)
            }
            SyntaxKind::MEMBER_ACCESS_EXPRESSION | SyntaxKind::OPTIONAL_MEMBER_EXPRESSION => {
                self.member_access(node, parent, segment, flags)
            }
            SyntaxKind::ELEMENT | SyntaxKind::TEXT_CHILD_ELEMENT => {
                self.element(node, parent, segment, flags)
            }
            SyntaxKind::VALUE_IF_SIMPLE_EXPRESSION | SyntaxKind::ELEMENTS_IF_SIMPLE_EXPRESSION => {
                self.condition(node, parent, segment, flags)
            }
            SyntaxKind::VALUE_IF_CONDITION_LIST_EXPRESSION
            | SyntaxKind::ELEMENTS_IF_CONDITION_LIST_EXPRESSION => {
                self.condition_list(node, parent, segment, flags)
            }
            SyntaxKind::VALUE_IF_MATCH_EXPRESSION | SyntaxKind::ELEMENTS_IF_MATCH_EXPRESSION => {
                self.matching(node, parent, segment, flags)
            }
            SyntaxKind::VALUE_FOR_EXPRESSION | SyntaxKind::ELEMENTS_FOR_EXPRESSION => {
                self.for_loop(node, parent, segment, flags)
            }
            SyntaxKind::PROVIDE_EXPRESSION => self.provide(node, parent, segment, flags),
            SyntaxKind::EMBED_BRACED_EXPRESSION => {
                let index = self.push_expression(SourceRole::Embed, node, parent, segment, flags);
                self.items(node, index, "");
            }
            SyntaxKind::TEXT_RUN | SyntaxKind::EMBED_TEXT_RUN | SyntaxKind::RAW_TEXT_RUN => {
                let index = self.push_expression(SourceRole::Text, node, parent, segment, flags);
                self.nodes[index].value = Some(node.text().to_string());
                self.nodes[index].text_type = self.text_type.clone();
                if self.raw {
                    self.nodes[index].flags.push(SourceFlag::Raw);
                }
            }
            _ => self.wrapper(node, parent, segment, flags),
        }
    }

    /// Gives the literal at `index` its suffix and what the suffix means there.
    fn unit_literal(&mut self, node: SyntaxNode<'_>, index: usize) {
        let suffixed = descendant(node, SyntaxKind::SUFFIXED_LITERAL);
        let Some((_, suffix)) = suffixed.and_then(|literal| split_suffixed_literal(literal.text()))
        else {
            return;
        };
        self.nodes[index].suffix = Some(suffix.to_string());
        let Some(literal) = self.unit_at(node.span()) else {
            return;
        };
        self.nodes[index].factor = Some(SourceNumber(literal.factor.to_f64()));
        self.nodes[index].ty = Some(literal.ty.to_string());
        if let UnitMeaning::Case { case, .. } = literal.meaning {
            self.nodes[index].declaration = self.case_declaration(node.span());
            self.nodes[index].name = Some(case.member.to_string());
        }
    }

    /// A node that only wraps the construct inside it: the construct takes its place.
    fn wrapper(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        for (_, child) in fields(node) {
            if self.trivia(child, parent) || !child.raw().is_named() {
                continue;
            }
            self.expression(child, parent, segment.clone(), flags);
        }
    }

    /// `{}` is the empty value, `{x}` is `x` written in braces, and two or more items are a
    /// sequence. Braces that hold only a region that did not parse are not `{}`: they are one
    /// unparsed region, braces included, since not every parent owns braces (`{@}.title`).
    fn braced(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let parts = parts(node);
        let items = parts
            .iter()
            .filter(|part| matches!(part, Part::Item(_)))
            .count();
        let unparsed = parts
            .iter()
            .any(|part| matches!(part, Part::Trivia(trivia) if trivia.raw().is_error()));
        match items {
            0 if unparsed => self.unparsed(node, parent),
            0 => {
                let index = self.push_expression(SourceRole::Empty, node, parent, segment, flags);
                self.place(parts, index, "");
            }
            1 => {
                let mut flags = flags.to_vec();
                flags.push(SourceFlag::Braced);
                for part in parts {
                    match part {
                        Part::Item(item) => self.expression(item, parent, segment.clone(), &flags),
                        Part::Trivia(trivia) => {
                            self.trivia(trivia, parent);
                        }
                    }
                }
            }
            _ => {
                let index =
                    self.push_expression(SourceRole::Sequence, node, parent, segment, flags);
                self.place(parts, index, "");
            }
        }
    }

    /// The items of a list, keyed by position after `prefix`, under `parent`.
    fn items(&mut self, node: SyntaxNode<'_>, parent: usize, prefix: &str) {
        let parts = parts(node);
        self.place(parts, parent, prefix);
    }

    fn place(&mut self, parts: Vec<Part<'_>>, parent: usize, prefix: &str) {
        let mut position = 0;
        for part in parts {
            match part {
                Part::Item(item) => {
                    self.expression(item, Some(parent), format!("{prefix}[{position}]"), &[]);
                    position += 1;
                }
                Part::Trivia(trivia) => {
                    self.trivia(trivia, Some(parent));
                }
            }
        }
    }

    /// The items of one branch: the items of its braces, or the one expression it is.
    fn branch(&mut self, node: SyntaxNode<'_>, parent: usize, prefix: &str) {
        match node.kind() {
            SyntaxKind::VALUES_BRACED_EXPRESSION | SyntaxKind::ELEMENTS_BRACED_EXPRESSION => {
                self.items(node, parent, prefix)
            }
            _ => self.expression(node, Some(parent), format!("{prefix}[0]"), &[]),
        }
    }

    fn operator(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let token = node
            .child_by_field("operator")
            .map(|operator| operator.text().to_string())
            .unwrap_or_else(|| "?".to_string());
        let index = self.push_expression(SourceRole::Operator, node, parent, segment, flags);
        self.nodes[index].value = Some(token);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            if let Some(slot @ ("left" | "right" | "operand")) = field {
                self.expression(child, Some(index), slot.to_string(), &[]);
            }
        }
    }

    /// `left with right`: an operator whose right side is an expression, or a field list whose
    /// entries are attributes of the operator, as an element's are.
    fn with_expression(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Operator, node, parent, segment, flags);
        self.nodes[index].value = Some("with".to_string());
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match field {
                Some("left") => self.expression(child, Some(index), "left".to_string(), &[]),
                Some("right") => self.with_operand(child, index, "right"),
                _ => {}
            }
        }
    }

    /// The right side of a `with`: a field list's entries as attributes of `owner`, or an
    /// expression in `slot`.
    fn with_operand(&mut self, node: SyntaxNode<'_>, owner: usize, slot: &str) {
        if node.kind() != SyntaxKind::WITH_FIELD_LIST {
            self.expression(node, Some(owner), slot.to_string(), &[]);
            return;
        }
        for (field, entry) in fields(node) {
            if self.trivia(entry, Some(owner)) || !entry.raw().is_named() {
                continue;
            }
            if field == Some("entry") {
                self.attribute(entry, owner, "", &[]);
            }
        }
    }

    fn call(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Call, node, parent, segment, flags);
        if let Some(callee) = node.child_by_field("callee") {
            if let Some(declaration) = self.visible_declaration(callee.text()) {
                let entry = &self.table[declaration as usize];
                if matches!(
                    entry.module.as_str(),
                    "@nx/color/color.nx" | "@nx/color/operations.nx"
                ) && matches!(
                    entry.name.as_str(),
                    "parse" | "rgb" | "rgba" | "srgb" | "displayP3" | "oklab" | "oklch"
                ) {
                    self.nodes[index].declaration = Some(declaration);
                    let name = entry.name.clone();
                    let args: Option<Vec<nx_value::NxValue>> = fields(node)
                        .into_iter()
                        .filter(|(field, child)| {
                            *field != Some("callee")
                                && child.raw().is_named()
                                && !matches!(
                                    child.kind(),
                                    SyntaxKind::LINE_COMMENT
                                        | SyntaxKind::BLOCK_COMMENT
                                        | SyntaxKind::DOC_COMMENT
                                )
                        })
                        .map(|(_, child)| {
                            let text = child.text();
                            if name == "parse" {
                                serde_json::from_str::<String>(text)
                                    .ok()
                                    .map(nx_value::NxValue::String)
                            } else {
                                let number = match self.unit_at(child.span()) {
                                    Some(literal) => Some(literal.value.to_f64()),
                                    None => text.parse::<f64>().ok(),
                                };
                                number.map(nx_value::NxValue::Float)
                            }
                        })
                        .collect();
                    if let Some(color) =
                        args.and_then(|args| suggestions::static_color(&name, args))
                    {
                        set_swatch(&mut self.nodes[index], color);
                    }
                }
            }
        }
        let mut argument = 0;
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            if field == Some("callee") {
                self.expression(child, Some(index), "callee".to_string(), &[]);
            } else {
                self.expression(child, Some(index), format!("args[{argument}]"), &[]);
                argument += 1;
            }
        }
    }

    /// `x.m` is a member access, except where it names a case of a union: `Role.admin`.
    fn member_access(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let member = field_text(node, "member").unwrap_or_default();
        let case = node.kind() == SyntaxKind::MEMBER_ACCESS_EXPRESSION
            && self.case_declaration(node.span()).is_some();
        let (role, object) = if case {
            (SourceRole::Case, "union")
        } else {
            (SourceRole::Member, "object")
        };
        let index = self.push_expression(role, node, parent, segment, flags);
        if case {
            self.nodes[index].declaration = self.case_declaration(node.span());
        }
        if node.kind() == SyntaxKind::OPTIONAL_MEMBER_EXPRESSION {
            self.nodes[index].flags.push(SourceFlag::Optional);
        }
        // `x.` mid-edit is a member access whose member the parser invented: it names nothing.
        self.nodes[index].name = written(member);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            if field == Some("target") {
                self.expression(child, Some(index), object.to_string(), &[]);
            }
        }
    }

    fn condition(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Condition, node, parent, segment, flags);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match field {
                Some("condition") => self.expression(child, Some(index), "test".to_string(), &[]),
                Some(slot @ ("then" | "else")) => self.branch(child, index, slot),
                _ => {}
            }
        }
    }

    fn condition_list(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Condition, node, parent, segment, flags);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match (field, child.kind()) {
                (_, SyntaxKind::VALUE_IF_CONDITION_ARM | SyntaxKind::ELEMENTS_IF_CONDITION_ARM) => {
                    let test = child.child_by_field("condition").map(spell);
                    let arm = self.push(
                        SourceRole::MatchArm,
                        child.span(),
                        Some(index),
                        format!("when {}", test.unwrap_or_default()),
                    );
                    for (field, part) in fields(child) {
                        if self.trivia(part, Some(arm)) || !part.raw().is_named() {
                            continue;
                        }
                        match field {
                            Some("condition") => {
                                self.expression(part, Some(arm), "test".to_string(), &[])
                            }
                            Some("body") => self.branch(part, arm, ""),
                            _ => {}
                        }
                    }
                }
                (Some("else"), _) => self.branch(child, index, "else"),
                _ => {}
            }
        }
    }

    fn matching(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Match, node, parent, segment, flags);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match (field, child.kind()) {
                (Some("scrutinee"), _) => {
                    self.expression(child, Some(index), "subject".to_string(), &[])
                }
                (_, SyntaxKind::VALUE_IF_MATCH_ARM | SyntaxKind::ELEMENTS_IF_MATCH_ARM) => {
                    let arm = self.match_arm(child, index);
                    for (field, part) in fields(child) {
                        if field == Some("body") && !self.trivia(part, Some(arm)) {
                            self.branch(part, arm, "");
                        }
                    }
                }
                (Some("else"), _) => self.branch(child, index, "else"),
                _ => {}
            }
        }
    }

    /// An arm of an `is` expression with its patterns; the caller places its result. The arm is
    /// named by its patterns, which is what tells it from its siblings.
    fn match_arm(&mut self, node: SyntaxNode<'_>, parent: usize) -> usize {
        let patterns = node
            .children()
            .filter(|child| child.kind() == SyntaxKind::PATTERN)
            .collect::<Vec<_>>();
        let name = patterns
            .iter()
            .map(|pattern| spell(*pattern))
            .collect::<Vec<_>>()
            .join(", ");
        let arm = self.push(
            SourceRole::MatchArm,
            node.span(),
            Some(parent),
            format!("is {name}"),
        );
        let mut position = 0;
        for (_, child) in fields(node) {
            if self.trivia(child, Some(arm)) {
                continue;
            }
            if child.kind() == SyntaxKind::PATTERN {
                self.pattern(child, arm, format!("pattern[{position}]"));
                position += 1;
            }
        }
        arm
    }

    /// A pattern: a literal, a numeric pattern, a case, or `{}`, which holds whatever comments are inside it. A
    /// pattern that is only a region that did not parse is that region.
    fn pattern(&mut self, node: SyntaxNode<'_>, parent: usize, segment: String) {
        let mut item = false;
        let mut unparsed = false;
        for child in node.children_with_tokens() {
            let raw = child.raw();
            unparsed |= raw.is_error();
            item |= raw.is_named()
                && !raw.is_error()
                && !raw.is_missing()
                && !child.kind().is_comment();
        }
        let owner = if item || unparsed {
            parent
        } else {
            self.push_expression(SourceRole::Empty, node, Some(parent), segment.clone(), &[])
        };
        for (_, child) in fields(node) {
            if self.trivia(child, Some(owner)) || !child.raw().is_named() {
                continue;
            }
            match child.kind() {
                SyntaxKind::QUALIFIED_NAME => self.qualified_case(child, parent, segment.clone()),
                // A numeric pattern, `in 0.0..1.0` or `> 0 && <= 10`, reads as one value, spelled
                // as written.
                SyntaxKind::NUMERIC_PATTERN => {
                    let index = self.push_expression(
                        SourceRole::Literal,
                        child,
                        Some(parent),
                        segment.clone(),
                        &[],
                    );
                    self.nodes[index].value = Some(spell(child));
                }
                _ => self.expression(child, Some(parent), segment.clone(), &[]),
            }
        }
    }

    /// A name in a pattern: a case, bare or qualified, or else a reference. A qualified case's
    /// qualifier is a reference to the union, as it is in a value.
    fn qualified_case(&mut self, node: SyntaxNode<'_>, parent: usize, segment: String) {
        if node.span().is_empty() {
            return;
        }
        let names = node
            .children()
            .filter(|child| child.kind() == SyntaxKind::IDENTIFIER)
            .collect::<Vec<_>>();
        let Some((last, qualifier)) = names.split_last() else {
            return;
        };
        let declaration = self.case_declaration(node.span());
        let role = if declaration.is_some() || qualifier.is_empty() {
            SourceRole::Case
        } else {
            SourceRole::Reference
        };
        let index = self.push_expression(role, node, Some(parent), segment, &[]);
        self.nodes[index].name = Some(match role {
            SourceRole::Case => last.text().to_string(),
            _ => spell(node),
        });
        if role == SourceRole::Reference {
            self.nodes[index].declaration = self.visible_declaration(&spell(node));
            return;
        }
        self.nodes[index].declaration = declaration;
        if let (Some(first), Some(end)) = (qualifier.first(), qualifier.last()) {
            let span = first.span().cover(end.span());
            let name = self.index_text(span);
            let reference = self.push(SourceRole::Reference, span, Some(index), "union");
            self.nodes[reference].declaration = self.visible_declaration(&name);
            self.nodes[reference].name = Some(name);
        }
        self.nested_trivia(node, index);
    }

    fn for_loop(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Loop, node, parent, segment, flags);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match field {
                Some("item" | "index") => {
                    let name = child.text().to_string();
                    let binding = self.push(SourceRole::Binding, child.span(), Some(index), &*name);
                    self.nodes[binding].name = Some(name);
                }
                Some("iterable") => self.expression(child, Some(index), "in".to_string(), &[]),
                Some("key") => self.expression(child, Some(index), "$key".to_string(), &[]),
                Some("body") => self.branch(child, index, ""),
                _ => {}
            }
        }
    }

    /// `provide env.locale="fr-FR" { … }`: each override an attribute, as on an element, then
    /// the body.
    fn provide(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Provide, node, parent, segment, flags);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match field {
                Some("override") if child.kind() == SyntaxKind::PROVIDE_BUNDLE => {
                    self.provide_bundle(child, index)
                }
                Some("override") => self.attribute(child, index, "", &[]),
                Some("body") => self.branch(child, index, ""),
                _ => {}
            }
        }
    }

    /// `env with bundle with step …` in a `provide`: an operator whose operands are the bundle and
    /// each step, a field list's entries as its attributes.
    fn provide_bundle(&mut self, node: SyntaxNode<'_>, owner: usize) {
        let index = self.push_expression(
            SourceRole::Operator,
            node,
            Some(owner),
            "bundle".to_string(),
            &[],
        );
        self.nodes[index].value = Some("env with".to_string());
        let mut step = 0;
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match field {
                Some("bundle") => self.with_operand(child, index, "bundle"),
                Some("step") => {
                    step += 1;
                    self.with_operand(child, index, &format!("step{step}"));
                }
                _ => {}
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Elements and attributes
    // -----------------------------------------------------------------------------------------

    fn element(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let tag = node.child_by_field("name").map(spell).unwrap_or_default();
        let index = self.push_expression(SourceRole::Element, node, parent, segment, flags);
        let text_type = field_text(node, "text_type");
        let raw = node
            .children_with_tokens()
            .any(|child| !child.raw().is_named() && child.text() == "raw");
        let origin = self.element_origin(&tag, node.span());
        // A union case's element, `<Status.shipped … />`, refers to its union.
        let declaration = match origin.as_ref() {
            Some(origin) => self.entry(origin),
            None => self.case_declaration(node.span()),
        }
        // A case of a union reached through an alias, `<g.Color.srgb … />`, refers to the alias
        // when the union's own module is not one this document reaches.
        .or_else(|| {
            let (union, _) = tag.rsplit_once('.')?;
            let id = self.expr_at(node.span())?;
            let is_case = matches!(
                self.analysis.as_ref()?.type_env().get_expr_type(id),
                Some(nx_types::Type::UnionCase(_))
            );
            if is_case {
                self.visible_declaration(union)
            } else {
                None
            }
        });
        if self.is_state_update(origin.as_ref()) {
            self.nodes[index].flags.push(SourceFlag::StateUpdate);
        }
        if raw {
            self.nodes[index].flags.push(SourceFlag::Raw);
        }
        self.nodes[index].declaration = declaration;
        self.nodes[index].name = Some(tag);
        self.nodes[index].text_type = text_type.clone();

        let content_property = declaration.and_then(|declaration| {
            self.table[declaration as usize]
                .properties
                .iter()
                .find(|property| property.flags.contains(&SourceFlag::Content))
                .map(|property| property.name.clone())
        });
        let type_parameters = origin
            .as_ref()
            .map(|origin| self.type_parameters(origin))
            .unwrap_or_default();

        let outer_text_type = std::mem::replace(&mut self.text_type, text_type);
        let outer_raw = std::mem::replace(&mut self.raw, raw);
        let outer_spreads = std::mem::take(&mut self.spread_count);
        let mut conditions = 0;
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match field {
                Some("properties") => {
                    self.properties(child, index, "", &type_parameters, &mut conditions)
                }
                Some("content") => self.content(child, index, content_property.as_deref()),
                // A closing tag that names another element is an error the parser lets through.
                Some("close_name")
                    if spell(child) != self.nodes[index].name.as_deref().unwrap_or("") =>
                {
                    self.unparsed(child, Some(index))
                }
                _ => {}
            }
        }
        self.text_type = outer_text_type;
        self.raw = outer_raw;
        self.spread_count = outer_spreads;
    }

    /// A record or a case written by position: an element whose attributes are its values, each
    /// named for the field that it fills, so that its keys are those of the element with names.
    fn construction(
        &mut self,
        node: SyntaxNode<'_>,
        parent: Option<usize>,
        segment: String,
        flags: &[SourceFlag],
    ) {
        let index = self.push_expression(SourceRole::Element, node, parent, segment, flags);
        self.nodes[index].flags.push(SourceFlag::Positional);
        let construction = self.construction_at(node.span()).cloned();
        let mut properties = Vec::new();
        if let Some(construction) = construction {
            let origin = match &construction.target {
                ConstructionTarget::Record(record) => record.origin(),
                ConstructionTarget::Case(case) => case.origin.as_ref(),
            };
            let origin =
                origin.map(|origin| (origin.module_identity().to_string(), origin.definition_id()));
            self.nodes[index].declaration = origin.and_then(|origin| self.entry(&origin));
            properties = construction.fields;
        }

        let mut position = 0;
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            if matches!(field, Some("callee" | "name")) {
                self.nodes[index].name = Some(spell(child));
                continue;
            }
            // A value that the parser invented to recover is not written, but has a position.
            let property = properties.get(position).map(|name| name.to_string());
            position += 1;
            if child.span().is_empty() {
                continue;
            }
            let segment = (property.clone()).unwrap_or_else(|| format!("[{}]", position - 1));
            let attribute = self.push(SourceRole::Attribute, child.span(), Some(index), segment);
            self.nodes[attribute].name = property;
            self.nodes[attribute].flags.push(SourceFlag::Positional);
            match negative_number(child) {
                Some(number) => self.negative_literal(child, number, attribute),
                None => self.expression(child, Some(attribute), "value".to_string(), &[]),
            }
        }
    }

    /// `-5` among values in braces: an operator there, and one literal here, as it is after a
    /// property's `=`.
    fn negative_literal(&mut self, node: SyntaxNode<'_>, number: SyntaxNode<'_>, owner: usize) {
        let index = self.push_expression(
            SourceRole::Literal,
            node,
            Some(owner),
            "value".to_string(),
            &[],
        );
        self.nodes[index].value = Some(node.text().to_string());
        self.unit_literal(number, index);
        self.nodes[index].implicit_case = self.implicit_case_at(node.span());
    }

    /// The body of an element: its items, under an attribute named for the content property they
    /// bind to when the element's declaration has one.
    fn content(&mut self, node: SyntaxNode<'_>, element: usize, property: Option<&str>) {
        // A body the parser invented to recover, as `<Note:markdown></Note>` holds, is not
        // written.
        if node.span().is_empty() {
            return;
        }
        let container = match property {
            Some(property) => {
                let attribute =
                    self.push(SourceRole::Attribute, node.span(), Some(element), property);
                self.nodes[attribute].name = Some(property.to_string());
                self.nodes[attribute].flags.push(SourceFlag::Content);
                attribute
            }
            None => element,
        };
        match node.kind() {
            SyntaxKind::MIXED_CONTENT
            | SyntaxKind::TEXT_CONTENT
            | SyntaxKind::EMBED_TEXT_CONTENT => self.items(node, container, ""),
            _ => self.expression(node, Some(container), "[0]".to_string(), &[]),
        }
    }

    /// The attributes of a property list, and the conditions and matches that choose among them.
    fn properties(
        &mut self,
        node: SyntaxNode<'_>,
        owner: usize,
        prefix: &str,
        type_parameters: &[String],
        conditions: &mut usize,
    ) {
        for (_, child) in fields(node) {
            if self.trivia(child, Some(owner)) || !child.raw().is_named() {
                continue;
            }
            match child.kind() {
                SyntaxKind::PROPERTY_VALUE => self.attribute(child, owner, prefix, type_parameters),
                SyntaxKind::PROPERTY_SPREAD => self.spread(child, owner, prefix),
                SyntaxKind::PROPERTY_LIST_IF_EXPRESSION => {
                    let segment = format!("{prefix}if[{conditions}]");
                    *conditions += 1;
                    for inner in child.children() {
                        self.property_condition(inner, owner, segment.clone(), type_parameters);
                    }
                    for (_, trivia) in fields(child) {
                        self.trivia(trivia, Some(owner));
                    }
                }
                _ => self.properties(child, owner, prefix, type_parameters, conditions),
            }
        }
    }

    fn spread(&mut self, node: SyntaxNode<'_>, owner: usize, prefix: &str) {
        let segment = format!("{prefix}$spread[{}]", self.spread_count);
        self.spread_count += 1;
        let index = self.push(SourceRole::Spread, node.span(), Some(owner), segment);
        if let Some(site) = self.spreads.get(&node.span()) {
            let (sets, may_set) = site.fields.iter().partition::<Vec<_>, _>(|field| {
                !site.optional && field.presence == FieldPresence::Always
            });
            let names = |fields: Vec<&SpreadField>| {
                fields.iter().map(|field| field.name.to_string()).collect()
            };
            self.nodes[index].sets = names(sets);
            self.nodes[index].may_set = names(may_set);
            self.nodes[index].overridden = (site.replaced.iter())
                .filter(|field| !site.optional && field.presence == FieldPresence::Always)
                .map(|field| field.name.to_string())
                .collect();
        }
        for (_, child) in fields(node) {
            if !self.trivia(child, Some(index)) && child.raw().is_named() {
                self.expression(child, Some(index), "value".to_string(), &[]);
            }
        }
    }

    fn attribute(
        &mut self,
        node: SyntaxNode<'_>,
        owner: usize,
        prefix: &str,
        type_parameters: &[String],
    ) {
        let name = node.child_by_field("name").map(spell).unwrap_or_default();
        let index = self.push(
            SourceRole::Attribute,
            node.span(),
            Some(owner),
            format!("{prefix}{name}"),
        );
        if self
            .expr_at(node.span())
            .zip(self.analysis.as_ref())
            .is_some_and(|(id, analysis)| {
                matches!(
                    analysis.lowered_module().expr(id),
                    Expr::ActionHandler { .. }
                )
            })
        {
            self.nodes[index].flags.push(SourceFlag::Handler);
        }
        let type_argument = type_parameters.contains(&name);
        // A name the parser invented to recover, as in `={x}` mid-edit, names nothing.
        self.nodes[index].name = written(name);
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            if field != Some("value") {
                continue;
            }
            // A bare name bound to a type parameter is a type argument, `T=int`, not a case.
            let written = child.children().next();
            match written {
                Some(name) if type_argument && name.kind() == SyntaxKind::CONTEXTUAL_NAME => {
                    self.type_reference(name, Some(index), "value");
                }
                _ => self.expression(child, Some(index), "value".to_string(), &[]),
            }
        }
    }

    fn property_condition(
        &mut self,
        node: SyntaxNode<'_>,
        owner: usize,
        segment: String,
        type_parameters: &[String],
    ) {
        let role = match node.kind() {
            SyntaxKind::PROPERTY_LIST_IF_MATCH_EXPRESSION => SourceRole::Match,
            _ => SourceRole::Condition,
        };
        let index = self.push(role, node.span(), Some(owner), segment);
        let mut conditions = 0;
        for (field, child) in fields(node) {
            if self.trivia(child, Some(index)) || !child.raw().is_named() {
                continue;
            }
            match (field, child.kind()) {
                (Some("condition"), _) => {
                    self.expression(child, Some(index), "test".to_string(), &[])
                }
                (Some("scrutinee"), _) => {
                    self.expression(child, Some(index), "subject".to_string(), &[])
                }
                (Some(slot @ ("then" | "else")), _) => self.properties(
                    child,
                    index,
                    &format!("{slot}."),
                    type_parameters,
                    &mut conditions,
                ),
                (_, SyntaxKind::PROPERTY_LIST_IF_CONDITION_ARM) => {
                    let test = child.child_by_field("condition").map(spell);
                    let arm = self.push(
                        SourceRole::MatchArm,
                        child.span(),
                        Some(index),
                        format!("when {}", test.unwrap_or_default()),
                    );
                    let mut arm_conditions = 0;
                    for (field, part) in fields(child) {
                        if self.trivia(part, Some(arm)) || !part.raw().is_named() {
                            continue;
                        }
                        match field {
                            Some("condition") => {
                                self.expression(part, Some(arm), "test".to_string(), &[])
                            }
                            _ => {
                                self.properties(part, arm, "", type_parameters, &mut arm_conditions)
                            }
                        }
                    }
                }
                (_, SyntaxKind::PROPERTY_LIST_IF_MATCH_ARM) => {
                    let arm = self.match_arm(child, index);
                    let mut arm_conditions = 0;
                    for (_, part) in fields(child) {
                        if part.kind() == SyntaxKind::PROPERTY_LIST && !self.trivia(part, Some(arm))
                        {
                            self.properties(part, arm, "", type_parameters, &mut arm_conditions);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Comments and regions that did not parse
    // -----------------------------------------------------------------------------------------

    /// Places a child every construct can hold — a comment, a region that did not parse, a token
    /// the parser invented — and returns whether `child` was one.
    fn trivia(&mut self, child: SyntaxNode<'_>, parent: Option<usize>) -> bool {
        if child.raw().is_missing() {
            return true;
        }
        if child.raw().is_error() {
            self.unparsed(child, parent);
            return true;
        }
        let role = match child.kind() {
            SyntaxKind::DOC_COMMENT => SourceRole::DocComment,
            SyntaxKind::LINE_COMMENT
            | SyntaxKind::BLOCK_COMMENT
            | SyntaxKind::HTML_BLOCK_COMMENT => SourceRole::Comment,
            _ => return false,
        };
        let index = self.push(role, child.span(), parent, "");
        self.nodes[index].value = Some(child.text().to_string());
        true
    }

    /// The comments and unparsed regions anywhere inside a construct that is one node.
    fn nested_trivia(&mut self, node: SyntaxNode<'_>, parent: usize) {
        for child in node.children_with_tokens() {
            if !self.trivia(child, Some(parent)) {
                self.nested_trivia(child, parent);
            }
        }
    }

    fn unparsed(&mut self, node: SyntaxNode<'_>, parent: Option<usize>) {
        if !node.span().is_empty() {
            self.unparsed_span(node.span(), parent);
        }
    }

    fn unparsed_span(&mut self, span: ByteTextRange, parent: Option<usize>) {
        let index = self.push(SourceRole::Unparsed, span, parent, "");
        self.nodes[index].value = Some(self.index_text(span));
    }

    fn index_text(&self, span: ByteTextRange) -> String {
        self.index.text[usize::from(span.start())..usize::from(span.end())].to_string()
    }

    // -----------------------------------------------------------------------------------------
    // What the analysis knows
    // -----------------------------------------------------------------------------------------

    fn expr_at(&self, span: ByteTextRange) -> Option<ExprId> {
        self.exprs.get(&span).copied()
    }

    /// What the values written by position at exactly `span` construct.
    fn construction_at(&self, span: ByteTextRange) -> Option<&Construction> {
        let analysis = self.analysis.as_ref()?;
        analysis.artifact().constructions.get(&self.expr_at(span)?)
    }

    /// What the number with a unit written at exactly `span` means at its site.
    fn unit_at(&self, span: ByteTextRange) -> Option<UnitLiteral> {
        let analysis = self.analysis.as_ref()?;
        analysis.unit_literal(self.expr_at(span)?).cloned()
    }

    /// The implicit case the value written at exactly `span` is read as.
    fn implicit_case_at(&mut self, span: ByteTextRange) -> Option<SourceImplicitCase> {
        let analysis = self.analysis.as_ref()?;
        let case = &analysis.implicit_case(self.expr_at(span)?)?.case;
        let name = case.member.to_string();
        let union = (case.origin.as_ref())
            .map(|origin| (origin.module_identity().to_string(), origin.definition_id()));
        Some(SourceImplicitCase {
            name,
            declaration: union.and_then(|union| self.entry(&union)),
        })
    }

    /// The type of the expression lowered at exactly `span`, as hover reports it there.
    fn type_at(&self, span: ByteTextRange) -> Option<String> {
        let analysis = self.analysis.as_ref()?;
        let ty = analysis.type_env().get_expr_type(self.expr_at(span)?)?;
        (!is_unresolved_type(ty)).then(|| ty.to_string())
    }

    /// The declaration whose props `props` holds at a node: the component or element function the
    /// node is written in, where nothing else can have that name.
    fn props_owner(&self, node: usize) -> Option<u32> {
        let mut root = node;
        while let Some(parent) = self.nodes[root].parent {
            root = parent as usize;
        }
        let declaration = self.nodes[root].declaration?;
        let name = self.table[declaration as usize].name.as_str();
        let module = self.analysis.as_ref()?.lowered_module();
        let has_props = module.items().iter().any(|item| match item {
            Item::Component(component) => component.name.as_str() == name,
            Item::Function(function) => {
                function.name.as_str() == name && function.form == FunctionForm::Element
            }
            _ => false,
        });
        has_props.then_some(declaration)
    }

    /// Whether the checker read the name written at exactly `span` as a case.
    fn is_resolved_case(&self, span: ByteTextRange) -> bool {
        self.analysis.as_ref().is_some_and(|analysis| {
            let id = self.expr_at(span);
            id.is_some_and(|id| {
                matches!(
                    analysis.lowered_module().expr(id),
                    Expr::ResolvedUnionCase { .. }
                )
            })
        })
    }

    /// The union a case written at exactly `span` belongs to.
    fn case_declaration(&mut self, span: ByteTextRange) -> Option<u32> {
        let analysis = self.analysis.as_ref()?;
        let id = self.expr_at(span)?;
        let origin = match analysis.type_env().get_expr_type(id) {
            Some(nx_types::Type::UnionCase(case)) => case
                .origin()
                .map(|origin| (origin.module_identity().to_string(), origin.definition_id())),
            _ => match analysis.lowered_module().expr(id) {
                Expr::ResolvedUnionCase {
                    module_identity,
                    definition_id,
                    ..
                } => Some((module_identity.clone(), *definition_id)),
                _ => None,
            },
        }?;
        self.entry(&origin)
    }

    /// The declaration a name the document can see denotes.
    fn visible_declaration(&mut self, name: &str) -> Option<u32> {
        let origin = self.scope.visible.get(name)?.origin.clone();
        self.entry(&origin)
    }

    /// The declaration a type name written in this document denotes.
    fn type_declaration(&mut self, name: &str) -> Option<u32> {
        let origin = self
            .scope
            .workspace
            .type_namespaces
            .get(self.identity)?
            .get(name)?
            .clone();
        self.entry(&origin)
    }

    /// The declaration an element's tag names: the visible declaration of that name, or else the
    /// one the element's type names, which is how a component's own `<State.Update>` resolves.
    fn element_origin(&self, tag: &str, span: ByteTextRange) -> Option<DeclarationOrigin> {
        // A tag that is a value names no declaration, whatever its name or its result.
        let called = self.analysis.as_ref().is_some_and(|analysis| {
            let element = self
                .expr_at(span)
                .map(|id| analysis.lowered_module().expr(id));
            matches!(element, Some(Expr::Element { element, .. })
                if analysis.artifact().function_value_calls.contains_key(element))
        });
        if called {
            return None;
        }
        if let Some(declaration) = self.scope.visible.get(tag) {
            return Some(declaration.origin.clone());
        }
        let analysis = self.analysis.as_ref()?;
        match analysis.type_env().get_expr_type(self.expr_at(span)?)? {
            nx_types::Type::Named(named) => named
                .origin()
                .map(|origin| (origin.module_identity().to_string(), origin.definition_id())),
            _ => None,
        }
    }

    /// Whether `origin` is the update record of the state record of the component the walk is
    /// inside.
    fn is_state_update(&self, origin: Option<&DeclarationOrigin>) -> bool {
        let (Some(origin), Some(component)) = (origin, self.component.as_deref()) else {
            return false;
        };
        let state = nx_hir::state_record_name(component);
        matches!(
            item_at(&self.scope.workspace, origin),
            Some(Item::Record(record))
                if matches!(&record.kind, RecordKind::Update { target } if *target == state)
        )
    }

    /// The type parameters of the declaration an element constructs, which its attributes bind
    /// to types rather than values.
    fn type_parameters(&self, origin: &DeclarationOrigin) -> Vec<String> {
        let names = match item_at(&self.scope.workspace, origin) {
            Some(Item::Component(component)) => &component.type_params,
            Some(Item::Record(record)) => &record.type_params,
            _ => return Vec::new(),
        };
        names
            .iter()
            .map(|param| param.name.as_str().to_string())
            .collect()
    }

    // -----------------------------------------------------------------------------------------
    // The declaration table
    // -----------------------------------------------------------------------------------------

    /// The table index of the declaration at `origin`, adding it, and its bases, on first use.
    fn entry(&mut self, origin: &DeclarationOrigin) -> Option<u32> {
        if let Some(index) = self.table_index.get(origin) {
            return Some(*index);
        }
        let workspace = Arc::clone(&self.scope.workspace);
        let item = item_at(&workspace, origin)?;
        let index = self.table.len() as u32;
        self.table_index.insert(origin.clone(), index);
        self.table.push(SourceDeclaration {
            module: origin.0.clone(),
            name: item.name().as_str().to_string(),
            kind: declaration_kind(item),
            range: None,
            doc: None,
            properties: Vec::new(),
            state: Vec::new(),
            bases: Vec::new(),
            positional: None,
            cases: Vec::new(),
            ty: None,
            value_range: None,
            visualizer: None,
            bounds: None,
            units: Vec::new(),
            units_optional: None,
            suggestion_key: None,
        });

        let chain = base_chain(&workspace, origin);
        let bases = chain
            .iter()
            .filter_map(|base| self.entry(base))
            .collect::<Vec<_>>();

        // Inherited properties come first, furthest base first; a property a nearer declaration
        // writes again replaces the inherited one where it stands.
        let mut properties: Vec<SourceProperty> = Vec::new();
        for declaring in chain.iter().rev().chain(std::iter::once(origin)) {
            let Some(declaring_item) = item_at(&workspace, declaring) else {
                continue;
            };
            let inherited = declaring != origin;
            for mut property in self.own_properties(&workspace, declaring, declaring_item) {
                if inherited {
                    property.flags.push(SourceFlag::Inherited);
                    property.position = None;
                }
                match properties
                    .iter_mut()
                    .find(|existing| existing.name == property.name)
                {
                    Some(existing) => *existing = property,
                    None => properties.push(property),
                }
            }
        }

        let module = origin.0.as_str();
        let here = module == self.identity;
        let entry = &mut self.table[index as usize];
        entry.properties = properties;
        entry.bases = bases;
        entry.doc = self.scope.render_doc(module, item.doc());
        entry.range = here.then(|| self.index.range_from_bytes(item.span()));
        match item {
            Item::Component(component) => {
                entry.state = component
                    .state
                    .iter()
                    .map(|field| field_property(&workspace, &self.scope, module, field))
                    .collect();
            }
            Item::Union(union_def) => {
                entry.cases = union_def
                    .cases
                    .iter()
                    .map(|case| SourceCase {
                        name: case.name.as_str().to_string(),
                        doc: self.scope.render_doc(module, case.doc.as_ref()),
                        positional: case.positional.then_some(true),
                        properties: positioned(
                            case.positional,
                            case.fields.iter().map(|field| {
                                property(&workspace, &self.scope, module, case_field_parts(field))
                            }),
                        ),
                        units: source_units(case.units.as_ref()),
                        implicit: implicit_field(&workspace, origin, case).map(
                            |(module, field)| property(&workspace, &self.scope, &module, field),
                        ),
                    })
                    .collect();
            }
            Item::TypeAlias(alias) => {
                entry.ty = Some(type_ref_display(&alias.ty));
                entry.bounds = type_bounds(&workspace, module, &alias.ty, 0);
                let units = alias.units.as_ref();
                let units = units.or_else(|| type_units(&workspace, module, &alias.ty));
                entry.units = source_units(units);
                entry.units_optional = units_optional(units);
            }
            Item::Value(value) => {
                entry.bounds = value
                    .ty
                    .as_ref()
                    .and_then(|ty| type_bounds(&workspace, module, ty, 0));
                let units = (value.ty.as_ref()).and_then(|ty| type_units(&workspace, module, ty));
                entry.units = source_units(units);
                entry.units_optional = units_optional(units);
                entry.ty = match &value.ty {
                    Some(ty) => Some(type_ref_display(ty)),
                    None => workspace
                        .artifact(module)
                        .and_then(|artifact| artifact.type_env.get_expr_type(value.value))
                        .filter(|ty| !is_unresolved_type(ty))
                        .map(|ty| ty.to_string()),
                };
                entry.value_range = here
                    .then(|| {
                        workspace
                            .artifact(module)?
                            .lowered_module
                            .as_deref()?
                            .known_expr_span(value.value)
                    })
                    .flatten()
                    .map(|span| self.index.range_from_bytes(span));
            }
            Item::Record(record) => entry.positional = record.positional.then_some(true),
            Item::Function(_) => {}
        }
        Some(index)
    }

    // -----------------------------------------------------------------------------------------
    // Visualizers
    // -----------------------------------------------------------------------------------------

    /// Attaches each listed declaration's resolved visualizer, and lists each alias with a
    /// visualizer that types a property of a listed declaration.
    fn attach_visualizers(&mut self, visualizers: &ProgramVisualizers) {
        let workspace = Arc::clone(&self.scope.workspace);
        self.list_property_types(&workspace);
        let mut index = 0;
        while index < self.table.len() {
            let Some(origin) = self
                .table_index
                .iter()
                .find(|(_, entry)| **entry as usize == index)
                .map(|(origin, _)| origin.clone())
            else {
                index += 1;
                continue;
            };
            let chain = base_chain(&workspace, &origin);
            let resolved = visualizers.resolve(&origin, &chain);
            let kind = self.table[index].kind;
            // An element function is written as an element, so its properties read as a
            // component's do.
            let element = match kind {
                SourceDeclarationKind::Record
                | SourceDeclarationKind::Action
                | SourceDeclarationKind::Component => true,
                SourceDeclarationKind::Function => matches!(
                    item_at(&workspace, &origin),
                    Some(Item::Function(function)) if function.form == FunctionForm::Element
                ),
                _ => false,
            };
            let visualizer = if element {
                let types = property_types(&workspace, &origin, &chain);
                // A property typed by an alias with a visualizer brings that alias into the
                // table, so a reader can read the property's format.
                for (_, _, typed, _) in &types {
                    if let Some(typed) = typed {
                        let chain = base_chain(&workspace, typed);
                        if visualizers.resolve(typed, &chain).is_some() {
                            self.entry(typed);
                        }
                    }
                }
                self.element_visualizer(index, resolved, &types, visualizers)
            } else if kind == SourceDeclarationKind::Alias {
                resolved.map(|resolved| {
                    let value_kind = match item_at(&workspace, &origin) {
                        Some(Item::TypeAlias(alias)) => {
                            hint_value_kind(&workspace, &origin.0, &alias.ty, 0)
                        }
                        _ => HintValueKind::Unknown,
                    };
                    SourceVisualizer {
                        format: resolved.format,
                        editor: editor_hints(
                            &alias_hints(&workspace, &origin, visualizers),
                            value_kind,
                        ),
                        ..SourceVisualizer::default()
                    }
                })
            } else if kind == SourceDeclarationKind::Union {
                resolved.and_then(|resolved| {
                    let cases =
                        self.table[index]
                            .cases
                            .iter()
                            .filter_map(|case| {
                                let (_, description) = resolved.case_descriptions.iter().find(
                                    |(name, description)| {
                                        *name == case.name && !description.is_empty()
                                    },
                                )?;
                                Some(SourceCaseVisualizer {
                                    name: case.name.clone(),
                                    description: description.clone(),
                                })
                            })
                            .collect::<Vec<_>>();
                    (!cases.is_empty()).then(|| SourceVisualizer {
                        cases,
                        ..SourceVisualizer::default()
                    })
                })
            } else {
                None
            };
            self.table[index].visualizer = visualizer;
            index += 1;
        }
    }

    /// Lists the declaration that types each property of every element declaration listed so far,
    /// and the declaration each listed alias names, through its chain, so a reader can edit a
    /// property an element does not write: a union's cases, an alias's end. A record listed this
    /// way does not list its own properties' types, so the table stays bounded.
    fn list_property_types(&mut self, workspace: &WorkspaceDeclarations) {
        let listed: Vec<DeclarationOrigin> = (0..self.table.len())
            .filter_map(|index| self.origin_of(index))
            .collect();
        for origin in &listed {
            let item = item_at(workspace, origin);
            let element = match item {
                Some(Item::Record(_) | Item::Component(_) | Item::Union(_)) => true,
                Some(Item::Function(function)) => function.form == FunctionForm::Element,
                _ => false,
            };
            if !element {
                continue;
            }
            // A union's case is written as an element too: its base's properties, then the case's.
            let case_types: Vec<DeclarationOrigin> = match item {
                Some(Item::Union(union_def)) => union_def
                    .cases
                    .iter()
                    .flat_map(|case| case.fields.iter())
                    .filter_map(|field| {
                        let name = written_type_name(&field.ty)?;
                        workspace
                            .type_namespaces
                            .get(origin.0.as_str())?
                            .get(name.as_str())
                            .cloned()
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let chain = base_chain(workspace, origin);
            for (_, _, typed, _) in property_types(workspace, origin, &chain) {
                if let Some(typed) = typed {
                    self.entry(&typed);
                }
            }
            for typed in &case_types {
                self.entry(typed);
            }
        }
        let mut index = 0;
        while index < self.table.len() {
            // A plain value at a union edits as its implicit case's field does.
            if self.table[index].kind == SourceDeclarationKind::Union {
                let target = self.origin_of(index).and_then(|origin| {
                    let Some(Item::Union(union_def)) = item_at(workspace, &origin) else {
                        return None;
                    };
                    let mut cases = union_def.cases.iter();
                    let (module, field) =
                        cases.find_map(|case| implicit_field(workspace, &origin, case))?;
                    let name = written_type_name(field.ty)?;
                    let namespace = workspace.type_namespaces.get(module.as_str())?;
                    namespace.get(name.as_str()).cloned()
                });
                if let Some(target) = target {
                    self.entry(&target);
                }
            }
            if self.table[index].kind == SourceDeclarationKind::Alias {
                let target = self.origin_of(index).and_then(|origin| {
                    let Some(Item::TypeAlias(alias)) = item_at(workspace, &origin) else {
                        return None;
                    };
                    let name = written_type_name(&alias.ty)?;
                    workspace
                        .type_namespaces
                        .get(origin.0.as_str())?
                        .get(name.as_str())
                        .cloned()
                });
                if let Some(target) = target {
                    self.entry(&target);
                }
            }
            index += 1;
        }
    }

    /// The origin of the table's entry at `index`.
    fn origin_of(&self, index: usize) -> Option<DeclarationOrigin> {
        self.table_index
            .iter()
            .find(|(_, entry)| **entry as usize == index)
            .map(|(origin, _)| origin.clone())
    }

    /// The visualizer of a record, an action, a component or an element function: its title, id
    /// and icon, and every property once, those its property visualizers name first in their
    /// resolved order and the rest in declaration order. A declaration with no visualizer of its
    /// own still has one when a property takes a format from its type.
    fn element_visualizer(
        &self,
        index: usize,
        resolved: Option<ResolvedVisualizer>,
        types: &[PropertyType],
        visualizers: &ProgramVisualizers,
    ) -> Option<SourceVisualizer> {
        let workspace = &self.scope.workspace;
        let typed = |name: &str| types.iter().find(|(property, _, _, _)| property == name);
        let type_format = |name: &str| {
            let (_, _, typed, _) = typed(name)?;
            alias_format(workspace, typed.as_ref()?, visualizers)
        };
        let type_hints = |name: &str| {
            typed(name)
                .and_then(|(_, _, typed, _)| typed.as_ref())
                .map(|typed| alias_hints(workspace, typed, visualizers))
                .unwrap_or_default()
        };
        let value_kind = |name: &str| match typed(name) {
            Some((_, module, _, ty)) => hint_value_kind(workspace, module, ty, 0),
            None => HintValueKind::Unknown,
        };
        let names = self.table[index]
            .properties
            .iter()
            .map(|property| property.name.clone())
            .collect::<Vec<_>>();
        if resolved.is_none()
            && !names.iter().any(|name| {
                let hints = type_hints(name);
                type_format(name).is_some()
                    || !hints.attributes.is_empty()
                    || !hints.choices.is_empty()
            })
        {
            return None;
        }
        let resolved = resolved.unwrap_or_default();
        // A property's own hints win one by one over those of the alias its type names.
        let editor = |name: &str, child: Option<&crate::visualizers::ResolvedChild>| {
            // The property's own hints, the latest first, come before its type's. A reader takes
            // the first of each name that fits, so a mismatched hint, a derived visualizer's over
            // its base's or a property's over its type's, leaves the one beneath it in force.
            let mut hints = Hints {
                attributes: child.map(|child| child.hints.clone()).unwrap_or_default(),
                choices: child.map(|child| child.choices.clone()).unwrap_or_default(),
            };
            let type_hints = type_hints(name);
            hints.attributes.extend(type_hints.attributes);
            hints.choices.extend(type_hints.choices);
            editor_hints(&hints, value_kind(name))
        };
        let mut properties = resolved
            .properties
            .iter()
            .filter(|merged| names.contains(&merged.property))
            .map(|merged| SourcePropertyVisualizer {
                name: merged.property.clone(),
                label: merged.get("label").map(str::to_string),
                format: merged
                    .get("format")
                    .map(str::to_string)
                    .or_else(|| type_format(&merged.property)),
                editor: editor(&merged.property, Some(merged)),
            })
            .collect::<Vec<_>>();
        for name in names {
            if !properties.iter().any(|property| property.name == name) {
                properties.push(SourcePropertyVisualizer {
                    format: type_format(&name),
                    editor: editor(&name, None),
                    name,
                    ..SourcePropertyVisualizer::default()
                });
            }
        }
        Some(SourceVisualizer {
            title: resolved.title,
            id_position: resolved
                .id
                .as_ref()
                .map(|_| resolved.id_position.unwrap_or_else(|| "start".to_string())),
            id: resolved.id,
            icon: resolved.icon,
            label: resolved.label,
            inline: resolved.inline.map(|inline| inline == "true"),
            collapsed: resolved.collapsed.map(|collapsed| collapsed == "true"),
            preview: resolved
                .preview
                .map(|renderer| SourcePreviewVisualizer { renderer }),
            properties,
            ..SourceVisualizer::default()
        })
    }

    /// The properties a declaration writes itself.
    fn own_properties(
        &self,
        workspace: &WorkspaceDeclarations,
        origin: &DeclarationOrigin,
        item: &Item,
    ) -> Vec<SourceProperty> {
        let module = origin.0.as_str();
        match item {
            Item::Record(record) => positioned(
                record.positional,
                (record.properties.iter())
                    .map(|field| field_property(workspace, &self.scope, module, field)),
            ),
            Item::Component(component) => component
                .props
                .iter()
                .map(|field| field_property(workspace, &self.scope, module, field))
                .collect(),
            Item::Function(function) => function
                .params
                .iter()
                .map(|param| {
                    property(
                        workspace,
                        &self.scope,
                        module,
                        PropertyParts {
                            name: param.name.as_str(),
                            ty: &param.ty,
                            optional: param.optional,
                            content: param.is_content,
                            default: param.default,
                            doc: param.doc.as_ref(),
                        },
                    )
                })
                .collect(),
            Item::Value(_) | Item::TypeAlias(_) | Item::Union(_) => Vec::new(),
        }
    }
}

/// A property's name, the module that declared it, the declaration its type names as written
/// (through occurrence suffixes), and its type as written.
pub(crate) type PropertyType = (
    String,
    String,
    Option<DeclarationOrigin>,
    nx_hir::ast::TypeRef,
);

/// Each property of the declaration at `origin`, whose bases are `chain`, with the module that
/// declared it, the declaration its type names as written, through occurrence suffixes, and its
/// type as written.
pub(crate) fn property_types(
    workspace: &WorkspaceDeclarations,
    origin: &DeclarationOrigin,
    chain: &[DeclarationOrigin],
) -> Vec<PropertyType> {
    let mut types: Vec<PropertyType> = Vec::new();
    for declaring in chain.iter().rev().chain(std::iter::once(origin)) {
        let fields: Vec<(&nx_hir::Name, &nx_hir::ast::TypeRef)> =
            match item_at(workspace, declaring) {
                Some(Item::Record(record)) => record
                    .properties
                    .iter()
                    .map(|field| (&field.name, &field.ty))
                    .collect(),
                Some(Item::Component(component)) => component
                    .props
                    .iter()
                    .map(|field| (&field.name, &field.ty))
                    .collect(),
                Some(Item::Function(function)) => function
                    .params
                    .iter()
                    .map(|param| (&param.name, &param.ty))
                    .collect(),
                _ => Vec::new(),
            };
        let module = declaring.0.as_str();
        for (name, ty) in fields {
            let typed = written_type_name(ty).and_then(|type_name| {
                workspace
                    .type_namespaces
                    .get(module)?
                    .get(type_name.as_str())
                    .cloned()
            });
            let property = (
                name.as_str().to_string(),
                module.to_string(),
                typed,
                ty.clone(),
            );
            match types.iter_mut().find(|existing| existing.0 == property.0) {
                Some(existing) => *existing = property,
                None => types.push(property),
            }
        }
    }
    types
}

/// The name a type is written with, under its occurrence suffixes: `ImageUrl` for `ImageUrl?`.
fn written_type_name(ty: &nx_hir::ast::TypeRef) -> Option<&nx_hir::Name> {
    match ty {
        nx_hir::ast::TypeRef::Name(name) => Some(name),
        nx_hir::ast::TypeRef::Seq { inner, .. } => written_type_name(inner),
        // A constrained number reads as its base, which is what its hints must fit.
        nx_hir::ast::TypeRef::Constrained { base, .. } => written_type_name(base),
        _ => None,
    }
}

/// The format of the alias at `origin`: its own visualizer's, or else that of the alias it names,
/// as written.
fn alias_format(
    workspace: &WorkspaceDeclarations,
    origin: &DeclarationOrigin,
    visualizers: &ProgramVisualizers,
) -> Option<String> {
    let mut current = origin.clone();
    let mut seen = Vec::new();
    loop {
        let Some(Item::TypeAlias(alias)) = item_at(workspace, &current) else {
            return None;
        };
        if let Some(format) = visualizers
            .resolve(&current, &[])
            .and_then(|resolved| resolved.format)
        {
            return Some(format);
        }
        seen.push(current.clone());
        let next = written_type_name(&alias.ty).and_then(|name| {
            workspace
                .type_namespaces
                .get(&current.0)?
                .get(name.as_str())
                .cloned()
        })?;
        if seen.contains(&next) {
            return None;
        }
        current = next;
    }
}

/// The editor hints of the alias at `origin`: each from its own visualizer, or else from that of
/// the alias it names, as written.
fn alias_hints(
    workspace: &WorkspaceDeclarations,
    origin: &DeclarationOrigin,
    visualizers: &ProgramVisualizers,
) -> Hints {
    let mut hints = Hints::default();
    let mut current = origin.clone();
    let mut seen = Vec::new();
    loop {
        let Some(Item::TypeAlias(alias)) = item_at(workspace, &current) else {
            return hints;
        };
        if let Some(resolved) = visualizers.resolve(&current, &[]) {
            hints.attributes.extend(resolved.hints);
            hints.choices.extend(resolved.choices);
        }
        seen.push(current.clone());
        let Some(next) = written_type_name(&alias.ty).and_then(|name| {
            workspace
                .type_namespaces
                .get(&current.0)?
                .get(name.as_str())
                .cloned()
        }) else {
            return hints;
        };
        if seen.contains(&next) {
            return hints;
        }
        current = next;
    }
}

/// The editor hints that may apply to a value, as written, the first in force first: hint
/// attributes by name, as text, a name perhaps more than once, and each set of choices given. A
/// reader takes the first hint of a name that fits the value, and the first set of choices any of
/// whose choices fit.
#[derive(Debug, Clone, Default)]
struct Hints {
    attributes: Vec<(String, String)>,
    choices: Vec<Vec<VisualizerChoice>>,
}

/// What kind of value an editor hint edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HintValueKind {
    /// A real number.
    Number,
    /// A whole number: an `int`, `int32` or `int64`.
    Integer,
    /// A string.
    String,
    /// A union of cases with no properties.
    Cases,
    /// Anything else.
    Other,
    /// A type that did not resolve, which every hint is kept for.
    Unknown,
}

/// What kind of value `ty`, written in `module`, is to an editor hint: through occurrence suffixes
/// and aliases.
fn hint_value_kind(
    workspace: &WorkspaceDeclarations,
    module: &str,
    ty: &nx_hir::ast::TypeRef,
    depth: usize,
) -> HintValueKind {
    let Some(name) = written_type_name(ty) else {
        return HintValueKind::Other;
    };
    match name.as_str() {
        "int" | "int32" | "int64" => return HintValueKind::Integer,
        "float32" | "float64" => return HintValueKind::Number,
        "string" => return HintValueKind::String,
        "boolean" => return HintValueKind::Other,
        _ => {}
    }
    let Some(origin) = workspace
        .type_namespaces
        .get(module)
        .and_then(|namespace| namespace.get(name.as_str()))
    else {
        return HintValueKind::Unknown;
    };
    match item_at(workspace, origin) {
        Some(Item::TypeAlias(alias)) if depth < 16 => {
            hint_value_kind(workspace, &origin.0, &alias.ty, depth + 1)
        }
        Some(Item::Union(union_def)) => {
            if union_def.cases.iter().all(|case| case.is_fieldless()) {
                HintValueKind::Cases
            } else {
                HintValueKind::Other
            }
        }
        Some(_) => HintValueKind::Other,
        None => HintValueKind::Unknown,
    }
}

/// Whether the editor hint `key=value` fits a value of `kind`. Analysis reports a hint that does not
/// fit as `editor-hint-mismatch`, and a reader never sees it.
fn hint_fits(key: &str, value: &str, kind: HintValueKind) -> bool {
    let fits = |needs: HintValueKind| {
        kind == HintValueKind::Unknown
            || kind == needs
            || (needs == HintValueKind::Number && kind == HintValueKind::Integer)
    };
    match key {
        "editor" => match value {
            "field" => fits(HintValueKind::Number),
            "dropdown" => fits(HintValueKind::Cases),
            _ => false,
        },
        "min" | "max" | "step" => fits(HintValueKind::Number),
        "multiline" | "placeholder" => fits(HintValueKind::String),
        _ => false,
    }
}

/// The choices among `choices` that fit a value of `kind`, typed as `setValue` takes them: number
/// literals for a number, string literals for a string. Analysis reports any other as
/// `editor-hint-mismatch`.
fn fitting_choices(choices: &[VisualizerChoice], kind: HintValueKind) -> Vec<SourceChoice> {
    choices
        .iter()
        .filter_map(|choice| {
            let value = match (&choice.value, kind) {
                (
                    VisualizerAttribute::Number(number),
                    HintValueKind::Number | HintValueKind::Integer | HintValueKind::Unknown,
                ) => {
                    // A whole number takes no fraction, which analysis reports.
                    if kind == HintValueKind::Integer && number.0.fract() != 0.0 {
                        return None;
                    }
                    SourceEditValue::Number {
                        text: choice
                            .number_text
                            .clone()
                            .unwrap_or_else(|| number.0.to_string()),
                    }
                }
                (
                    VisualizerAttribute::Text(text),
                    HintValueKind::String | HintValueKind::Unknown,
                ) => SourceEditValue::String {
                    value: text.clone(),
                },
                _ => return None,
            };
            Some(SourceChoice {
                value,
                label: choice.label.clone(),
            })
        })
        .collect()
}

/// The editor hints among `hints` that fit a value of `kind`, or `None` when none does. A hint
/// that does not fit is left out, and so is a range whose `min` is above its `max`, which analysis
/// reports as `editor-hint-range`.
fn editor_hints(hints: &Hints, kind: HintValueKind) -> Option<SourceEditorHints> {
    let get = |name: &str| {
        hints
            .attributes
            .iter()
            .find(|(key, value)| key == name && hint_fits(key, value, kind))
            .map(|(_, value)| value.as_str())
    };
    let number = |name: &str| hint_number(hints, name, kind).map(SourceNumber);
    let (mut min, mut max) = (number("min"), number("max"));
    if let (Some(low), Some(high)) = (&min, &max) {
        if low.0 > high.0 {
            (min, max) = (None, None);
        }
    }
    let editor = SourceEditorHints {
        kind: get("editor").map(str::to_string),
        min,
        max,
        step: number("step"),
        multiline: get("multiline")
            .filter(|value| *value == "true")
            .map(|_| true),
        placeholder: get("placeholder").map(str::to_string),
        choices: hints
            .choices
            .iter()
            .map(|choices| fitting_choices(choices, kind))
            .find(|fitting| !fitting.is_empty())
            .unwrap_or_default(),
    };
    (editor != SourceEditorHints::default()).then_some(editor)
}

/// The `editor-hint-range` warnings of the visualizer declarations `module` holds: each where the
/// range a property or an alias reads is empty only once the hints it merges with are in, as a
/// `PropertyVisualizer`'s `min=100` over its type's `max=64`, or a derived visualizer's over its
/// base's. Each is at the declaration's `min` or `max` that takes part, with its message.
///
/// <para>One visualizer element's own empty range is analysis's to report, and so are a hint that
/// does not fit and a `min` or `max` its property's constraint does not admit; none is reported
/// again here.</para>
pub(crate) fn merged_range_warnings(
    workspace: &WorkspaceDeclarations,
    visualizers: &ProgramVisualizers,
    module: &str,
) -> Vec<(ByteTextRange, String)> {
    let Some(lowered) = workspace
        .artifact(module)
        .and_then(|artifact| artifact.lowered_module.as_deref())
    else {
        return Vec::new();
    };
    let parts = |expr: ExprId| match lowered.expr(expr) {
        Expr::Element { element, .. } => {
            let element = lowered.element(*element);
            Some((element.properties.clone(), element.content.clone()))
        }
        _ => None,
    };
    let mut warnings = Vec::new();
    for (origin, visualizer) in visualizers.declared_in(module) {
        let Some(declaration) = lowered.visualizers().get(visualizer.index) else {
            continue;
        };
        let Some((properties, content)) = parts(declaration.value) else {
            continue;
        };
        match visualizer.value.record {
            nx_hir::VisualizerRecord::Function | nx_hir::VisualizerRecord::Union => {}
            nx_hir::VisualizerRecord::Value => {
                let Some(Item::TypeAlias(alias)) = item_at(workspace, origin) else {
                    continue;
                };
                let kind = hint_value_kind(workspace, &origin.0, &alias.ty, 0);
                let hints = alias_hints(workspace, origin, visualizers);
                warnings.extend(merged_range_warning(
                    &properties,
                    &visualizer.value.attributes,
                    &hints,
                    kind,
                    type_interval(workspace, &origin.0, &alias.ty, 0),
                    "this type",
                ));
            }
            nx_hir::VisualizerRecord::Element => {
                let chain = base_chain(workspace, origin);
                let types = property_types(workspace, origin, &chain);
                let resolved = visualizers.resolve(origin, &chain).unwrap_or_default();
                for (child, written) in content.iter().zip(&visualizer.value.children) {
                    let Some((child_properties, _)) = parts(*child) else {
                        continue;
                    };
                    let Some(name) = written.attribute("property").map(VisualizerAttribute::text)
                    else {
                        continue;
                    };
                    let Some((_, type_module, typed, ty)) =
                        types.iter().find(|(property, _, _, _)| *property == name)
                    else {
                        continue;
                    };
                    let mut hints = Hints {
                        attributes: resolved
                            .properties
                            .iter()
                            .find(|merged| merged.property == name)
                            .map(|merged| merged.hints.clone())
                            .unwrap_or_default(),
                        choices: Vec::new(),
                    };
                    if let Some(typed) = typed {
                        hints
                            .attributes
                            .extend(alias_hints(workspace, typed, visualizers).attributes);
                    }
                    warnings.extend(merged_range_warning(
                        &child_properties,
                        &written.attributes,
                        &hints,
                        hint_value_kind(workspace, type_module, ty, 0),
                        type_interval(workspace, type_module, ty, 0),
                        &format!("'{name}'"),
                    ));
                }
            }
        }
    }
    warnings.sort_by_key(|(range, _)| (range.start(), range.end()));
    warnings
}

/// The warning for one visualizer element whose `min` or `max`, written as `properties` and read
/// as `written`, makes the range of `hints` empty, where its own range is not. A hint outside
/// `constraint`, the value's own interval, is left to analysis, which reports it as outside.
fn merged_range_warning(
    properties: &[nx_hir::Property],
    written: &[(String, VisualizerAttribute)],
    hints: &Hints,
    kind: HintValueKind,
    constraint: Option<(nx_types::Primitive, nx_hir::ast::Interval)>,
    subject: &str,
) -> Option<(ByteTextRange, String)> {
    let own = |name: &str| {
        written
            .iter()
            .find(|(key, value)| key == name && hint_fits(key, &value.text(), kind))
            .and_then(|(_, value)| value.text().parse::<f64>().ok())
    };
    let (own_min, own_max) = (own("min"), own("max"));
    if let (Some(low), Some(high)) = (own_min, own_max) {
        if low > high {
            return None;
        }
    }
    let (Some(min), Some(max)) = (
        hint_number(hints, "min", kind),
        hint_number(hints, "max", kind),
    ) else {
        return None;
    };
    if min <= max {
        return None;
    }
    let at = if own_min == Some(min) {
        "min"
    } else if own_max == Some(max) {
        "max"
    } else {
        return None;
    };
    if let Some((base, interval)) = constraint {
        let value = if at == "min" { min } else { max };
        let at_base = if base == nx_types::Primitive::Float32 {
            f64::from(value as f32)
        } else {
            value
        };
        if !interval.contains(at_base) {
            return None;
        }
    }
    let span = properties
        .iter()
        .find(|property| property.key.as_str() == at)?
        .span;
    Some((
        ByteTextRange::new(span.start(), span.end()),
        format!(
            "With the hints it merges with, {subject} reads 'min' ({min}) above 'max' ({max}), so the range is empty and a viewer ignores both"
        ),
    ))
}

/// The number the first hint `name` among `hints` that fits a value of `kind` gives.
fn hint_number(hints: &Hints, name: &str, kind: HintValueKind) -> Option<f64> {
    hints
        .attributes
        .iter()
        .find(|(key, value)| key == name && hint_fits(key, value, kind))
        .and_then(|(_, value)| value.parse::<f64>().ok())
}

/// What a property is made of, whichever kind of declaration wrote it.
struct PropertyParts<'i> {
    name: &'i str,
    ty: &'i nx_hir::ast::TypeRef,
    optional: bool,
    content: bool,
    default: Option<ExprId>,
    doc: Option<&'i Doc>,
}

fn record_field_parts(field: &RecordField) -> PropertyParts<'_> {
    PropertyParts {
        name: field.name.as_str(),
        ty: &field.ty,
        optional: field.optional,
        content: field.is_content,
        default: field.default,
        doc: field.doc.as_ref(),
    }
}

fn case_field_parts(field: &UnionCaseField) -> PropertyParts<'_> {
    PropertyParts {
        name: field.name.as_str(),
        ty: &field.ty,
        optional: field.optional,
        content: field.is_content,
        default: field.default,
        doc: field.doc.as_ref(),
    }
}

/// The declared fields of a record or a case, with their positions when it is `positional`.
fn positioned(
    positional: bool,
    properties: impl Iterator<Item = SourceProperty>,
) -> Vec<SourceProperty> {
    (0..)
        .zip(properties)
        .map(|(position, property)| SourceProperty {
            position: positional.then_some(position),
            ..property
        })
        .collect()
}

fn field_property(
    workspace: &WorkspaceDeclarations,
    scope: &DocumentScope,
    module: &str,
    field: &RecordField,
) -> SourceProperty {
    property(workspace, scope, module, record_field_parts(field))
}

fn property(
    workspace: &WorkspaceDeclarations,
    scope: &DocumentScope,
    module: &str,
    parts: PropertyParts<'_>,
) -> SourceProperty {
    let mut flags = Vec::new();
    if parts.optional {
        flags.push(SourceFlag::Optional);
    }
    if parts.content {
        flags.push(SourceFlag::Content);
    }
    let units = type_units(workspace, module, parts.ty);
    SourceProperty {
        name: parts.name.to_string(),
        ty: type_ref_display(parts.ty),
        default: parts
            .default
            .and_then(|default| default_text(workspace, module, default)),
        doc: scope.render_doc(module, parts.doc),
        position: None,
        flags,
        bounds: type_bounds(workspace, module, parts.ty, 0),
        units: source_units(units),
        units_optional: units_optional(units),
        suggestion_key: None,
    }
}

/// The bounds of the interval `ty` admits, read in `module` through aliases, for a constrained
/// type or a sequence or optional of one.
fn type_bounds(
    workspace: &WorkspaceDeclarations,
    module: &str,
    ty: &nx_hir::ast::TypeRef,
    depth: usize,
) -> Option<SourceBounds> {
    let (_, interval) = type_interval(workspace, module, ty, depth)?;
    Some(source_bounds(interval))
}

fn source_bounds(interval: nx_hir::ast::Interval) -> SourceBounds {
    let end = |end: Option<nx_hir::ast::IntervalEnd>| end.map(|end| SourceNumber(end.value.0));
    let exclusive =
        |end: Option<nx_hir::ast::IntervalEnd>| end.filter(|end| end.exclusive).map(|_| true);
    SourceBounds {
        min: end(interval.low),
        max: end(interval.high),
        min_exclusive: exclusive(interval.low),
        max_exclusive: exclusive(interval.high),
    }
}

/// The field a plain value fills when `case`, of the union at `union`, is implicit, with the module
/// that declares it: the one field, inherited ones included, that construction must supply.
fn implicit_field<'w>(
    workspace: &'w WorkspaceDeclarations,
    union: &DeclarationOrigin,
    case: &'w UnionCaseDef,
) -> Option<(String, PropertyParts<'w>)> {
    case.implicit?;
    let mut fields: Vec<_> = (case.fields.iter())
        .map(|field| (union.0.clone(), case_field_parts(field)))
        .collect();
    for base in base_chain(workspace, union) {
        let Some(Item::Record(record)) = item_at(workspace, &base) else {
            continue;
        };
        for field in &record.properties {
            if fields
                .iter()
                .all(|(_, own)| own.name != field.name.as_str())
            {
                fields.push((base.0.clone(), record_field_parts(field)));
            }
        }
    }
    fields.retain(|(_, field)| !field.optional && field.default.is_none());
    let field = fields.pop();
    field.filter(|_| fields.is_empty())
}

fn source_units(clause: Option<&nx_hir::UnitsClause>) -> Vec<SourceUnit> {
    clause
        .into_iter()
        .flat_map(|clause| &clause.units)
        .map(|unit| SourceUnit {
            name: unit.name.to_string(),
            factor: SourceNumber(unit.factor.parse().unwrap_or(f64::NAN)),
        })
        .collect()
}

fn units_optional(clause: Option<&nx_hir::UnitsClause>) -> Option<bool> {
    clause.filter(|clause| clause.optional).map(|_| true)
}

/// The units the numeric type `ty`, or a sequence or optional of one, declares, read in `module`
/// through aliases: the nearest alias that declares some gives them.
fn type_units<'w>(
    workspace: &'w WorkspaceDeclarations,
    module: &'w str,
    ty: &'w nx_hir::ast::TypeRef,
) -> Option<&'w nx_hir::UnitsClause> {
    use nx_hir::ast::TypeRef;
    let (mut module, mut current) = (module, ty);
    for _ in 0..16 {
        while let TypeRef::Seq { inner, .. } | TypeRef::Constrained { base: inner, .. } = current {
            current = inner;
        }
        let TypeRef::Name(name) = current else {
            break;
        };
        let origin = workspace
            .type_namespaces
            .get(module)
            .and_then(|namespace| namespace.get(name.as_str()))?;
        let Item::TypeAlias(alias) = item_at(workspace, origin)? else {
            break;
        };
        if alias.units.is_some() {
            return alias.units.as_ref();
        }
        (module, current) = (&origin.0, &alias.ty);
    }
    None
}

/// The base and the interval of a constrained `ty`, the item type's for a sequence or an
/// optional, intersected through every alias it names; `None` when nothing constrains it.
pub(crate) fn type_interval(
    workspace: &WorkspaceDeclarations,
    module: &str,
    ty: &nx_hir::ast::TypeRef,
    depth: usize,
) -> Option<(nx_types::Primitive, nx_hir::ast::Interval)> {
    let (primitive, interval) = numeric_interval(workspace, module, ty, depth)?;
    match nx_types::Type::constrained(primitive, interval) {
        nx_types::Type::Constrained { base, interval, .. } => Some((base, interval)),
        _ => None,
    }
}

/// The numeric primitive `ty` resolves to through its aliases, with the interval its constraints
/// leave, which is the whole type's when nothing constrains it; `None` when `ty` is no number.
fn numeric_interval(
    workspace: &WorkspaceDeclarations,
    module: &str,
    ty: &nx_hir::ast::TypeRef,
    depth: usize,
) -> Option<(nx_types::Primitive, nx_hir::ast::Interval)> {
    use nx_hir::ast::TypeRef;
    if depth >= 16 {
        return None;
    }
    match ty {
        TypeRef::Seq { inner, .. } => numeric_interval(workspace, module, inner, depth + 1),
        TypeRef::Constrained { base, pattern, .. } => {
            let (primitive, outer) = numeric_interval(workspace, module, base, depth + 1)?;
            let interval = nx_types::pattern_interval_at(primitive, pattern)?.intersect(&outer);
            Some((primitive, interval))
        }
        TypeRef::Name(name) => {
            if let Some(primitive) = nx_types::Primitive::from_name(name.as_str()) {
                return Some((primitive, nx_hir::ast::Interval::ALL));
            }
            let origin = workspace
                .type_namespaces
                .get(module)
                .and_then(|namespace| namespace.get(name.as_str()))?;
            match item_at(workspace, origin) {
                Some(Item::TypeAlias(alias)) => {
                    numeric_interval(workspace, &origin.0, &alias.ty, depth + 1)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A default as its declaring module wrote it.
fn default_text(
    workspace: &WorkspaceDeclarations,
    module: &str,
    default: ExprId,
) -> Option<String> {
    let span = workspace
        .artifact(module)?
        .lowered_module
        .as_deref()?
        .known_expr_span(default)?;
    let source = workspace.sources.get(module)?;
    source
        .get(usize::from(span.start())..usize::from(span.end()))
        .map(str::to_string)
}

pub(crate) fn item_at<'w>(
    workspace: &'w WorkspaceDeclarations,
    origin: &DeclarationOrigin,
) -> Option<&'w Item> {
    workspace
        .artifact(&origin.0)?
        .lowered_module
        .as_deref()?
        .item_by_definition(origin.1)
}

/// The bases of the declaration at `origin`, nearest first, each resolved in the module of the
/// declaration that names it.
pub(crate) fn base_chain(
    workspace: &WorkspaceDeclarations,
    origin: &DeclarationOrigin,
) -> Vec<DeclarationOrigin> {
    let mut chain: Vec<DeclarationOrigin> = Vec::new();
    let mut current = origin.clone();
    loop {
        let base = match item_at(workspace, &current) {
            Some(Item::Record(record)) => record.base.as_ref(),
            Some(Item::Component(component)) => component.base.as_ref(),
            Some(Item::Union(union_def)) => union_def.base.as_ref(),
            _ => None,
        };
        let Some(base) = base else {
            break;
        };
        let kind = workspace
            .by_origin
            .get(&current)
            .map(|declaration| declaration.kind);
        let resolved = kind
            .and_then(|kind| workspace.base_origin(&current, base.as_str(), kind))
            .or_else(|| {
                workspace
                    .type_namespaces
                    .get(&current.0)?
                    .get(base.as_str())
                    .cloned()
            });
        // A cycle is a declaration error the compiler reports; here it ends the chain.
        match resolved {
            Some(next) if next != *origin && !chain.contains(&next) => {
                chain.push(next.clone());
                current = next;
            }
            _ => break,
        }
    }
    chain
}

fn declaration_kind(item: &Item) -> SourceDeclarationKind {
    match item {
        Item::Function(_) => SourceDeclarationKind::Function,
        Item::Value(_) => SourceDeclarationKind::Value,
        Item::Component(_) => SourceDeclarationKind::Component,
        Item::TypeAlias(_) => SourceDeclarationKind::Alias,
        Item::Union(_) => SourceDeclarationKind::Union,
        Item::Record(record) if record.kind == RecordKind::Action => SourceDeclarationKind::Action,
        Item::Record(_) => SourceDeclarationKind::Record,
    }
}

/// Whether a node names nothing, so its key is taken from the sibling it precedes.
fn is_anonymous(role: SourceRole) -> bool {
    matches!(
        role,
        SourceRole::Comment | SourceRole::DocComment | SourceRole::Unparsed
    )
}

fn role_name(role: SourceRole) -> &'static str {
    match role {
        SourceRole::DocComment => "docComment",
        SourceRole::Unparsed => "unparsed",
        _ => "comment",
    }
}

/// The number in `-5` that is written as an expression, with nothing between it and its sign.
fn negative_number(node: SyntaxNode<'_>) -> Option<SyntaxNode<'_>> {
    let sign = descendant(node, SyntaxKind::PREFIX_UNARY_EXPRESSION)?;
    let digits = node.text().strip_prefix('-')?;
    let number = sign.child_by_field("operand")?;
    let is_number = digits.starts_with(|c: char| c.is_ascii_digit());
    (sign.span() == node.span() && is_number && number.text() == digits)
        .then(|| {
            descendant(number, SyntaxKind::LITERAL)
                .or_else(|| descendant(number, SyntaxKind::SUFFIXED_LITERAL))
        })
        .flatten()
        .filter(|literal| literal.text() == digits)
}

/// Each child of `node`, tokens included, with the field it fills.
fn fields(node: SyntaxNode<'_>) -> Vec<(Option<&'static str>, SyntaxNode<'_>)> {
    let raw = node.raw();
    node.children_with_tokens()
        .enumerate()
        .map(|(index, child)| (raw.field_name_for_child(index as u32), child))
        .collect()
}

/// The items and the trivia of a list, through the hidden list nodes that group items.
fn parts(node: SyntaxNode<'_>) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    for child in node.children_with_tokens() {
        if child.raw().is_error() || child.raw().is_missing() || child.kind().is_comment() {
            parts.push(Part::Trivia(child));
        } else if !child.raw().is_named() {
            continue;
        } else if child.kind() == SyntaxKind::ELEMENTS_EXPRESSION {
            parts.extend(self::parts(child));
        } else {
            parts.push(Part::Item(child));
        }
    }
    parts
}

/// A name as the source writes it, or none where the parser invented it to recover.
fn written(name: String) -> Option<String> {
    (!name.is_empty()).then_some(name)
}

fn field_text(node: SyntaxNode<'_>, field: &str) -> Option<String> {
    node.child_by_field(field).map(spell)
}

fn field_kind_text(node: SyntaxNode<'_>, kind: SyntaxKind) -> Option<String> {
    node.children()
        .find(|child| child.kind() == kind)
        .map(|child| child.text().to_string())
}

/// The first descendant of `node` of `kind`, `node` included.
fn descendant(node: SyntaxNode<'_>, kind: SyntaxKind) -> Option<SyntaxNode<'_>> {
    if node.kind() == kind {
        return Some(node);
    }
    node.children().find_map(|child| descendant(child, kind))
}

/// The name a written type is declared under: the named type at its root, under any occurrence
/// suffix or parentheses.
fn type_name(node: SyntaxNode<'_>) -> Option<String> {
    match node.kind() {
        SyntaxKind::TYPE => node.children().next().and_then(type_name),
        SyntaxKind::PARENTHESIZED_TYPE => node.child_by_field("type").and_then(type_name),
        SyntaxKind::USER_DEFINED_TYPE | SyntaxKind::QUALIFIED_NAME => Some(spell(node)),
        SyntaxKind::APPLIED_TYPE => node.child_by_field("name").map(spell),
        SyntaxKind::CONTEXTUAL_NAME => field_kind_text(node, SyntaxKind::IDENTIFIER),
        _ => None,
    }
}

/// The text of `node` without its comments, with each run of whitespace or comments between two
/// tokens written as one space.
fn spell(node: SyntaxNode<'_>) -> String {
    fn tokens<'t>(node: SyntaxNode<'t>, into: &mut Vec<SyntaxNode<'t>>) {
        if node.kind().is_comment() || node.raw().is_missing() {
            return;
        }
        if node.raw().child_count() == 0 {
            into.push(node);
            return;
        }
        for child in node.children_with_tokens() {
            tokens(child, into);
        }
    }
    let mut leaves = Vec::new();
    tokens(node, &mut leaves);
    let mut spelled = String::new();
    let mut end = None;
    for leaf in leaves {
        if end.is_some_and(|end| end < leaf.start_byte()) {
            spelled.push(' ');
        }
        spelled.push_str(leaf.text());
        end = Some(leaf.end_byte());
    }
    spelled
}

/// Gives a node the swatch for a statically known color, or the reason it is not a color.
fn set_swatch(node: &mut SourceNode, value: Result<nx_value::NxValue, nx_value::color::Error>) {
    match swatch(value) {
        Ok((color, outside)) => {
            node.color = Some(color);
            node.color_outside_srgb = outside;
        }
        Err(error) => node.color_error = Some(error),
    }
}

/// The swatch text of a statically known color and whether it is outside sRGB, or the reason it
/// is not a color.
fn swatch(
    value: Result<nx_value::NxValue, nx_value::color::Error>,
) -> Result<(String, bool), String> {
    match value.and_then(|value| nx_value::color::read(&value)) {
        Ok(color) => Ok((
            nx_value::color::swatch(color),
            nx_value::color::outside_srgb(color),
        )),
        Err(error) => Err(format!("{}: {}", error.code, error.message)),
    }
}
