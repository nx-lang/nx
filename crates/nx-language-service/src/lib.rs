//! Protocol-independent editor language service for NX.

mod bare_names;
#[cfg(test)]
mod bare_names_tests;
mod environment;
#[cfg(test)]
mod environment_tests;
mod hover;
#[cfg(test)]
mod key_tests;
mod positional;
#[cfg(test)]
mod positional_tests;
mod positions;
mod source_edit;
#[cfg(test)]
mod source_edit_tests;
mod source_tree;
#[cfg(test)]
mod source_tree_tests;
mod spread;
#[cfg(test)]
mod spread_tests;
#[cfg(test)]
mod suggestions_tests;
mod value_tags;
#[cfg(test)]
mod value_tags_tests;
mod visualizers;
mod with;

pub use source_edit::{SourceEdit, SourceEditAnswer, SourceEditRefusal, SourceEditValue, TextEdit};
pub use source_tree::{
    SourceBounds, SourceCase, SourceCaseVisualizer, SourceChoice, SourceDeclaration,
    SourceDeclarationKind, SourceEditorHints, SourceFlag, SourceNode, SourceNumber, SourcePlace,
    SourcePreview, SourcePreviewKind, SourcePreviewVisualizer, SourceProperty,
    SourcePropertyVisualizer, SourceRole, SourceSuggestion, SourceSuggestionGroup,
    SourceSuggestionGroupKind, SourceTree, SourceTreeOptions, SourceTreeVisualizers, SourceUnit,
    SourceVisualizer,
};

use nx_hir::{
    ast::TypeRef, Doc, Item, LocalDefinitionId, LoweredModule, PreparedBinding, PreparedNamespace,
    RecordKind,
};
use nx_program::{
    analyze_workspace_modules, validate_workspace, NxDiagnostic, NxDiagnosticLabel, NxSeverity,
    NxWorkspace, NxWorkspaceInputError, NxWorkspaceModule, ProgramBuildContext,
};
use nx_syntax::{parse_str, SyntaxKind, SyntaxNode};
use nx_types::{ModuleArtifact, TypeEnvironment};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use text_size::TextRange as ByteTextRange;
use url::Url;

const KEYWORD_COMPLETIONS: &[&str] = &[
    "import",
    "from",
    "as",
    "export",
    "private",
    "abstract",
    "external",
    "type",
    "action",
    "component",
    "let",
    "if",
    "else",
    "for",
    "in",
    "match",
    "true",
    "false",
    "environment",
    "provide",
    "env",
];

const PRIMITIVE_TYPE_COMPLETIONS: &[&str] = &nx_syntax::PRIMITIVE_TYPE_NAMES;

/// Built-in type names that are valid in type position but are not primitives.
const BUILTIN_TYPE_COMPLETIONS: &[&str] = &nx_syntax::BUILTIN_TYPE_NAMES;

/// Client-owned document URI.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DocumentUri(String);

impl DocumentUri {
    /// Creates a URI from an editor-provided string.
    pub fn new(uri: impl Into<String>) -> Self {
        Self(uri.into())
    }

    /// Returns the URI string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocumentUri {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for DocumentUri {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for DocumentUri {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

/// Normalized NX workspace identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NxIdentity(String);

impl NxIdentity {
    /// Creates and normalizes an NX workspace identity.
    pub fn new(identity: impl AsRef<str>) -> Result<Self, SnapshotError> {
        Ok(Self(normalize_identity(identity.as_ref())?))
    }

    /// Returns the normalized identity string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NxIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Monotonically increasing editor document version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DocumentVersion(i32);

impl DocumentVersion {
    /// Creates a document version value.
    pub fn new(value: i32) -> Self {
        Self(value)
    }

    /// Returns the raw version number.
    pub fn value(self) -> i32 {
        self.0
    }
}

/// Zero-based editor text position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPosition {
    /// Zero-based line number.
    pub line: u32,
    /// Zero-based character offset in the line.
    pub character: u32,
}

impl TextPosition {
    /// Creates a text position.
    pub fn new(line: u32, character: u32) -> Self {
        Self { line, character }
    }
}

/// Editor text range with byte offsets preserved for staleness and query checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorRange {
    /// Range start.
    pub start: TextPosition,
    /// Range end.
    pub end: TextPosition,
    /// Start byte offset in the source text.
    pub start_byte: u32,
    /// End byte offset in the source text.
    pub end_byte: u32,
}

/// One document submitted to a language-service snapshot.
#[derive(Debug, Clone)]
pub struct DocumentInput {
    uri: DocumentUri,
    identity: Option<NxIdentity>,
    version: Option<DocumentVersion>,
    source: Arc<str>,
}

impl DocumentInput {
    /// Creates a document input whose NX identity will be derived from its URI.
    pub fn new(uri: impl Into<DocumentUri>, source: impl Into<Arc<str>>) -> Self {
        Self {
            uri: uri.into(),
            identity: None,
            version: None,
            source: source.into(),
        }
    }

    /// Sets an explicit normalized NX identity.
    pub fn with_identity(mut self, identity: impl AsRef<str>) -> Result<Self, SnapshotError> {
        self.identity = Some(NxIdentity::new(identity)?);
        Ok(self)
    }

    /// Sets an editor version.
    pub fn with_version(mut self, version: i32) -> Self {
        self.version = Some(DocumentVersion::new(version));
        self
    }
}

/// One immutable document in a workspace snapshot.
#[derive(Debug, Clone)]
pub struct DocumentSnapshot {
    uri: DocumentUri,
    identity: NxIdentity,
    version: Option<DocumentVersion>,
    source: Arc<str>,
}

impl DocumentSnapshot {
    /// Returns the client URI.
    pub fn uri(&self) -> &DocumentUri {
        &self.uri
    }

    /// Returns the normalized NX identity.
    pub fn identity(&self) -> &NxIdentity {
        &self.identity
    }

    /// Returns the editor version, if one was supplied.
    pub fn version(&self) -> Option<DocumentVersion> {
        self.version
    }

    /// Returns the source text.
    pub fn source(&self) -> &str {
        &self.source
    }
}

/// Immutable logical editor workspace snapshot.
#[derive(Debug, Clone)]
pub struct WorkspaceSnapshot {
    documents: Vec<DocumentSnapshot>,
    by_uri: FxHashMap<DocumentUri, usize>,
    by_identity: FxHashMap<String, usize>,
    /// The workspace analysis every completion request reads, computed at most once.
    ///
    /// <para>Building it type checks every module in the workspace. A snapshot is immutable, so
    /// the result is too, and a keystroke cannot afford to derive it again — the plain keyword
    /// path pays for it as much as the ones that use it.</para>
    declarations: OnceLock<Arc<WorkspaceDeclarations>>,
    /// The libraries every query in this snapshot can see.
    ///
    /// <para>Visibility is a property of the whole analysis the snapshot caches once, so the
    /// context belongs to the snapshot, not to a query: a per-query context would either
    /// invalidate the cache or silently answer from the wrong one.</para>
    build_context: ProgramBuildContext,
}

impl WorkspaceSnapshot {
    /// Builds a snapshot from filesystem-backed and virtual documents.
    pub fn from_documents(
        workspace_root: Option<impl AsRef<Path>>,
        documents: Vec<DocumentInput>,
    ) -> Result<Self, SnapshotError> {
        let workspace_root = workspace_root.map(|root| root.as_ref().to_path_buf());
        let mut snapshots = Vec::with_capacity(documents.len());
        let mut by_uri = FxHashMap::default();
        let mut by_identity = FxHashMap::default();

        for input in documents {
            let identity = match input.identity {
                Some(identity) => identity,
                None => identity_from_uri(&input.uri, workspace_root.as_deref())?,
            };
            let snapshot = DocumentSnapshot {
                uri: input.uri,
                identity,
                version: input.version,
                source: input.source,
            };

            if by_uri
                .insert(snapshot.uri.clone(), snapshots.len())
                .is_some()
            {
                return Err(SnapshotError::DuplicateUri(snapshot.uri.to_string()));
            }
            if by_identity
                .insert(snapshot.identity.as_str().to_string(), snapshots.len())
                .is_some()
            {
                return Err(SnapshotError::DuplicateIdentity(
                    snapshot.identity.as_str().to_string(),
                ));
            }

            snapshots.push(snapshot);
        }

        Ok(Self {
            documents: snapshots,
            by_uri,
            by_identity,
            declarations: OnceLock::new(),
            build_context: ProgramBuildContext::empty(),
        })
    }

    /// Analyzes the snapshot against `build_context`, so that every library the context makes
    /// visible is visible to diagnostics, hover, completion, and symbols, under the same rules
    /// the compiler applies.
    ///
    /// <para>Discards any analysis already computed: the context decides what the analysis
    /// sees, so it has to be set before the first query.</para>
    pub fn with_build_context(mut self, build_context: ProgramBuildContext) -> Self {
        self.build_context = build_context;
        self.declarations = OnceLock::new();
        self
    }

    /// Returns all snapshot documents.
    pub fn documents(&self) -> &[DocumentSnapshot] {
        &self.documents
    }

    /// Returns one document by URI.
    pub fn document(&self, uri: &DocumentUri) -> Option<&DocumentSnapshot> {
        self.by_uri.get(uri).map(|index| &self.documents[*index])
    }

    /// Whether the snapshot holds a document with this NX identity.
    fn has_identity(&self, identity: &str) -> bool {
        self.by_identity.contains_key(identity)
    }

    /// The libraries every query in this snapshot can see.
    fn build_context(&self) -> &ProgramBuildContext {
        &self.build_context
    }

    /// Computes editor diagnostics for every submitted document.
    pub fn diagnostics(&self) -> Result<Vec<DocumentDiagnostics>, SnapshotError> {
        Ok(self.diagnostic_report()?.documents)
    }

    /// Computes editor diagnostics plus diagnostics that are not tied to any submitted document.
    pub fn diagnostic_report(&self) -> Result<DiagnosticReport, SnapshotError> {
        let workspace = self.to_workspace()?;
        let mut diagnostics = validate_workspace(&workspace, &self.build_context);
        diagnostics.extend(self.merged_hint_diagnostics());
        diagnostics.extend(self.color_diagnostics());
        Ok(self.project_diagnostic_report(&diagnostics))
    }

    /// The `editor-hint-range` warnings of each document's visualizer declarations whose range is
    /// empty only once merged with the hints of the program's other visualizer declarations, which
    /// analysis, checking one visualizer element at a time, does not see.
    fn merged_hint_diagnostics(&self) -> Vec<NxDiagnostic> {
        let declarations = self.workspace_declarations();
        let mut found = Vec::new();
        for document in &self.documents {
            let identity = document.identity.as_str();
            let holds_visualizers = declarations
                .artifact(identity)
                .and_then(|artifact| artifact.lowered_module.as_deref())
                .is_some_and(|module| !module.visualizers().is_empty());
            if !holds_visualizers {
                continue;
            }
            let visualizers = visualizers::ProgramVisualizers::gather(
                &declarations,
                identity,
                |identity| self.has_identity(identity),
                self.build_context(),
                &[],
            );
            let index = LineIndex::new(document.source());
            for (range, message) in
                source_tree::merged_range_warnings(&declarations, &visualizers, identity)
            {
                let (start, end): (usize, usize) = (range.start().into(), range.end().into());
                let (from, to) = (
                    index.byte_offset_to_position(start),
                    index.byte_offset_to_position(end),
                );
                found.push(NxDiagnostic {
                    severity: NxSeverity::Warning,
                    code: Some("editor-hint-range".to_string()),
                    message,
                    labels: vec![NxDiagnosticLabel {
                        file: identity.to_string(),
                        span: nx_program::NxTextSpan {
                            start_byte: start as i32,
                            end_byte: end as i32,
                            start_line: from.line as i32 + 1,
                            start_column: from.character as i32 + 1,
                            end_line: to.line as i32 + 1,
                            end_column: to.character as i32 + 1,
                        },
                        message: None,
                        primary: true,
                    }],
                    help: None,
                    note: None,
                });
            }
        }
        found
    }

    fn color_diagnostics(&self) -> Vec<NxDiagnostic> {
        let mut found = Vec::new();
        for document in &self.documents {
            let Ok(tree) = self.source_tree(&document.uri) else {
                continue;
            };
            let index = LineIndex::new(document.source());
            for (at, node) in tree.nodes.iter().enumerate() {
                let Some(error) = &node.color_error else {
                    continue;
                };
                let Some((code, message)) = error.split_once(": ") else {
                    continue;
                };
                let field = message.rsplit(": ").next().unwrap_or("");
                let channel = match field {
                    "r" => Some(0),
                    "g" => Some(1),
                    "b" => Some(2),
                    "a" | "alpha" => Some(3),
                    _ => None,
                };
                let literals: Vec<_> = tree
                    .nodes
                    .iter()
                    .filter(|candidate| {
                        candidate.parent == Some(at as u32) && candidate.role == SourceRole::Literal
                    })
                    .collect();
                let record_literal = tree
                    .nodes
                    .iter()
                    .enumerate()
                    .find(|(_, candidate)| {
                        candidate.parent == Some(at as u32)
                            && candidate.role == SourceRole::Attribute
                            && candidate.name.as_deref() == Some(field)
                    })
                    .and_then(|(attribute, _)| {
                        tree.nodes.iter().find(|candidate| {
                            candidate.parent == Some(attribute as u32)
                                && candidate.role == SourceRole::Literal
                        })
                    });
                let range = record_literal
                    .or_else(|| literals.get(channel.unwrap_or(0)).copied())
                    .map(|candidate| &candidate.range)
                    .unwrap_or(&node.range);
                let start = range.start_byte as usize;
                let end = range.end_byte as usize;
                let from = index.byte_offset_to_position(start);
                let to = index.byte_offset_to_position(end);
                found.push(NxDiagnostic {
                    severity: NxSeverity::Error,
                    code: Some(code.to_string()),
                    message: message.to_string(),
                    labels: vec![NxDiagnosticLabel {
                        file: document.identity.to_string(),
                        span: nx_program::NxTextSpan {
                            start_byte: start as i32,
                            end_byte: end as i32,
                            start_line: from.line as i32 + 1,
                            start_column: from.character as i32 + 1,
                            end_line: to.line as i32 + 1,
                            end_column: to.character as i32 + 1,
                        },
                        message: None,
                        primary: true,
                    }],
                    help: None,
                    note: None,
                });
            }
        }
        found
    }

    /// Extracts top-level document symbols for the requested document.
    pub fn document_symbols(
        &self,
        uri: &DocumentUri,
    ) -> Result<Vec<DocumentSymbol>, SnapshotError> {
        let document = self
            .document(uri)
            .ok_or_else(|| SnapshotError::UnknownDocument(uri.to_string()))?;
        Ok(document_symbols_for_document(document))
    }

    /// Returns conservative hover content for a position in the requested document.
    ///
    /// <para>The position is resolved against the analyzed document, so hover answers at a
    /// reference and at an expression, not only at the name of a top-level declaration. Where the
    /// resolved position carries nothing the analysis knows about, hover returns nothing rather
    /// than a fabricated result.</para>
    pub fn hover(
        &self,
        uri: &DocumentUri,
        position: TextPosition,
    ) -> Result<Option<Hover>, SnapshotError> {
        let resolved = self.resolve_position(uri, position)?;

        // A doc link inside a doc comment answers as a reference to what it names. The comment is
        // trivia, so the position resolves to no construct, and nothing below would answer.
        // An `env.` read or override names an environment value, whose declaration is the answer.
        let answer = match self
            .doc_link_hover(&resolved)
            .or_else(|| self.environment_hover(&resolved))
            .or_else(|| self.with_hover(&resolved))
            .or_else(|| self.spread_hover(&resolved))
            .or_else(|| self.value_tag_hover(&resolved))
            .or_else(|| self.construction_hover(&resolved))
        {
            Some(answer) => Some(answer),
            None => self
                .hover_contents(&resolved)
                .and_then(|contents| Some((contents, resolved.context.span()?))),
        };
        // A top-level `provide` adds what it sets to whatever the position answers on its own.
        let answer = match self.provide_hover(&resolved, answer.clone()) {
            Some(answer) => Some(answer),
            None => answer,
        };
        // A value written by position also says which field it is.
        let answer = match (answer, self.positional_field_hover(&resolved)) {
            (Some((contents, span)), Some((field, _))) => {
                Some((format!("{contents}\n\n{field}"), span))
            }
            (answer, field) => answer.or(field),
        };
        let Some((mut contents, span)) = answer else {
            return Ok(None);
        };
        if let Some(note) = self.implicit_case_note(uri, resolved.offset, span) {
            contents.push_str(&format!("\n\n{note}"));
        }

        Ok(Some(Hover {
            uri: resolved.document.uri.clone(),
            identity: resolved.document.identity.clone(),
            version: resolved.document.version,
            range: resolved.index.range_from_bytes(span),
            contents,
        }))
    }

    /// What to add about the value at `offset` that is read as a union's implicit case.
    fn implicit_case_note(
        &self,
        uri: &DocumentUri,
        offset: usize,
        within: ByteTextRange,
    ) -> Option<String> {
        let analysis = self.module_analysis(uri)?;
        let id = analysis
            .lowered_module()
            .innermost_expr_at(within, (offset as u32).into())?;
        analysis.implicit_case(id).map(hover::implicit_case_note)
    }

    /// Turns a position query into the construct it names, once, for every query that asks.
    ///
    /// <para>Hover and completions must agree about what the cursor is on. Two hand-written copies
    /// of this preamble is where that agreement would drift, so there is one. A document that does
    /// not parse resolves to no construct, which both entry points already answer conservatively.
    /// </para>
    fn resolve_position(
        &self,
        uri: &DocumentUri,
        position: TextPosition,
    ) -> Result<ResolvedPosition<'_>, SnapshotError> {
        let document = self
            .document(uri)
            .ok_or_else(|| SnapshotError::UnknownDocument(uri.to_string()))?;
        let index = LineIndex::new(document.source());
        let offset = index.position_to_byte_offset(position);
        let context = parse_str(document.source(), document.identity.as_str())
            .tree
            .map(|tree| positions::resolve(&tree, offset))
            .unwrap_or(positions::PositionContext::Unresolved);
        let scope = self.document_scope(document.identity.as_str());

        Ok(ResolvedPosition {
            document,
            index,
            offset,
            context,
            scope,
        })
    }

    /// The hover at a resolved doc link, and the link's range: what a hover at a reference to the
    /// link's target reports. An unresolved link has no entry, so it reports nothing.
    fn doc_link_hover(&self, resolved: &ResolvedPosition<'_>) -> Option<(String, ByteTextRange)> {
        let analysis = self.module_analysis(&resolved.document.uri)?;
        let offset = text_size::TextSize::from(resolved.offset as u32);
        let link = analysis
            .artifact()
            .doc_links
            .iter()
            .find(|link| link.span.start() <= offset && offset < link.span.end())?;
        let scope = &resolved.scope;
        let declaration = scope.visible.get(link.target.declaration.as_str())?;
        let contents = match &link.target.member {
            None => self.declaration_hover(scope, declaration)?,
            Some(member) => {
                let (kind, name) = match member {
                    nx_types::DocLinkMember::Parameter(name) => {
                        (positions::LocalDeclarationKind::Parameter, name)
                    }
                    nx_types::DocLinkMember::UnionCase(name) => {
                        (positions::LocalDeclarationKind::UnionCase, name)
                    }
                    nx_types::DocLinkMember::UnionPayloadField { case, field } => (
                        positions::LocalDeclarationKind::UnionPayloadField {
                            case: case.as_str().to_string(),
                        },
                        field,
                    ),
                    // A `state` field has no hover of its own, at a reference or anywhere else.
                    nx_types::DocLinkMember::State(_) => return None,
                    // An `emits` entry names an action, inline or shared, and that action is what
                    // a reference to the entry reaches.
                    nx_types::DocLinkMember::Emit(name) => {
                        let Item::Component(component) = scope.item(declaration)? else {
                            return None;
                        };
                        let emit = component.emits.iter().find(|emit| &emit.name == name)?;
                        let action = scope.visible.get(emit.action_name.as_str())?;
                        return Some((self.declaration_hover(scope, action)?, link.span));
                    }
                    // A record field or component property may be inherited, and only the
                    // declaration's flattened property list has inherited members.
                    nx_types::DocLinkMember::RecordField(name)
                    | nx_types::DocLinkMember::Property(name) => {
                        let property = declaration
                            .properties
                            .iter()
                            .find(|property| property.name == name.as_str())?;
                        let content = hover::fenced(hover::property(
                            Some(link.target.declaration.as_str()),
                            name.as_str(),
                            property.optional,
                            &property.display_type,
                        ));
                        return Some((
                            hover::with_doc(content, property.doc.as_deref()),
                            link.span,
                        ));
                    }
                };
                let item = scope.item(declaration)?;
                let owner = link.target.declaration.as_str();
                let content = local_declaration_hover(&kind, name.as_str(), owner, item)?;
                let doc = scope.render_doc(
                    &declaration.origin.0,
                    local_declaration_doc(&kind, name.as_str(), item),
                );
                hover::with_doc(content, doc.as_deref())
            }
        };
        Some((contents, link.span))
    }

    /// The text a resolved position reports, or nothing where the analysis has nothing to say.
    fn hover_contents(&self, resolved: &ResolvedPosition<'_>) -> Option<String> {
        let uri = &resolved.document.uri;
        let offset = resolved.offset;
        let scope = &resolved.scope;
        match &resolved.context {
            // A declaration and a reference both report the declaration, spelled the way its
            // author wrote it.
            positions::PositionContext::Declaration { name, .. } => {
                self.declaration_hover(scope, scope.visible.get(name)?)
            }
            positions::PositionContext::ComponentTag { tag, .. } => {
                self.declaration_hover(scope, scope.visible.get(tag)?)
            }
            // A name is an expression first. Looking the spelling up among the top-level
            // declarations first would answer for the wrong binding wherever a local shadows one,
            // because that map is keyed by name and knows nothing of locals; the type environment
            // reports what the name actually resolved to. The declaration is the answer only
            // where the name reaches no expression, as in an import clause.
            positions::PositionContext::Reference { name, span } => self
                .function_value_hover(uri, offset, *span, scope, name)
                .or_else(|| {
                    let content = self.inferred_type_hover(uri, offset, *span, scope)?;
                    let doc = self.value_reference_doc(uri, offset, *span, scope, name);
                    Some(hover::with_doc(content, doc.as_deref()))
                })
                // Where analysis has no type to report, the name's top-level declaration answers,
                // unless the name is a local of the same spelling, which that declaration is not.
                .or_else(|| {
                    if self.is_local_name_at(uri, offset, *span, name) {
                        return None;
                    }
                    self.declaration_hover(scope, scope.visible.get(name)?)
                }),
            positions::PositionContext::Expression { span } => {
                self.inferred_type_hover(uri, offset, *span, scope)
            }
            // The member of a member access is answered on the same terms as the access it
            // belongs to: the access's type is the member's type, and the receiver's type names
            // what declares it.
            positions::PositionContext::MemberAccess { member, span } => {
                self.member_access_hover(uri, offset, *span, member, scope)
            }
            // A property name is not an expression and has no type of its own, but the component
            // it is supplied to declares one, and that declaration is the metadata the position
            // has. An empty slot in a tag names no property, so it still reports nothing.
            positions::PositionContext::PropertyName { tag, property, .. } => {
                let property = property.as_deref()?;
                let declared = scope
                    .element(tag)?
                    .properties
                    .iter()
                    .find(|declared| declared.name == property)?;
                let origin = &scope.element(tag)?.origin.0;
                let mut content = hover::fenced(hover::with_origin_label(
                    origin,
                    hover::property(
                        Some(tag),
                        &declared.name,
                        declared.optional,
                        &declared.display_type,
                    ),
                ));
                if !declared.display_type.contains(" where ") {
                    if let Some(note) = alias_constraint_note(
                        &scope.workspace,
                        &declared.declaring_module,
                        &TypeRef::Name(nx_hir::Name::new(&declared.base_type)),
                    ) {
                        content = format!("{content}\n\n{note}");
                    }
                }
                Some(hover::with_doc(content, declared.doc.as_deref()))
            }
            // A written type annotation names a type, and a name has a declaration behind it. An
            // annotation with nothing written in it yet does not.
            positions::PositionContext::TypeAnnotation { name, .. } => {
                let name = name.as_deref()?;
                match scope.visible.get(name) {
                    Some(declaration) => self.declaration_hover(scope, declaration),
                    None => builtin_type_hover(name),
                }
            }
            // A bare name in a value slot resolves against the property's declared type, so it is
            // answered the same way the same name written at any other site of that type is —
            // design D4. A slot with nothing written in it names nothing.
            positions::PositionContext::PropertyValue {
                tag,
                property,
                name,
                span,
            } => {
                let name = name.as_deref()?;
                // The name's own span reaches the expression lowering recorded for it, so the
                // answer here is the one the same name gets at any other site of that type. The
                // declared type is consulted only where analysis recorded nothing.
                self.inferred_type_hover(uri, offset, *span, scope)
                    .or_else(|| property_value_hover(tag, property, name, scope))
            }
            // A parameter, a record field, a union case, and a payload field are written by the
            // author but named by no top-level scope; the declaration they are written in is what
            // the type is read out of — design D2.
            positions::PositionContext::LocalDeclaration {
                kind, name, owner, ..
            } => {
                let owner_declaration = scope.visible.get(owner)?;
                let item = scope.item(owner_declaration)?;
                let mut content = local_declaration_hover(kind, name, owner, item)?;
                if let Some(note) = local_declaration_type(kind, name, item).and_then(|ty| {
                    alias_constraint_note(&scope.workspace, &owner_declaration.origin.0, ty)
                }) {
                    content = format!("{content}\n\n{note}");
                }
                let doc = scope.render_doc(
                    &owner_declaration.origin.0,
                    local_declaration_doc(kind, name, item),
                );
                Some(hover::with_doc(content, doc.as_deref()))
            }
            // A field a key clause names is the record's own field or one it inherits, and is
            // reported as hover on that field's declaration reports it.
            positions::PositionContext::KeyField { record, name, .. } => {
                let name = name.as_deref()?;
                let record = scope.visible.get(record)?;
                let (owner, field) = scope.workspace.field_declaration(&record.origin, name)?;
                let content = hover::fenced(hover::property(
                    Some(&owner.name),
                    &field.name,
                    field.optional,
                    &field.display_type,
                ));
                Some(hover::with_doc(content, field.doc.as_deref()))
            }
            positions::PositionContext::Comment { .. } | positions::PositionContext::Unresolved => {
                None
            }
        }
    }

    /// A declaration as an author writes it, in a fenced NX block.
    ///
    /// <para>The spelling comes from the HIR item rather than from `Declaration::detail`, which is
    /// the single-line projection completions render next to a label — design D6.</para>
    fn declaration_hover(
        &self,
        scope: &DocumentScope,
        declaration: &Declaration,
    ) -> Option<String> {
        // `Declaration` carries only the name lists completions and symbols need. Spelling a
        // declaration from those alone loses `abstract`, `extends`, and the `action` keyword,
        // cannot tell `let <X />` from `component <X />`, and — because `members` is filtered to
        // payloadless cases — silently drops a union's payload cases and spells a single-case
        // union as the type alias that spelling actually means. A fragment that wrong is the
        // fabricated answer the conservative contract rules out, so a declaration whose module
        // has no lowered item reports nothing instead.
        let item = scope.item(declaration)?;
        if let Item::Value(value) = item {
            if nx_hir::environment_value_name(value.name.as_str()).is_some() {
                return self.environment_declaration_hover(scope, declaration);
            }
        }
        // Only a declaration with nothing written for its type asks analysis what it is — D5.
        let inferred = match item {
            Item::Value(value) if value.ty.is_none() => scope
                .artifact(declaration)
                .and_then(|artifact| artifact.type_env.get_expr_type(value.value))
                .filter(|ty| !is_unresolved_type(ty))
                .map(|ty| ty.to_string()),
            _ => None,
        };
        let signature = hover::item_signature(item, declaration.kind, inferred.as_deref());
        // A prelude declaration is a built-in: the same label `Element` carries, over the real
        // declaration, because an author meeting `Range` needs both — that it is the language's,
        // and what it holds.
        let mut content = if declaration.origin.0 == nx_hir::PRELUDE_MODULE_IDENTITY {
            hover::fenced(format!(
                "{}\n{signature}",
                hover::builtin_type_label("built-in type")
            ))
        } else {
            // A standard library's declaration says which library it is from, since the author
            // has no file of it to open.
            hover::fenced(hover::with_origin_label(&declaration.origin.0, signature))
        };
        content = hover::with_doc(content, declaration.doc.as_deref());
        // What the declaration accepts beyond what it wrote: the chain it extends, and each
        // inherited property with its type, so the author can see the whole contract at the tag.
        let inherited = &declaration.properties[declaration.own_properties..];
        if !inherited.is_empty() {
            let bases = declaration
                .inherited_from
                .iter()
                .map(|base| format!("`{base}`"))
                .collect::<Vec<_>>()
                .join(", ");
            let properties = inherited
                .iter()
                .map(|property| {
                    format!(
                        "{}{}:{}",
                        property.name,
                        hover::optional_mark(property.optional),
                        property.display_type
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            content.push_str(&format!(
                "\n\nInherited from {bases}:\n\n{}",
                hover::fenced(properties)
            ));
        }
        // A key the declaration inherits is not written in its signature, which can't declare one,
        // but it is what loops over the declaration's items take: the base's clause as written.
        if let Some((base, key)) = inherited_key(scope, declaration) {
            content.push_str(&format!(
                "\n\nKeyed by `{base}`:\n\n{}",
                hover::fenced(hover::key_clause_text(&key))
            ));
        }
        if let Some(note) = environment::reads_note(scope, declaration) {
            content.push_str(&format!("\n\n{note}"));
        }
        Some(content)
    }

    /// The member of a member access, with the type the access has.
    fn member_access_hover(
        &self,
        uri: &DocumentUri,
        offset: usize,
        span: ByteTextRange,
        member: &str,
        scope: &DocumentScope,
    ) -> Option<String> {
        let analysis = self.module_analysis(uri)?;
        let id = analysis
            .lowered_module()
            .innermost_expr_at(span, (offset as u32).into())?;
        let ty = analysis.type_env().get_expr_type(id)?;
        if is_unresolved_type(ty) {
            return None;
        }

        // A module-qualified binding has no inferred runtime receiver type. Follow the
        // compiler's qualified binding here; inferred receiver members use property hover below.
        let mut path = Vec::new();
        let mut root = id;
        while let nx_hir::ast::Expr::Member { base, member, .. } =
            analysis.lowered_module().expr(root)
        {
            path.push(member.as_str());
            root = *base;
        }
        if let nx_hir::ast::Expr::Ident(name) = analysis.lowered_module().expr(root) {
            if !analysis.is_local_reference(root)
                && analysis.type_env().get_expr_type(root).is_none()
            {
                path.push(name.as_str());
                path.reverse();
                if let Some(declaration) = scope.visible.get(&path.join(".")) {
                    if matches!(
                        scope.item(declaration),
                        Some(Item::Function(_) | Item::Value(_))
                    ) {
                        return self.declaration_hover(scope, declaration);
                    }
                }
            }
        }

        // `Role.admin` reaches this as a member access, but it names a case rather than a
        // property of one, and reports what the case's own declaration reports.
        let expr = analysis.lowered_module().expr(id);
        if let Some(fragment) = hover::union_case_expression(expr, ty) {
            let doc = match ty {
                nx_types::Type::UnionCase(case_ty) => scope.case_doc(case_ty),
                _ => None,
            };
            return Some(hover::with_doc(hover::fenced(fragment), doc.as_deref()));
        }

        // The receiver's type is what declares the member, and naming it is what tells
        // `user.name` from any other `name`. Through `x?.m` the receiver is `T?`, and `T` is
        // still what declares `m`.
        let qualifier = match expr {
            nx_hir::ast::Expr::Member { base, .. }
            | nx_hir::ast::Expr::OptionalMember { base, .. } => analysis
                .type_env()
                .get_expr_type(*base)
                .filter(|base_ty| !is_unresolved_type(base_ty))
                .map(|base_ty| base_ty.to_string().trim_end_matches('?').to_string()),
            _ => None,
        };

        let doc = match expr {
            nx_hir::ast::Expr::Member { base, .. }
            | nx_hir::ast::Expr::OptionalMember { base, .. } => analysis
                .type_env()
                .get_expr_type(*base)
                .and_then(|base_ty| scope.member_doc(base_ty, member)),
            _ => None,
        };

        // The type is the access's own — `string?` for a read of `subtitle?:string` — so there is
        // no mark to spell on the name.
        Some(hover::with_doc(
            hover::fenced(hover::property(
                qualifier.as_deref(),
                member,
                false,
                &ty.to_string(),
            )),
            doc.as_deref(),
        ))
    }

    /// A function named as a value — `ItemTemplate={ContactRow}` — hovers as its declaration.
    ///
    /// <para>The value is a reference to the declaration and nothing more, so the declaration's
    /// signature is the whole story, where the type alone would drop the name. It answers only
    /// where the name reached that declaration: the expression's type is the function's own
    /// binding, not a parameter's or local's of the same spelling, which shadows it.</para>
    fn function_value_hover(
        &self,
        uri: &DocumentUri,
        offset: usize,
        within: ByteTextRange,
        scope: &DocumentScope,
        name: &str,
    ) -> Option<String> {
        let analysis = self.module_analysis(uri)?;
        let id = analysis
            .lowered_module()
            .innermost_expr_at(within, (offset as u32).into())?;
        let nx_hir::ast::Expr::Ident(ident) = analysis.lowered_module().expr(id) else {
            return None;
        };
        if ident.as_str() != name {
            return None;
        }
        let ty = analysis.type_env().get_expr_type(id)?;
        if !matches!(ty, nx_types::Type::Function { .. }) || analysis.is_local_reference(id) {
            return None;
        }
        let declaration = scope.visible.get(name)?;
        if !matches!(scope.item(declaration)?, Item::Function(_)) {
            return None;
        }
        self.declaration_hover(scope, declaration)
    }

    /// The inferred type of the innermost expression the resolved construct covers.
    ///
    /// <para>`LoweredModule::innermost_expr_at` does the locating, because the arena and the spans
    /// are its own. What is decided here is what to do with the answer: an expression the analysis
    /// reached but has no type for reports nothing, which is the conservative answer the contract
    /// permits rather than the fabricated one it rules out.</para>
    fn inferred_type_hover(
        &self,
        uri: &DocumentUri,
        offset: usize,
        within: ByteTextRange,
        scope: &DocumentScope,
    ) -> Option<String> {
        let analysis = self.module_analysis(uri)?;
        let id = analysis
            .lowered_module()
            .innermost_expr_at(within, (offset as u32).into())?;

        if let Some(literal) = analysis.unit_literal(id) {
            return Some(hover::fenced(hover::unit_literal(literal)));
        }
        let ty = analysis.type_env().get_expr_type(id)?;
        if is_unresolved_type(ty) {
            return None;
        }
        let expr = analysis.lowered_module().expr(id);
        // A union case written as one is reported as the case, so it carries the case's doc.
        let doc = match ty {
            nx_types::Type::UnionCase(case_ty)
                if hover::union_case_expression(expr, ty).is_some() =>
            {
                scope.case_doc(case_ty)
            }
            _ => None,
        };
        Some(hover::with_doc(
            hover::fenced(hover::expression_fragment(expr, ty)),
            doc.as_deref(),
        ))
    }

    /// Whether the identifier `name` at `offset` names a parameter, property, `state` field, or
    /// local binding rather than a top-level declaration.
    fn is_local_name_at(
        &self,
        uri: &DocumentUri,
        offset: usize,
        within: ByteTextRange,
        name: &str,
    ) -> bool {
        let Some(analysis) = self.module_analysis(uri) else {
            return false;
        };
        let Some(id) = analysis
            .lowered_module()
            .innermost_expr_at(within, (offset as u32).into())
        else {
            return false;
        };
        matches!(analysis.lowered_module().expr(id), nx_hir::ast::Expr::Ident(ident) if ident.as_str() == name)
            && analysis.is_local_reference(id)
    }

    /// The documentation of the top-level declaration a name written as a value refers to.
    ///
    /// <para>Answers on the same terms `function_value_hover` does: only where the name reached
    /// the module-level binding, not a parameter or local of the same spelling that shadows
    /// it.</para>
    fn value_reference_doc(
        &self,
        uri: &DocumentUri,
        offset: usize,
        within: ByteTextRange,
        scope: &DocumentScope,
        name: &str,
    ) -> Option<String> {
        let analysis = self.module_analysis(uri)?;
        let id = analysis
            .lowered_module()
            .innermost_expr_at(within, (offset as u32).into())?;
        let nx_hir::ast::Expr::Ident(ident) = analysis.lowered_module().expr(id) else {
            return None;
        };
        if ident.as_str() != name {
            return None;
        }
        if analysis.is_local_reference(id) {
            return None;
        }
        scope.visible.get(name)?.doc.clone()
    }

    /// Returns conservative completion items for a position in the requested document.
    pub fn completions(
        &self,
        uri: &DocumentUri,
        position: TextPosition,
    ) -> Result<CompletionList, SnapshotError> {
        let resolved = self.resolve_position(uri, position)?;
        let scope = &resolved.scope;
        if let Some(items) = self
            .environment_completions(&resolved)
            .or_else(|| self.with_completions(&resolved))
            .or_else(|| self.spread_completions(&resolved))
            .or_else(|| self.positional_value_completions(&resolved))
        {
            return Ok(CompletionList {
                uri: resolved.document.uri.clone(),
                identity: resolved.document.identity.clone(),
                version: resolved.document.version,
                items,
            });
        }

        // A context the resolver classified but the scope cannot fill in — an unknown element, a
        // property with no union type — offers no contextual completions, and falls back to the
        // general set exactly as an unrecognized position does.
        let items = match &resolved.context {
            positions::PositionContext::PropertyValue { tag, property, .. } => {
                // A bare value resolves against the property's declared type, so only its members
                // are valid here; lexically visible names cannot appear unbraced.
                match property_value_members(tag, property, scope) {
                    Some(members) => members,
                    None => general_completion_items(scope),
                }
            }
            positions::PositionContext::PropertyName {
                tag,
                property,
                supplied,
                later_spreads,
                ..
            } => {
                // A record written as an element takes its fields as properties, exactly as a
                // component takes its own. What a later spread always sets can't be set here.
                let mut supplied = supplied.clone();
                supplied.extend(self.names_set_later(&resolved, later_spreads));
                let called = self.value_tag_property_completions(&resolved, tag, &supplied);
                let mut items = match (called, scope.element(tag)) {
                    (Some(items), _) => items,
                    (None, Some(declaration)) => {
                        property_completion_items(PropertyCompletionContext {
                            properties: declaration.properties.clone(),
                            supplied,
                        })
                    }
                    (None, None) => general_completion_items(scope),
                };
                if property.is_none() {
                    if let Some(item) = self.props_spread_completion(&resolved, tag) {
                        items.insert(0, item);
                    }
                }
                items
            }
            positions::PositionContext::TypeAnnotation { .. } => type_completion_items(scope),
            // A key clause names fields of its record and nothing else, each at most once.
            positions::PositionContext::KeyField {
                record,
                named,
                displaced,
                ..
            } => match scope.visible.get(record) {
                Some(declaration) => {
                    // A field the parser invented to recover has no name to offer.
                    let mut items = property_completion_items(PropertyCompletionContext {
                        properties: declaration
                            .properties
                            .iter()
                            .filter(|property| !property.name.is_empty())
                            .cloned()
                            .collect(),
                        supplied: named.clone(),
                    });
                    // A field the clause being typed took is still a field the author wrote.
                    for name in displaced {
                        if !named.contains(name) && items.iter().all(|item| &item.label != name) {
                            items.push(CompletionItem {
                                label: name.clone(),
                                kind: CompletionItemKind::Property,
                                detail: None,
                                documentation: None,
                            });
                        }
                    }
                    items
                }
                None => Vec::new(),
            },
            // Nothing in a comment is code, so only a doc link being written is offered anything.
            positions::PositionContext::Comment { doc_link } => match doc_link {
                Some(link) => self.doc_link_completion_items(&resolved, link),
                None => Vec::new(),
            },
            _ => {
                let mut items = self.bare_name_completions(&resolved).unwrap_or_default();
                items.extend(general_completion_items(scope));
                let mut items = dedupe_completions(items);
                // `key` is a keyword only after a loop's iterable, so it is offered only there.
                // Markup prose and strings can spell a loop header too, and are not code.
                let source = resolved.document.source();
                if follows_loop_iterable(source, resolved.offset)
                    && !parse_str(source, resolved.document.identity.as_str())
                        .tree
                        .is_some_and(|tree| positions::in_text(&tree, resolved.offset))
                {
                    items.insert(
                        0,
                        CompletionItem {
                            label: "key".to_string(),
                            kind: CompletionItemKind::Keyword,
                            detail: None,
                            documentation: None,
                        },
                    );
                }
                items
            }
        };

        Ok(CompletionList {
            uri: resolved.document.uri.clone(),
            identity: resolved.document.identity.clone(),
            version: resolved.document.version,
            items,
        })
    }

    /// What a doc link written up to the cursor can go on with: with no qualifier, the members of
    /// the declarations the documentation belongs to and then every visible declaration, the order
    /// the link is resolved in; after `Type.`, the members of `Type`.
    fn doc_link_completion_items(
        &self,
        resolved: &ResolvedPosition<'_>,
        link: &positions::DocLinkPrefix,
    ) -> Vec<CompletionItem> {
        let Some(module) = self
            .workspace_declarations()
            .artifact(resolved.document.identity.as_str())
            .and_then(|artifact| artifact.prepared_module.clone())
        else {
            return Vec::new();
        };
        let qualifier = link
            .qualifier
            .iter()
            .map(|part| nx_hir::Name::new(part))
            .collect::<Vec<_>>();
        let offset = text_size::TextSize::from(resolved.offset as u32);
        let scope = &resolved.scope;
        let mut items = nx_types::doc_link_candidates(&module, offset, &qualifier)
            .into_iter()
            .map(|candidate| CompletionItem {
                label: candidate.name().to_string(),
                kind: match candidate.member {
                    nx_types::DocLinkMember::UnionCase(_) | nx_types::DocLinkMember::Emit(_) => {
                        CompletionItemKind::Member
                    }
                    _ => CompletionItemKind::Property,
                },
                detail: None,
                documentation: doc_link_candidate_documentation(
                    scope,
                    resolved.document.identity.as_str(),
                    &candidate,
                ),
            })
            .collect::<Vec<_>>();
        if qualifier.is_empty() {
            items.extend(
                general_completion_items(scope)
                    .into_iter()
                    .filter(|item| item.kind != CompletionItemKind::Keyword),
            );
        }
        dedupe_completions(items)
    }

    fn to_workspace(&self) -> Result<NxWorkspace, SnapshotError> {
        let modules = self
            .documents
            .iter()
            .map(|document| {
                NxWorkspaceModule::from_source(
                    document.identity.as_str(),
                    Arc::clone(&document.source),
                )
            })
            .collect::<Result<Vec<_>, NxWorkspaceInputError>>()?;
        Ok(NxWorkspace::new(modules)?)
    }

    fn project_diagnostic_report(&self, diagnostics: &[NxDiagnostic]) -> DiagnosticReport {
        let mut by_document = self
            .documents
            .iter()
            .map(|document| {
                (
                    document.identity.as_str().to_string(),
                    DocumentDiagnostics {
                        uri: document.uri.clone(),
                        identity: document.identity.clone(),
                        version: document.version,
                        diagnostics: Vec::new(),
                    },
                )
            })
            .collect::<FxHashMap<_, _>>();
        let mut workspace = Vec::new();

        for diagnostic in diagnostics {
            match self.project_diagnostic(diagnostic) {
                ProjectedDiagnostic::Document {
                    identity,
                    diagnostic,
                } => {
                    if let Some(document_diagnostics) = by_document.get_mut(&identity) {
                        document_diagnostics.diagnostics.push(diagnostic);
                    }
                }
                ProjectedDiagnostic::Workspace(diagnostic) => {
                    workspace.push(diagnostic);
                }
            }
        }

        let documents = self
            .documents
            .iter()
            .filter_map(|document| by_document.remove(document.identity.as_str()))
            .collect();

        DiagnosticReport {
            documents,
            workspace,
        }
    }

    fn project_diagnostic(&self, diagnostic: &NxDiagnostic) -> ProjectedDiagnostic {
        let Some(primary) = diagnostic
            .labels
            .iter()
            .find(|label| label.primary)
            .or_else(|| diagnostic.labels.first())
        else {
            return ProjectedDiagnostic::Workspace(workspace_diagnostic(diagnostic));
        };
        let Some(document_index) = self.by_identity.get(&primary.file).copied() else {
            return ProjectedDiagnostic::Workspace(workspace_diagnostic(diagnostic));
        };
        let document = &self.documents[document_index];
        let primary_range = label_range(primary);
        let related = diagnostic
            .labels
            .iter()
            .filter(|label| !label.primary)
            .filter_map(|label| {
                let related_document = self
                    .by_identity
                    .get(&label.file)
                    .map(|index| &self.documents[*index])?;
                Some(RelatedLocation {
                    uri: related_document.uri.clone(),
                    identity: related_document.identity.clone(),
                    range: label_range(label),
                    message: label.message.clone(),
                })
            })
            .collect();

        ProjectedDiagnostic::Document {
            identity: document.identity.as_str().to_string(),
            diagnostic: EditorDiagnostic {
                range: primary_range,
                severity: diagnostic.severity.into(),
                code: diagnostic.code.clone(),
                message: diagnostic.message.clone(),
                related,
            },
        }
    }

    /// Resolves what one document can see, through the same import graph the compiler uses.
    fn document_scope(&self, identity: &str) -> DocumentScope {
        let workspace = self.workspace_declarations();

        // Only what the edited document itself can name. A declaration in a document it does not
        // import is not a completion candidate, however its name is spelled.
        let mut visible = FxHashMap::default();
        if let Some(bindings) = workspace.visible_bindings.get(identity) {
            for (name, target) in bindings {
                if let Some(declaration) = workspace.by_origin.get(target) {
                    visible.insert(
                        name.clone(),
                        Declaration {
                            name: name.clone(),
                            ..declaration.clone()
                        },
                    );
                }
            }
        }

        DocumentScope { visible, workspace }
    }

    /// The analysis of one document, as the position resolver reads it.
    ///
    /// <para>Returns `None` for a document the snapshot does not hold, and for one whose analysis
    /// produced no lowered module — a document that failed to parse has no arena to resolve a
    /// position against.</para>
    fn module_analysis(&self, uri: &DocumentUri) -> Option<ModuleAnalysis> {
        let identity = self.document(uri)?.identity.as_str().to_string();
        let workspace = self.workspace_declarations();
        workspace.artifact(&identity)?.lowered_module.as_ref()?;
        Some(ModuleAnalysis {
            workspace,
            identity,
        })
    }

    /// Analyzes the workspace once and keeps the result for the snapshot's lifetime.
    fn workspace_declarations(&self) -> Arc<WorkspaceDeclarations> {
        Arc::clone(
            self.declarations
                .get_or_init(|| Arc::new(self.build_workspace_declarations())),
        )
    }

    fn build_workspace_declarations(&self) -> WorkspaceDeclarations {
        let Ok(workspace) = self.to_workspace() else {
            return WorkspaceDeclarations::default();
        };
        let modules = analyze_workspace_modules(&workspace, &self.build_context);

        // A standard library is indexed only when something reaches it: a document's import of
        // it, written or implicit (a synthesized implicit import is among the module's imports),
        // or a visible library that depends on it. No build context is needed for either.
        let visible_libraries = self.build_context.visible_libraries();
        // A standard library that another one imports is indexed too, so a type such as
        // `@nx/graphics`'s `design.Radius` resolves to `@nx/design`'s declaration.
        let standards = nx_program::standard_libraries();
        let mut reached = standards
            .iter()
            .map(|standard| {
                modules.iter().any(|module| {
                    module
                        .imports
                        .iter()
                        .any(|import| import.library_path.trim() == standard.root)
                }) || visible_libraries.iter().any(|library| {
                    library
                        .dependency_roots
                        .iter()
                        .any(|root| root.to_str() == Some(standard.root))
                })
            })
            .collect::<Vec<_>>();
        loop {
            let mut grew = false;
            for index in 0..standards.len() {
                if reached[index] {
                    continue;
                }
                let root = standards[index].root;
                let imported = standards.iter().zip(&reached).any(|(other, reached)| {
                    *reached
                        && other.artifact().modules.iter().any(|module| {
                            module
                                .imports
                                .iter()
                                .any(|import| import.library_path.trim() == root)
                        })
                });
                if imported {
                    reached[index] = true;
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        let standard_libraries = standards
            .iter()
            .zip(&reached)
            .filter(|(_, reached)| **reached)
            .map(|(standard, _)| Arc::clone(standard.artifact()))
            .collect::<Vec<_>>();

        let mut declarations = WorkspaceDeclarations::default();
        for module in modules {
            declarations.index_module(module);
        }
        for document in &self.documents {
            declarations.sources.insert(
                document.identity.as_str().to_string(),
                Arc::clone(&document.source),
            );
        }

        // A workspace module's import of a library binds names whose origin is a module of that
        // library, and the analysis above returns only the workspace's own modules. The
        // declarations those origins point at are read from the library snapshots the context
        // holds, so a library name resolves the way a peer module's name does.
        // The prelude is one of the program's libraries, so its declarations are indexed like a
        // library's: the bindings above already name them, and this is what those origins point at.
        for library in std::iter::once(Arc::clone(nx_program::prelude_library()))
            .chain(standard_libraries)
            .chain(visible_libraries)
        {
            for module in &library.modules {
                if declarations.artifacts.contains_key(&module.file_name) {
                    continue;
                }
                if let Some(source) = library.sources.get(&module.file_name) {
                    declarations
                        .sources
                        .insert(module.file_name.clone(), Arc::clone(source));
                }
                declarations.index_module(module.clone());
            }
        }

        declarations.flatten_inheritance();
        declarations
    }
}

enum ProjectedDiagnostic {
    Document {
        identity: String,
        diagnostic: EditorDiagnostic,
    },
    Workspace(WorkspaceDiagnostic),
}

fn workspace_diagnostic(diagnostic: &NxDiagnostic) -> WorkspaceDiagnostic {
    WorkspaceDiagnostic {
        severity: diagnostic.severity.into(),
        code: diagnostic.code.clone(),
        message: diagnostic.message.clone(),
        labels: diagnostic
            .labels
            .iter()
            .map(|label| WorkspaceDiagnosticLabel {
                identity: label.file.clone(),
                message: label.message.clone(),
            })
            .collect(),
    }
}

/// Diagnostics report for editor integrations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticReport {
    /// Diagnostics that can be published against submitted documents.
    pub documents: Vec<DocumentDiagnostics>,
    /// Diagnostics that do not map to a submitted document and should be surfaced outside inline
    /// editor ranges.
    pub workspace: Vec<WorkspaceDiagnostic>,
}

/// Diagnostic list for one document and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentDiagnostics {
    /// Client URI.
    pub uri: DocumentUri,
    /// Normalized NX identity.
    pub identity: NxIdentity,
    /// Source document version used for analysis.
    pub version: Option<DocumentVersion>,
    /// Projected diagnostics.
    pub diagnostics: Vec<EditorDiagnostic>,
}

/// Diagnostic that is not tied to a submitted document URI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDiagnostic {
    /// Severity.
    pub severity: DiagnosticSeverity,
    /// Optional diagnostic code.
    pub code: Option<String>,
    /// Human-readable message.
    pub message: String,
    /// Original labels, if the diagnostic had labels that could not be mapped to submitted
    /// documents.
    pub labels: Vec<WorkspaceDiagnosticLabel>,
}

/// Original label metadata for a workspace diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDiagnosticLabel {
    /// Original NX identity or file name from the diagnostic label.
    pub identity: String,
    /// Optional label-specific message.
    pub message: Option<String>,
}

/// Editor diagnostic severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    /// Error severity.
    Error,
    /// Warning severity.
    Warning,
    /// Informational severity.
    Info,
    /// Hint severity.
    Hint,
}

impl From<NxSeverity> for DiagnosticSeverity {
    fn from(value: NxSeverity) -> Self {
        match value {
            NxSeverity::Error => Self::Error,
            NxSeverity::Warning => Self::Warning,
            NxSeverity::Info => Self::Info,
            NxSeverity::Hint => Self::Hint,
        }
    }
}

/// One diagnostic projected for editor clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorDiagnostic {
    /// Primary range.
    pub range: EditorRange,
    /// Severity.
    pub severity: DiagnosticSeverity,
    /// Optional diagnostic code.
    pub code: Option<String>,
    /// Human-readable message.
    pub message: String,
    /// Secondary locations associated with the diagnostic.
    pub related: Vec<RelatedLocation>,
}

/// Secondary diagnostic location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedLocation {
    /// Client URI for the related location.
    pub uri: DocumentUri,
    /// NX identity for the related location.
    pub identity: NxIdentity,
    /// Related range.
    pub range: EditorRange,
    /// Optional related-location message.
    pub message: Option<String>,
}

/// Document symbol kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentSymbolKind {
    /// Function declaration.
    Function,
    /// Top-level value declaration.
    Value,
    /// Type alias declaration.
    TypeAlias,
    /// Record declaration.
    Record,
    /// Action declaration.
    Action,
    /// Union declaration.
    Union,
    /// Component declaration.
    Component,
    /// Top-level element.
    Element,
}

/// Top-level document symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSymbol {
    /// Symbol name.
    pub name: String,
    /// Symbol kind.
    pub kind: DocumentSymbolKind,
    /// Whole declaration range.
    pub range: EditorRange,
    /// Name selection range.
    pub selection_range: EditorRange,
}

/// Hover result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hover {
    /// Client URI.
    pub uri: DocumentUri,
    /// NX identity.
    pub identity: NxIdentity,
    /// Document version used for the result.
    pub version: Option<DocumentVersion>,
    /// Hover range.
    pub range: EditorRange,
    /// Markdown-ish hover content.
    pub contents: String,
}

/// Completion response for one document and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionList {
    /// Client URI.
    pub uri: DocumentUri,
    /// NX identity.
    pub identity: NxIdentity,
    /// Document version used for the result.
    pub version: Option<DocumentVersion>,
    /// Completion candidates.
    pub items: Vec<CompletionItem>,
}

/// Completion item kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompletionItemKind {
    /// Language keyword.
    Keyword,
    /// Type name.
    Type,
    /// Top-level declaration.
    Declaration,
    /// Component/tag name.
    Component,
    /// Component property.
    Property,
    /// Constant union case, offered at a property value position.
    Member,
}

/// Completion candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionItem {
    /// Insert/display label.
    pub label: String,
    /// Candidate kind.
    pub kind: CompletionItemKind,
    /// Optional detail text.
    pub detail: Option<String>,
    /// The documentation of what the item names, as markdown rendered the way hover renders it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documentation: Option<String>,
}

/// Snapshot construction and analysis error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotError {
    /// URI string failed to parse.
    InvalidUri(String),
    /// URI could not be converted to a filesystem path.
    InvalidFileUri(String),
    /// Derived identity was invalid.
    InvalidIdentity { identity: String, message: String },
    /// Duplicate client URI.
    DuplicateUri(String),
    /// Duplicate NX identity.
    DuplicateIdentity(String),
    /// Requested document is not present.
    UnknownDocument(String),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUri(uri) => write!(formatter, "Invalid document URI '{}'", uri),
            Self::InvalidFileUri(uri) => {
                write!(formatter, "Document URI '{}' is not a valid file URI", uri)
            }
            Self::InvalidIdentity { identity, message } => {
                write!(formatter, "Invalid NX identity '{}': {}", identity, message)
            }
            Self::DuplicateUri(uri) => write!(formatter, "Duplicate document URI '{}'", uri),
            Self::DuplicateIdentity(identity) => {
                write!(formatter, "Duplicate NX identity '{}'", identity)
            }
            Self::UnknownDocument(uri) => write!(formatter, "Unknown document URI '{}'", uri),
        }
    }
}

impl Error for SnapshotError {}

impl From<NxWorkspaceInputError> for SnapshotError {
    fn from(value: NxWorkspaceInputError) -> Self {
        match value {
            NxWorkspaceInputError::InvalidIdentity { identity, message } => {
                SnapshotError::InvalidIdentity { identity, message }
            }
            NxWorkspaceInputError::DuplicateIdentity { identity } => {
                SnapshotError::DuplicateIdentity(identity)
            }
            NxWorkspaceInputError::InvalidSourceUtf8 { identity } => {
                SnapshotError::InvalidIdentity {
                    identity,
                    message: "source is not valid UTF-8".to_string(),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
    name: String,
    kind: DocumentSymbolKind,
    detail: String,
    /// The properties this declaration accepts: its own first, as its declaring module wrote
    /// them, then those it inherits through `extends`, nearest base first.
    properties: Vec<PropertyDeclaration>,
    /// How many of `properties` the declaration wrote itself; the rest are inherited.
    own_properties: usize,
    /// The base this declaration extends, as its declaring module wrote the name.
    base: Option<String>,
    /// The bases the inherited properties come from, nearest first.
    inherited_from: Vec<String>,
    /// Union case names, for contextual completions at a value position.
    members: Vec<String>,
    /// The documentation of each union case that has one, rendered, keyed by case name.
    member_docs: FxHashMap<String, String>,
    /// The declaration's documentation, rendered as hover shows it.
    doc: Option<String>,
    /// The declaration this came from, as `(module identity, definition id)`.
    origin: DeclarationOrigin,
}

type DeclarationOrigin = (String, LocalDefinitionId);

/// One property of a component, record, or markup function.
///
/// <para>The two spellings of the type are both needed and neither derives from the other here.
/// `base_type` is what a namespace lookup takes — the declaring module's name for the type, with
/// its occurrence suffix stripped, so `Fit`, `Fit?`, and `Fit+` all reach the `Fit` declaration.
/// `display_type` is what a reader is shown, where that stripping would be a lie.</para>
#[derive(Debug, Clone, PartialEq, Eq)]
struct PropertyDeclaration {
    /// The name the property is supplied under.
    name: String,
    /// Whether the property carries the `?` mark (`subtitle?:string`), so it may be omitted.
    optional: bool,
    /// The base name of the declared type, resolved in the declaring module's namespace.
    base_type: String,
    /// The declared type as it is written.
    display_type: String,
    /// The module that declared the property, whose namespace `base_type` is resolved in. For an
    /// inherited property that is the base's module, not the module of the declaration it was
    /// reached through.
    declaring_module: String,
    /// The property's documentation, rendered as hover shows it.
    doc: Option<String>,
}

/// Hover content for a type the language declares rather than the workspace.
///
/// <para>A primitive has no declaration to report, but the editor still knows what it is, and the
/// same word is what type completions offer at this position. Anything else is a name the document
/// cannot resolve, which reports nothing.</para>
fn builtin_type_hover(name: &str) -> Option<String> {
    if PRIMITIVE_TYPE_COMPLETIONS.contains(&name) {
        return Some(hover::fenced(hover::builtin_type("primitive type", name)));
    }
    BUILTIN_TYPE_COMPLETIONS
        .contains(&name)
        .then(|| hover::fenced(hover::builtin_type("built-in type", name)))
}

/// Hover content for a declaration written inside another one.
///
/// <para>Which list of the owning item to read is what the kind decides; the type is then the one
/// the author wrote there — design D5.</para>
fn local_declaration_hover(
    kind: &positions::LocalDeclarationKind,
    name: &str,
    owner: &str,
    item: &Item,
) -> Option<String> {
    let rendered = match (kind, item) {
        (positions::LocalDeclarationKind::Parameter, Item::Function(function)) => {
            let param = function
                .params
                .iter()
                .find(|param| param.name.as_str() == name)?;
            hover::parameter(name, param.optional, &type_ref_display(&param.ty))
        }
        // A component declares properties rather than parameters, and is written at the same
        // position an element-style function's are.
        (positions::LocalDeclarationKind::Parameter, Item::Component(component)) => {
            let property = component
                .props
                .iter()
                .find(|property| property.name.as_str() == name)?;
            hover::property(
                Some(owner),
                name,
                property.optional,
                &type_ref_display(&property.ty),
            )
        }
        // A type parameter is a type, not a value, so it renders the same way whichever kind of
        // declaration declares it.
        (positions::LocalDeclarationKind::TypeParameter, Item::Record(record)) => {
            record
                .type_params
                .iter()
                .find(|param| param.name.as_str() == name)?;
            hover::type_parameter(owner, name)
        }
        (positions::LocalDeclarationKind::TypeParameter, Item::Component(component)) => {
            component
                .type_params
                .iter()
                .find(|param| param.name.as_str() == name)?;
            hover::type_parameter(owner, name)
        }
        (positions::LocalDeclarationKind::RecordField, Item::Record(record)) => {
            let field = record
                .properties
                .iter()
                .find(|field| field.name.as_str() == name)?;
            hover::property(
                Some(owner),
                name,
                field.optional,
                &type_ref_display(&field.ty),
            )
        }
        (positions::LocalDeclarationKind::UnionCase, Item::Union(union_def)) => {
            union_def
                .cases
                .iter()
                .find(|case| case.name.as_str() == name)?;
            hover::union_case(owner, name)
        }
        (positions::LocalDeclarationKind::UnionPayloadField { case }, Item::Union(union_def)) => {
            let field = union_def
                .cases
                .iter()
                .find(|declared| declared.name.as_str() == case)?
                .fields
                .iter()
                .find(|field| field.name.as_str() == name)?;
            hover::property(
                Some(&format!("{}.{}", owner, case)),
                name,
                field.optional,
                &type_ref_display(&field.ty),
            )
        }
        _ => return None,
    };
    Some(hover::fenced(rendered))
}

/// The type written for a parameter, field or payload field inside `item`.
fn local_declaration_type<'a>(
    kind: &positions::LocalDeclarationKind,
    name: &str,
    item: &'a Item,
) -> Option<&'a TypeRef> {
    match (kind, item) {
        (positions::LocalDeclarationKind::Parameter, Item::Function(function)) => function
            .params
            .iter()
            .find(|param| param.name.as_str() == name)
            .map(|param| &param.ty),
        (positions::LocalDeclarationKind::Parameter, Item::Component(component)) => component
            .props
            .iter()
            .find(|property| property.name.as_str() == name)
            .map(|property| &property.ty),
        (positions::LocalDeclarationKind::RecordField, Item::Record(record)) => record
            .properties
            .iter()
            .find(|field| field.name.as_str() == name)
            .map(|field| &field.ty),
        (positions::LocalDeclarationKind::UnionPayloadField { case }, Item::Union(union_def)) => {
            union_def
                .cases
                .iter()
                .find(|declared| declared.name.as_str() == case)?
                .fields
                .iter()
                .find(|field| field.name.as_str() == name)
                .map(|field| &field.ty)
        }
        _ => None,
    }
}

/// `` `Ratio` is `float32 where in 0.0..=1.0` ``: the constraint and the units behind a type written
/// as the name of an alias, read in `module`, so a hover shows what the name admits. A type written
/// with its own `where` clause already shows its constraint and has no note.
fn alias_constraint_note(
    workspace: &WorkspaceDeclarations,
    module: &str,
    ty: &TypeRef,
) -> Option<String> {
    let mut named = ty;
    while let TypeRef::Seq { inner, .. } = named {
        named = inner;
    }
    let TypeRef::Name(name) = named else {
        return None;
    };
    let mut current_module = module.to_owned();
    let mut current = named;
    for _ in 0..16 {
        let TypeRef::Name(target) = current else {
            break;
        };
        let origin = workspace
            .type_namespaces
            .get(&current_module)?
            .get(target.as_str())?;
        let Some(Item::TypeAlias(alias)) = source_tree::item_at(workspace, origin) else {
            break;
        };
        if alias.units.is_some() || matches!(alias.ty, TypeRef::Constrained { .. }) {
            return Some(format!(
                "`{}` is `{}`",
                name.as_str(),
                hover::alias_target(alias)
            ));
        }
        current_module = origin.0.clone();
        current = &alias.ty;
    }
    let (base, interval) = source_tree::type_interval(workspace, module, named, 0)?;
    Some(format!(
        "`{}` is `{}`",
        name.as_str(),
        nx_types::Type::constrained(base, interval)
    ))
}

/// The documentation of a parameter, field, case, or payload field written inside `item`.
fn local_declaration_doc<'a>(
    kind: &positions::LocalDeclarationKind,
    name: &str,
    item: &'a Item,
) -> Option<&'a Doc> {
    match (kind, item) {
        (positions::LocalDeclarationKind::Parameter, Item::Function(function)) => function
            .params
            .iter()
            .find(|param| param.name.as_str() == name)?
            .doc
            .as_ref(),
        (positions::LocalDeclarationKind::Parameter, Item::Component(component)) => component
            .props
            .iter()
            .find(|property| property.name.as_str() == name)?
            .doc
            .as_ref(),
        (positions::LocalDeclarationKind::RecordField, Item::Record(record)) => record
            .properties
            .iter()
            .find(|field| field.name.as_str() == name)?
            .doc
            .as_ref(),
        (positions::LocalDeclarationKind::UnionCase, Item::Union(union_def)) => union_def
            .cases
            .iter()
            .find(|case| case.name.as_str() == name)?
            .doc
            .as_ref(),
        (positions::LocalDeclarationKind::UnionPayloadField { case }, Item::Union(union_def)) => {
            union_def
                .cases
                .iter()
                .find(|declared| declared.name.as_str() == case)?
                .fields
                .iter()
                .find(|field| field.name.as_str() == name)?
                .doc
                .as_ref()
        }
        _ => None,
    }
}

/// Hover content for a bare name in a value slot that analysis recorded no type for.
///
/// <para>A bare value resolves against the property's declared type and nothing else, so the
/// resolution completions offer is what answers when the type environment cannot — the same
/// declaration, reached the same way, rather than a second guess at what the name means.</para>
fn property_value_hover(
    tag: &str,
    property_name: &str,
    name: &str,
    scope: &DocumentScope,
) -> Option<String> {
    let union = property_value_union(tag, property_name, scope)?;
    if !union.members.iter().any(|member| member == name) {
        return None;
    }
    // The same fragment the type environment produces for this position, so the fallback firing
    // is not observable as a different answer.
    Some(hover::with_doc(
        hover::fenced(hover::union_case(&union.name, name)),
        union.member_docs.get(name).map(String::as_str),
    ))
}

/// A position query resolved to the construct the cursor is on, shared by hover and completions.
struct ResolvedPosition<'a> {
    /// The document the position is in.
    document: &'a DocumentSnapshot,
    /// Line and character offsets for that document's source.
    index: LineIndex<'a>,
    /// The queried position as a byte offset into the source.
    offset: usize,
    /// What the cursor is on.
    context: positions::PositionContext,
    /// Everything the document can name.
    scope: DocumentScope,
}

/// Everything one document can see, resolved through its own import graph.
///
/// Joining a flat list of every workspace declaration by name is what made an element resolve to
/// whichever document happened to declare that spelling, alias or no alias, imported or not. Names
/// here are resolved where they are written: a tag in the document being edited against that
/// document's namespace, and a property's declared type against the namespace of the module that
/// declared the property.
#[derive(Default)]
struct DocumentScope {
    /// Declarations the edited document can name, keyed by the name it writes.
    visible: FxHashMap<String, Declaration>,
    /// The workspace analysis, shared by every document in the snapshot.
    workspace: Arc<WorkspaceDeclarations>,
}

/// Everything a document scope reads that does not depend on which document is being edited.
#[derive(Debug, Default)]
struct WorkspaceDeclarations {
    /// Every workspace declaration, keyed by where it is declared.
    by_origin: FxHashMap<DeclarationOrigin, Declaration>,
    /// The type namespace of each module, as `module identity → (visible name → origin)`.
    type_namespaces: FxHashMap<String, FxHashMap<String, DeclarationOrigin>>,
    /// Every visible binding of each module, as `module identity → (visible name, origin)`.
    visible_bindings: FxHashMap<String, Vec<(String, DeclarationOrigin)>>,
    /// The analysis artifact of each module, keyed by module identity.
    ///
    /// <para>The names and kinds above are derived from these and were all that survived. A
    /// position query needs the rest — the expression arena the spans live in and the type
    /// environment the inferred types live in — so the artifacts are kept rather than consumed and
    /// dropped. They are computed once per snapshot under the same `OnceLock`, so this changes
    /// what the snapshot holds, not how often analysis runs.</para>
    artifacts: FxHashMap<String, ModuleArtifact>,
    /// The source text of each module, keyed by module identity: the workspace's documents and
    /// the modules of every library indexed beside them.
    ///
    /// <para>A source tree describes a declaration's defaults as they were written, in whichever
    /// module wrote them, and an artifact keeps spans but not the text they index.</para>
    sources: FxHashMap<String, Arc<str>>,
}

impl WorkspaceDeclarations {
    /// The analysis artifact for one module identity.
    fn artifact(&self, identity: &str) -> Option<&ModuleArtifact> {
        self.artifacts.get(identity)
    }

    /// Gives every declaration that extends a base the base's properties as well as its own.
    ///
    /// <para>A tag written against `<SkiaLabel extends SkiaLabelBase />` accepts everything the
    /// chain declares, and the compiler checks it that way; hover and completion have to know the
    /// same set or they describe a component the author cannot actually write. The base is a name
    /// the declaring module wrote, so it is resolved in that module, and each inherited property
    /// keeps the module that declared it so its type resolves there too.</para>
    fn flatten_inheritance(&mut self) {
        let extending = self
            .by_origin
            .iter()
            .filter(|(_, declaration)| declaration.base.is_some())
            .map(|(origin, _)| origin.clone())
            .collect::<Vec<_>>();
        let mut flattened = FxHashMap::default();
        for origin in &extending {
            self.flattened_properties(origin, &mut flattened, &mut Vec::new());
        }
        for (origin, (properties, inherited_from)) in flattened {
            if let Some(declaration) = self.by_origin.get_mut(&origin) {
                declaration.properties = properties;
                declaration.inherited_from = inherited_from;
            }
        }
    }

    /// The full property list of the declaration at `origin`, and the bases it was read from.
    fn flattened_properties(
        &self,
        origin: &DeclarationOrigin,
        flattened: &mut FxHashMap<DeclarationOrigin, (Vec<PropertyDeclaration>, Vec<String>)>,
        chain: &mut Vec<DeclarationOrigin>,
    ) -> (Vec<PropertyDeclaration>, Vec<String>) {
        if let Some(known) = flattened.get(origin) {
            return known.clone();
        }
        let Some(declaration) = self.by_origin.get(origin) else {
            return (Vec::new(), Vec::new());
        };
        let own = declaration.properties[..declaration.own_properties].to_vec();
        // A cycle is a declaration error the compiler reports; here it just ends the chain.
        let base = match (&declaration.base, chain.contains(origin)) {
            (Some(base), false) => base,
            _ => return (own, Vec::new()),
        };
        let Some(base_origin) = self.base_origin(origin, base, declaration.kind) else {
            return (own, Vec::new());
        };

        chain.push(origin.clone());
        let (base_properties, base_ancestors) =
            self.flattened_properties(&base_origin, flattened, chain);
        chain.pop();

        let mut properties = own;
        for property in base_properties {
            if !properties
                .iter()
                .any(|existing| existing.name == property.name)
            {
                properties.push(property);
            }
        }
        let mut inherited_from = vec![base.clone()];
        inherited_from.extend(base_ancestors);
        flattened.insert(origin.clone(), (properties.clone(), inherited_from.clone()));
        (properties, inherited_from)
    }

    /// The declaration that writes the field `name` of the declaration at `origin`, and the field:
    /// the declaration itself, or the nearest base that declares it.
    fn field_declaration(
        &self,
        origin: &DeclarationOrigin,
        name: &str,
    ) -> Option<(&Declaration, &PropertyDeclaration)> {
        let mut origin = origin.clone();
        let mut seen = Vec::new();
        loop {
            let declaration = self.by_origin.get(&origin)?;
            if let Some(field) = declaration.properties[..declaration.own_properties]
                .iter()
                .find(|field| field.name == name)
            {
                return Some((declaration, field));
            }
            // A cycle is a declaration error the compiler reports; here it just ends the search.
            if seen.contains(&origin) {
                return None;
            }
            let base = declaration.base.as_deref()?;
            let next = self.base_origin(&origin, base, declaration.kind)?;
            seen.push(origin);
            origin = next;
        }
    }

    /// The declaration the base name written by the declaration at `origin` denotes: the same kind
    /// of declaration, reached through the declaring module's own bindings.
    fn base_origin(
        &self,
        origin: &DeclarationOrigin,
        base: &str,
        kind: DocumentSymbolKind,
    ) -> Option<DeclarationOrigin> {
        self.visible_bindings
            .get(&origin.0)?
            .iter()
            .filter(|(name, _)| name == base)
            .map(|(_, target)| target)
            .find(|target| {
                self.by_origin
                    .get(*target)
                    .is_some_and(|declaration| declaration.kind == kind)
            })
            .cloned()
    }

    /// Records one analyzed module: what it can see, its type namespace, its artifact, and a
    /// `Declaration` for each of its items, read from `source`.
    fn index_module(&mut self, module: ModuleArtifact) {
        let identity = module.file_name.clone();
        let origin_of = |binding: &PreparedBinding| {
            (
                binding.module_identity(&identity).to_string(),
                binding.definition_id(),
            )
        };

        self.visible_bindings.insert(
            identity.clone(),
            module
                .prepared_bindings
                .iter()
                .map(|binding| {
                    (
                        binding.visible_name.as_str().to_string(),
                        origin_of(binding),
                    )
                })
                .collect(),
        );

        self.type_namespaces.insert(
            identity.clone(),
            module
                .prepared_bindings
                .iter()
                .filter(|binding| binding.namespace == PreparedNamespace::Type)
                .map(|binding| {
                    (
                        binding.visible_name.as_str().to_string(),
                        origin_of(binding),
                    )
                })
                .collect(),
        );

        // The artifact is moved in rather than copied, once, whether or not the module lowered.
        // The lowered module is behind an `Arc`, so keeping a handle to it across the move costs
        // a refcount.
        let lowered = module.lowered_module.clone();
        let doc_links = module.doc_links.clone();
        self.artifacts.insert(identity.clone(), module);

        let Some(lowered) = lowered else {
            return;
        };
        let render = |doc: Option<&Doc>| doc.map(|doc| hover::render_doc(doc, &doc_links));
        for (item_index, item) in lowered.items().iter().enumerate() {
            let origin = (identity.clone(), LocalDefinitionId::new(item_index as u32));
            self.by_origin
                .insert(origin.clone(), declaration_from_item(item, origin, &render));
        }
    }
}

/// One document's analysis, held open for the length of a position request.
///
/// <para>The artifacts live behind the snapshot's `OnceLock`, which hands out an `Arc` rather than
/// a borrow, so a resolver that wants to read them has to hold that `Arc` while it does. This is
/// the handle that holds it.</para>
struct ModuleAnalysis {
    workspace: Arc<WorkspaceDeclarations>,
    identity: String,
}

impl ModuleAnalysis {
    /// The lowered module every expression span is measured against.
    fn lowered_module(&self) -> &LoweredModule {
        self.artifact()
            .lowered_module
            .as_deref()
            .expect("module analysis is only constructed for a module that lowered")
    }

    /// The inferred type of every expression the checker reached.
    fn type_env(&self) -> &TypeEnvironment {
        &self.artifact().type_env
    }

    /// What the number with a unit lowered as `id` means at its site.
    fn unit_literal(&self, id: nx_hir::ExprId) -> Option<&nx_types::UnitLiteral> {
        self.artifact().unit_literals.get(&id)
    }

    /// The number type expected of the value lowered as `id`, where one with units is.
    fn unit_site(&self, id: nx_hir::ExprId) -> Option<&nx_types::Type> {
        self.artifact().unit_sites.get(&id)
    }

    /// The implicit case the value lowered as `id` is read as.
    fn implicit_case(&self, id: nx_hir::ExprId) -> Option<&nx_types::ImplicitCase> {
        self.artifact().implicit_cases.get(&id)
    }

    fn artifact(&self) -> &ModuleArtifact {
        self.workspace
            .artifact(&self.identity)
            .expect("module analysis is only constructed for a retained artifact")
    }

    /// Whether the identifier expression `id` names a parameter, property, `state` field, or local
    /// binding rather than the top-level declaration of the same spelling, as the compiler's own
    /// scope walk resolves it. A name the walk did not reach is not called local.
    fn is_local_reference(&self, id: nx_hir::ExprId) -> bool {
        self.artifact()
            .prepared_module
            .as_deref()
            .is_some_and(|module| nx_hir::local_references(module).contains(&id))
    }
}

impl DocumentScope {
    /// The element or record a tag written in the edited document names.
    fn element(&self, tag: &str) -> Option<&Declaration> {
        self.visible.get(tag).filter(|declaration| {
            matches!(
                declaration.kind,
                DocumentSymbolKind::Component | DocumentSymbolKind::Record
            )
        })
    }

    /// The analysis artifact of the module a declaration was declared in.
    fn artifact(&self, declaration: &Declaration) -> Option<&ModuleArtifact> {
        self.workspace.artifact(&declaration.origin.0)
    }

    /// The HIR item a visible declaration was lowered from — design D2.
    ///
    /// <para>`Declaration` is the projection completions and document symbols need, and grew the
    /// lists those two surfaces read one name at a time. Everything else about a declaration is
    /// still in the item it came from, and `origin` addresses that item directly, so hover reads
    /// the declaration as written rather than through a second projection of it.</para>
    fn item(&self, declaration: &Declaration) -> Option<&Item> {
        self.artifact(declaration)?
            .lowered_module
            .as_deref()?
            .item_by_definition(declaration.origin.1)
    }

    /// The HIR item declared at `origin`, in whichever module declares it.
    fn item_at(&self, origin: &nx_hir::DeclaringOrigin) -> Option<&Item> {
        self.workspace
            .artifact(origin.module_identity())?
            .lowered_module
            .as_deref()?
            .item_by_definition(origin.definition_id())
    }

    /// A doc written in the module with identity `module`, rendered as hover shows it: the links
    /// that module's analysis resolved as code, the rest as written.
    fn render_doc(&self, module: &str, doc: Option<&Doc>) -> Option<String> {
        let doc = doc?;
        let resolved = self
            .workspace
            .artifact(module)
            .map(|artifact| artifact.doc_links.as_slice())
            .unwrap_or_default();
        Some(hover::render_doc(doc, resolved))
    }

    /// The rendered documentation of the union case a union case type names.
    fn case_doc(&self, case_ty: &nx_types::UnionCaseType) -> Option<String> {
        let origin = case_ty.origin()?;
        let Item::Union(union_def) = self.item_at(origin)? else {
            return None;
        };
        let case = union_def
            .cases
            .iter()
            .find(|case| case.name == case_ty.case)?;
        self.render_doc(origin.module_identity(), case.doc.as_ref())
    }

    /// The rendered documentation of the field `member` of the record or component a type names,
    /// whether it declares the field itself or inherits it.
    fn member_doc(&self, receiver: &nx_types::Type, member: &str) -> Option<String> {
        let nx_types::Type::Named(named) = receiver.split().0 else {
            return None;
        };
        let origin = named.origin()?;
        let declaration = self
            .workspace
            .by_origin
            .get(&(origin.module_identity().to_string(), origin.definition_id()))?;
        declaration
            .properties
            .iter()
            .find(|property| property.name == member)?
            .doc
            .clone()
    }

    /// The declaration a type name written by the module with identity `module` denotes.
    fn type_declared_in(&self, module: &str, name: &str) -> Option<&Declaration> {
        let target = self.workspace.type_namespaces.get(module)?.get(name)?;
        self.workspace.by_origin.get(target)
    }

    /// Every declaration the edited document can name, in a stable order.
    fn visible_declarations(&self) -> Vec<&Declaration> {
        let mut declarations = self.visible.values().collect::<Vec<_>>();
        declarations.sort_by(|lhs, rhs| lhs.name.cmp(&rhs.name));
        declarations
    }
}

fn identity_from_uri(
    uri: &DocumentUri,
    workspace_root: Option<&Path>,
) -> Result<NxIdentity, SnapshotError> {
    let parsed =
        Url::parse(uri.as_str()).map_err(|_| SnapshotError::InvalidUri(uri.to_string()))?;
    if parsed.scheme() == "file" {
        let path = parsed
            .to_file_path()
            .map_err(|_| SnapshotError::InvalidFileUri(uri.to_string()))?;
        let identity = file_identity(&path, workspace_root);
        return NxIdentity::new(identity);
    }

    let mut segments = Vec::new();
    if let Some(host) = parsed.host_str() {
        if !host.is_empty() {
            segments.push(host.to_string());
        }
    }
    if let Some(path_segments) = parsed.path_segments() {
        segments.extend(
            path_segments
                .filter(|segment| !segment.is_empty())
                .map(ToString::to_string),
        );
    }
    if segments.is_empty() {
        segments.push(parsed.scheme().to_string());
    }

    NxIdentity::new(segments.join("/"))
}

fn file_identity(path: &Path, workspace_root: Option<&Path>) -> String {
    let relative = workspace_root
        .and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or_else(|| path.file_name().map(Path::new).unwrap_or(path));
    path_to_identity(relative)
}

fn path_to_identity(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            std::path::Component::Normal(segment) => Some(segment.to_string_lossy().to_string()),
            std::path::Component::CurDir => Some(".".to_string()),
            std::path::Component::ParentDir => Some("..".to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn normalize_identity(identity: &str) -> Result<String, SnapshotError> {
    let identity = identity.trim().replace('\\', "/");
    if identity.is_empty() {
        return Err(SnapshotError::InvalidIdentity {
            identity,
            message: "identity must not be empty".to_string(),
        });
    }
    if identity.starts_with('/') {
        return Err(SnapshotError::InvalidIdentity {
            identity,
            message: "identity must not be absolute".to_string(),
        });
    }

    let mut normalized = Vec::new();
    for raw_segment in identity.split('/') {
        let segment = raw_segment.trim();
        if segment.is_empty() {
            return Err(SnapshotError::InvalidIdentity {
                identity: identity.clone(),
                message: "identity must not contain empty segments".to_string(),
            });
        }
        match segment {
            "." => {}
            ".." => {
                if normalized.pop().is_none() {
                    return Err(SnapshotError::InvalidIdentity {
                        identity: identity.clone(),
                        message: "identity escapes the workspace root".to_string(),
                    });
                }
            }
            _ => normalized.push(segment.to_string()),
        }
    }

    if normalized.is_empty() {
        return Err(SnapshotError::InvalidIdentity {
            identity,
            message: "identity must not be empty".to_string(),
        });
    }

    Ok(normalized.join("/"))
}

fn label_range(label: &NxDiagnosticLabel) -> EditorRange {
    EditorRange {
        start: TextPosition::new(
            label.span.start_line.saturating_sub(1) as u32,
            label.span.start_column.saturating_sub(1) as u32,
        ),
        end: TextPosition::new(
            label.span.end_line.saturating_sub(1) as u32,
            label.span.end_column.saturating_sub(1) as u32,
        ),
        start_byte: label.span.start_byte.max(0) as u32,
        end_byte: label.span.end_byte.max(0) as u32,
    }
}

fn document_symbols_for_document(document: &DocumentSnapshot) -> Vec<DocumentSymbol> {
    let parse_result = parse_str(document.source(), document.identity.as_str());
    let Some(tree) = parse_result.tree else {
        return Vec::new();
    };
    let index = LineIndex::new(document.source());
    let mut symbols = Vec::new();

    for child in tree.root().children() {
        if let Some((kind, name_node)) = symbol_name_node(child) {
            let name = clean_symbol_name(name_node.text());
            if name.is_empty() {
                continue;
            }

            symbols.push(DocumentSymbol {
                name,
                kind,
                range: index.range_from_bytes(child.span()),
                selection_range: index.range_from_bytes(name_node.span()),
            });
        }
    }
    collect_declaration_symbols(tree.root(), &index, &mut symbols);

    for symbol in hir_document_symbols(document) {
        if !symbols
            .iter()
            .any(|existing| existing.name == symbol.name && existing.kind == symbol.kind)
        {
            symbols.push(symbol);
        }
    }

    symbols
}

fn collect_declaration_symbols(
    node: SyntaxNode<'_>,
    index: &LineIndex,
    symbols: &mut Vec<DocumentSymbol>,
) {
    for child in node.children() {
        if !matches!(
            child.kind(),
            SyntaxKind::ELEMENT | SyntaxKind::SELF_CLOSING_ELEMENT
        ) {
            if let Some((kind, name_node)) = symbol_name_node(child) {
                let name = clean_symbol_name(name_node.text());
                if !name.is_empty()
                    && !symbols
                        .iter()
                        .any(|symbol| symbol.name == name && symbol.kind == kind)
                {
                    symbols.push(DocumentSymbol {
                        name,
                        kind,
                        range: index.range_from_bytes(child.span()),
                        selection_range: index.range_from_bytes(name_node.span()),
                    });
                }
            }
        }

        collect_declaration_symbols(child, index, symbols);
    }
}

fn hir_document_symbols(document: &DocumentSnapshot) -> Vec<DocumentSymbol> {
    let artifact = nx_types::analyze_str(document.source(), document.identity.as_str());
    let Some(module) = artifact.lowered_module else {
        return Vec::new();
    };
    let index = LineIndex::new(document.source());

    module
        .items()
        .iter()
        .enumerate()
        .map(|(item_index, item)| {
            let origin = (
                document.identity.as_str().to_string(),
                LocalDefinitionId::new(item_index as u32),
            );
            // A document symbol shows no documentation.
            let declaration = declaration_from_item(item, origin, &|_| None);
            let range = item_span(item);
            DocumentSymbol {
                name: declaration.name,
                kind: declaration.kind,
                range: index.range_from_bytes(range),
                selection_range: selection_range_for_name(document.source(), &index, range, item),
            }
        })
        .collect()
}

/// True where a type still carries something inference has not resolved.
///
/// <para>`?` and `<error>` are the two the checker spells as failures, but not the only two it
/// produces where it has nothing. An unsolved variable renders as `T0` and a bare
/// `ContextualName` renders as the name itself, which reads as a type of that name; either may sit
/// under an occurrence suffix, so the unresolved part need not be at the top of the type.
/// Rendering any of them would be the fabricated hover the conservative contract rules out.</para>
fn is_unresolved_type(ty: &nx_types::Type) -> bool {
    match ty {
        nx_types::Type::Unknown
        | nx_types::Type::Error
        | nx_types::Type::ContextualName(_)
        | nx_types::Type::PendingUnits => true,
        nx_types::Type::Seq { item, .. } => is_unresolved_type(item),
        nx_types::Type::Function { params, ret } => {
            params.iter().any(|param| is_unresolved_type(&param.ty)) || is_unresolved_type(ret)
        }
        nx_types::Type::AnyFunction { ret } => is_unresolved_type(ret),
        nx_types::Type::Primitive(_)
        | nx_types::Type::Constrained { .. }
        | nx_types::Type::Named(_)
        | nx_types::Type::Union(_)
        | nx_types::Type::UnionCase(_)
        | nx_types::Type::Parameter(_) => false,
    }
}

fn item_span(item: &Item) -> ByteTextRange {
    match item {
        Item::Function(function) => function.span,
        Item::Value(value) => value.span,
        Item::Component(component) => component.span,
        Item::TypeAlias(alias) => alias.span,
        Item::Union(union_def) => union_def.span,
        Item::Record(record) => record.span,
    }
}

fn selection_range_for_name(
    source: &str,
    index: &LineIndex,
    range: ByteTextRange,
    item: &Item,
) -> EditorRange {
    let name = item.name().as_str();
    let start: usize = range.start().into();
    let end: usize = range.end().into();
    let Some(slice) = source.get(start..end) else {
        return index.range_from_bytes(range);
    };
    if let Some(relative_start) = slice.find(name) {
        let selection_start = start + relative_start;
        let selection_end = selection_start + name.len();
        return index.range_from_bytes(ByteTextRange::new(
            (selection_start as u32).into(),
            (selection_end as u32).into(),
        ));
    }

    index.range_from_bytes(range)
}

fn symbol_name_node(node: SyntaxNode<'_>) -> Option<(DocumentSymbolKind, SyntaxNode<'_>)> {
    match node.kind() {
        SyntaxKind::FUNCTION_DEFINITION => {
            if node.text().trim_start().starts_with("let <") {
                component_name(node).map(|name| (DocumentSymbolKind::Component, name))
            } else {
                declaration_name(node).map(|name| (DocumentSymbolKind::Function, name))
            }
        }
        SyntaxKind::VALUE_DEFINITION => {
            declaration_name(node).map(|name| (DocumentSymbolKind::Value, name))
        }
        SyntaxKind::TYPE_DEFINITION => {
            declaration_name(node).map(|name| (DocumentSymbolKind::TypeAlias, name))
        }
        SyntaxKind::RECORD_DEFINITION => {
            declaration_name(node).map(|name| (DocumentSymbolKind::Record, name))
        }
        SyntaxKind::ACTION_DEFINITION => {
            declaration_name(node).map(|name| (DocumentSymbolKind::Action, name))
        }
        SyntaxKind::UNION_DEFINITION => {
            declaration_name(node).map(|name| (DocumentSymbolKind::Union, name))
        }
        SyntaxKind::COMPONENT_DEFINITION => component_name(node)
            .or_else(|| declaration_name(node))
            .map(|name| (DocumentSymbolKind::Component, name)),
        SyntaxKind::ELEMENT | SyntaxKind::SELF_CLOSING_ELEMENT => {
            element_name(node).map(|name| (DocumentSymbolKind::Element, name))
        }
        _ => None,
    }
}

fn declaration_name(node: SyntaxNode<'_>) -> Option<SyntaxNode<'_>> {
    node.child_by_field("name")
        .or_else(|| {
            node.child_by_field("signature")
                .and_then(|signature| signature.child_by_field("name"))
        })
        .or_else(|| {
            first_descendant_matching(
                node,
                &[
                    SyntaxKind::IDENTIFIER,
                    SyntaxKind::QUALIFIED_NAME,
                    SyntaxKind::MARKUP_IDENTIFIER,
                    SyntaxKind::QUALIFIED_MARKUP_NAME,
                    SyntaxKind::ELEMENT_NAME,
                ],
            )
        })
}

fn component_name(node: SyntaxNode<'_>) -> Option<SyntaxNode<'_>> {
    node.child_by_field("signature")
        .and_then(|signature| signature.child_by_field("name"))
        .or_else(|| {
            first_descendant_matching(
                node,
                &[
                    SyntaxKind::MARKUP_IDENTIFIER,
                    SyntaxKind::QUALIFIED_MARKUP_NAME,
                ],
            )
        })
}

fn element_name(node: SyntaxNode<'_>) -> Option<SyntaxNode<'_>> {
    node.child_by_field("open_tag")
        .and_then(|open_tag| open_tag.child_by_field("name"))
        .or_else(|| {
            first_descendant_matching(
                node,
                &[SyntaxKind::ELEMENT_NAME, SyntaxKind::QUALIFIED_MARKUP_NAME],
            )
        })
}

fn first_descendant_matching<'tree>(
    node: SyntaxNode<'tree>,
    kinds: &[SyntaxKind],
) -> Option<SyntaxNode<'tree>> {
    for child in node.children() {
        if kinds.contains(&child.kind()) {
            return Some(child);
        }
        if let Some(descendant) = first_descendant_matching(child, kinds) {
            return Some(descendant);
        }
    }
    None
}

fn clean_symbol_name(text: &str) -> String {
    let cleaned = text
        .trim()
        .trim_start_matches('<')
        .trim_start_matches('/')
        .trim_end_matches("/>")
        .trim_end_matches('>')
        .trim();
    cleaned
        .chars()
        .take_while(|ch| !ch.is_whitespace() && !matches!(ch, '/' | '>'))
        .collect()
}

/// The completion and hover projection of one item. `render` renders a doc of this item's module
/// as hover shows it.
fn declaration_from_item(
    item: &Item,
    origin: DeclarationOrigin,
    render: &dyn Fn(Option<&Doc>) -> Option<String>,
) -> Declaration {
    match item {
        Item::Function(function) => {
            let is_markup_function = function.form == nx_hir::FunctionForm::Element;
            Declaration {
                name: function.name.as_str().to_string(),
                kind: if is_markup_function {
                    DocumentSymbolKind::Component
                } else {
                    DocumentSymbolKind::Function
                },
                detail: if is_markup_function {
                    format!(
                        "{}{}",
                        if function.is_external {
                            "external "
                        } else {
                            ""
                        },
                        markup_signature(
                            function.name.as_str(),
                            function.params.iter().map(|param| (
                                param.name.as_str(),
                                param.optional,
                                &param.ty
                            )),
                        )
                    )
                } else {
                    format!(
                        "{} {}",
                        if function.is_external {
                            "external"
                        } else {
                            "function"
                        },
                        function_signature(function)
                    )
                },
                properties: if is_markup_function {
                    function
                        .params
                        .iter()
                        .map(|param| {
                            property_declaration(
                                param.name.as_str(),
                                param.optional,
                                &param.ty,
                                &origin.0,
                                render(param.doc.as_ref()),
                            )
                        })
                        .collect()
                } else {
                    Vec::new()
                },
                own_properties: if is_markup_function {
                    function.params.len()
                } else {
                    0
                },
                base: None,
                inherited_from: Vec::new(),
                members: Vec::new(),
                member_docs: FxHashMap::default(),
                doc: render(function.doc.as_ref()),
                origin: origin.clone(),
            }
        }
        Item::Value(value) => Declaration {
            name: value.name.as_str().to_string(),
            kind: DocumentSymbolKind::Value,
            detail: value
                .ty
                .as_ref()
                .map(|ty| format!("value: {}", type_ref_display(ty)))
                .unwrap_or_else(|| "value".to_string()),
            properties: Vec::new(),
            own_properties: 0,
            base: None,
            inherited_from: Vec::new(),
            members: Vec::new(),
            member_docs: FxHashMap::default(),
            doc: render(value.doc.as_ref()),
            origin: origin.clone(),
        },
        Item::Component(component) => Declaration {
            name: component.name.as_str().to_string(),
            kind: DocumentSymbolKind::Component,
            detail: markup_signature(
                component.name.as_str(),
                component
                    .props
                    .iter()
                    .map(|property| (property.name.as_str(), property.optional, &property.ty)),
            ),
            // An emit is bound at a use site as `on<Emit>`, checked like any other property of the
            // component, so it is listed with them: after the props, in declaration order.
            properties: component
                .props
                .iter()
                .map(|property| {
                    property_declaration(
                        property.name.as_str(),
                        property.optional,
                        &property.ty,
                        &origin.0,
                        render(property.doc.as_ref()),
                    )
                })
                .chain(component.emits.iter().map(|emit| {
                    handler_property_declaration(emit, &origin.0, render(emit.doc.as_ref()))
                }))
                .collect(),
            own_properties: component.props.len() + component.emits.len(),
            base: component
                .base
                .as_ref()
                .map(|base| base.as_str().to_string()),
            inherited_from: Vec::new(),
            members: Vec::new(),
            member_docs: FxHashMap::default(),
            doc: render(component.doc.as_ref()),
            origin: origin.clone(),
        },
        Item::TypeAlias(alias) => Declaration {
            name: alias.name.as_str().to_string(),
            kind: DocumentSymbolKind::TypeAlias,
            detail: format!("type = {}", type_ref_display(&alias.ty)),
            properties: Vec::new(),
            own_properties: 0,
            base: None,
            inherited_from: Vec::new(),
            members: Vec::new(),
            member_docs: FxHashMap::default(),
            doc: render(alias.doc.as_ref()),
            origin: origin.clone(),
        },
        Item::Union(union_def) => Declaration {
            name: union_def.name.as_str().to_string(),
            kind: DocumentSymbolKind::Union,
            detail: "union".to_string(),
            // Only payloadless cases have a bare spelling; a payload case needs element-style
            // construction and must not be offered here.
            properties: Vec::new(),
            own_properties: 0,
            base: None,
            inherited_from: Vec::new(),
            members: union_def
                .cases
                .iter()
                .filter(|case| case.fields.is_empty())
                .map(|case| case.name.as_str().to_string())
                .collect(),
            member_docs: union_def
                .cases
                .iter()
                .filter_map(|case| {
                    Some((case.name.as_str().to_string(), render(case.doc.as_ref())?))
                })
                .collect(),
            doc: render(union_def.doc.as_ref()),
            origin: origin.clone(),
        },
        Item::Record(record) => Declaration {
            name: record.name.as_str().to_string(),
            kind: if record.kind == RecordKind::Action {
                DocumentSymbolKind::Action
            } else {
                DocumentSymbolKind::Record
            },
            detail: if record.kind == RecordKind::Action {
                "action".to_string()
            } else {
                "record".to_string()
            },
            properties: record
                .properties
                .iter()
                .map(|property| {
                    property_declaration(
                        property.name.as_str(),
                        property.optional,
                        &property.ty,
                        &origin.0,
                        render(property.doc.as_ref()),
                    )
                })
                .collect(),
            own_properties: record.properties.len(),
            base: record.base.as_ref().map(|base| base.as_str().to_string()),
            inherited_from: Vec::new(),
            members: Vec::new(),
            member_docs: FxHashMap::default(),
            doc: render(record.doc.as_ref()),
            origin: origin.clone(),
        },
    }
}

fn property_declaration(
    name: &str,
    optional: bool,
    ty: &TypeRef,
    declaring_module: &str,
    doc: Option<String>,
) -> PropertyDeclaration {
    PropertyDeclaration {
        name: name.to_string(),
        optional,
        base_type: base_type_name(ty),
        display_type: type_ref_display(ty),
        declaring_module: declaring_module.to_string(),
        doc,
    }
}

/// The `on<Emit>` property a component accepts for one of its emits.
///
/// <para>NX has no spelling for a handler's type, so the display names what the handler is for.
/// The base type is the emitted action, which is what a lookup from this property should
/// reach.</para>
fn handler_property_declaration(
    emit: &nx_hir::ComponentEmit,
    declaring_module: &str,
    doc: Option<String>,
) -> PropertyDeclaration {
    PropertyDeclaration {
        name: format!("on{}", emit.name.as_str()),
        optional: false,
        base_type: emit.action_name.as_str().to_string(),
        display_type: format!("handler of {}", emit.action_name.as_str()),
        declaring_module: declaring_module.to_string(),
        doc,
    }
}

/// A component's signature as it is written: the tag with its properties and their types.
///
/// <para>`component <Panel />` says only that a component exists. What the reader wants at a tag
/// is what the tag accepts, which is the same list completions offer one name at a time.</para>
fn markup_signature<'a>(
    name: &str,
    properties: impl Iterator<Item = (&'a str, bool, &'a TypeRef)>,
) -> String {
    let properties = properties
        .map(|(property, optional, ty)| {
            format!(
                "{}{}:{}",
                property,
                hover::optional_mark(optional),
                type_ref_display(ty)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    if properties.is_empty() {
        return format!("component <{} />", name);
    }
    format!("component <{} {} />", name, properties)
}

fn function_signature(function: &nx_hir::Function) -> String {
    let params = function
        .params
        .iter()
        .map(|param| format!("{}: {}", param.name.as_str(), type_ref_display(&param.ty)))
        .collect::<Vec<_>>()
        .join(", ");
    let return_type = function
        .return_type
        .as_ref()
        .map(|ty| format!(": {}", type_ref_display(ty)))
        .unwrap_or_default();
    format!("{}({}){}", function.name.as_str(), params, return_type)
}

/// Strips the occurrence suffix to reach the type a bare value would resolve against.
///
/// Mirrors the checker's normalization, so completions offer members exactly where the compiler
/// would accept a bare name.
fn base_type_name(ty: &TypeRef) -> String {
    match ty {
        // An applied type reaches its record: a bare name resolves against the record's members,
        // which the type arguments do not change.
        TypeRef::Name(name) | TypeRef::Applied { name, .. } => name.as_str().to_string(),
        TypeRef::Seq { inner, .. } | TypeRef::Constrained { base: inner, .. } => {
            base_type_name(inner)
        }
        TypeRef::Function { .. } | TypeRef::AnyFunction { .. } => String::new(),
    }
}

/// Spells a type reference as source does: a function type as `<function Name:Type ... />:
/// Result`, parenthesized under a suffix because a suffix after the result would bind to the
/// result.
///
/// <para>The spelling is `nx-hir`'s, shared with the checker's diagnostics and the explained form
/// of an IR artifact, so a hover shows a function type the way every other surface does.</para>
fn type_ref_display(ty: &TypeRef) -> String {
    nx_hir::ast::spell_type_ref(ty)
}

/// The members a bare name could resolve to in one property's value slot.
///
/// <para>Returns `None` when the element or property is unknown, or when the property's declared
/// type is not a union, because a bare name is not accepted at those sites either.</para>
/// The constant cases a bare value in one property's slot may name, each with its rendered
/// documentation.
fn property_value_members(
    tag: &str,
    property_name: &str,
    scope: &DocumentScope,
) -> Option<Vec<CompletionItem>> {
    let union = property_value_union(tag, property_name, scope)?;
    let items = bare_names::unbraced_case_items(scope, &union.origin);
    (!items.is_empty()).then_some(items)
}

/// The union a bare name written in one property's value slot resolves against.
///
/// <para>Completions and hover ask the same question here and must not answer it two ways, so they
/// ask it once — design D4. Returns `None` where the element or property is unknown, or where the
/// property's declared type is not a union, because a bare name is not accepted at those sites
/// either.</para>
fn property_value_union<'a>(
    tag: &str,
    property_name: &str,
    scope: &'a DocumentScope,
) -> Option<&'a Declaration> {
    let element = scope.element(tag)?;

    let property = element
        .properties
        .iter()
        .find(|property| property.name == property_name)?;

    // The property's type was written in the declaring module's namespace, so it is resolved
    // there — the base's module for an inherited property. Looking it up by name among everything
    // in the workspace is what let an unrelated same-named declaration supply the members.
    let target = scope.type_declared_in(&property.declaring_module, &property.base_type)?;
    matches!(target.kind, DocumentSymbolKind::Union).then_some(target)
}

#[derive(Debug, Clone)]
struct PropertyCompletionContext {
    properties: Vec<PropertyDeclaration>,
    supplied: FxHashSet<String>,
}

fn property_completion_items(context: PropertyCompletionContext) -> Vec<CompletionItem> {
    context
        .properties
        .into_iter()
        .filter(|property| !context.supplied.contains(&property.name))
        .map(|property| CompletionItem {
            // The detail is the property as hover reports it at the same position, less hover's
            // qualifier. The name is part of it because optionality is marked on the name, not in
            // the type.
            detail: Some(hover::signature(
                &property.name,
                property.optional,
                &property.display_type,
            )),
            label: property.name,
            kind: CompletionItemKind::Property,
            documentation: property.doc,
        })
        .collect()
}

fn type_completion_items(scope: &DocumentScope) -> Vec<CompletionItem> {
    let mut items = PRIMITIVE_TYPE_COMPLETIONS
        .iter()
        .map(|label| CompletionItem {
            label: (*label).to_string(),
            kind: CompletionItemKind::Type,
            detail: Some("primitive type".to_string()),
            documentation: None,
        })
        .collect::<Vec<_>>();

    items.extend(BUILTIN_TYPE_COMPLETIONS.iter().map(|label| CompletionItem {
        label: (*label).to_string(),
        kind: CompletionItemKind::Type,
        detail: Some("built-in type".to_string()),
        documentation: None,
    }));

    items.extend(
        scope
            .visible_declarations()
            .into_iter()
            .filter(|&declaration| {
                matches!(
                    declaration.kind,
                    DocumentSymbolKind::TypeAlias
                        | DocumentSymbolKind::Record
                        | DocumentSymbolKind::Action
                        | DocumentSymbolKind::Union
                        | DocumentSymbolKind::Component
                )
            })
            .map(|declaration| CompletionItem {
                label: declaration.name.clone(),
                kind: CompletionItemKind::Type,
                detail: Some(declaration.detail.clone()),
                documentation: declaration.doc.clone(),
            }),
    );

    dedupe_completions(items)
}

/// The key a record or union inherits, and the base that declares it, where the declaration
/// declares none of its own.
fn inherited_key(
    scope: &DocumentScope,
    declaration: &Declaration,
) -> Option<(String, nx_hir::KeyClause)> {
    // A union keeps its base on its item: the projection records only a record's.
    let mut base = match scope.item(declaration)? {
        Item::Record(record) if record.key.is_none() => record.base.clone()?,
        Item::Union(union_def) => union_def.base.clone()?,
        _ => return None,
    };
    let mut origin = declaration.origin.clone();
    let mut seen = vec![origin.clone()];
    loop {
        // The base is a name the declaring module wrote, so it resolves among that module's.
        let next = scope
            .workspace
            .visible_bindings
            .get(&origin.0)?
            .iter()
            .filter(|(name, _)| name == base.as_str())
            .map(|(_, target)| target)
            .find(|target| {
                scope
                    .workspace
                    .by_origin
                    .get(*target)
                    .is_some_and(|candidate| candidate.kind == DocumentSymbolKind::Record)
            })?
            .clone();
        if seen.contains(&next) {
            return None;
        }
        let Item::Record(record) = scope.item(scope.workspace.by_origin.get(&next)?)? else {
            return None;
        };
        if let Some(key) = &record.key {
            return Some((record.name.as_str().to_string(), key.clone()));
        }
        base = record.base.clone()?;
        seen.push(next.clone());
        origin = next;
    }
}

/// Whether the word at `offset` is written where a loop key may start: after a `for` loop's
/// complete iterable and whitespace, on the loop's header, before its body or a key.
///
/// <para>The header being typed rarely parses, so this reads the text: the word being typed, the
/// whitespace before it, and before that an iterable that ends in a complete operand and follows
/// `for name in` or `for name, index in` with no brace, tag or `key` between.</para>
fn follows_loop_iterable(source: &str, offset: usize) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let Some(before) = source.get(..offset) else {
        return false;
    };
    let header = before.trim_end_matches(is_word);
    if !header.ends_with(char::is_whitespace) {
        return false;
    }
    let header = header.trim_end();
    if !header
        .chars()
        .next_back()
        .is_some_and(|c| is_word(c) || matches!(c, ')' | ']' | '"' | '\''))
    {
        return false;
    }
    // The last `for` written as a word.
    let Some(for_at) = header
        .rmatch_indices("for")
        .map(|(at, _)| at)
        .find(|&at| !header[..at].ends_with(is_word) && !header[at + 3..].starts_with(is_word))
    else {
        return false;
    };
    let rest = header[for_at + 3..].trim_start();
    let Some(rest) = skip_word(rest) else {
        return false;
    };
    let rest = rest.trim_start();
    let rest = match rest.strip_prefix(',') {
        Some(index) => match skip_word(index.trim_start()) {
            Some(rest) => rest.trim_start(),
            None => return false,
        },
        None => rest,
    };
    let Some(iterable) = rest
        .strip_prefix("in")
        .filter(|iterable| iterable.starts_with(char::is_whitespace))
    else {
        return false;
    };
    !iterable.trim().is_empty()
        && !iterable.contains(['{', '}', '<', '>', '=', ';'])
        && !iterable
            .split(|c: char| !is_word(c))
            .any(|word| word == "key")
}

/// The text after the name `text` starts with, or nothing where it does not start with one.
fn skip_word(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
    (rest.len() < text.len()).then_some(rest)
}

fn general_completion_items(scope: &DocumentScope) -> Vec<CompletionItem> {
    let mut items = KEYWORD_COMPLETIONS
        .iter()
        .map(|label| CompletionItem {
            label: (*label).to_string(),
            kind: CompletionItemKind::Keyword,
            detail: None,
            documentation: None,
        })
        .collect::<Vec<_>>();

    items.extend(
        scope
            .visible_declarations()
            .into_iter()
            // An environment value is written after `env.`, which offers it there.
            .filter(|declaration| nx_hir::environment_binding_name(&declaration.name).is_none())
            .map(|declaration| CompletionItem {
                label: declaration.name.clone(),
                kind: if declaration.kind == DocumentSymbolKind::Component {
                    CompletionItemKind::Component
                } else {
                    CompletionItemKind::Declaration
                },
                detail: Some(declaration.detail.clone()),
                documentation: declaration.doc.clone(),
            }),
    );

    dedupe_completions(items)
}

/// A doc link candidate's documentation, rendered as hover renders it: against the links the
/// declaring module resolved, which for an imported or inherited member is not this document's
/// module. A field, property, case, or `emits` entry is read from the declaration's projection,
/// where hover reads it; any other member is one the declaration writes itself, and is rendered in
/// the module that declares the declaration.
fn doc_link_candidate_documentation(
    scope: &DocumentScope,
    module: &str,
    candidate: &nx_types::DocLinkCandidate,
) -> Option<String> {
    let Some(declaration) = scope.visible.get(candidate.declaration.as_str()) else {
        return scope.render_doc(module, candidate.doc.as_ref());
    };
    match &candidate.member {
        nx_types::DocLinkMember::RecordField(name) | nx_types::DocLinkMember::Property(name) => {
            declaration
                .properties
                .iter()
                .find(|property| property.name == name.as_str())
                .and_then(|property| property.doc.clone())
        }
        nx_types::DocLinkMember::UnionCase(name) => {
            declaration.member_docs.get(name.as_str()).cloned()
        }
        // An `emits` entry is projected as the `on<Entry>` handler property it binds as,
        // inherited entries included, with the entry's documentation rendered where it was written.
        nx_types::DocLinkMember::Emit(name) => {
            let handler = format!("on{}", name.as_str());
            declaration
                .properties
                .iter()
                .find(|property| property.name == handler)
                .and_then(|property| property.doc.clone())
        }
        _ => scope.render_doc(&declaration.origin.0, candidate.doc.as_ref()),
    }
}

fn dedupe_completions(items: Vec<CompletionItem>) -> Vec<CompletionItem> {
    let mut seen = FxHashSet::default();
    items
        .into_iter()
        .filter(|item| seen.insert(item.label.clone()))
        .collect()
}

/// Converts between editor positions and byte offsets in one document.
///
/// <para>Editors count a position's `character` in UTF-16 code units from the line start — the
/// LSP default encoding, and the only one Monaco and VS Code's own buffers know — while every
/// span the analysis produces is in UTF-8 bytes. This is the one place the two meet, in both
/// directions, so a character earlier on the line that is two units and four bytes moves every
/// later position by the right amount on each side.</para>
struct LineIndex<'a> {
    text: &'a str,
    line_starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    fn new(text: &'a str) -> Self {
        let mut line_starts = vec![0usize];
        for (index, ch) in text.char_indices() {
            if ch == '\n' {
                line_starts.push(index + 1);
            }
        }

        Self { text, line_starts }
    }

    fn range_from_bytes(&self, range: ByteTextRange) -> EditorRange {
        let start: usize = range.start().into();
        let end: usize = range.end().into();
        EditorRange {
            start: self.byte_offset_to_position(start),
            end: self.byte_offset_to_position(end),
            start_byte: start as u32,
            end_byte: end as u32,
        }
    }

    /// The byte range of one line's content, without its line terminator.
    ///
    /// A line past the end of the document is empty at the end of the text.
    fn line_content_bounds(&self, line: usize) -> (usize, usize) {
        let Some(line_start) = self.line_starts.get(line).copied() else {
            return (self.text.len(), self.text.len());
        };
        let next_start = self
            .line_starts
            .get(line + 1)
            .copied()
            .unwrap_or(self.text.len());
        let content = self.text[line_start..next_start]
            .trim_end_matches('\n')
            .trim_end_matches('\r');
        (line_start, line_start + content.len())
    }

    /// The byte offset of an editor position, whose `character` counts UTF-16 code units.
    ///
    /// <para>A character offset past the end of the line is the end of the line. One that falls
    /// between the two units of a surrogate pair is the start of that character: no byte offset
    /// lies inside it, and the character it is inside of is the one the editor is pointing at.
    /// </para>
    fn position_to_byte_offset(&self, position: TextPosition) -> usize {
        let (line_start, line_end) = self.line_content_bounds(position.line as usize);
        let mut remaining = position.character as usize;
        for (index, ch) in self.text[line_start..line_end].char_indices() {
            let units = ch.len_utf16();
            if remaining < units {
                return line_start + index;
            }
            remaining -= units;
        }
        line_end
    }

    /// The editor position of a byte offset, with `character` in UTF-16 code units.
    fn byte_offset_to_position(&self, offset: usize) -> TextPosition {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let line_index = match self.line_starts.binary_search(&offset) {
            Ok(exact) => exact,
            Err(insert) => insert.saturating_sub(1),
        };
        let line_start = self.line_starts[line_index];
        let character = self.text[line_start..offset].encode_utf16().count();
        TextPosition::new(line_index as u32, character as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nx_program::NxTextSpan;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn snapshot_for(uri: &str, source: &str, version: i32) -> WorkspaceSnapshot {
        WorkspaceSnapshot::from_documents(
            Option::<PathBuf>::None,
            vec![DocumentInput::new(uri, source).with_version(version)],
        )
        .expect("snapshot")
    }

    /// The marker fixtures write where the cursor sits.
    const CURSOR: &str = "⟨cursor⟩";

    /// Splits a marked fixture into the source the editor holds and the position of the cursor.
    ///
    /// <para>Scenarios about multi-line constructs are unreadable when the cursor is a pair of
    /// literal numbers: the reader has to count columns to know what is being asked. Writing the
    /// marker into the fixture puts the question where it can be seen.</para>
    fn position_for(source: &str, marker: &str) -> (String, TextPosition) {
        let offset = source
            .find(marker)
            .unwrap_or_else(|| panic!("fixture has no `{marker}` marker"));
        let prefix = &source[..offset];
        let line = prefix.matches('\n').count() as u32;
        let line_start = prefix.rfind('\n').map(|index| index + 1).unwrap_or(0);
        // Counted the way an editor counts: in UTF-16 code units, so a fixture holding a
        // character outside the BMP asks the question the editor would ask.
        let character = prefix[line_start..].encode_utf16().count() as u32;

        let mut stripped = String::with_capacity(source.len() - marker.len());
        stripped.push_str(prefix);
        stripped.push_str(&source[offset + marker.len()..]);

        (stripped, TextPosition::new(line, character))
    }

    /// Resolves completion labels for a fixture that deliberately does not parse — the half-typed
    /// states an editor asks from, which are what this change is about.
    ///
    /// The exception to `assert_fixture_parses`, stated at each site rather than implied.
    fn labels_at_incomplete(source: &str) -> Vec<String> {
        let (source, position) = position_for(source, CURSOR);
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        completion_labels(&snapshot, "nx://tenant/form.nx", position)
    }

    /// Resolves completion labels for a marked fixture in a single-document snapshot.
    fn labels_at(source: &str) -> Vec<String> {
        let (source, position) = position_for(source, CURSOR);
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        assert_fixture_parses(&snapshot, &source);
        completion_labels(&snapshot, "nx://tenant/form.nx", position)
    }

    /// Resolves hover for a marked fixture in a single-document snapshot.
    fn hover_at(source: &str) -> Option<Hover> {
        let (source, position) = position_for(source, CURSOR);
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        assert_fixture_parses(&snapshot, &source);
        snapshot
            .hover(&DocumentUri::from("nx://tenant/form.nx"), position)
            .expect("hover")
    }

    /// Resolves hover for a fixture that deliberately does not parse — half-typed code, or a
    /// syntax error that is itself under test.
    ///
    /// The exception to `assert_fixture_parses`, stated at each site rather than implied.
    fn hover_at_incomplete(source: &str) -> Option<Hover> {
        let (source, position) = position_for(source, CURSOR);
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        snapshot
            .hover(&DocumentUri::from("nx://tenant/form.nx"), position)
            .expect("hover")
    }

    /// Fails where a fixture is not valid NX.
    ///
    /// <para>Hover declines inside a syntax error deliberately — pinned by
    /// `hover_inside_a_declaration_with_a_syntax_error_returns_no_result` — and the `None` it
    /// returns there is indistinguishable from the `None` a position hover genuinely cannot answer
    /// returns. So a fixture with a typo in it reads as a discovered gap, and the cost is
    /// asymmetric: a fixture that should hover and does not fails its assertion, while one that
    /// cannot parse looks exactly like the finding its author went looking for. Three wrong
    /// conclusions were drawn from that in this change's review cycle, one of which reached
    /// `specs/future.md`.</para>
    fn assert_fixture_parses(snapshot: &WorkspaceSnapshot, source: &str) {
        let errors: Vec<String> = snapshot
            .diagnostics()
            .expect("diagnostics")
            .into_iter()
            .flat_map(|document| document.diagnostics)
            .filter(|diagnostic| diagnostic.code.as_deref() == Some("syntax-error"))
            .map(|diagnostic| diagnostic.message)
            .collect();

        assert!(
            errors.is_empty(),
            "fixture is not valid NX: {source:?} — {errors:?}"
        );
    }

    /// Asserts two spellings of one construct offer identical completions.
    ///
    /// <para>The single-line spelling is the behavior that works today, so it is the standard the
    /// multi-line spelling is held to — the specified guarantee is that layout does not change the
    /// answer, not that some particular list comes back.</para>
    ///
    /// <para>Exempt from `assert_fixture_parses` by construction rather than by omission: a parity
    /// fixture is half-typed on both sides, because the positions where layout could change the
    /// answer are the ones mid-edit. Naming the exemption here is what `hover_at_incomplete` and
    /// `labels_at_incomplete` do at their call sites.</para>
    fn assert_same_completions(single_line: &str, multi_line: &str, marker: &str) {
        let (single_source, single_position) = position_for(single_line, marker);
        let (multi_source, multi_position) = position_for(multi_line, marker);
        let single = snapshot_for("nx://tenant/form.nx", &single_source, 1);
        let multi = snapshot_for("nx://tenant/form.nx", &multi_source, 1);

        let expected = completion_labels(&single, "nx://tenant/form.nx", single_position);
        let actual = completion_labels(&multi, "nx://tenant/form.nx", multi_position);

        assert_eq!(
            expected, actual,
            "layout changed the completions\n  single-line: {expected:?}\n   multi-line: {actual:?}"
        );
    }

    /// The completion list is the primitive set, and `void` is no longer in it.
    /// A name directly after `<` hovers at its first character, as a record type's name does at
    /// its own. The `<` ends where the name starts, and used to take the position.
    #[test]
    fn hover_shows_what_a_unit_means() {
        const TYPES: &str = "type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }\n\
                             type Angle = float64 units { deg  turn=360 }\n\
                             type Percent = float64 optional units { %=1 }\n\
                             type Length = | auto | px { value: float64 } units { px  in=96 } | percent { value: float64 } units { % }\n\
                             type Fade = { time: Duration  turn: Angle = 0  width: Length = auto }\n";
        for (source, expected) in [
            (
                "let fade = <Fade time=1.5⟨cursor⟩s />",
                "```nx\n(number) 1500: float64 where finite && >= 0.0\n```",
            ),
            (
                "let fade = <Fade time=0 turn=-0.2⟨cursor⟩5turn />",
                "```nx\n(number) -90: float64\n```",
            ),
            (
                "let fade = <Fade time=0 width=2⟨cursor⟩in />",
                "```nx\n<Length.px value=192 />\n```",
            ),
            (
                "let half = {3.0 * 5⟨cursor⟩0%}",
                "```nx\n(number) 0.5: float64\n```",
            ),
            (
                "let d: Dur⟨cursor⟩ation = 0",
                "type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }",
            ),
            (
                "let p: Per⟨cursor⟩cent = 0",
                "type Percent = float64 optional units { %=1 }",
            ),
            (
                "let l: Len⟨cursor⟩gth = auto",
                "  | px { value:float64 } units { px  in=96 }\n  | percent { value:float64 } units { % }",
            ),
            (
                "let fade = <Fade time=0 tu⟨cursor⟩rn=0 />",
                "`Angle` is `float64 units { deg  turn=360 }`",
            ),
        ] {
            let hover = hover_at(&format!("{TYPES}{source}\n")).expect(source);
            assert!(
                hover.contents.contains(expected),
                "`{source}`: {}",
                hover.contents
            );
        }
    }

    /// Hover says what the value is, as it does anywhere, and then which case it becomes.
    #[test]
    fn hover_names_the_implicit_case_a_value_is_read_as() {
        const TYPES: &str = "type Length = | auto | implicit px { value: float64 } units { px }\n\
                             type Insets = | implicit all { size: Length } | none\n\
                             type Card = { width?: Length  gaps?: Length+  padding?: Insets }\n\
                             let size = 12\nlet sizes = {1 2}\n";
        const PX: &str = "Read as `Length.px`, the implicit case of `Length`.";
        const EACH: &str = "Each item is read as `Length.px`, the implicit case of `Length`.";
        for (source, expected) in [
            ("let c = <Card width=1⟨cursor⟩20 />", vec![PX]),
            ("let c = <Card width={si⟨cursor⟩ze} />", vec!["int", PX]),
            ("let c = <Card gaps={1 2⟨cursor⟩0} />", vec![PX]),
            ("let c = <Card gaps={si⟨cursor⟩zes} />", vec!["int+", EACH]),
            (
                "let c = <Card padding=2⟨cursor⟩0px />",
                vec![
                    "<Length.px value=20 />",
                    "Read as `Insets.all`, the implicit case of `Insets`.",
                ],
            ),
            (
                "let c: Len⟨cursor⟩gth = auto",
                vec!["  | implicit px { value:float64 } units { px }"],
            ),
        ] {
            let hover = hover_at(&format!("{TYPES}{source}\n")).expect(source);
            for part in expected {
                assert!(
                    hover.contents.contains(part),
                    "`{source}`: {}",
                    hover.contents
                );
            }
        }
        // A case's own literal, and an operand of a value read as a case, say nothing of it.
        for source in [
            "let c = <Card width=2⟨cursor⟩0px />",
            "let c = <Card width={si⟨cursor⟩ze * 2} />",
        ] {
            let hover = hover_at(&format!("{TYPES}{source}\n")).expect(source);
            assert!(
                !hover.contents.contains("implicit"),
                "`{source}`: {}",
                hover.contents
            );
        }
    }

    #[test]
    fn hover_answers_on_the_first_character_of_a_name_after_an_angle_bracket() {
        const SOURCE: &str = "external component <Button label:string />\n\
                              component <Counter start:int = 0 /> = {\n  <Button label=\"a\" />\n}\n\
                              let <Card t:string /> = <div />\n\
                              let root() = { <Counter start=1 /> <Card t=\"x\" /> }\n";
        for (marked, expected) in [
            (
                "external component <⟨cursor⟩Button",
                "external component <Button",
            ),
            ("component <⟨cursor⟩Counter start", "component <Counter"),
            ("let <⟨cursor⟩Card t", "let <Card"),
            (
                "  <⟨cursor⟩Button label=\"a\"",
                "external component <Button",
            ),
            ("{ <⟨cursor⟩Counter start=1", "component <Counter"),
        ] {
            let unmarked = marked.replace("⟨cursor⟩", "");
            let source = SOURCE.replacen(&unmarked, marked, 1);
            assert_ne!(source, SOURCE, "fixture should contain {unmarked:?}");
            let hover = hover_at(&source).unwrap_or_else(|| panic!("no hover at {marked:?}"));
            assert!(
                hover.contents.contains(expected),
                "{marked:?}: {}",
                hover.contents
            );
        }
    }

    #[test]
    fn primitive_type_completions_are_exactly_the_canonical_names() {
        assert_eq!(
            PRIMITIVE_TYPE_COMPLETIONS,
            &["string", "int", "int32", "int64", "float32", "float64", "boolean", "object",]
        );
        for absent in ["void", "long", "double", "bool", "f64", "float"] {
            assert!(
                !PRIMITIVE_TYPE_COMPLETIONS.contains(&absent),
                "{absent} is not an NX primitive type name"
            );
        }
    }

    #[test]
    fn filesystem_document_maps_to_workspace_identity() {
        let temp = TempDir::new().expect("temp dir");
        let source_path = temp.path().join("forms").join("signup.nx");
        let uri = Url::from_file_path(&source_path).expect("file uri");

        let snapshot = WorkspaceSnapshot::from_documents(
            Some(temp.path()),
            vec![DocumentInput::new(uri.to_string(), "let value = 1").with_version(7)],
        )
        .expect("snapshot");

        let document = snapshot.documents().first().expect("document");
        assert_eq!(document.identity().as_str(), "forms/signup.nx");
        assert_eq!(document.version(), Some(DocumentVersion::new(7)));
    }

    #[test]
    fn virtual_document_maps_to_logical_identity_without_filesystem() {
        let snapshot = snapshot_for("nx://tenant/form.nx", "let value = 1", 1);

        let document = snapshot.documents().first().expect("document");
        assert_eq!(document.identity().as_str(), "tenant/form.nx");
        assert_eq!(document.uri().as_str(), "nx://tenant/form.nx");
    }

    #[test]
    fn record_call_diagnostics_reach_the_editor() {
        let snapshot = snapshot_for(
            "nx://tenant/form.nx",
            "type User = { age:int = 30 }\nlet root() = { User() }",
            1,
        );
        let documents = snapshot.diagnostics().expect("diagnostics");
        let diagnostics = &documents[0].diagnostics;
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].code.as_deref(),
            Some("record-construction-requires-element")
        );
        assert!(diagnostics[0].message.contains("<User ... />"));
    }

    #[test]
    fn diagnostics_clear_when_document_becomes_valid() {
        let invalid = snapshot_for("nx://tenant/form.nx", "let count: string = 1", 1);
        let invalid_diagnostics = invalid.diagnostics().expect("invalid diagnostics");
        assert!(
            invalid_diagnostics[0]
                .diagnostics
                .iter()
                .any(
                    |diagnostic| diagnostic.severity == DiagnosticSeverity::Error
                        && diagnostic
                            .code
                            .as_deref()
                            .is_some_and(|code| code.contains("type-mismatch"))
                ),
            "expected type mismatch diagnostics: {invalid_diagnostics:#?}"
        );

        let valid = snapshot_for("nx://tenant/form.nx", "let count: string = \"one\"", 2);
        let valid_diagnostics = valid.diagnostics().expect("valid diagnostics");
        assert_eq!(valid_diagnostics[0].version, Some(DocumentVersion::new(2)));
        assert!(valid_diagnostics[0].diagnostics.is_empty());
    }

    #[test]
    fn diagnostics_accept_an_int_literal_at_a_float_site_and_still_reject_an_inexact_one() {
        // The editor runs the same analysis, so the notation has to be as quiet here as it is at
        // the command line — a marker under `24` would make the language look like it disagreed
        // with itself.
        let accepted = snapshot_for("nx://tenant/ui.nx", "let width: float64 = 24", 1);
        assert!(
            accepted.diagnostics().expect("diagnostics")[0]
                .diagnostics
                .is_empty(),
            "an integer literal at a float site should not be marked"
        );

        // The property binding is the site the notation exists for, so it gets its own check
        // rather than riding on the annotated `let` above.
        let property = snapshot_for(
            "nx://tenant/ui.nx",
            "external component <B v:float64 />\nlet root() = { <B v=1 /> }",
            2,
        );
        assert!(
            property.diagnostics().expect("diagnostics")[0]
                .diagnostics
                .is_empty(),
            "an integer literal at a float property binding should not be marked"
        );

        let inexact = snapshot_for(
            "nx://tenant/ui.nx",
            "let width: float64 = 9007199254740993",
            3,
        );
        assert!(
            inexact.diagnostics().expect("diagnostics")[0]
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic
                    .code
                    .as_deref()
                    .is_some_and(|code| code == "float-literal-not-exact")),
            "a literal that cannot be represented should still be marked"
        );
    }

    #[test]
    fn diagnostics_preserve_stale_version_metadata() {
        let snapshot = snapshot_for("nx://tenant/form.nx", "let count: string = 1", 3);

        let diagnostics = snapshot.diagnostics().expect("diagnostics");

        assert_eq!(diagnostics[0].version, Some(DocumentVersion::new(3)));
    }

    #[test]
    fn diagnostics_separate_unmapped_or_label_less_results() {
        let snapshot = snapshot_for("nx://tenant/form.nx", "let value = 1", 1);
        let report = snapshot.project_diagnostic_report(&[
            NxDiagnostic {
                severity: NxSeverity::Error,
                code: Some("workspace".to_string()),
                message: "workspace diagnostic".to_string(),
                labels: Vec::new(),
                help: None,
                note: None,
            },
            NxDiagnostic {
                severity: NxSeverity::Error,
                code: Some("other".to_string()),
                message: "other diagnostic".to_string(),
                labels: vec![NxDiagnosticLabel {
                    file: "other.nx".to_string(),
                    span: NxTextSpan {
                        start_byte: 0,
                        end_byte: 1,
                        start_line: 1,
                        start_column: 1,
                        end_line: 1,
                        end_column: 2,
                    },
                    message: None,
                    primary: true,
                }],
                help: None,
                note: None,
            },
        ]);

        assert_eq!(report.documents.len(), 1);
        assert!(report.documents[0].diagnostics.is_empty());
        assert_eq!(report.workspace.len(), 2);
        assert_eq!(report.workspace[0].code.as_deref(), Some("workspace"));
        assert_eq!(report.workspace[1].labels[0].identity, "other.nx");
    }

    #[test]
    fn document_symbols_include_top_level_declarations() {
        let source = r#"
type User = { name: string }
action Save = { id: int }
let title = "Hello"
"#;
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let symbols = snapshot.document_symbols(&uri).expect("symbols");
        let names = symbols
            .iter()
            .map(|symbol| (symbol.name.as_str(), symbol.kind))
            .collect::<Vec<_>>();

        assert!(
            names.contains(&("User", DocumentSymbolKind::Record)),
            "{names:#?}"
        );
        assert!(
            names.contains(&("Save", DocumentSymbolKind::Action)),
            "{names:#?}"
        );
        assert!(
            names.contains(&("title", DocumentSymbolKind::Value)),
            "{names:#?}"
        );
    }

    #[test]
    fn document_symbols_include_functions() {
        let source = "let root() = 1";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let symbols = snapshot.document_symbols(&uri).expect("symbols");
        let names = symbols
            .iter()
            .map(|symbol| (symbol.name.as_str(), symbol.kind))
            .collect::<Vec<_>>();

        assert!(
            names.contains(&("root", DocumentSymbolKind::Function)),
            "{names:#?}"
        );
    }

    #[test]
    fn document_symbols_include_unions() {
        let source = "type LoadState = | idle";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let symbols = snapshot.document_symbols(&uri).expect("symbols");
        let names = symbols
            .iter()
            .map(|symbol| (symbol.name.as_str(), symbol.kind))
            .collect::<Vec<_>>();

        assert!(
            names.contains(&("LoadState", DocumentSymbolKind::Union)),
            "{names:#?}"
        );
    }

    #[test]
    fn document_symbols_include_components_and_root_elements() {
        let source = r#"
component <SearchBox placeholder:string /> = {
  <input value={placeholder}/>
}

<SearchBox placeholder="Find docs" />
"#;
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let symbols = snapshot.document_symbols(&uri).expect("symbols");
        let names = symbols
            .iter()
            .map(|symbol| (symbol.name.as_str(), symbol.kind))
            .collect::<Vec<_>>();

        assert!(
            names.contains(&("SearchBox", DocumentSymbolKind::Component)),
            "{names:#?}"
        );
        assert!(
            names.contains(&("SearchBox", DocumentSymbolKind::Element)),
            "{names:#?}"
        );
    }

    #[test]
    fn declaration_hover_returns_conservative_content() {
        let source = "let root() = 1";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let hover = snapshot
            .hover(&uri, TextPosition::new(0, 5))
            .expect("hover")
            .expect("hover content");

        assert_eq!(hover.contents, nx("let root()"));
        assert_eq!(hover.version, Some(DocumentVersion::new(1)));
    }

    #[test]
    fn hover_returns_none_for_unknown_syntax() {
        let source = "let root() = 1";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let hover = snapshot
            .hover(&uri, TextPosition::new(0, 3))
            .expect("hover");

        assert!(hover.is_none());
    }

    #[test]
    fn type_position_completions_include_primitives_and_visible_types() {
        let source = "type User = { name: string }\nlet value:  = 1";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let completions = snapshot
            .completions(&uri, TextPosition::new(1, 11))
            .expect("completions");
        let labels = completions
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();

        assert!(labels.contains(&"string"));
        assert!(labels.contains(&"boolean"));
        assert!(labels.contains(&"int"));
        assert!(labels.contains(&"int32"));
        assert!(labels.contains(&"int64"));
        assert!(labels.contains(&"User"));
        assert!(!labels.contains(&"bool"));
        assert!(!labels.contains(&"long"));
        assert!(!labels.contains(&"double"));
    }

    /// `enum` was removed from the language, so it must not be offered as a declaration keyword.
    #[test]
    fn declaration_completions_do_not_offer_the_removed_enum_keyword() {
        let source = "\n";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let completions = snapshot
            .completions(&uri, TextPosition::new(0, 0))
            .expect("completions");
        let labels = completions
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();

        assert!(labels.contains(&"type"), "got: {labels:?}");
        assert!(!labels.contains(&"enum"), "got: {labels:?}");
    }

    #[test]
    fn property_value_completions_offer_members_of_the_declared_type() {
        let (source, position) = position_for(
            "type Fit = fill | contain | cover\nlet <Img fit:Fit /> = <img />\n<Img fit=⟨cursor⟩ />\n",
            CURSOR,
        );
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let completions = snapshot.completions(&uri, position).expect("completions");
        let labels = completions
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();

        assert!(labels.contains(&"fill"), "got: {labels:?}");
        assert!(labels.contains(&"contain"), "got: {labels:?}");
        assert!(labels.contains(&"cover"), "got: {labels:?}");
        // Only members are valid unbraced, so nothing lexical may be offered here.
        assert!(!labels.contains(&"Img"), "got: {labels:?}");
        assert!(!labels.contains(&"Fit"), "got: {labels:?}");
        assert!(
            completions
                .items
                .iter()
                .all(|item| item.kind == CompletionItemKind::Member),
            "every item should be a member: {:?}",
            completions.items
        );
    }

    #[test]
    fn property_value_completions_offer_only_payloadless_union_cases() {
        let source = concat!(
            "type LoadState = idle | failed { message:string }\n",
            "let <View state:LoadState /> = <div />\n",
            "<View state= />\n"
        );
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let completions = snapshot
            .completions(&uri, TextPosition::new(2, 12))
            .expect("completions");
        let labels = completions
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();

        assert!(labels.contains(&"idle"), "got: {labels:?}");
        // `failed` carries a payload, so it has no bare spelling.
        assert!(!labels.contains(&"failed"), "got: {labels:?}");
    }

    #[test]
    fn property_value_completions_absent_without_a_nominal_type() {
        let source = "let <Img alt:string /> = <img />\n<Img alt= />\n";
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1);
        let uri = DocumentUri::from("nx://tenant/form.nx");

        let completions = snapshot
            .completions(&uri, TextPosition::new(1, 9))
            .expect("completions");

        assert!(
            completions
                .items
                .iter()
                .all(|item| item.kind != CompletionItemKind::Member),
            "a string-typed property has no contextual members: {:?}",
            completions.items
        );
    }

    /// Measures what a build context contributes to workspace analysis before the snapshot
    /// carries one. Decides D1's fallback branch of `add-web-editor-packages`.
    #[test]
    fn measure_library_modules_reaching_workspace_analysis() {
        use nx_hir::PreparedBindingTarget;
        use nx_program::LibraryRegistry;

        let temp = TempDir::new().expect("temp dir");
        let ui_dir = temp.path().join("ui");
        std::fs::create_dir_all(&ui_dir).expect("ui dir");
        std::fs::write(
            ui_dir.join("button.nx"),
            "export let <Button label:string /> = <button />\n",
        )
        .expect("ui file");

        let registry = LibraryRegistry::new();
        let library = registry
            .load_library_from_directory(&ui_dir)
            .expect("library loads");
        let context = registry.build_context();

        let workspace = NxWorkspace::new(vec![NxWorkspaceModule::from_source(
            "tenant/form.nx",
            Arc::<str>::from("import { Button } from \"../ui\"\n<Button label=\"go\" />\n"),
        )
        .expect("module")])
        .expect("workspace");
        let modules = analyze_workspace_modules(&workspace, &context);

        let names = modules
            .iter()
            .map(|module| module.file_name.clone())
            .collect::<Vec<_>>();
        eprintln!("workspace modules: {names:?}");
        eprintln!(
            "library modules: {:?}",
            library
                .modules
                .iter()
                .map(|module| (module.file_name.clone(), module.lowered_module.is_some()))
                .collect::<Vec<_>>()
        );
        let form = modules
            .iter()
            .find(|module| module.file_name == "tenant/form.nx")
            .expect("form module");
        eprintln!(
            "form diagnostics: {:?}",
            form.diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message().to_string())
                .collect::<Vec<_>>()
        );
        let button = form
            .prepared_bindings
            .iter()
            .find(|binding| binding.visible_name.as_str() == "Button");
        eprintln!(
            "Button binding: {:?}",
            button.map(|binding| (
                binding.module_identity("tenant/form.nx").to_string(),
                binding.definition_id(),
                matches!(binding.target, PreparedBindingTarget::Imported { .. }),
            ))
        );

        assert!(button.is_some(), "the import binds Button");
        assert!(
            !names.iter().any(|name| name.ends_with("button.nx")),
            "library modules are not in the workspace module list: {names:?}"
        );
    }

    /// A library on disk that the build-context scenarios import as `"../ui"`.
    ///
    /// <para>The directory has to outlive nothing — the registry keeps what it loaded — but it
    /// is returned so a test that wants to compare against the compiler can build against the
    /// same registry.</para>
    fn ui_library() -> (TempDir, nx_program::LibraryRegistry) {
        let temp = TempDir::new().expect("temp dir");
        let ui_dir = temp.path().join("ui");
        std::fs::create_dir_all(&ui_dir).expect("ui dir");
        std::fs::write(
            ui_dir.join("button.nx"),
            concat!(
                "export type Size = small | large\n",
                "export let <Button label:string size:Size /> = <button />\n",
            ),
        )
        .expect("ui file");
        let registry = nx_program::LibraryRegistry::new();
        registry
            .load_library_from_directory(&ui_dir)
            .expect("library loads");
        (temp, registry)
    }

    /// A single-document snapshot whose build context sees [`ui_library`].
    fn snapshot_with_library(source: &str) -> (TempDir, WorkspaceSnapshot) {
        let (temp, registry) = ui_library();
        let snapshot = snapshot_for("nx://tenant/form.nx", source, 1)
            .with_build_context(registry.build_context());
        (temp, snapshot)
    }

    const FORM_URI: &str = "nx://tenant/form.nx";
    const IMPORT_UI: &str = "import { Button, Size } from \"../ui\"\n";

    /// Spec: "Hover resolves a library component".
    #[test]
    fn hover_resolves_a_library_component_through_the_build_context() {
        let (source, position) = position_for(
            &format!("{IMPORT_UI}<But⟨cursor⟩ton label=\"go\" />\n"),
            CURSOR,
        );
        let (_temp, snapshot) = snapshot_with_library(&source);

        let hover = snapshot
            .hover(&DocumentUri::from(FORM_URI), position)
            .expect("hover")
            .expect("hover content");

        assert!(
            hover.contents.contains("<Button"),
            "got: {}",
            hover.contents
        );
        assert!(hover.contents.contains("label"), "got: {}", hover.contents);
        assert!(hover.contents.contains("string"), "got: {}", hover.contents);
        assert!(hover.contents.contains("size"), "got: {}", hover.contents);
        assert!(hover.contents.contains("Size"), "got: {}", hover.contents);
    }

    /// Spec: "Completions offer library declarations" — the tag name.
    #[test]
    fn completions_offer_a_library_component_at_a_tag_name() {
        let (source, position) = position_for(&format!("{IMPORT_UI}<⟨cursor⟩\n"), CURSOR);
        let (_temp, snapshot) = snapshot_with_library(&source);

        let labels = completion_labels(&snapshot, FORM_URI, position);

        assert!(labels.contains(&"Button".to_string()), "got: {labels:?}");
    }

    /// A generic component and its use site flow through diagnostics, hover, and completions
    /// without a panic, and a type parameter renders under its own name.
    #[test]
    fn a_generic_component_does_not_regress_diagnostics_hover_or_completions() {
        const GENERIC: &str = "type Contact = { name:string }\n\
            type Range = { T:type start:T end:T }\n\
            external component <SkiaLayout TItem:type itemsSource?:TItem+ />\n\
            component <Section TItem:type items:TItem+ /> = { <SkiaLayout TItem=TItem itemsSource={items} /> }\n\
            let contacts:Contact+ = { <Contact name=\"a\" /> }\n\
            let span:<Range T=int/> = <Range T=int start={1} end={5} />\n\
            <Section TItem=Contact items={contacts} />\n";

        let snapshot = snapshot_for("nx://tenant/form.nx", GENERIC, 1);
        let diagnostics = snapshot.diagnostics().expect("diagnostics");
        assert!(
            diagnostics[0].diagnostics.is_empty(),
            "expected a clean generic program, got: {:#?}",
            diagnostics[0].diagnostics
        );

        // Hover over a prop typed by the parameter renders the parameter as `TItem`.
        let hover = hover_at(&GENERIC.replace("items:TItem+ />", "it⟨cursor⟩ems:TItem+ />"))
            .expect("hover over the prop name");
        assert!(hover.contents.contains("TItem"), "got: {}", hover.contents);

        // A type parameter's own declaration hovers as one, whether a component or a record
        // declares it.
        let hover =
            hover_at(&GENERIC.replace("<Section TItem:type", "<Section TI⟨cursor⟩tem:type"))
                .expect("hover over the component's type parameter");
        assert!(
            hover.contents.contains("(type parameter) Section.TItem"),
            "got: {}",
            hover.contents
        );
        let hover =
            hover_at(&GENERIC.replace("type Range = { T:type", "type Range = { ⟨cursor⟩T:type"))
                .expect("hover over the record's type parameter");
        assert!(
            hover.contents.contains("(type parameter) Range.T"),
            "got: {}",
            hover.contents
        );
        let _ = hover_at(&GENERIC.replace("TItem=Contact", "TItem=Con⟨cursor⟩tact"));

        // Hovering inside an applied type must not panic.
        let _ = hover_at(
            &GENERIC.replace("let span:<Range T=int/>", "let span:<Ran⟨cursor⟩ge T=int/>"),
        );
        let _ = hover_at(
            &GENERIC.replace("let span:<Range T=int/>", "let span:<Range ⟨cursor⟩T=int/>"),
        );

        // A type parameter is not a missing field at a construction site.
        let labels = labels_at_incomplete(
            &GENERIC.replace("<Range T=int start={1}", "<Range T=int ⟨cursor⟩start={1}"),
        );
        assert!(
            !labels.contains(&"T".to_string()),
            "a type parameter is not a field: {labels:?}"
        );

        // Completions inside the body and at the use site must not panic.
        let _ = labels_at_incomplete(
            &GENERIC.replace("itemsSource={items} />", "itemsSource={items} ⟨cursor⟩/>"),
        );
        let _ = labels_at_incomplete(
            &GENERIC.replace("items={contacts} />", "items={contacts} ⟨cursor⟩/>"),
        );
    }

    /// Spec: "Completions offer library declarations" — the properties, and their values.
    #[test]
    fn completions_offer_a_library_components_properties_and_member_values() {
        let (source, position) = position_for(
            &format!("{IMPORT_UI}<Button label=\"go\" ⟨cursor⟩/>\n"),
            CURSOR,
        );
        let (_temp, snapshot) = snapshot_with_library(&source);
        let labels = completion_labels(&snapshot, FORM_URI, position);
        assert!(labels.contains(&"size".to_string()), "got: {labels:?}");
        assert!(!labels.contains(&"label".to_string()), "got: {labels:?}");

        let (source, position) =
            position_for(&format!("{IMPORT_UI}<Button size=⟨cursor⟩ />\n"), CURSOR);
        let (_temp, snapshot) = snapshot_with_library(&source);
        let labels = completion_labels(&snapshot, FORM_URI, position);
        assert!(labels.contains(&"small".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"large".to_string()), "got: {labels:?}");
    }

    /// Spec: "Diagnostics honor library types".
    #[test]
    fn diagnostics_honor_library_types_through_the_build_context() {
        let correct = format!("{IMPORT_UI}<Button label=\"go\" size=small />\n");
        let (_temp, snapshot) = snapshot_with_library(&correct);
        let messages = diagnostic_messages(&snapshot);
        assert!(messages.is_empty(), "got: {messages:?}");

        let wrong = format!("{IMPORT_UI}<Button label=1 size=small />\n");
        let (_temp, registry) = ui_library();
        let context = registry.build_context();
        let snapshot = snapshot_for(FORM_URI, &wrong, 1).with_build_context(context.clone());
        let messages = diagnostic_messages(&snapshot);
        assert!(!messages.is_empty(), "the wrong property type is reported");

        let workspace = NxWorkspace::new(vec![NxWorkspaceModule::from_source(
            "tenant/form.nx",
            Arc::<str>::from(wrong.as_str()),
        )
        .expect("module")])
        .expect("workspace");
        let compiler = validate_workspace(&workspace, &context)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>();
        assert_eq!(messages, compiler);
    }

    /// Spec: "Snapshot without a context sees no libraries".
    #[test]
    fn a_snapshot_without_a_context_treats_library_names_as_unresolved() {
        let (source, position) = position_for(
            &format!("{IMPORT_UI}<But⟨cursor⟩ton label=\"go\" />\n"),
            CURSOR,
        );
        let snapshot = snapshot_for(FORM_URI, &source, 1);

        let messages = diagnostic_messages(&snapshot);
        assert!(
            messages
                .iter()
                .any(|message| message.contains("Missing workspace module or loaded library")),
            "got: {messages:?}"
        );
        let hover = snapshot
            .hover(&DocumentUri::from(FORM_URI), position)
            .expect("hover");
        assert!(
            hover
                .as_ref()
                .is_none_or(|hover| !hover.contents.contains("label")),
            "got: {hover:?}"
        );
        let labels = completion_labels(&snapshot, FORM_URI, TextPosition::new(1, 1));
        assert!(!labels.contains(&"Button".to_string()), "got: {labels:?}");
    }

    fn diagnostic_messages(snapshot: &WorkspaceSnapshot) -> Vec<String> {
        let report = snapshot.diagnostic_report().expect("diagnostics");
        report
            .documents
            .into_iter()
            .flat_map(|document| document.diagnostics)
            .map(|diagnostic| diagnostic.message)
            .chain(
                report
                    .workspace
                    .into_iter()
                    .map(|diagnostic| diagnostic.message),
            )
            .collect()
    }

    /// Spec: "Query after a non-BMP character resolves correctly" and "Returned range counts
    /// UTF-16 units". The emoji is two units and four bytes; the editor's column for `name` and
    /// the byte offset the analysis knows differ by two, and both sides have to agree on which
    /// is which.
    #[test]
    fn hover_after_a_non_bmp_character_resolves_and_reports_utf16_columns() {
        let hover = hover_at("let greet(name:string) = { \"😀\" + na⟨cursor⟩me }\n")
            .expect("hover content");

        assert!(hover.contents.contains("string"), "got: {}", hover.contents);
        assert_eq!(hover.range.start, TextPosition::new(0, 34));
        assert_eq!(hover.range.end, TextPosition::new(0, 38));
        assert_eq!(hover.range.start_byte, 36);
        assert_eq!(hover.range.end_byte, 40);
    }

    /// Spec: "Offsets past the end of a line clamp", and a position inside a surrogate pair.
    #[test]
    fn line_index_converts_utf16_positions_both_ways() {
        let index = LineIndex::new("a😀b\nnext");

        assert_eq!(index.position_to_byte_offset(TextPosition::new(0, 0)), 0);
        assert_eq!(index.position_to_byte_offset(TextPosition::new(0, 1)), 1);
        // Between the two units of the emoji: the character the editor is inside of.
        assert_eq!(index.position_to_byte_offset(TextPosition::new(0, 2)), 1);
        assert_eq!(index.position_to_byte_offset(TextPosition::new(0, 3)), 5);
        assert_eq!(index.position_to_byte_offset(TextPosition::new(0, 4)), 6);
        // Past the end of the line: the end of that line, not the next line's start.
        assert_eq!(index.position_to_byte_offset(TextPosition::new(0, 100)), 6);
        assert_eq!(index.position_to_byte_offset(TextPosition::new(1, 100)), 11);
        assert_eq!(index.position_to_byte_offset(TextPosition::new(9, 0)), 11);

        assert_eq!(index.byte_offset_to_position(5), TextPosition::new(0, 3));
        assert_eq!(index.byte_offset_to_position(6), TextPosition::new(0, 4));
        assert_eq!(index.byte_offset_to_position(7), TextPosition::new(1, 0));
        // Inside the emoji's bytes: its start.
        assert_eq!(index.byte_offset_to_position(3), TextPosition::new(0, 1));
        assert_eq!(index.byte_offset_to_position(99), TextPosition::new(1, 4));
    }

    /// The JSON a binding emits from these results is read by JavaScript, whose convention is
    /// camelCase; the field names cross that boundary once, here, rather than in every consumer.
    #[test]
    fn results_serialize_with_camel_case_fields() {
        let hover = hover_at("let ad⟨cursor⟩d(count:int) = { count + 1 }\n").expect("hover");

        let json = serde_json::to_string(&hover).expect("json");

        assert!(json.contains("\"startByte\""), "got: {json}");
        assert!(json.contains("\"endByte\""), "got: {json}");
        assert!(!json.contains("start_byte"), "got: {json}");
        assert!(!json.contains("end_byte"), "got: {json}");
    }

    /// A component that extends a base accepts the base's properties too, and hover and completion
    /// describe the same contract the compiler checks. The base and its union live in another
    /// module, so an inherited property's type has to be resolved where it was written.
    const CONTROLS: (&str, &str) = (
        "nx://tenant/controls.nx",
        concat!(
            "export type Mode = light | dark\n",
            "export abstract external component <Control mode?:Mode margin?:int />\n",
        ),
    );
    const LABELS: (&str, &str) = (
        "nx://tenant/labels.nx",
        concat!(
            "import { Control } from \"./controls.nx\"\n",
            "export external component <Label extends Control text:string />\n",
        ),
    );
    const USES_LABEL: &str = "import { Label } from \"./labels.nx\"\n";

    #[test]
    fn property_completions_include_what_a_component_inherits() {
        let (source, position) = position_for(&format!("{USES_LABEL}<Label ⟨cursor⟩/>\n"), CURSOR);
        let snapshot = snapshot_of(&[("nx://tenant/form.nx", source.as_str()), CONTROLS, LABELS]);

        let labels = completion_labels(&snapshot, "nx://tenant/form.nx", position);

        assert!(labels.contains(&"text".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"mode".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"margin".to_string()), "got: {labels:?}");
    }

    #[test]
    fn member_completions_resolve_an_inherited_property_type_in_the_base_module() {
        let snapshot = snapshot_of(&[
            (
                "nx://tenant/form.nx",
                &format!("{USES_LABEL}<Label mode= />\n"),
            ),
            CONTROLS,
            LABELS,
        ]);

        let labels = completion_labels(&snapshot, "nx://tenant/form.nx", TextPosition::new(1, 12));

        assert!(labels.contains(&"light".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"dark".to_string()), "got: {labels:?}");
    }

    #[test]
    fn hover_over_an_extending_component_lists_what_it_inherits() {
        let hover = hover_in(
            &[CONTROLS, LABELS],
            "nx://tenant/form.nx",
            &format!("{USES_LABEL}<La⟨cursor⟩bel text=\"hi\" />\n"),
        )
        .expect("hover content");

        assert!(hover.contents.contains("<Label"), "got: {}", hover.contents);
        assert!(
            hover.contents.contains("text:string"),
            "got: {}",
            hover.contents
        );
        assert!(
            hover.contents.contains("Inherited from `Control`"),
            "got: {}",
            hover.contents
        );
        assert!(
            hover.contents.contains("mode?:Mode"),
            "got: {}",
            hover.contents
        );
        assert!(
            hover.contents.contains("margin?:int"),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_over_an_inherited_property_name_reports_its_type() {
        let hover = hover_in(
            &[CONTROLS, LABELS],
            "nx://tenant/form.nx",
            &format!("{USES_LABEL}<Label mar⟨cursor⟩gin=2 />\n"),
        )
        .expect("hover content");

        assert!(hover.contents.contains("int"), "got: {}", hover.contents);
    }

    /// A type's occurrence is its suffix, and hover is where an author reads it back. `Person?`,
    /// `Person+` and `Person*` are three types, spelled as source spells them: never "nullable",
    /// never `[]`, never `void`.
    #[test]
    fn hover_over_a_binding_spells_its_occurrence_suffix() {
        const PERSON: &str = "type Person = { name:string }\n";
        for (source, expected) in [
            ("let ma⟨cursor⟩ybe:Person? = {}\n", "let maybe: Person?"),
            (
                "let so⟨cursor⟩me:Person+ = { <Person name=\"a\" /> }\n",
                "let some: Person+",
            ),
            ("let an⟨cursor⟩y:Person* = {}\n", "let any: Person*"),
        ] {
            let hover = hover_at(&format!("{PERSON}{source}")).expect("hover content");
            assert_eq!(hover.contents, nx(expected), "for: {source:?}");
            for spelling in ["nullable", "[]", "void"] {
                assert!(
                    !hover.contents.contains(spelling),
                    "{spelling:?} in: {}",
                    hover.contents
                );
            }
        }
    }

    /// The optional mark is the property's, not its type's, and hover spells it where the author
    /// wrote it — `subtitle?:string` on the declaration, `string?` on a read of it.
    #[test]
    fn hover_spells_an_optional_property_by_its_mark_and_a_read_of_it_by_its_type() {
        let declaration = hover_at("type Person = { name:string sub⟨cursor⟩title?:string }\n")
            .expect("hover content");
        assert_eq!(
            declaration.contents,
            nx("(property) Person.subtitle?: string")
        );

        let read = hover_at(concat!(
            "type Person = { name:string subtitle?:string }\n",
            "let describe(p:Person) = { p.sub⟨cursor⟩title }\n",
        ))
        .expect("hover content");
        assert_eq!(read.contents, nx("(property) Person.subtitle: string?"));
    }

    /// An emit is bound at a use site as `on<Emit>`, which the compiler checks like any other
    /// property of the component, so completion offers it and hover describes it: the component's
    /// own emits and the ones it inherits, from whichever module declared them.
    const BUTTONS: (&str, &str) = (
        "nx://tenant/buttons.nx",
        concat!(
            "export abstract external component <Pressable emits { Tapped { } } />\n",
            "export external component <Toggle extends Pressable on?:boolean\n",
            "  emits { Toggled { value:boolean } } />\n",
        ),
    );
    const USES_TOGGLE: &str = "import { Toggle } from \"./buttons.nx\"\n";

    #[test]
    fn property_completions_offer_a_handler_for_each_emit_own_and_inherited() {
        let (source, position) =
            position_for(&format!("{USES_TOGGLE}<Toggle ⟨cursor⟩/>\n"), CURSOR);
        let snapshot = snapshot_of(&[("nx://tenant/form.nx", source.as_str()), BUTTONS]);

        let labels = completion_labels(&snapshot, "nx://tenant/form.nx", position);

        assert!(labels.contains(&"on".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"onToggled".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"onTapped".to_string()), "got: {labels:?}");
    }

    #[test]
    fn property_completions_omit_a_handler_already_bound() {
        let (source, position) = position_for(
            &format!("{USES_TOGGLE}action Log = {{ }}\n<Toggle onTapped=<Log /> ⟨cursor⟩/>\n"),
            CURSOR,
        );
        let snapshot = snapshot_of(&[("nx://tenant/form.nx", source.as_str()), BUTTONS]);

        let labels = completion_labels(&snapshot, "nx://tenant/form.nx", position);

        assert!(!labels.contains(&"onTapped".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"onToggled".to_string()), "got: {labels:?}");
    }

    #[test]
    fn hover_over_a_handler_property_names_the_action_it_handles() {
        let hover = hover_in(
            &[BUTTONS],
            "nx://tenant/form.nx",
            &format!("{USES_TOGGLE}action Log = {{ }}\n<Toggle onTog⟨cursor⟩gled=<Log /> />\n"),
        )
        .expect("hover content");

        assert!(
            hover
                .contents
                .contains("Toggle.onToggled: handler of Toggle.Toggled"),
            "got: {}",
            hover.contents
        );
    }

    fn snapshot_of(documents: &[(&str, &str)]) -> WorkspaceSnapshot {
        WorkspaceSnapshot::from_documents(
            Option::<PathBuf>::None,
            documents
                .iter()
                .map(|(uri, source)| DocumentInput::new(*uri, *source).with_version(1))
                .collect(),
        )
        .expect("snapshot")
    }

    fn completion_labels(
        snapshot: &WorkspaceSnapshot,
        uri: &str,
        position: TextPosition,
    ) -> Vec<String> {
        snapshot
            .completions(&DocumentUri::from(uri), position)
            .expect("completions")
            .items
            .into_iter()
            .map(|item| item.label)
            .collect()
    }

    /// An element reached through a selective import resolves through that import, not by finding
    /// some document that happens to declare the tag.
    #[test]
    fn member_completions_follow_a_selective_import() {
        let snapshot = snapshot_of(&[
            (
                "nx://tenant/app.nx",
                "import { Img } from \"./widgets.nx\"\n<Img fit= />\n",
            ),
            (
                "nx://tenant/widgets.nx",
                "export type Fit = fill | contain | cover\nexport let <Img fit:Fit /> = <img />\n",
            ),
        ]);

        let labels = completion_labels(&snapshot, "nx://tenant/app.nx", TextPosition::new(1, 9));

        assert!(labels.contains(&"cover".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"fill".to_string()), "got: {labels:?}");
    }

    /// The alias is the name the element is written under, so the lookup has to go through it.
    #[test]
    fn member_completions_follow_a_wildcard_import_alias() {
        let snapshot = snapshot_of(&[
            (
                "nx://tenant/app.nx",
                "import \"./widgets.nx\" as ui\n<ui.Img fit= />\n",
            ),
            (
                "nx://tenant/widgets.nx",
                "export type Fit = fill | contain | cover\nexport let <Img fit:Fit /> = <img />\n",
            ),
        ]);

        let labels = completion_labels(&snapshot, "nx://tenant/app.nx", TextPosition::new(1, 12));

        assert!(labels.contains(&"cover".to_string()), "got: {labels:?}");
    }

    /// A declaration the document does not import is not a completion candidate.
    #[test]
    fn completions_are_not_drawn_from_a_document_that_is_not_imported() {
        let snapshot = snapshot_of(&[
            ("nx://tenant/app.nx", "<Img fit= />\n"),
            (
                "nx://tenant/widgets.nx",
                "export type Fit = fill | contain | cover\nexport let <Img fit:Fit /> = <img />\n",
            ),
        ]);

        let labels = completion_labels(&snapshot, "nx://tenant/app.nx", TextPosition::new(0, 9));

        assert!(!labels.contains(&"cover".to_string()), "got: {labels:?}");
        assert!(!labels.contains(&"Img".to_string()), "got: {labels:?}");
    }

    /// Two documents declaring `Fit` are two types; the members offered are the declaring
    /// module's, not whichever document the flat list reached first.
    #[test]
    fn member_completions_come_from_the_declaring_module_not_a_same_named_local_type() {
        let snapshot = snapshot_of(&[
            (
                "nx://tenant/app.nx",
                "import { Img } from \"./widgets.nx\"\ntype Fit = stretch | squish\n<Img fit= />\n",
            ),
            (
                "nx://tenant/widgets.nx",
                "export type Fit = fill | contain | cover\nexport let <Img fit:Fit /> = <img />\n",
            ),
        ]);

        let labels = completion_labels(&snapshot, "nx://tenant/app.nx", TextPosition::new(2, 9));

        assert!(labels.contains(&"cover".to_string()), "got: {labels:?}");
        assert!(!labels.contains(&"stretch".to_string()), "got: {labels:?}");
    }

    // ---------------------------------------------------------------------------------------
    // The single-line behavior the measurement table in `proposal.md` recorded as working. These
    // are the standard the resolver replaces the line-scanning heuristics against: a regression on
    // any of them is attributable to the replacement rather than to the change as a whole.
    // ---------------------------------------------------------------------------------------

    const PANEL: &str = concat!(
        "type Mode = light | dark\n",
        "let <Panel mode:Mode title:string caption:string /> = <div />\n"
    );

    #[test]
    fn baseline_single_line_tag_offers_property_names() {
        let labels = labels_at(&format!("{PANEL}<Panel ⟨cursor⟩/>\n"));

        assert_eq!(
            labels,
            vec![
                "mode".to_string(),
                "title".to_string(),
                "caption".to_string()
            ],
            "got: {labels:?}"
        );
    }

    #[test]
    fn baseline_single_line_tag_offers_property_value_members() {
        let labels = labels_at_incomplete(&format!("{PANEL}<Panel mode=⟨cursor⟩ />\n"));

        assert_eq!(
            labels,
            vec!["light".to_string(), "dark".to_string()],
            "got: {labels:?}"
        );
    }

    #[test]
    fn baseline_single_line_tag_omits_a_supplied_property() {
        let labels = labels_at(&format!("{PANEL}<Panel mode=\"light\" ⟨cursor⟩/>\n"));

        assert!(!labels.contains(&"mode".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"title".to_string()), "got: {labels:?}");
    }

    #[test]
    fn baseline_hover_on_a_declaration_name_reports_its_kind() {
        let hover = hover_at(concat!(
            "type Mode = light | dark\n",
            "let <P⟨cursor⟩anel mode:Mode /> = <div />\n"
        ))
        .expect("hover content");

        // An element-style function's kind is its spelling: `let <Panel />` is what an author
        // writes, and no NX keyword `component` appears in it — design D7.
        assert_eq!(hover.contents, nx("let <Panel mode:Mode />"));
    }

    /// The retained artifacts are what a position query reads, so the snapshot has to hand back an
    /// environment that actually has types in it — not an empty one that would make every hover
    /// conservative for the wrong reason.
    ///
    /// <para>A parameter interpolated into a markup body — `let &lt;Panel width:int /&gt; =
    /// &lt;div&gt;{width}&lt;/div&gt;` — used to lower with a span and reach the type environment
    /// with no entry, because inference never visited an element whose tag resolved to nothing.
    /// That hole is closed, and
    /// `hover_answers_inside_an_element_whose_tag_resolves_to_nothing` pins the result.</para>
    #[test]
    fn retained_analysis_carries_inferred_types_for_a_parameter_reference() {
        let snapshot = snapshot_for(
            "nx://tenant/form.nx",
            "let add(count:int) = { count + 1 }\n",
            1,
        );

        let analysis = snapshot
            .module_analysis(&DocumentUri::from("nx://tenant/form.nx"))
            .expect("retained analysis");
        let module = analysis.lowered_module();
        let types = analysis.type_env();

        let counts = module
            .exprs()
            .filter(|(_, expr)| {
                matches!(expr, nx_hir::ast::Expr::Ident(name) if name.as_str() == "count")
            })
            .map(|(id, _)| id)
            .collect::<Vec<_>>();

        assert!(!counts.is_empty(), "the body reference should have lowered");
        assert!(
            counts.iter().any(|id| types
                .get_expr_type(*id)
                .is_some_and(|ty| ty.to_string() == "int")),
            "no `count` reference carried its declared type"
        );
    }

    // ---------------------------------------------------------------------------------------
    // The specified scenarios. Layout must not change what a position means, hover must answer at
    // references and expressions, and neither may invent an answer where analysis has none.
    // ---------------------------------------------------------------------------------------

    /// Spec: "Multi-line opening tag offers the same property completions as a single-line one".
    #[test]
    fn multi_line_opening_tag_offers_the_same_property_completions() {
        assert_same_completions(
            &format!("{PANEL}<Panel ⟨cursor⟩/>\n"),
            &format!("{PANEL}<Panel\n  ⟨cursor⟩\n/>\n"),
            CURSOR,
        );
    }

    /// Spec: "Multi-line opening tag offers contextual member completions".
    #[test]
    fn multi_line_opening_tag_offers_contextual_member_completions() {
        assert_same_completions(
            &format!("{PANEL}<Panel mode=⟨cursor⟩ />\n"),
            &format!("{PANEL}<Panel\n  mode=⟨cursor⟩\n/>\n"),
            CURSOR,
        );

        let labels = labels_at_incomplete(&format!("{PANEL}<Panel\n  mode=⟨cursor⟩\n/>\n"));
        assert!(labels.contains(&"light".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"dark".to_string()), "got: {labels:?}");
    }

    /// Spec: "Supplied properties are recognized anywhere in the opening tag".
    #[test]
    fn a_property_supplied_on_another_line_is_not_offered_again() {
        let labels = labels_at(&format!(
            "{PANEL}<Panel\n  mode=\"light\"\n  ⟨cursor⟩\n  caption=\"c\"\n/>\n"
        ));

        assert!(!labels.contains(&"mode".to_string()), "got: {labels:?}");
        assert!(!labels.contains(&"caption".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"title".to_string()), "got: {labels:?}");
    }

    /// Spec: "Type completions are offered in a multi-line signature".
    #[test]
    fn type_completions_are_offered_in_a_multi_line_signature() {
        let labels = labels_at_incomplete(concat!(
            "type Mode = light | dark\n",
            "let <Panel\n",
            "  title:string\n",
            "  mode:⟨cursor⟩\n",
            "/> = <div />\n"
        ));

        assert!(labels.contains(&"string".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"boolean".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"Mode".to_string()), "got: {labels:?}");
        // A type position is not a declaration position, so the keyword list must be absent.
        assert!(!labels.contains(&"import".to_string()), "got: {labels:?}");
        assert!(
            !labels.contains(&"component".to_string()),
            "got: {labels:?}"
        );
        assert!(!labels.contains(&"let".to_string()), "got: {labels:?}");
    }

    /// The same requirement read the other way: a colon that is not an annotation must not make a
    /// property-name position look like a type position just because it shares the cursor's line.
    #[test]
    fn a_colon_inside_a_property_value_does_not_make_a_type_position() {
        let labels = labels_at(&format!("{PANEL}<Panel\n  title=\"a:b\" ⟨cursor⟩\n/>\n"));

        assert!(labels.contains(&"mode".to_string()), "got: {labels:?}");
        assert!(!labels.contains(&"string".to_string()), "got: {labels:?}");
    }

    /// Spec: "Hover over a reference reports the referenced declaration".
    #[test]
    fn hover_over_a_component_tag_reports_the_declaration_it_resolves_to() {
        let hover = hover_at(&format!("{PANEL}<Pa⟨cursor⟩nel />\n")).expect("hover content");

        assert!(hover.contents.contains("<Panel"), "got: {}", hover.contents);
    }

    /// Spec: "Hover over an expression reports its inferred type".
    #[test]
    fn hover_over_a_parameter_reference_reports_its_inferred_type() {
        let hover =
            hover_at("let add(count:int) = { c⟨cursor⟩ount + 1 }\n").expect("hover content");

        assert!(hover.contents.contains("int"), "got: {}", hover.contents);
    }

    /// The fenced NX block hover content is made of, for an assertion to compare against.
    fn nx(fragment: &str) -> String {
        format!("```nx\n{fragment}\n```")
    }

    /// A hover fixture resolved against a multi-document snapshot.
    fn hover_in(documents: &[(&str, &str)], uri: &str, marked: &str) -> Option<Hover> {
        let (source, position) = position_for(marked, CURSOR);
        let mut all = vec![(uri, source.as_str())];
        all.extend_from_slice(documents);
        let snapshot = snapshot_of(&all);
        assert_fixture_parses(&snapshot, &source);
        snapshot
            .hover(&DocumentUri::from(uri), position)
            .expect("hover")
    }

    const WIDGETS: (&str, &str) = (
        "nx://tenant/widgets.nx",
        "export type Fit = fill | contain | cover\nexport let <Img fit:Fit /> = <img />\n",
    );

    /// The name being edited is not a name already supplied. Counting it would offer every
    /// property of the tag except the one the cursor is in the middle of typing.
    #[test]
    fn the_property_name_under_the_cursor_is_still_offered() {
        for spelling in [
            format!("{PANEL}<Panel mo⟨cursor⟩de=\"light\" />\n"),
            format!("{PANEL}<Panel\n  mo⟨cursor⟩de=\"light\"\n/>\n"),
        ] {
            let labels = labels_at(&spelling);

            assert!(labels.contains(&"mode".to_string()), "got: {labels:?}");
            assert!(labels.contains(&"title".to_string()), "got: {labels:?}");
        }
    }

    /// A cursor in a quoted property value is on the string, so the string's type is the answer.
    /// The element the string is written inside is not: answering with the type the tag evaluates
    /// to would be the fabricated hover the contract rules out, and it is what a lookup by offset
    /// alone reported before the resolved construct bounded it.
    #[test]
    fn hover_inside_a_string_property_value_reports_the_string_not_its_element() {
        let hover = hover_at(&format!("{PANEL}<Panel title=\"he⟨cursor⟩llo\" />\n"))
            .expect("hover content");

        assert_eq!(hover.contents, nx("string"), "got: {}", hover.contents);
    }

    /// Design D6 recorded hover on a literal as out of reach, because lowering located no literal
    /// by offset. It records their spans now, so the type a literal already had reaches the reader.
    #[test]
    fn hover_over_a_literal_reports_its_type() {
        for (fixture, expected) in [
            ("let value = \"he⟨cursor⟩llo\"\n", nx("string")),
            ("let value = 4⟨cursor⟩2\n", nx("int")),
            ("let value = 1.⟨cursor⟩5\n", nx("float64")),
            ("let value = tr⟨cursor⟩ue\n", nx("boolean")),
            // The `-` and the digits are one literal, so the cursor is on it wherever it sits —
            // and however it parsed. Unbraced it is one signed-numeric-literal node; braced or
            // nested it is a prefix `-` over the digits, which lowering folds into the same
            // literal.
            ("let value = -4⟨cursor⟩2\n", nx("int")),
            ("let value = ⟨cursor⟩-42\n", nx("int")),
            ("let value = {-4⟨cursor⟩2}\n", nx("int")),
            ("let value = {-⟨cursor⟩42}\n", nx("int")),
            ("let value = {-1.⟨cursor⟩5}\n", nx("float64")),
            ("let add(x:int) = {x + -1⟨cursor⟩0}\n", nx("int")),
            ("let add(x:int) = {x + ⟨cursor⟩-10}\n", nx("int")),
        ] {
            let hover = hover_at(fixture).unwrap_or_else(|| panic!("no hover for: {fixture:?}"));

            assert_eq!(hover.contents, expected, "for: {fixture:?}");
        }
    }

    /// A list is written `{a b}`, and its items are ordinary expressions — a literal answers there,
    /// and so does a reference. Pinned because the opposite was measured from `[1, 2]`, which is
    /// not NX and so reported nothing for the reason every syntax error does.
    #[test]
    fn hover_inside_a_list_reports_the_item_it_is_on() {
        for (fixture, expected) in [
            ("let value = {1⟨cursor⟩ 2}\n", nx("int")),
            ("let value = {1 2⟨cursor⟩}\n", nx("int")),
            ("let value = {\"a⟨cursor⟩b\" \"c\"}\n", nx("string")),
            ("let value = {1 -4⟨cursor⟩2}\n", nx("int")),
            // A reference to a value declared earlier reaches the expression type analysis
            // recorded for it, and reports that, as a parameter reference does. The declaration
            // is the answer only where the name reaches no expression.
            ("let ab = 1\nlet value = {a⟨cursor⟩b 2}\n", nx("int")),
        ] {
            let hover = hover_at(fixture).unwrap_or_else(|| panic!("no hover for: {fixture:?}"));

            assert_eq!(hover.contents, expected, "for: {fixture:?}");
        }
    }

    /// `{}` is the empty value, and its type is the empty type, which renders as `{}`: the form
    /// the author can act on, rather than the `never?` it is made of.
    #[test]
    fn hover_over_the_empty_value_reports_the_empty_type() {
        for fixture in [
            "let value:string? = {⟨cursor⟩}\n",
            "let value:string* = { ⟨cursor⟩ }\n",
        ] {
            let hover = hover_at(fixture).unwrap_or_else(|| panic!("no hover for: {fixture:?}"));

            assert_eq!(hover.contents, nx("{}"), "for: {fixture:?}");
        }
    }

    /// A local shadows the top-level declaration of the same name, so the name the cursor is on is
    /// not the one a lookup by spelling finds. The type environment knows which binding it is.
    #[test]
    fn hover_on_a_shadowing_parameter_reports_the_parameter_not_the_top_level_name() {
        let hover = hover_at(concat!(
            "let count = \"top\"\n",
            "let add(count:int) = { c⟨cursor⟩ount + 1 }\n"
        ))
        .expect("hover content");

        assert!(hover.contents.contains("int"), "got: {}", hover.contents);
        assert!(!hover.contents.contains("value"), "got: {}", hover.contents);
    }

    /// A local of the same type as the documented top-level name it shadows is still the local:
    /// its hover carries no documentation of the top-level name.
    #[test]
    fn hover_on_a_same_typed_shadowing_local_shows_no_top_level_documentation() {
        for source in [
            concat!(
                "/// The global answer.\n",
                "let answer = 42\n",
                "let f(answer:int): int = { ans⟨cursor⟩wer }\n",
            ),
            concat!(
                "/// The global label.\n",
                "let label = \"x\"\n",
                "component <C label:string /> = { <span>{lab⟨cursor⟩el}</span> }\n",
            ),
            concat!(
                "/// The global item.\n",
                "let item = 1\n",
                "let f(items:int+) = { for item in items { it⟨cursor⟩em } }\n",
            ),
            concat!(
                "/// The global step.\n",
                "let step(n:int): int = { n + 1 }\n",
                "let apply(step:<function n:int />:int): int = { st⟨cursor⟩ep(1) }\n",
            ),
        ] {
            let hover = hover_at(source).expect("hover content");
            assert!(
                !hover.contents.contains("The global"),
                "{source}\ngot: {}",
                hover.contents
            );
        }

        let hover = hover_at(concat!(
            "/// The global answer.\n",
            "let answer = 42\n",
            "let f(): int = { ans⟨cursor⟩wer }\n",
        ))
        .expect("hover content");
        assert!(
            hover.contents.contains("The global answer."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_a_loop_variable_in_a_module_with_errors_shows_no_top_level_documentation() {
        // `int[]` is the removed list spelling, reported as an error; the checker then records no
        // type for the loop variable, and hover falls back to naming a declaration.
        let (source, position) = position_for(
            "/// The item.\nlet item = 1\nlet f(items:int[]) = { for item in items { it⟨cursor⟩em } }\n",
            CURSOR,
        );
        let snapshot = snapshot_of(&[(FORM_URI, source.as_str())]);
        let hover = snapshot
            .hover(&DocumentUri::from(FORM_URI), position)
            .expect("hover");
        assert!(
            hover
                .as_ref()
                .is_none_or(|hover| !hover.contents.contains("The item.")),
            "got: {hover:?}"
        );
    }

    /// A hover states the kind once. A union spells its own — `type Mode = …` names it, and the
    /// cases are what the reader came for, so nothing repeats the word `union` beside them.
    #[test]
    fn hover_on_a_union_declaration_does_not_repeat_its_kind() {
        let hover = hover_at("type M⟨cursor⟩ode = light | dark\n").expect("hover content");

        assert_eq!(
            hover.contents,
            nx("type Mode = light | dark"),
            "got: {}",
            hover.contents
        );
    }

    /// Spec: the referenced declaration may be "declared elsewhere in the workspace snapshot".
    #[test]
    fn hover_over_a_selectively_imported_tag_reports_the_declaration() {
        let hover = hover_in(
            &[WIDGETS],
            "nx://tenant/app.nx",
            "import { Img } from \"./widgets.nx\"\n<I⟨cursor⟩mg />\n",
        )
        .expect("hover content");

        assert!(hover.contents.contains("<Img"), "got: {}", hover.contents);
        assert!(hover.contents.contains("fit"), "got: {}", hover.contents);
    }

    /// The alias is the name the tag is written under, so hover has to go through it too.
    #[test]
    fn hover_over_a_wildcard_aliased_tag_reports_the_declaration() {
        let hover = hover_in(
            &[WIDGETS],
            "nx://tenant/app.nx",
            "import \"./widgets.nx\" as ui\n<ui.I⟨cursor⟩mg />\n",
        )
        .expect("hover content");

        assert!(hover.contents.contains("<Img"), "got: {}", hover.contents);
    }

    /// Spec: "Hover over a component declaration reports its signature".
    #[test]
    fn hover_over_a_component_declaration_reports_its_properties() {
        let hover = hover_at(concat!(
            "type Mode = light | dark\n",
            "let <Pa⟨cursor⟩nel mode:Mode title:string /> = <div />\n"
        ))
        .expect("hover content");

        assert!(hover.contents.contains("<Panel"), "got: {}", hover.contents);
        assert!(hover.contents.contains("mode"), "got: {}", hover.contents);
        assert!(hover.contents.contains("Mode"), "got: {}", hover.contents);
        assert!(hover.contents.contains("title"), "got: {}", hover.contents);
        assert!(hover.contents.contains("string"), "got: {}", hover.contents);
    }

    /// Spec: "Hover over a property name reports the property's declared type".
    #[test]
    fn hover_over_a_property_name_reports_its_declared_type() {
        for spelling in [
            format!("{PANEL}<Panel ti⟨cursor⟩tle=\"x\" />\n"),
            format!("{PANEL}<Panel\n  ti⟨cursor⟩tle=\"x\"\n/>\n"),
        ] {
            let hover = hover_at(&spelling).expect("hover content");

            assert!(
                hover.contents.contains("property"),
                "got: {}",
                hover.contents
            );
            assert!(hover.contents.contains("title"), "got: {}", hover.contents);
            assert!(hover.contents.contains("string"), "got: {}", hover.contents);
        }
    }

    /// An empty slot names no property, so there is nothing to report there.
    #[test]
    fn hover_over_an_empty_property_slot_returns_no_result() {
        assert!(
            hover_at(&format!("{PANEL}<Panel ⟨cursor⟩/>\n")).is_none(),
            "an empty property slot reported hover"
        );
    }

    /// Spec: "Hover over a type annotation reports the type it names".
    #[test]
    fn hover_over_a_type_annotation_reports_the_type_it_names() {
        let hover = hover_at(concat!(
            "type Mode = light | dark\n",
            "let <Panel mode:M⟨cursor⟩ode /> = <div />\n"
        ))
        .expect("hover content");

        assert_eq!(
            hover.contents,
            nx("type Mode = light | dark"),
            "got: {}",
            hover.contents
        );
    }

    /// A primitive has no declaration to report, but it is still what the editor knows is there.
    #[test]
    fn hover_over_a_primitive_type_annotation_reports_the_primitive() {
        let hover = hover_at("let count:i⟨cursor⟩nt = 1\n").expect("hover content");

        assert_eq!(
            hover.contents,
            nx("(primitive type) int"),
            "got: {}",
            hover.contents
        );
    }

    /// An annotation is an annotation wherever it is written, so every declaration that can carry
    /// one answers at it — the resolver keys on the annotation, not on what encloses it.
    #[test]
    fn hover_over_a_type_annotation_reports_it_in_every_declaration_that_can_carry_one() {
        for (fixture, expected) in [
            (
                "action Go = {\n  query:str⟨cursor⟩ing\n}\n",
                nx("(primitive type) string"),
            ),
            (
                "type R = {\n  a:in⟨cursor⟩t\n}\n",
                nx("(primitive type) int"),
            ),
            (
                "let <Panel mode:str⟨cursor⟩ing /> = <div />\n",
                nx("(primitive type) string"),
            ),
            (
                "let add(count:in⟨cursor⟩t) = count\n",
                nx("(primitive type) int"),
            ),
            ("let value:in⟨cursor⟩t = 1\n", nx("(primitive type) int")),
        ] {
            let hover = hover_at(fixture).unwrap_or_else(|| panic!("no hover for: {fixture:?}"));

            assert_eq!(hover.contents, expected, "for: {fixture:?}");
        }
    }

    /// Spec: "Hover answers inside an element whose tag resolves to nothing".
    ///
    /// <para>This is the hover half of the checker hole group 1 closed. Lowering always recorded
    /// the span; inference never visited the expression, so the type environment had no entry to
    /// report. Nothing in hover changed to make this answer.</para>
    #[test]
    fn hover_answers_inside_an_element_whose_tag_resolves_to_nothing() {
        let inside = hover_at("let <Row count:int /> = <div>{c⟨cursor⟩ount + 1}</div>\n")
            .expect("hover content");
        let outside =
            hover_at("let <Row count:int /> = {c⟨cursor⟩ount + 1}\n").expect("hover content");

        assert_eq!(inside.contents, nx("int"), "got: {}", inside.contents);
        assert_eq!(
            inside.contents, outside.contents,
            "an unresolved tag must not change what the expression under it reports"
        );
    }

    /// Spec: "Hover over a member of a member access reports the member".
    #[test]
    fn hover_over_a_member_of_a_member_access_reports_the_member() {
        let hover = hover_at(concat!(
            "type User = { name:string }\n",
            "let describe(user:User) = { user.na⟨cursor⟩me }\n"
        ))
        .expect("hover content");

        assert_eq!(hover.contents, nx("(property) User.name: string"));
    }

    /// `x?.m` is a member access too: the member reports the access's optional type, qualified by
    /// the type that declares it rather than the optional receiver.
    #[test]
    fn hover_over_a_member_of_an_optional_member_access_reports_the_member() {
        let hover = hover_at(concat!(
            "type Author = { name:string }\n",
            "type Book = { author?:Author }\n",
            "let byline(b:Book): string? = { b.author?.na⟨cursor⟩me }\n"
        ))
        .expect("hover content");

        assert_eq!(hover.contents, nx("(property) Author.name: string?"));
    }

    /// The receiver is not the member: a cursor before the dot still reports the value it is on.
    #[test]
    fn hover_on_the_receiver_of_a_member_access_reports_the_receiver() {
        let hover = hover_at(concat!(
            "type User = { name:string }\n",
            "let describe(user:User) = { us⟨cursor⟩er.name }\n"
        ))
        .expect("hover content");

        assert_eq!(hover.contents, nx("User"));
    }

    /// Spec: "A function-typed property's hover shows the function type".
    #[test]
    fn hover_over_a_function_typed_property_shows_the_function_type_in_nx_spelling() {
        let hover = hover_at(concat!(
            "abstract external component <DrawnNode />\n",
            "type Contact = { name:string }\n",
            "component <Section extends DrawnNode Ro⟨cursor⟩w?:(<function Item:Contact Index:int />: DrawnNode) /> = { <DrawnNode /> }\n"
        ))
        .expect("hover content");

        assert_eq!(
            hover.contents,
            nx("(property) Section.Row?: <function Item:Contact Index:int />: DrawnNode")
        );
        assert!(!hover.contents.contains("=>"), "{}", hover.contents);
    }

    /// One function type, one spelling: what a hover shows is what the checker writes into a
    /// diagnostic, because both assemble it through `nx_hir::ast::spell_function_type`.
    #[test]
    fn a_hover_spells_a_function_type_the_way_the_checker_does() {
        let hover = hover_at(concat!(
            "abstract external component <DrawnNode />\n",
            "type Contact = { name:string }\n",
            "component <Section extends DrawnNode Ro⟨cursor⟩w?:(<function Item:Contact Index:int />: DrawnNode) /> = { <DrawnNode /> }\n"
        ))
        .expect("hover content");

        let checked = nx_types::Type::function(
            vec![
                nx_types::FunctionParam::new("Item", nx_types::Type::named("Contact")),
                nx_types::FunctionParam::new("Index", nx_types::Type::int()),
            ],
            nx_types::Type::named("DrawnNode"),
        );
        assert_eq!(
            hover.contents,
            nx(&format!("(property) Section.Row?: {checked}"))
        );
    }

    /// Spec: "A function name used as a value hovers as its declaration".
    #[test]
    fn hover_over_a_function_name_used_as_a_value_shows_its_declaration() {
        let hover = hover_at(concat!(
            "abstract external component <DrawnNode />\n",
            "type Contact = { name:string }\n",
            "external component <List ItemTemplate:(<function Item:Contact Index:int />: DrawnNode)? />\n",
            "let <ContactRow Item:Contact Index:int />: DrawnNode = <DrawnNode />\n",
            "let v = <List ItemTemplate={Contact⟨cursor⟩Row} />\n"
        ))
        .expect("hover content");

        assert_eq!(
            hover.contents,
            nx("let <ContactRow Item:Contact Index:int />: DrawnNode")
        );
    }

    /// Spec: "A hover shows the type as written", for a function reference type.
    #[test]
    fn hover_over_a_function_reference_field_shows_the_type_as_written() {
        let hover = hover_at(concat!(
            "type Args = { q:string }\n",
            "type Tool = { bu⟨cursor⟩ild: <function ... />: Args }\n"
        ))
        .expect("hover content");
        assert_eq!(
            hover.contents,
            nx("(property) Tool.build: <function ... />: Args")
        );

        let optional = hover_at("type Kit = { al⟨cursor⟩l?: (<function ... />: object*)+ }\n")
            .expect("hover content");
        assert_eq!(
            optional.contents,
            nx("(property) Kit.all?: (<function ... />: object*)+")
        );
    }

    /// A function bound at a function reference site keeps its own type, so its name hovers as
    /// its own declaration there too.
    #[test]
    fn hover_over_a_function_bound_at_a_function_reference_site_shows_its_declaration() {
        let hover = hover_at(concat!(
            "type Tool = { fn: <function ... />: object* }\n",
            "let double(n:int): int = {n * 2}\n",
            "let t = <Tool fn={dou⟨cursor⟩ble} />\n"
        ))
        .expect("hover content");
        assert_eq!(hover.contents, nx("let double(n:int): int"));
    }

    /// Spec: "Hover over a function parameter declaration reports the parameter".
    #[test]
    fn hover_over_a_parameter_declaration_reports_the_parameter() {
        let plain = hover_at("let add(cou⟨cursor⟩nt:int): int = 1\n").expect("hover content");
        assert_eq!(plain.contents, nx("(parameter) count: int"));

        let element_style =
            hover_at("let <Panel tit⟨cursor⟩le:string /> = <div />\n").expect("hover content");
        assert_eq!(element_style.contents, nx("(parameter) title: string"));
    }

    /// The kind is stated once, in the fence, and not repeated as prose beside it.
    #[test]
    fn a_parameter_hover_states_its_kind_exactly_once() {
        let hover = hover_at("let add(cou⟨cursor⟩nt:int): int = 1\n").expect("hover content");

        assert_eq!(hover.contents.matches("parameter").count(), 1);
    }

    /// Spec: "Hover over a record field declaration reports the field".
    #[test]
    fn hover_over_a_record_field_declaration_reports_the_field() {
        let hover = hover_at("type User = {\n  na⟨cursor⟩me: string\n}\n").expect("hover content");

        assert_eq!(hover.contents, nx("(property) User.name: string"));
    }

    /// Spec: "Hover over a union case declaration reports the case".
    #[test]
    fn hover_over_a_union_case_declaration_reports_the_case() {
        let case = hover_at("type Role = admin | gu⟨cursor⟩est\n").expect("hover content");
        assert_eq!(case.contents, nx("(case) Role.guest"));

        let payload_field =
            hover_at("type S =\n  | failed { mess⟨cursor⟩age:string }\n").expect("hover content");
        assert_eq!(
            payload_field.contents,
            nx("(property) S.failed.message: string")
        );
    }

    /// Spec: "Hover over a bare property value reports what the name resolves to".
    ///
    /// <para>A bare name resolves against the type of the site it is written at, and that is the
    /// whole rule: the value slot of a tag and a typed declaration are two spellings of the same
    /// question — design D4.</para>
    #[test]
    fn hover_over_a_bare_property_value_reports_the_case_it_resolves_to() {
        const ROLE: &str = concat!(
            "type Role = admin | guest\n",
            "let <Card role:Role /> = <div />\n"
        );

        let in_tag =
            hover_at(&format!("{ROLE}<Card role=ad⟨cursor⟩min />\n")).expect("hover content");
        assert_eq!(in_tag.contents, nx("(case) Role.admin"));

        let at_declaration =
            hover_at(&format!("{ROLE}let chosen: Role = ad⟨cursor⟩min\n")).expect("hover content");
        assert_eq!(
            in_tag.contents, at_declaration.contents,
            "a bare name reports the same thing wherever the type expecting it is written"
        );
    }

    /// A qualified case is a case, not a property of the union it is written under. Named in the
    /// proposal's table of silent positions, and one of four spellings of one concept that must
    /// agree: the case's declaration, a bare name at a typed site, a bare name in a value slot,
    /// and this.
    #[test]
    fn hover_over_a_qualified_union_case_reports_the_case() {
        const ROLE: &str = concat!(
            "type Role = admin | guest\n",
            "let <Card role:Role /> = <div />\n"
        );

        let qualified =
            hover_at(&format!("{ROLE}let r: Role = {{Role.ad⟨cursor⟩min}}\n")).expect("hover");
        let bare_at_declaration =
            hover_at(&format!("{ROLE}let r: Role = ad⟨cursor⟩min\n")).expect("hover");
        let bare_in_a_value_slot =
            hover_at(&format!("{ROLE}<Card role=ad⟨cursor⟩min />\n")).expect("hover");
        let at_the_declaration = hover_at("type Role = ad⟨cursor⟩min | guest\n").expect("hover");

        assert_eq!(qualified.contents, nx("(case) Role.admin"));
        assert_eq!(bare_at_declaration.contents, qualified.contents);
        assert_eq!(bare_in_a_value_slot.contents, qualified.contents);
        assert_eq!(at_the_declaration.contents, qualified.contents);
    }

    /// An expression whose *type* is a union case is not itself one. A read of a value declared
    /// `Role.admin` reports the type it has, not `(case)`, which would name the wrong thing.
    #[test]
    fn hover_over_a_value_typed_by_a_union_case_reports_the_type_not_the_case() {
        let hover = hover_at(concat!(
            "type Role = admin | guest\n",
            "let chosen = {Role.admin}\n",
            "let again = {cho⟨cursor⟩sen}\n"
        ))
        .expect("hover content");

        // The type the read has — and in particular not `(case) Role.admin`, which would say the
        // value *is* the case rather than has its type.
        assert_eq!(hover.contents, nx("Role.admin"));
        assert!(
            !hover.contents.contains("(case)"),
            "got: {}",
            hover.contents
        );
    }

    /// Design D4's rule reaches a third place a bare name is written: a declared default.
    #[test]
    fn hover_over_a_bare_default_value_reports_the_case_it_resolves_to() {
        for fixture in [
            "type Role = admin | guest\ntype Opt = { role: Role = ad⟨cursor⟩min }\n",
            concat!(
                "type Role = admin | guest\n",
                "abstract external component <Node />\n",
                "external component <Card extends Node role:Role = ad⟨cursor⟩min />\n"
            ),
        ] {
            let hover = hover_at(fixture).unwrap_or_else(|| panic!("no hover for: {fixture:?}"));

            assert_eq!(hover.contents, nx("(case) Role.admin"), "for: {fixture:?}");
        }
    }

    /// Spec: "Hover over an unannotated value declaration reports its inferred type".
    #[test]
    fn hover_over_an_unannotated_value_declaration_reports_its_inferred_type() {
        let hover = hover_at("let cou⟨cursor⟩nt = 42\n").expect("hover content");

        assert_eq!(hover.contents, nx("let count: int"));
    }

    /// Design D5: a written annotation is shown as written. The author chose the alias, and
    /// expanding it to what it resolves to would answer a question nobody asked.
    #[test]
    fn hover_over_an_annotated_value_declaration_reports_the_annotation_as_written() {
        let hover = hover_at(concat!(
            "type UserId = int\n",
            "let cur⟨cursor⟩rent: UserId = 1\n"
        ))
        .expect("hover content");

        assert_eq!(hover.contents, nx("let current: UserId"));
    }

    /// Spec: "Hover over a union declaration reports its cases".
    #[test]
    fn hover_over_a_union_declaration_reports_its_cases() {
        let hover = hover_at("type Ro⟨cursor⟩le = admin | guest\n").expect("hover content");

        assert_eq!(hover.contents, nx("type Role = admin | guest"));
    }

    /// A case list that does not fit on one line takes a bar on every case, which is the house
    /// style for a multi-line union — and a payload case is spelled with its fields.
    #[test]
    fn a_union_with_payload_cases_lists_them_one_per_line() {
        let hover = hover_at(concat!(
            "type Lo⟨cursor⟩adState =\n",
            "  | idle\n",
            "  | failed { message:string }\n"
        ))
        .expect("hover content");

        assert_eq!(
            hover.contents,
            nx("type LoadState =\n  | idle\n  | failed { message:string }")
        );
    }

    /// The cases a union hover lists are all of them. `Declaration::members` is filtered to the
    /// payloadless ones, because that is what a bare-name completion may offer — which makes it
    /// the wrong source for this, and is why the item is read from HIR instead (design D2).
    #[test]
    fn a_union_hover_lists_cases_a_bare_name_completion_would_not_offer() {
        let hover = hover_at("type S⟨cursor⟩tate =\n  | idle\n  | failed { message:string }\n")
            .expect("hover content");

        assert!(hover.contents.contains("failed"), "got: {}", hover.contents);
    }

    /// Spec: "Hover over a record type declaration reports its fields".
    #[test]
    fn hover_over_a_record_type_declaration_reports_its_fields() {
        let hover = hover_at("type U⟨cursor⟩ser = {\n  name: string\n  email?: string\n}\n")
            .expect("hover content");

        assert_eq!(
            hover.contents,
            nx("type User = {\n  name: string\n  email?: string\n}")
        );
    }

    /// Spec: "A function declaration's hover shows an NX signature", including that it spells no
    /// keyword NX does not have.
    #[test]
    fn a_function_declaration_hover_is_spelled_in_nx() {
        let hover = hover_at("let a⟨cursor⟩dd(count:int): int = count\n").expect("hover content");

        assert_eq!(hover.contents, nx("let add(count:int): int"));
        assert!(
            !hover.contents.contains("function"),
            "`function` is not an NX keyword, got: {}",
            hover.contents
        );
    }

    /// Spec: "A type alias declaration's hover shows an NX signature".
    #[test]
    fn a_type_alias_hover_is_spelled_in_nx() {
        let hover = hover_at("type S⟨cursor⟩ize = int\n").expect("hover content");

        assert_eq!(hover.contents, nx("type Size = int"));
    }

    /// Spec: "An element-style function's hover shows an NX signature".
    #[test]
    fn an_element_style_function_hover_is_spelled_in_nx() {
        let hover =
            hover_at("let <P⟨cursor⟩anel title:string /> = <div />\n").expect("hover content");

        assert_eq!(hover.contents, nx("let <Panel title:string />"));
    }

    /// A `component` declaration spells its own keyword, and its modifiers with it. Unlike an
    /// element-style function, `component` *is* NX here, so the fragment carries it.
    #[test]
    fn a_component_declaration_hover_is_spelled_in_nx() {
        let hover = hover_at(concat!(
            "type Hue = Red | Green\n",
            "external component <Pa⟨cursor⟩int colour?:Hue />\n"
        ))
        .expect("hover content");

        assert_eq!(
            hover.contents,
            nx("external component <Paint colour?:Hue />")
        );
    }

    /// An action is a record declared with the `action` keyword, and is spelled with it.
    #[test]
    fn an_action_declaration_hover_is_spelled_in_nx() {
        let hover = hover_at("action G⟨cursor⟩o = {\n  query: string\n}\n").expect("hover content");

        assert_eq!(hover.contents, nx("action Go = {\n  query: string\n}"));
    }

    /// Every hover that says anything says it as a fenced NX block, so a client that highlights NX
    /// highlights the hover.
    #[test]
    fn hover_content_is_a_fenced_nx_block() {
        for fixture in [
            "let a⟨cursor⟩dd(count:int): int = count\n",
            "type S⟨cursor⟩ize = int\n",
            "let <P⟨cursor⟩anel title:string /> = <div />\n",
            "let add(cou⟨cursor⟩nt:int): int = count\n",
            "let value = 4⟨cursor⟩2\n",
            "let count:i⟨cursor⟩nt = 1\n",
        ] {
            let hover = hover_at(fixture).unwrap_or_else(|| panic!("no hover for: {fixture:?}"));

            assert!(
                hover.contents.starts_with("```nx\n") && hover.contents.ends_with("\n```"),
                "for {fixture:?}, got: {}",
                hover.contents
            );
        }
    }

    /// An annotation with nothing written in it names no type.
    #[test]
    fn hover_over_an_empty_type_annotation_returns_no_result() {
        assert!(
            hover_at_incomplete("let value:⟨cursor⟩ = 1\n").is_none(),
            "an empty annotation reported hover"
        );
    }

    /// Spec: "A position inside no identifiable construct yields no contextual result".
    ///
    /// A position in ordinary whitespace is not a property, value, or type position, so it falls
    /// back to the general completion set rather than to a contextual one.
    #[test]
    fn a_position_in_no_construct_offers_no_contextual_completions() {
        let (source, position) = position_for(&format!("{PANEL}⟨cursor⟩\n"), CURSOR);
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        let completions = snapshot
            .completions(&DocumentUri::from("nx://tenant/form.nx"), position)
            .expect("completions");

        assert!(
            completions.items.iter().all(|item| !matches!(
                item.kind,
                CompletionItemKind::Member | CompletionItemKind::Property
            )),
            "got: {:?}",
            completions.items
        );
    }

    /// Spec: "Hover on unknown syntax returns no result".
    #[test]
    fn hover_on_a_keyword_returns_no_result() {
        assert!(hover_at("l⟨cursor⟩et root() = 1\n").is_none());
    }

    /// Spec: "Hover on an expression with no inferred type returns no result".
    #[test]
    fn hover_inside_a_declaration_with_a_syntax_error_returns_no_result() {
        assert!(hover_at_incomplete("let broken( = { mis⟨cursor⟩sing }\n").is_none());
    }

    // Malformed states the design's first Risk enumerates. These assert only that a position query
    // answers at all — tree-sitter's recovery is what is under test, not any particular answer.

    #[test]
    fn malformed_documents_answer_position_queries_without_panicking() {
        for fixture in [
            // An unterminated tag.
            "let <Panel mode:string /> = <div />\n<Panel ⟨cursor⟩\n",
            // An empty property slot on its own line.
            "let <Panel mode:string /> = <div />\n<Panel\n  ⟨cursor⟩\n/>\n",
            // `name=` with no value.
            "let <Panel mode:string /> = <div />\n<Panel mode=⟨cursor⟩ />\n",
            // An annotation with no type.
            "let value:⟨cursor⟩\n",
            // An annotation with no type, in a signature.
            "let <Panel mode:⟨cursor⟩ /> = <div />\n",
        ] {
            let (source, position) = position_for(fixture, CURSOR);
            let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
            let uri = DocumentUri::from("nx://tenant/form.nx");

            snapshot.completions(&uri, position).expect("completions");
            snapshot.hover(&uri, position).expect("hover");
        }
    }

    /// The parity helper has to be able to fail, or the parity tests written with it prove
    /// nothing. Two single-line spellings of the same tag agree; two genuinely different
    /// positions do not.
    #[test]
    fn parity_helper_distinguishes_agreeing_and_disagreeing_positions() {
        const DECLARATIONS: &str =
            "type Fit = fill | contain | cover\nlet <Img fit:Fit /> = <img />\n";

        assert_same_completions(
            &format!("{DECLARATIONS}<Img fit=⟨cursor⟩ />\n"),
            &format!("{DECLARATIONS}<Img  fit=⟨cursor⟩ />\n"),
            CURSOR,
        );

        let disagreement = std::panic::catch_unwind(|| {
            assert_same_completions(
                &format!("{DECLARATIONS}<Img fit=⟨cursor⟩ />\n"),
                &format!("{DECLARATIONS}⟨cursor⟩\n"),
                CURSOR,
            );
        });
        assert!(
            disagreement.is_err(),
            "a property value and a top-level position must not offer the same completions"
        );
    }

    #[test]
    fn component_property_completions_omit_supplied_properties() {
        let labels = labels_at(
            "\nlet <Card title:string subtitle:string /> = <div>{title}</div>\n<Card title=\"Hello\" ⟨cursor⟩/>\n",
        );

        assert!(!labels.contains(&"title".to_string()), "got: {labels:?}");
        assert!(labels.contains(&"subtitle".to_string()), "got: {labels:?}");
    }

    /// Optionality is on a property's name now, not in its type, so the detail has to carry the
    /// name for the `?` to survive. It reads as hover does, less hover's qualifier.
    #[test]
    fn a_property_completion_detail_marks_an_optional_property_as_hover_does() {
        let (source, position) = position_for(
            "\nlet <Card title:string subtitle?:string tags?:string+ /> = <div>{title}</div>\n<Card ⟨cursor⟩/>\n",
            CURSOR,
        );
        let snapshot = snapshot_for("nx://tenant/form.nx", &source, 1);
        assert_fixture_parses(&snapshot, &source);

        let details = snapshot
            .completions(&DocumentUri::from("nx://tenant/form.nx"), position)
            .expect("completions")
            .items
            .into_iter()
            .filter(|item| item.kind == CompletionItemKind::Property)
            .map(|item| (item.label, item.detail))
            .collect::<Vec<_>>();

        assert!(
            details.contains(&("title".to_string(), Some("title: string".to_string()))),
            "got: {details:?}"
        );
        assert!(
            details.contains(&(
                "subtitle".to_string(),
                Some("subtitle?: string".to_string())
            )),
            "got: {details:?}"
        );
        assert!(
            details.contains(&("tags".to_string(), Some("tags?: string+".to_string()))),
            "got: {details:?}"
        );
    }

    // ---------------------------------------------------------------------------------------------
    // The prelude
    // ---------------------------------------------------------------------------------------------

    /// The prelude is part of every snapshot, so a one-document editor session offers and describes
    /// its declarations without the host supplying anything.
    #[test]
    fn a_one_document_snapshot_offers_the_prelude_in_a_type_position() {
        let labels = labels_at_incomplete("type Slider = { range:⟨cursor⟩ }\n");
        assert!(labels.contains(&"Range".to_string()), "{labels:?}");
    }

    #[test]
    fn a_one_document_snapshot_offers_the_prelude_as_an_element_tag() {
        let labels = labels_at_incomplete("let r = <⟨cursor⟩\n");
        assert!(labels.contains(&"Range".to_string()), "{labels:?}");
    }

    #[test]
    fn hover_on_a_prelude_declaration_labels_it_a_built_in_type() {
        let hover =
            hover_at("type Slider = { range:<Ran⟨cursor⟩ge T=int/> }\n").expect("hover on Range");
        let contents = hover.contents;

        assert!(
            contents.contains("built-in type"),
            "labelled as `Element` is: {contents}"
        );
        assert!(
            contents.contains("Range") && contents.contains("T:type"),
            "the real declaration, with its type parameter: {contents}"
        );
        assert!(
            contents.contains("start") && contents.contains("endInclusive"),
            "and its fields: {contents}"
        );
    }

    /// The prelude documents its declarations like any library, and hover shows it.
    #[test]
    fn hover_on_a_prelude_declaration_shows_its_documentation() {
        let hover =
            hover_at("type Slider = { range:<Ran⟨cursor⟩ge T=int/> }\n").expect("hover on Range");

        assert!(
            after_fragment(&hover.contents).starts_with("\n\nThe bounds of a range."),
            "{}",
            hover.contents
        );
    }

    // ============================================================================================
    // Documentation
    // ============================================================================================

    /// The part of hover content after its first fenced block: the documentation, if any.
    fn after_fragment(contents: &str) -> &str {
        let open = contents.find("```nx").expect("a fenced block");
        let close = contents[open + 5..].find("```").expect("a closed block") + open + 5 + 3;
        &contents[close..]
    }

    const MATH: (&str, &str) = (
        "nx://tenant/math.nx",
        "/// Adds one.\nexport let add(count:int): int = { count + 1 }\n",
    );

    /// Spec: "Hover on a documented declaration shows its documentation".
    #[test]
    fn hover_on_a_documented_declaration_shows_its_documentation() {
        let hover = hover_at("/// Adds one.\nlet a⟨cursor⟩dd(count:int): int = { count + 1 }\n")
            .expect("hover content");

        assert!(
            hover.contents.starts_with("```nx\nlet add(count:int): int"),
            "got: {}",
            hover.contents
        );
        assert_eq!(after_fragment(&hover.contents), "\n\nAdds one.");
    }

    /// Spec: "Hover on a reference shows the declaration's documentation".
    #[test]
    fn hover_on_a_reference_in_another_module_shows_the_documentation() {
        let hover = hover_in(
            &[MATH],
            "nx://tenant/form.nx",
            "import { add } from \"./math.nx\"\nlet root() = { a⟨cursor⟩dd(1) }\n",
        )
        .expect("hover content");

        assert!(
            hover.contents.contains("Adds one."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_a_value_reference_shows_the_documentation() {
        let hover = hover_at("/// The answer.\nlet answer = 42\nlet root() = { ans⟨cursor⟩wer }\n")
            .expect("hover content");

        assert!(
            hover.contents.contains("The answer."),
            "got: {}",
            hover.contents
        );
    }

    const SEARCH_BOX: &str = concat!(
        "component <SearchBox\n",
        "  placeholder:string   /// Hint text.\n",
        "  value:string\n",
        "/> = { <span /> }\n",
    );

    /// Spec: "Hover on a property in an element tag shows the property's documentation".
    #[test]
    fn hover_on_a_property_in_a_tag_shows_its_documentation() {
        let hover = hover_at(&format!(
            "{SEARCH_BOX}let root() = {{ <SearchBox place⟨cursor⟩holder=\"Find\" value=\"\" /> }}\n"
        ))
        .expect("hover content");

        assert_eq!(after_fragment(&hover.contents), "\n\nHint text.");
    }

    /// Spec: "Hover on a union case shows the case's documentation".
    #[test]
    fn hover_on_a_union_case_shows_its_documentation() {
        let hover = hover_at(concat!(
            "type LoadState =\n",
            "  | idle   /// No search has run yet.\n",
            "  | loading\n",
            "let state: LoadState = { LoadState.id⟨cursor⟩le }\n",
        ))
        .expect("hover content");

        assert!(
            hover.contents.contains("No search has run yet."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_a_bare_case_in_a_property_value_shows_its_documentation() {
        let hover = hover_at(concat!(
            "type Mode =\n",
            "  | light   /// Dark text on light.\n",
            "  | dark\n",
            "let <Panel mode:Mode /> = <div />\n",
            "let root() = { <Panel mode=li⟨cursor⟩ght /> }\n",
        ))
        .expect("hover content");

        assert!(
            hover.contents.contains("Dark text on light."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_members_where_they_are_declared_shows_their_documentation() {
        for (marked, doc) in [
            (
                "let add(\n  cou⟨cursor⟩nt:int   /// The count.\n): int = { count + 1 }\n",
                "The count.",
            ),
            (
                "type Contact = {\n  na⟨cursor⟩me:string   /// The display name.\n}\n",
                "The display name.",
            ),
            (
                "type LoadState =\n  | idle\n  | failed {\n    mess⟨cursor⟩age:string   /// Why.\n  }\n",
                "Why.",
            ),
            (
                "type LoadState =\n  /// Nothing yet.\n  | id⟨cursor⟩le\n  | loading\n",
                "Nothing yet.",
            ),
        ] {
            let hover = hover_at(marked).expect("hover content");
            assert!(
                after_fragment(&hover.contents).contains(doc),
                "{marked}: got {}",
                hover.contents
            );
        }
    }

    #[test]
    fn hover_on_a_field_access_shows_the_fields_documentation() {
        let hover = hover_at(concat!(
            "type Contact = {\n",
            "  name:string   /// The display name.\n",
            "}\n",
            "let label(contact:Contact): string = { contact.na⟨cursor⟩me }\n",
        ))
        .expect("hover content");

        assert!(
            hover.contents.contains("The display name."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_an_inherited_field_access_shows_the_base_fields_documentation() {
        let hover = hover_at(concat!(
            "abstract type Named = {\n",
            "  name:string   /// The display name, from [Named].\n",
            "}\n",
            "type User extends Named = {\n",
            "  email:string   /// Where to write.\n",
            "}\n",
            "let label(user:User): string = { user.na⟨cursor⟩me }\n",
        ))
        .expect("hover content");

        assert!(
            hover.contents.contains("The display name, from `Named`."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_a_doc_link_to_an_inherited_field_reports_the_field() {
        let hover = hover_at(concat!(
            "abstract type Named = {\n",
            "  name:string   /// The display name.\n",
            "}\n",
            "/// Shown as [User.na⟨cursor⟩me].\n",
            "type User extends Named = {\n",
            "  email:string\n",
            "}\n",
        ))
        .expect("hover content");

        assert!(
            hover.contents.contains("User.name: string"),
            "got: {}",
            hover.contents
        );
        assert!(
            hover.contents.contains("The display name."),
            "got: {}",
            hover.contents
        );
    }

    /// Spec: "Hover on a library declaration shows its documentation".
    #[test]
    fn hover_on_a_library_declaration_shows_its_documentation() {
        let temp = TempDir::new().expect("temp dir");
        let ui_dir = temp.path().join("ui");
        std::fs::create_dir_all(&ui_dir).expect("ui dir");
        std::fs::write(
            ui_dir.join("button.nx"),
            concat!(
                "/// A pressable button. See [Size].\n",
                "export let <Button\n",
                "  label:string   /// The caption.\n",
                "/> = <button />\n",
                "export type Size = small | large\n",
            ),
        )
        .expect("ui file");
        let registry = nx_program::LibraryRegistry::new();
        registry
            .load_library_from_directory(&ui_dir)
            .expect("library loads");

        let (source, position) = position_for(
            "import { Button } from \"../ui\"\nlet root() = { <But⟨cursor⟩ton label=\"go\" /> }\n",
            CURSOR,
        );
        let snapshot =
            snapshot_for(FORM_URI, &source, 1).with_build_context(registry.build_context());
        let hover = snapshot
            .hover(&DocumentUri::from(FORM_URI), position)
            .expect("hover")
            .expect("hover content");
        assert!(
            hover.contents.contains("A pressable button. See `Size`."),
            "got: {}",
            hover.contents
        );

        let (source, position) = position_for(
            "import { Button } from \"../ui\"\nlet root() = { <Button lab⟨cursor⟩el=\"go\" /> }\n",
            CURSOR,
        );
        let snapshot =
            snapshot_for(FORM_URI, &source, 1).with_build_context(registry.build_context());
        let hover = snapshot
            .hover(&DocumentUri::from(FORM_URI), position)
            .expect("hover")
            .expect("hover content");
        assert!(
            hover.contents.contains("The caption."),
            "got: {}",
            hover.contents
        );
    }

    /// Spec: "A resolved doc link is shown as code".
    #[test]
    fn a_resolved_doc_link_is_shown_as_code_and_an_unresolved_one_as_written() {
        let hover = hover_at(concat!(
            "let renderNotice(): string = \"hi\"\n",
            "/// See [renderNotice], not [Missing].\n",
            "let sh⟨cursor⟩ow(): string = { renderNotice() }\n",
        ))
        .expect("hover content");

        assert!(
            hover
                .contents
                .contains("See `renderNotice`, not [Missing]."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn an_undocumented_declaration_hovers_as_before() {
        let hover =
            hover_at("// Not documentation.\nlet a⟨cursor⟩dd(count:int): int = { count + 1 }\n")
                .expect("hover content");

        assert_eq!(hover.contents, "```nx\nlet add(count:int): int\n```");
    }

    #[test]
    fn documentation_comes_before_the_inherited_properties() {
        let hover = hover_in(
            &[CONTROLS, LABELS],
            "nx://tenant/form.nx",
            "import { Control } from \"./controls.nx\"\n/// A caption.\nexternal component <Cap⟨cursor⟩tion extends Control text:string />\n",
        )
        .expect("hover content");

        let doc = hover
            .contents
            .find("A caption.")
            .expect("the documentation");
        let inherited = hover
            .contents
            .find("Inherited from")
            .expect("the inherited section");
        assert!(doc < inherited, "got: {}", hover.contents);
    }

    /// Spec: "Hover on a doc link reports the linked declaration".
    #[test]
    fn hover_on_a_doc_link_reports_the_linked_declaration() {
        let source = concat!(
            "/// Shows a notice.\n",
            "let renderNotice(): string = \"hi\"\n",
            "/// See [render⟨cursor⟩Notice].\n",
            "let show(): string = { renderNotice() }\n",
        );
        let hover = hover_at(source).expect("hover content");
        let at_reference = hover_at(&source.replace("⟨cursor⟩", "").replace(
            "let show(): string = { renderNotice() }",
            "let show(): string = { render⟨cursor⟩Notice() }",
        ))
        .expect("hover content");

        assert_eq!(hover.contents, at_reference.contents);
        let (stripped, _) = position_for(source, CURSOR);
        let start = stripped.find("[renderNotice]").unwrap();
        let index = LineIndex::new(&stripped);
        assert_eq!(
            hover.range,
            index.range_from_bytes(ByteTextRange::new(
                (start as u32).into(),
                ((start + "[renderNotice]".len()) as u32).into()
            ))
        );
    }

    #[test]
    fn hover_on_a_doc_link_to_a_member_reports_the_member() {
        let hover = hover_at(concat!(
            "component <SearchBox\n",
            "  value:string   /// The text.\n",
            "  placeholder:string   /// Ignored when [val⟨cursor⟩ue] is set.\n",
            "/> = { <span /> }\n",
        ))
        .expect("hover content");

        assert!(
            hover.contents.contains("SearchBox.value: string"),
            "got: {}",
            hover.contents
        );
        assert!(
            hover.contents.contains("The text."),
            "got: {}",
            hover.contents
        );
    }

    #[test]
    fn hover_on_a_doc_link_to_an_emits_entry_reports_its_action() {
        for source in [
            concat!(
                "/// Raises [Chan⟨cursor⟩ged].\n",
                "component <C emits { Changed { v:int } } /> = { <span /> }\n",
            ),
            concat!(
                "action Saved = { id:int }\n",
                "/// Raises [Sav⟨cursor⟩ed].\n",
                "component <C emits { Saved } /> = { <span /> }\n",
            ),
        ] {
            let hover = hover_at(source).expect("hover content");
            assert!(
                hover.contents.contains("action"),
                "{source}\ngot: {}",
                hover.contents
            );
        }
    }

    /// Spec: "Hover on an unresolved doc link reports nothing".
    #[test]
    fn hover_on_an_unresolved_doc_link_reports_nothing() {
        let hover = hover_at("/// See [Miss⟨cursor⟩ing].\nlet show(): string = \"\"\n");

        assert!(hover.is_none(), "got: {hover:?}");
    }

    fn completion_items_at(documents: &[(&str, &str)], marked: &str) -> Vec<CompletionItem> {
        let (source, position) = position_for(marked, CURSOR);
        let mut all = vec![(FORM_URI, source.as_str())];
        all.extend_from_slice(documents);
        let snapshot = snapshot_of(&all);
        snapshot
            .completions(&DocumentUri::from(FORM_URI), position)
            .expect("completions")
            .items
    }

    fn item<'a>(items: &'a [CompletionItem], label: &str) -> &'a CompletionItem {
        items
            .iter()
            .find(|item| item.label == label)
            .unwrap_or_else(|| panic!("no {label} item in {items:?}"))
    }

    /// Spec: "A property completion carries the property's documentation".
    #[test]
    fn a_property_completion_carries_the_propertys_documentation() {
        let items = completion_items_at(
            &[],
            &format!("{SEARCH_BOX}let root() = {{ <SearchBox ⟨cursor⟩/> }}\n"),
        );

        let placeholder = item(&items, "placeholder");
        assert_eq!(placeholder.documentation.as_deref(), Some("Hint text."));
        assert_eq!(placeholder.detail.as_deref(), Some("placeholder: string"));
        assert_eq!(item(&items, "value").documentation, None);
    }

    /// Spec: "A doc link completes the owner's members, then visible declarations".
    #[test]
    fn a_doc_link_completes_the_owners_members_then_visible_declarations() {
        let labels = labels_at(concat!(
            "let helper() = { 1 }\n",
            "component <Counter\n",
            "  start:int = 0    /// Starts below [⟨cursor⟩\n",
            "/> = {\n",
            "  state { count:int = 0 }\n",
            "  <span />\n",
            "}\n",
        ));
        assert_eq!(labels[..2], ["start", "count"], "{labels:?}");
        assert!(labels.contains(&"helper".to_string()), "{labels:?}");
        assert!(
            !labels.contains(&"let".to_string()),
            "no keywords: {labels:?}"
        );
    }

    /// Spec: "A qualified doc link completes the members of what it names".
    #[test]
    fn a_qualified_doc_link_completes_the_members_with_their_documentation() {
        let items = completion_items_at(
            &[],
            concat!(
                "type LoadState =\n",
                "  | idle      /// Nothing has run.\n",
                "  | failed { message:string }\n",
                "/// Starts as [LoadState.i⟨cursor⟩\n",
                "let initial: LoadState = idle\n",
            ),
        );
        let labels = items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["idle", "failed"]);
        assert_eq!(item(&items, "idle").kind, CompletionItemKind::Member);
        assert_eq!(
            item(&items, "idle").documentation.as_deref(),
            Some("Nothing has run.")
        );

        let labels = labels_at(concat!(
            "type LoadState =\n",
            "  | idle\n",
            "  | failed { message:string }\n",
            "/// Shows [`LoadState.failed.⟨cursor⟩\n",
            "let initial: LoadState = idle\n",
        ));
        assert_eq!(labels, ["message"]);
    }

    #[test]
    fn a_doc_link_completion_renders_an_imported_members_documentation_in_its_module() {
        let theme = (
            "nx://tenant/theme.nx",
            "export type Mode =\n  | light   /// Unlike [Mode.dark].\n  | dark\n",
        );
        let items = completion_items_at(
            &[theme],
            concat!(
                "import { Mode } from \"./theme.nx\"\n",
                "/// See [Mode.⟨cursor⟩\n",
                "let initial: Mode = light\n",
            ),
        );
        assert_eq!(
            item(&items, "light").documentation.as_deref(),
            Some("Unlike `Mode.dark`.")
        );
    }

    #[test]
    fn a_doc_link_completes_a_hyphenated_member_name() {
        let labels = labels_at(concat!(
            "component <Box\n",
            "  aria-label:string\n",
            "  tone:string   /// Read after [aria-⟨cursor⟩\n",
            "/> = { <span /> }\n",
        ));
        assert!(labels.contains(&"aria-label".to_string()), "{labels:?}");
    }

    #[test]
    fn a_doc_link_completion_renders_an_inherited_emits_entry_in_its_module() {
        let base = (
            "nx://tenant/base.nx",
            concat!(
                "export abstract component <Base\n",
                "  tone:string\n",
                "  emits {\n",
                "    Clicked { at:int }   /// Raised, see [Base.tone].\n",
                "  }\n",
                "/>\n",
            ),
        );
        let items = completion_items_at(
            &[base],
            concat!(
                "import { Base } from \"./base.nx\"\n",
                "/// Raises [⟨cursor⟩\n",
                "component <Derived extends Base /> = { <span /> }\n",
            ),
        );
        assert_eq!(
            item(&items, "Clicked").documentation.as_deref(),
            Some("Raised, see `Base.tone`.")
        );
    }

    /// Spec: "A comment offers no completions outside a doc link".
    #[test]
    fn a_comment_offers_nothing_outside_a_doc_link() {
        let declarations = "type Theme = light | dark\n";
        for line in [
            "// Uses [Th⟨cursor⟩\n",
            "/// Uses Th⟨cursor⟩\n",
            "/// Uses `items[Th⟨cursor⟩\n",
            "/// Uses ``a ` [Th⟨cursor⟩``\n",
            "/// Uses [the spec](https://nxlang.org/⟨cursor⟩\n",
            "/* [Th⟨cursor⟩ */\n",
            "/// Example:\n///\n///     code [Th⟨cursor⟩\n",
            "/// Example:\n///\n/// ```\n/// [Th⟨cursor⟩\n/// ```\n",
        ] {
            let labels = labels_at(&format!("{declarations}{line}let x = 1\n"));
            assert!(labels.is_empty(), "{line}: {labels:?}");
        }

        // A code span closed before the link is code no longer.
        let labels = labels_at(&format!(
            "{declarations}/// Use ``a ` b`` and [Th⟨cursor⟩\nlet x = 1\n"
        ));
        assert!(labels.contains(&"Theme".to_string()), "{labels:?}");
    }

    /// Spec: "A declaration completion carries its documentation".
    #[test]
    fn a_declaration_completion_carries_its_documentation() {
        let items = completion_items_at(
            &[MATH],
            "import { add } from \"./math.nx\"\nlet root() = { ⟨cursor⟩ }\n",
        );

        assert_eq!(
            item(&items, "add").documentation.as_deref(),
            Some("Adds one.")
        );
        assert_eq!(item(&items, "root").documentation, None);
    }

    /// Spec: "A case completion carries the case's documentation".
    #[test]
    fn a_case_completion_carries_the_cases_documentation() {
        let items = completion_items_at(
            &[],
            concat!(
                "type Mode =\n",
                "  | light   /// Dark text on light.\n",
                "  | dark\n",
                "let <Panel mode:Mode /> = <div />\n",
                "let root() = { <Panel mode=⟨cursor⟩ /> }\n",
            ),
        );

        assert_eq!(
            item(&items, "light").documentation.as_deref(),
            Some("Dark text on light.")
        );
        assert_eq!(item(&items, "dark").documentation, None);
    }

    #[test]
    fn a_completion_without_documentation_serializes_as_before() {
        let item = CompletionItem {
            label: "add".to_string(),
            kind: CompletionItemKind::Declaration,
            detail: None,
            documentation: None,
        };
        assert_eq!(
            serde_json::to_string(&item).unwrap(),
            r#"{"label":"add","kind":"Declaration","detail":null}"#
        );
    }

    // --------------------------------------------------------------------------------------------
    // Standard libraries
    // --------------------------------------------------------------------------------------------

    const AGENT_URI: &str = "nx://tenant/agent.nx";
    const AGENT_IMPORT: &str = "import \"@nx/agent\"\n";

    fn agent_snapshot(marked: &str, implicit: bool) -> (WorkspaceSnapshot, TextPosition) {
        let (source, position) = position_for(marked, CURSOR);
        let snapshot = snapshot_for(AGENT_URI, &source, 1);
        let snapshot = if implicit {
            snapshot.with_build_context(
                ProgramBuildContext::empty().with_implicit_imports(["@nx/agent"]),
            )
        } else {
            snapshot
        };
        assert_fixture_parses(&snapshot, &source);
        (snapshot, position)
    }

    fn agent_hover(marked: &str, implicit: bool) -> String {
        let (snapshot, position) = agent_snapshot(marked, implicit);
        snapshot
            .hover(&DocumentUri::from(AGENT_URI), position)
            .expect("hover")
            .expect("a hover answer")
            .contents
    }

    fn agent_completions(marked: &str) -> Vec<CompletionItem> {
        let (snapshot, position) = agent_snapshot(marked, false);
        snapshot
            .completions(&DocumentUri::from(AGENT_URI), position)
            .expect("completions")
            .items
    }

    #[test]
    fn standard_math_source_docs_reach_hover_and_completions() {
        for (source, text) in [
            (
                "import \"@nx/math\" as math\nlet root() = { math.si⟨cursor⟩n(0.0) }\n",
                "measured in radians",
            ),
            (
                "import { atan2 } from \"@nx/math\"\nlet root() = { ata⟨cursor⟩n2(0.0, 1.0) }\n",
                "Arguments are ordered y, x",
            ),
            (
                "import \"@nx/math\"\nlet root() = { ro⟨cursor⟩und(-3.5) }\n",
                "ties toward positive infinity",
            ),
            (
                "import \"@nx/math\"\nlet root() = { p⟨cursor⟩i }\n",
                "half a turn in radians",
            ),
            (
                "import \"@nx/math\"\nlet root() = { ta⟨cursor⟩u }\n",
                "a full turn in radians",
            ),
        ] {
            let hover = hover_at(source).expect("documented math hover");
            assert!(hover.contents.contains(text), "{}", hover.contents);
        }
        let (source, position) =
            position_for("import \"@nx/math\"\nlet root() = { s⟨cursor⟩ }\n", CURSOR);
        let uri = "file:///math-docs.nx";
        let snapshot = snapshot_for(uri, &source, 1);
        let completions = snapshot
            .completions(&DocumentUri::from(uri), position)
            .unwrap();
        for (name, text) in [
            ("sin", "measured in radians"),
            ("atan2", "Arguments are ordered y, x"),
            ("round", "ties toward positive infinity"),
            ("pi", "half a turn"),
            ("tau", "a full turn"),
        ] {
            let item = completions
                .items
                .iter()
                .find(|item| item.label == name)
                .expect(name);
            assert!(
                item.documentation
                    .as_deref()
                    .unwrap_or_default()
                    .contains(text),
                "{item:?}"
            );
        }
    }

    #[test]
    fn standard_math_aliased_completion_keeps_source_documentation() {
        let (source, position) = position_for(
            "import \"@nx/math\" as math\nlet root() = { math.si⟨cursor⟩ }\n",
            CURSOR,
        );
        let uri = "file:///aliased-math-docs.nx";
        let snapshot = snapshot_for(uri, &source, 1);
        let completions = snapshot
            .completions(&DocumentUri::from(uri), position)
            .unwrap();
        let item = completions
            .items
            .iter()
            .find(|item| item.label == "math.sin")
            .expect("aliased sin");
        assert!(item
            .documentation
            .as_deref()
            .unwrap_or_default()
            .contains("measured in radians"));
    }

    #[test]
    fn incomplete_external_syntax_has_no_misleading_runtime_or_body_diagnostics() {
        let uri = "file:///typing-external.nx";
        for head in ["external cos(", "external ", "export external cos(x:"] {
            let source = format!("{head}\nlet other() = {{ 1 }}\nlet root() = {{ other() }}\n");
            let snapshot = snapshot_for(uri, &source, 1);
            let documents = snapshot.diagnostics().unwrap();
            assert!(documents
                .iter()
                .any(|document| !document.diagnostics.is_empty()));
            for diagnostic in documents.iter().flat_map(|document| &document.diagnostics) {
                assert!(
                    !diagnostic.message.contains("runtime implementation"),
                    "{diagnostic:?}"
                );
                assert!(
                    !diagnostic.message.contains("cannot have a body"),
                    "{diagnostic:?}"
                );
            }
        }
    }

    #[test]
    fn external_function_hover_and_completion_use_the_source_keyword() {
        for (source, expected) in [
            (
                "import \"@nx/math\"\nlet root() = { si⟨cursor⟩n(0.0) }",
                "external sin(",
            ),
            ("external co⟨cursor⟩s(x:float64):float64", "external cos("),
            (
                "external <Co⟨cursor⟩s x:float64 />:float64",
                "external <Cos",
            ),
            ("let co⟨cursor⟩s(x:float64):float64 = x", "let cos("),
        ] {
            let hover = hover_at(source).expect("function hover");
            assert!(hover.contents.contains(expected), "{}", hover.contents);
        }
        let (source, position) =
            position_for("import \"@nx/math\"\nlet root() = { si⟨cursor⟩ }", CURSOR);
        let uri = "file:///external-keyword.nx";
        let snapshot = snapshot_for(uri, &source, 1);
        let items = snapshot
            .completions(&DocumentUri::from(uri), position)
            .unwrap()
            .items;
        assert!(items
            .iter()
            .find(|item| item.label == "sin")
            .unwrap()
            .detail
            .as_deref()
            .unwrap()
            .starts_with("external "));
    }

    #[test]
    fn hover_describes_standard_math_signature() {
        let hover = hover_at("import \"@nx/math\"\nlet root() = { si⟨cursor⟩n(0.0) }\n")
            .expect("math hover");
        assert!(hover.contents.contains("sin"), "{}", hover.contents);
        assert!(hover.contents.contains("float64"), "{}", hover.contents);
        assert!(hover.contents.contains("@nx/math"), "{}", hover.contents);
    }

    #[test]
    fn hover_describes_an_imported_standard_library_type_with_no_build_context() {
        let contents = agent_hover(
            &format!("{AGENT_IMPORT}let a = <Age⟨cursor⟩nt name=\"support\">Be brief.</Agent>\n"),
            false,
        );
        assert!(
            contents.contains("(standard library @nx/agent)"),
            "got: {contents}"
        );
        assert!(contents.contains("type Agent"), "got: {contents}");
        assert!(
            contents.contains("A reusable definition of an agent"),
            "got: {contents}"
        );
    }

    #[test]
    fn hover_describes_a_field_of_a_standard_library_type() {
        let contents = agent_hover(
            &format!(
                "{AGENT_IMPORT}let a = <Agent name=\"support\" mo⟨cursor⟩del=\"fast\">Be brief.</Agent>\n"
            ),
            false,
        );
        assert!(
            contents.contains("(standard library @nx/agent)"),
            "got: {contents}"
        );
        assert!(
            contents.contains("(property) Agent.model?: string"),
            "got: {contents}"
        );
        assert!(contents.contains("The model to run."), "got: {contents}");
    }

    #[test]
    fn completions_offer_a_standard_library_elements_properties_with_their_documentation() {
        let items = agent_completions(&format!(
            "{AGENT_IMPORT}<Agent name=\"support\" ⟨cursor⟩/>\n"
        ));
        for name in [
            "description",
            "model",
            "documents",
            "tools",
            "limits",
            "instructions",
        ] {
            let item = items
                .iter()
                .find(|item| item.label == name)
                .unwrap_or_else(|| panic!("'{name}' is offered: {items:?}"));
            assert!(item.documentation.is_some(), "'{name}' is documented");
        }

        // A subtype's inherited properties are offered with its own.
        let labels = agent_completions(&format!("{AGENT_IMPORT}<FunctionTool ⟨cursor⟩/>\n"))
            .into_iter()
            .map(|item| item.label)
            .collect::<Vec<_>>();
        for name in ["function", "name", "description"] {
            assert!(labels.contains(&name.to_string()), "got: {labels:?}");
        }
    }

    #[test]
    fn a_standard_library_is_offered_only_where_it_is_in_scope() {
        let labels = |marked: &str| {
            agent_completions(marked)
                .into_iter()
                .map(|item| item.label)
                .collect::<Vec<_>>()
        };
        let without = labels("let a = <⟨cursor⟩Card />\nlet <Card /> = <div />\n");
        for name in ["Agent", "Tool", "Document"] {
            assert!(!without.contains(&name.to_string()), "got: {without:?}");
        }
        let with = labels(&format!(
            "{AGENT_IMPORT}let a = <⟨cursor⟩Card />\nlet <Card /> = <div />\n"
        ));
        for name in ["Agent", "Document"] {
            assert!(with.contains(&name.to_string()), "got: {with:?}");
        }
    }

    #[test]
    fn an_implicit_import_puts_a_standard_library_in_scope() {
        let marked = "let a = <Age⟨cursor⟩nt name=\"support\">Be brief.</Agent>\n";
        let (snapshot, _) = agent_snapshot(marked, true);
        let diagnostics = snapshot.diagnostics().expect("diagnostics");
        assert!(
            diagnostics
                .iter()
                .all(|document| document.diagnostics.is_empty()),
            "{diagnostics:?}"
        );
        let contents = agent_hover(marked, true);
        assert!(
            contents.contains("(standard library @nx/agent)") && contents.contains("type Agent"),
            "got: {contents}"
        );
    }

    #[test]
    fn an_unknown_standard_library_is_reported_at_the_import() {
        let snapshot = snapshot_for(
            AGENT_URI,
            "import \"@nx/automation\"\nlet root() = { 1 }\n",
            1,
        );
        let diagnostics = snapshot.diagnostics().expect("diagnostics");
        let reported = diagnostics
            .iter()
            .flat_map(|document| &document.diagnostics)
            .collect::<Vec<_>>();
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert_eq!(
            reported[0].code.as_deref(),
            Some("unknown-standard-library")
        );
        assert!(reported[0].message.contains("@nx/automation"));
        assert!(reported[0].message.contains("@nx/agent"));
        assert_eq!(reported[0].range.start.line, 0);
    }

    #[test]
    fn hover_preserves_finite_pattern_spelling_through_an_alias() {
        let hover =
            hover_at("type F = float64 where finite && >= 0.0\ntype R = { va⟨cursor⟩lue: F }")
                .expect("hover");
        assert!(
            hover.contents.contains("float64 where finite && >= 0.0"),
            "{}",
            hover.contents
        );
    }

    #[test]
    fn hover_spells_a_constraint_and_follows_an_alias_to_it() {
        let source =
            "type Ratio = float32 where in 0.0..=1.0\ntype Fade = { am⟨cursor⟩ount: Ratio }\n";
        let hover = hover_at(source).expect("hover on amount");
        assert!(
            hover.contents.contains("amount: Ratio"),
            "{}",
            hover.contents
        );
        assert!(
            hover.contents.contains("float32 where in 0.0..=1.0"),
            "{}",
            hover.contents
        );

        let source = "let pick(co⟨cursor⟩unt: int where in 1..=10): int = { count }\n";
        let hover = hover_at(source).expect("hover on count");
        assert!(
            hover.contents.contains("count: int where in 1..=10"),
            "{}",
            hover.contents
        );

        let source = "type Rat⟨cursor⟩io = float32 where in 0.0..=1.0\n";
        let hover = hover_at(source).expect("hover on the alias");
        assert!(
            hover
                .contents
                .contains("type Ratio = float32 where in 0.0..=1.0"),
            "{}",
            hover.contents
        );
    }
}
