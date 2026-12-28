use super::*;
use nx_syntax::parse_str;
use std::path::{Path, PathBuf};
use std::time::Instant;

const URI: &str = "nx://tenant/form.nx";

fn snapshot_for(source: &str) -> WorkspaceSnapshot {
    WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![DocumentInput::new(URI, source).with_version(1)],
    )
    .expect("snapshot")
}

/// The source tree of a single-document snapshot, checked against the token rule.
fn tree_for(source: &str) -> SourceTree {
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .expect("source tree");
    let violations = violations(source, &tree);
    assert!(
        violations.is_empty(),
        "{source}\n{}\n{}",
        violations.join("\n"),
        outline(&tree)
    );
    tree
}

/// The question-flow conformance program: a flow in `main.nx` over a library of question kinds
/// in three modules, every module a document of one snapshot.
fn question_flow() -> (WorkspaceSnapshot, String) {
    let root = repository().join("specs/ir-conformance/question-flow");
    let documents = [
        "main.nx",
        "library/answers.nx",
        "library/questions.nx",
        "library/layout.nx",
    ]
    .into_iter()
    .map(|path| {
        let source = std::fs::read_to_string(root.join(path)).expect("question-flow source");
        DocumentInput::new(format!("nx://flow/{path}"), source).with_version(1)
    })
    .collect();
    let snapshot =
        WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, documents).expect("snapshot");
    let source = std::fs::read_to_string(root.join("main.nx")).expect("main.nx");
    (snapshot, source)
}

const FLOW: &str = "nx://flow/main.nx";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The nodes of `role`, in order.
fn nodes(tree: &SourceTree, role: SourceRole) -> Vec<&SourceNode> {
    tree.nodes.iter().filter(|node| node.role == role).collect()
}

/// The one node of `role` named `name`.
fn named<'t>(tree: &'t SourceTree, role: SourceRole, name: &str) -> &'t SourceNode {
    let found = tree
        .nodes
        .iter()
        .filter(|node| node.role == role && node.name.as_deref() == Some(name))
        .collect::<Vec<_>>();
    assert_eq!(
        found.len(),
        1,
        "one {role:?} named {name}:\n{}",
        outline(tree)
    );
    found[0]
}

/// The one node of `role` whose value is `value`.
fn valued<'t>(tree: &'t SourceTree, role: SourceRole, value: &str) -> &'t SourceNode {
    let found = tree
        .nodes
        .iter()
        .filter(|node| node.role == role && node.value.as_deref() == Some(value))
        .collect::<Vec<_>>();
    assert_eq!(
        found.len(),
        1,
        "one {role:?} valued {value}:\n{}",
        outline(tree)
    );
    found[0]
}

fn keyed<'t>(tree: &'t SourceTree, key: &str) -> &'t SourceNode {
    tree.nodes
        .iter()
        .find(|node| node.key == key)
        .unwrap_or_else(|| panic!("no node keyed {key}:\n{}", outline(tree)))
}

fn declaration<'t>(tree: &'t SourceTree, node: &SourceNode) -> &'t SourceDeclaration {
    let index = node
        .declaration
        .unwrap_or_else(|| panic!("{node:?} refers to no declaration"));
    &tree.declarations[index as usize]
}

fn parent<'t>(tree: &'t SourceTree, node: &SourceNode) -> &'t SourceNode {
    &tree.nodes[node.parent.expect("a parent") as usize]
}

fn children<'t>(tree: &'t SourceTree, node: &SourceNode) -> Vec<&'t SourceNode> {
    let index = tree
        .nodes
        .iter()
        .position(|candidate| std::ptr::eq(candidate, node))
        .expect("a node of the tree") as u32;
    tree.nodes
        .iter()
        .filter(|child| child.parent == Some(index))
        .collect()
}

/// The text a node covers.
fn text<'s>(source: &'s str, node: &SourceNode) -> &'s str {
    &source[node.range.start_byte as usize..node.range.end_byte as usize]
}

/// The tree as indented lines, for failure messages.
fn outline(tree: &SourceTree) -> String {
    let mut lines = Vec::new();
    for node in &tree.nodes {
        let mut depth = 0;
        let mut parent = node.parent;
        while let Some(index) = parent {
            depth += 1;
            parent = tree.nodes[index as usize].parent;
        }
        lines.push(format!(
            "{}{:?} {} name={:?} value={:?} type={:?} decl={:?} flags={:?} [{}..{}]",
            "  ".repeat(depth),
            node.role,
            node.key,
            node.name,
            node.value,
            node.ty,
            node.declaration
                .map(|index| tree.declarations[index as usize].name.clone()),
            node.flags,
            node.range.start_byte,
            node.range.end_byte
        ));
    }
    lines.join("\n")
}

// ---------------------------------------------------------------------------------------------
// The token rule
// ---------------------------------------------------------------------------------------------

/// The punctuation and keywords a node of `role` may own directly. Anything else it owns has to
/// be what it carries.
fn punctuation(role: SourceRole) -> &'static [&'static str] {
    const EXPRESSION: &[&str] = &["{", "}", "(", ")"];
    match role {
        SourceRole::Import => &["import", "from", "as", "{", "}", ","],
        SourceRole::Declaration => &[
            "let",
            "visualizer",
            "type",
            "action",
            "component",
            "abstract",
            "external",
            "export",
            "private",
            "extends",
            "emits",
            "state",
            "=",
            "{",
            "}",
            "<",
            ">",
            "/",
            "(",
            ")",
            ",",
            ":",
            "|",
        ],
        SourceRole::Parameter | SourceRole::StateField | SourceRole::Field => {
            &["content", "?", ":", "=", "{", "}", "(", ")"]
        }
        SourceRole::UnionCase => &["|", "implicit", "{", "}", "(", ")", ","],
        SourceRole::Emit => &["extends", "{", "}"],
        SourceRole::KeyClause => &["key", "{", "}"],
        // A construction by position is an element too, whose values commas separate.
        SourceRole::Element => &["<", ">", "/", ":", "raw", "{", "}", "(", ")", ","],
        SourceRole::Attribute => &["=", "{", "}", "(", ")"],
        SourceRole::Embed => &["@{", "}", "{", "(", ")"],
        SourceRole::Empty => &["{", "}"],
        SourceRole::Spread => &["...", "{", "}"],
        // A parenthesized object's parentheses, `(a ?? b).title`, as an operator owns its
        // operands'.
        SourceRole::Case => &[".", "(", ")"],
        SourceRole::Member => &[".", "?.", "(", ")"],
        SourceRole::Operator | SourceRole::Literal => EXPRESSION,
        SourceRole::Call | SourceRole::Sequence => &["{", "}", "(", ")", ","],
        SourceRole::Condition => &["if", "else", "=>", "{", "}", "(", ")", ","],
        SourceRole::Match => &["if", "is", "else", "=>", "{", "}", "(", ")", ","],
        SourceRole::MatchArm => &["=>", ",", "{", "}", "(", ")"],
        SourceRole::Loop => &["for", "in", "key", ",", "{", "}", "(", ")"],
        SourceRole::Provide => &["provide", "{", "}", "(", ")"],
        // `as` renames an imported name.
        SourceRole::Reference => &["as"],
        SourceRole::TypeReference
        | SourceRole::Units
        | SourceRole::Text
        | SourceRole::Binding
        | SourceRole::Comment
        | SourceRole::DocComment
        | SourceRole::Unparsed => &[],
    }
}

/// Whether `node` carries `token` as its name, its value or its text type.
///
/// <para>A token is carried when it is the name, one of the lexemes of the value, or the text
/// type. A qualified name, as an element's tag, an attribute's name, an emitted action or an
/// imported name's alias may be, carries each of its parts and the dots between them. A node that
/// carries its whole text as its value — a literal, a type, a text run, a comment, an unparsed
/// region — carries every token inside it.</para>
fn carries(node: &SourceNode, token: &str) -> bool {
    let qualified = matches!(
        node.role,
        SourceRole::Element
            | SourceRole::Attribute
            | SourceRole::Reference
            | SourceRole::Emit
            | SourceRole::Declaration
    );
    let names = |text: &str| {
        text == token
            || (qualified
                && (token == "."
                    || text
                        .split(|c: char| c == '.' || c.is_whitespace())
                        .any(|part| part == token)))
    };
    let whole = matches!(
        node.role,
        SourceRole::Literal
            | SourceRole::TypeReference
            | SourceRole::Units
            | SourceRole::Text
            | SourceRole::Comment
            | SourceRole::DocComment
            | SourceRole::Unparsed
    );
    let in_value = node.value.as_deref().is_some_and(|value| {
        if whole {
            value.contains(token)
        } else {
            value.split_whitespace().any(names)
        }
    });
    node.name.as_deref().is_some_and(names) || in_value || node.text_type.as_deref() == Some(token)
}

/// Every way `tree` breaks the rules a source tree keeps: ranges nested, in order and not empty,
/// keys unique, and every token of `source` owned by the smallest node holding it and allowed
/// there.
fn violations(source: &str, tree: &SourceTree) -> Vec<String> {
    let mut violations = Vec::new();
    let line_of = |byte: usize| source[..byte].matches('\n').count() + 1;

    let mut top = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); tree.nodes.len()];
    let mut keys = FxHashSet::default();
    for (index, node) in tree.nodes.iter().enumerate() {
        let (start, end) = (node.range.start_byte, node.range.end_byte);
        if start > end {
            violations.push(format!("node {index} ends before it starts"));
        }
        // A node with nothing in its range stands for something the source does not say.
        if start == end {
            violations.push(format!("node {index} `{}` covers no source", node.key));
        }
        if !keys.insert(node.key.as_str()) {
            violations.push(format!("key `{}` is shared", node.key));
        }
        if index > 0 && tree.nodes[index - 1].range.start_byte > start {
            violations.push(format!("node {index} `{}` is out of order", node.key));
        }
        let siblings = match node.parent {
            Some(parent) if parent as usize >= index => {
                violations.push(format!("node {index} follows its parent"));
                continue;
            }
            Some(parent) => {
                let outer = &tree.nodes[parent as usize].range;
                if start < outer.start_byte || end > outer.end_byte {
                    violations.push(format!("`{}` is outside its parent", node.key));
                }
                &mut children[parent as usize]
            }
            None => &mut top,
        };
        if let Some(&previous) = siblings.last() {
            if tree.nodes[previous].range.end_byte > start {
                violations.push(format!(
                    "`{}` overlaps its sibling `{}`",
                    node.key, tree.nodes[previous].key
                ));
            }
        }
        siblings.push(index);
    }

    let Some(syntax) = parse_str(source, "check.nx").tree else {
        return violations;
    };
    let mut leaves = Vec::new();
    collect_leaves(syntax.root(), &mut leaves);
    for leaf in leaves {
        let (start, end) = (leaf.start_byte(), leaf.end_byte());
        let mut owner = None;
        let mut candidates = &top;
        while let Some(&found) = candidates.iter().find(|&&candidate| {
            let range = &tree.nodes[candidate].range;
            range.start_byte as usize <= start && end <= range.end_byte as usize
        }) {
            owner = Some(found);
            candidates = &children[found];
        }
        let token = leaf.text();
        let Some(owner) = owner else {
            violations.push(format!(
                "line {}: `{token}` belongs to no node",
                line_of(start)
            ));
            continue;
        };
        let node = &tree.nodes[owner];
        // `content` is a keyword the grammar reads as a name, so a keyword may be named.
        let allowed = punctuation(node.role).contains(&token);
        if !allowed && !carries(node, token) {
            violations.push(format!(
                "line {}: `{token}` belongs to {:?} `{}`, which does not say what it is",
                line_of(start),
                node.role,
                node.key
            ));
        }
    }
    violations
}

fn collect_leaves<'t>(node: SyntaxNode<'t>, into: &mut Vec<SyntaxNode<'t>>) {
    if node.raw().child_count() == 0 {
        if node.end_byte() > node.start_byte() {
            into.push(node);
        }
        return;
    }
    for child in node.children_with_tokens() {
        collect_leaves(child, into);
    }
}

// ---------------------------------------------------------------------------------------------
// The answer
// ---------------------------------------------------------------------------------------------

/// Spec: "The tree agrees with hover".
#[test]
fn the_tree_agrees_with_hover() {
    let (snapshot, source) = question_flow();
    let uri = DocumentUri::from(FLOW);
    let tree = snapshot.source_tree(&uri).expect("source tree");
    let element = keyed(&tree, "roleQuestion.value");
    assert_eq!(element.role, SourceRole::Element);
    assert_eq!(element.ty.as_deref(), Some("SingleChoice"));

    let offset = element.range.start_byte as usize + "<Single".len();
    let prefix = &source[..offset];
    let line = prefix.matches('\n').count() as u32;
    let character = prefix[prefix.rfind('\n').map_or(0, |at| at + 1)..]
        .encode_utf16()
        .count() as u32;
    let hover = snapshot
        .hover(&uri, TextPosition::new(line, character))
        .expect("hover")
        .expect("hover at the tag");
    let entry = declaration(&tree, element);
    assert_eq!(entry.name, "SingleChoice");
    assert!(
        hover.contents.contains("SingleChoice"),
        "hover describes {}",
        hover.contents
    );
    assert_eq!(entry.module, "flow/library/questions.nx");
}

/// Spec: "An unknown document".
#[test]
fn an_unknown_document_fails_as_hover_does() {
    let snapshot = snapshot_for("let a = 1");
    let uri = DocumentUri::from("nx://tenant/missing.nx");
    let tree = snapshot.source_tree(&uri).expect_err("unknown document");
    let hover = snapshot
        .hover(&uri, TextPosition::new(0, 0))
        .expect_err("unknown document");
    assert_eq!(tree, hover);
}

#[test]
fn the_answer_round_trips_through_json() {
    let (snapshot, _) = question_flow();
    let tree = snapshot
        .source_tree(&DocumentUri::from(FLOW))
        .expect("source tree");
    let json = serde_json::to_string(&tree).expect("serialize");
    let back: SourceTree = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, tree);
    assert!(json.contains("\"role\":\"matchArm\"") || json.contains("\"role\":\"condition\""));
    assert!(json.contains("\"startByte\""));
}

// ---------------------------------------------------------------------------------------------
// Order, ranges and keys
// ---------------------------------------------------------------------------------------------

/// Spec: "A parent precedes its children".
#[test]
fn a_parent_precedes_its_children() {
    let tree = tree_for(r#"let a = <Card title="Hi" />"#);
    let roles = tree.nodes.iter().map(|node| node.role).collect::<Vec<_>>();
    assert_eq!(
        roles,
        [
            SourceRole::Declaration,
            SourceRole::Element,
            SourceRole::Attribute,
            SourceRole::Literal
        ]
    );
    assert_eq!(tree.nodes[0].parent, None);
    for index in 1..4 {
        assert_eq!(tree.nodes[index].parent, Some(index as u32 - 1));
    }
}

/// Spec: "Ranges count UTF-16 units and bytes".
#[test]
fn ranges_count_utf16_units_and_bytes() {
    let source = "let pair = { \"😀\" 42 }";
    let tree = tree_for(source);
    let literal = valued(&tree, SourceRole::Literal, "42");
    let prefix = &source[..source.find("42").expect("the literal")];
    assert_eq!(literal.range.start_byte as usize, prefix.len());
    assert_eq!(
        literal.range.start.character as usize,
        prefix.encode_utf16().count()
    );
    // The emoji is four bytes and two UTF-16 units.
    assert_eq!(literal.range.start_byte - literal.range.start.character, 2);
}

/// Spec: "An insertion elsewhere does not move a key".
#[test]
fn an_insertion_elsewhere_does_not_move_a_key() {
    let before = tree_for("let a = 1\nlet b = <Card title=\"Hi\" />");
    let after = tree_for("let a = 1\nlet inserted = { 2 3 }\nlet b = <Card title=\"Hi\" />");
    let title = |tree: &SourceTree| named(tree, SourceRole::Attribute, "title").key.clone();
    assert_eq!(title(&before), "b.value.title");
    assert_eq!(title(&before), title(&after));

    // Every node the edit did not touch keeps its key.
    let keys = |tree: &SourceTree| {
        tree.nodes
            .iter()
            .map(|node| (node.key.clone(), node.role))
            .collect::<FxHashSet<_>>()
    };
    let (before, after) = (keys(&before), keys(&after));
    assert!(before.is_subset(&after), "{before:?} ⊄ {after:?}");
}

/// Spec: "Items are keyed by position".
#[test]
fn items_are_keyed_by_position() {
    let (snapshot, _) = question_flow();
    let tree = snapshot
        .source_tree(&DocumentUri::from(FLOW))
        .expect("source tree");
    let choices = keyed(&tree, "roleQuestion.value.choices");
    let items = children(&tree, choices)
        .into_iter()
        .map(|child| child.key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        items,
        [
            "roleQuestion.value.choices[0]",
            "roleQuestion.value.choices[1]",
            "roleQuestion.value.choices[2]",
            "roleQuestion.value.choices[3]"
        ]
    );
}

#[test]
fn no_two_nodes_share_a_key() {
    // Two declarations of one name, as a document mid-edit holds, and comments between items.
    let tree = tree_for("let a = 1\nlet a = 2\n// one\n// two\nlet c = { 1 /* x */ 2 }");
    let keys = tree
        .nodes
        .iter()
        .map(|node| node.key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        [
            "a",
            "a.value",
            "a#2",
            "a#2.value",
            "c:comment[0]",
            "c:comment[1]",
            "c",
            "c.value",
            "c.value[0]",
            "c.value[1]:comment[0]",
            "c.value[1]"
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// Roles
// ---------------------------------------------------------------------------------------------

#[test]
fn an_import_holds_its_path_and_names() {
    let source = "import \"./ui.nx\" as ui\nimport { Button as B, Card } from \"./kit.nx\"";
    let tree = tree_for(source);
    let imports = nodes(&tree, SourceRole::Import);
    assert_eq!(imports.len(), 2);
    assert_eq!(imports[0].name.as_deref(), Some("ui"));
    assert_eq!(imports[0].key, "import \"./ui.nx\"");
    let path = valued(&tree, SourceRole::Literal, "\"./ui.nx\"");
    assert_eq!(path.key, "import \"./ui.nx\".path");
    let button = named(&tree, SourceRole::Reference, "Button");
    assert_eq!(button.value.as_deref(), Some("B"));
    named(&tree, SourceRole::Reference, "Card");
}

#[test]
fn a_declaration_has_its_name_flags_and_entry() {
    let tree = tree_for(
        "/// A card.\nexport type Card = { title:string }\nprivate abstract external component <Base />",
    );
    let card = named(&tree, SourceRole::Declaration, "Card");
    assert_eq!(card.flags, [SourceFlag::Export]);
    let entry = declaration(&tree, card);
    assert_eq!(entry.kind, SourceDeclarationKind::Record);
    assert_eq!(entry.doc.as_deref(), Some("A card."));
    assert_eq!(entry.range, Some(card.range));
    let base = named(&tree, SourceRole::Declaration, "Base");
    assert_eq!(
        base.flags,
        [
            SourceFlag::Private,
            SourceFlag::Abstract,
            SourceFlag::External
        ]
    );
    assert_eq!(
        declaration(&tree, base).kind,
        SourceDeclarationKind::Component
    );
    let doc = &nodes(&tree, SourceRole::DocComment)[0];
    assert_eq!(doc.value.as_deref(), Some("/// A card."));
    assert_eq!(doc.key, "Card:docComment[0]");
}

#[test]
fn members_have_their_roles() {
    let tree = tree_for(
        "type Mode = light | dark { level:int }\n\
         action Saved = { id:string }\n\
         type Card = { title?:string = \"x\" content body:string }\n\
         let f(x:int) = { x }\n\
         component <Counter start:int = 0 emits { Done { total:int } Saved } /> = {\n\
           state { count:int = {start} }\n\
           <div />\n\
         }",
    );
    let title = named(&tree, SourceRole::Field, "title");
    assert_eq!(title.flags, [SourceFlag::Optional]);
    let default = keyed(&tree, "Card.title.default");
    assert_eq!(default.value.as_deref(), Some("\"x\""));
    assert_eq!(
        named(&tree, SourceRole::Field, "body").flags,
        [SourceFlag::Content]
    );
    named(&tree, SourceRole::Field, "id");
    assert_eq!(keyed(&tree, "Mode.dark.level").role, SourceRole::Field);
    assert_eq!(
        named(&tree, SourceRole::UnionCase, "light").key,
        "Mode.light"
    );
    named(&tree, SourceRole::Parameter, "x");
    named(&tree, SourceRole::Parameter, "start");
    let count = named(&tree, SourceRole::StateField, "count");
    assert_eq!(count.key, "Counter.count");
    assert_eq!(
        keyed(&tree, "Counter.count.default").flags,
        [SourceFlag::Braced]
    );
    named(&tree, SourceRole::Emit, "Done");
    assert_eq!(keyed(&tree, "Counter.Done.total").role, SourceRole::Field);
    let saved = named(&tree, SourceRole::Emit, "Saved");
    assert_eq!(
        declaration(&tree, saved).kind,
        SourceDeclarationKind::Action
    );
}

#[test]
fn a_type_reference_is_spelled_in_nx() {
    let tree =
        tree_for("type Card = { title:string }\nlet f(cards: Card+ , n:int?): string = { \"\" }");
    let cards = keyed(&tree, "f.cards.type");
    assert_eq!(cards.role, SourceRole::TypeReference);
    assert_eq!(cards.value.as_deref(), Some("Card+"));
    assert_eq!(declaration(&tree, cards).name, "Card");
    assert_eq!(keyed(&tree, "f.n.type").value.as_deref(), Some("int?"));
    assert_eq!(keyed(&tree, "f.type").value.as_deref(), Some("string"));
}

/// Spec: "An element and its attributes".
#[test]
fn an_element_and_its_attributes() {
    let (snapshot, source) = question_flow();
    let tree = snapshot
        .source_tree(&DocumentUri::from(FLOW))
        .expect("source tree");
    assert!(violations(&source, &tree).is_empty());
    let element = keyed(&tree, "roleQuestion.value");
    assert_eq!(element.name.as_deref(), Some("SingleChoice"));
    assert_eq!(declaration(&tree, element).name, "SingleChoice");
    let attributes = children(&tree, element)
        .into_iter()
        .filter(|child| child.role == SourceRole::Attribute)
        .map(|child| (child.name.clone().unwrap_or_default(), child.flags.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        attributes,
        [
            ("id".to_string(), vec![]),
            ("label".to_string(), vec![]),
            ("layout".to_string(), vec![]),
            ("allowsOther".to_string(), vec![]),
            ("choices".to_string(), vec![SourceFlag::Content]),
        ]
    );
    let id = keyed(&tree, "roleQuestion.value.id.value");
    assert_eq!(
        (id.role, id.value.as_deref()),
        (SourceRole::Literal, Some("\"role\""))
    );
    let chips = keyed(&tree, "roleQuestion.value.layout.value");
    assert_eq!(chips.role, SourceRole::Case);
    assert_eq!(chips.name.as_deref(), Some("chips"));
    assert_eq!(declaration(&tree, chips).name, "ChoiceLayout");
    let allows = keyed(&tree, "roleQuestion.value.allowsOther.value");
    assert_eq!(allows.role, SourceRole::Literal);
    assert_eq!(allows.value.as_deref(), Some("true"));
    assert_eq!(allows.flags, [SourceFlag::Braced]);
}

#[test]
fn an_element_without_a_content_property_holds_its_items() {
    let tree = tree_for("let a = <div><span /><span /></div>");
    let div = named(&tree, SourceRole::Element, "div");
    let items = children(&tree, div)
        .into_iter()
        .map(|child| child.key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(items, ["a.value[0]", "a.value[1]"]);
}

#[test]
fn text_and_embeds_carry_their_text_type() {
    let source = "let a = <Note:markdown>Hello @{name} &amp; bye</Note>\nlet name = \"x\"\n\
                  let b = <p:>Plain <b>bold</b></p>\nlet c = <Code:raw>if x > 1 {</Code>";
    let tree = tree_for(source);
    let note = named(&tree, SourceRole::Element, "Note");
    assert_eq!(note.text_type.as_deref(), Some("markdown"));
    let hello = valued(&tree, SourceRole::Text, "Hello ");
    assert_eq!(hello.text_type.as_deref(), Some("markdown"));
    let embed = &nodes(&tree, SourceRole::Embed)[0];
    assert_eq!(text(source, embed), "@{name}");
    assert_eq!(children(&tree, embed)[0].name.as_deref(), Some("name"));
    valued(&tree, SourceRole::Text, " &amp; bye");
    valued(&tree, SourceRole::Text, "Plain ");
    named(&tree, SourceRole::Element, "b");
    let code = named(&tree, SourceRole::Element, "Code");
    assert_eq!(code.flags, [SourceFlag::Raw]);
    let raw = valued(&tree, SourceRole::Text, "if x > 1 {");
    assert_eq!(raw.flags, [SourceFlag::Raw]);
}

#[test]
fn literals_and_the_empty_value() {
    let tree = tree_for(
        "type Box = { n:float64 }\nlet a = { 1 2.5 \"s\" true () }\nlet b = <Box n=-2.5 />\nlet e = {}",
    );
    for value in ["1", "2.5", "\"s\"", "true", "()"] {
        let literal = valued(&tree, SourceRole::Literal, value);
        assert_eq!(parent(&tree, literal).role, SourceRole::Sequence);
    }
    assert_eq!(
        keyed(&tree, "b.value.n.value").value.as_deref(),
        Some("-2.5")
    );
    assert_eq!(keyed(&tree, "e.value").role, SourceRole::Empty);
}

#[test]
fn cases_bare_and_qualified_name_their_union() {
    let tree = tree_for(
        "type Mode = light | dark\nlet <Panel mode:Mode /> = <div />\n\
         let a = <Panel mode=dark />\nlet b = { Mode.light }",
    );
    let dark = named(&tree, SourceRole::Case, "dark");
    assert_eq!(dark.ty.as_deref(), Some("Mode.dark"));
    assert_eq!(declaration(&tree, dark).kind, SourceDeclarationKind::Union);
    let light = named(&tree, SourceRole::Case, "light");
    assert_eq!(declaration(&tree, light).name, "Mode");
    let union = &children(&tree, light)[0];
    assert_eq!(union.role, SourceRole::Reference);
    assert_eq!(union.key, "b.value.union");
    assert_eq!(declaration(&tree, union).name, "Mode");
    let entry = declaration(&tree, light);
    let cases = entry
        .cases
        .iter()
        .map(|case| case.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(cases, ["light", "dark"]);
}

#[test]
fn a_case_element_refers_to_its_union() {
    let tree = tree_for(
        "type Status =\n  | pending\n  | shipped { carrier:string }\n\
         let a = <Status.shipped carrier=\"x\" />\n\
         type Order = { status:Status }\nlet b = <Order status=<Status.shipped carrier=\"y\" /> />",
    );
    let elements = nodes(&tree, SourceRole::Element)
        .into_iter()
        .filter(|node| node.name.as_deref() == Some("Status.shipped"))
        .collect::<Vec<_>>();
    assert_eq!(elements.len(), 2, "{}", outline(&tree));
    for element in elements {
        let entry = declaration(&tree, element);
        assert_eq!(entry.name, "Status");
        assert_eq!(entry.kind, SourceDeclarationKind::Union);
    }
}

/// Spec: "In a list".
#[test]
fn a_name_in_braces_that_is_a_case_is_a_case() {
    let source = "type Track = auto | fr { value: float64 } units { fr }\n\
                  external component <Grid columns: Track+ />\n\
                  let root(on: boolean) = <Grid columns={auto if on { auto } else { 1fr }} />\n\
                  let plain = <Grid columns=auto />";
    let tree = tree_for(source);
    let plain = keyed(&tree, "plain.value.columns.value");
    for key in [
        "root.body.columns.value[0]",
        "root.body.columns.value[1].then[0]",
    ] {
        let node = keyed(&tree, key);
        assert_eq!(node.role, SourceRole::Case, "{}", outline(&tree));
        assert_eq!(node.name.as_deref(), Some("auto"));
        assert_eq!(declaration(&tree, node), declaration(&tree, plain));
    }
    let tree = tree_for(&format!("let auto = 80\n{source}"));
    let node = keyed(&tree, "root.body.columns.value[0]");
    assert_eq!(node.role, SourceRole::Reference);
    assert_eq!(declaration(&tree, node).name, "auto");
}

#[test]
fn a_tag_that_is_a_value_names_no_declaration() {
    let tree = tree_for(
        "external component <Text label: string />\n\
         type Theme = { button: <function label: string />: Text }\n\
         let a(theme: Theme, Text: <function label: string />: Text) = \
         { <theme.button label=\"a\" /> <Text label=\"b\" /> }\n\
         let b() = <Text label=\"c\" />",
    );
    for (key, name) in [("a.body[0]", "theme.button"), ("a.body[1]", "Text")] {
        let element = keyed(&tree, key);
        assert_eq!(element.name.as_deref(), Some(name));
        assert_eq!(element.declaration, None);
    }
    assert_eq!(declaration(&tree, keyed(&tree, "b.body")).name, "Text");
}

#[test]
fn references_and_members() {
    let tree = tree_for(
        "type Card = { title:string }\nlet card = <Card title=\"x\" />\n\
         let f(c:Card) = { c.title }\nlet g = { card?.title }",
    );
    let member = keyed(&tree, "f.body");
    assert_eq!(member.role, SourceRole::Member);
    assert_eq!(member.name.as_deref(), Some("title"));
    assert_eq!(member.ty.as_deref(), Some("string"));
    let parameter = keyed(&tree, "f.body.object");
    assert_eq!(parameter.role, SourceRole::Reference);
    // A parameter is local: it refers to no declaration.
    assert_eq!(parameter.declaration, None);
    assert_eq!(parameter.ty.as_deref(), Some("Card"));
    let optional = keyed(&tree, "g.value");
    assert_eq!(optional.flags, [SourceFlag::Braced, SourceFlag::Optional]);
    let card = keyed(&tree, "g.value.object");
    assert_eq!(declaration(&tree, card).kind, SourceDeclarationKind::Value);
}

/// Spec: "An operator keeps its token".
#[test]
fn an_operator_keeps_its_token() {
    let tree = tree_for(
        "let f(step:int, role:string) = { if step == 3 && role != \"engineer\" { 1 } else { 2 } }",
    );
    let condition = keyed(&tree, "f.body");
    assert_eq!(condition.role, SourceRole::Condition);
    let test = keyed(&tree, "f.body.test");
    assert_eq!(
        (test.role, test.value.as_deref()),
        (SourceRole::Operator, Some("&&"))
    );
    let operands = children(&tree, test)
        .into_iter()
        .map(|child| (child.role, child.value.clone().unwrap_or_default()))
        .collect::<Vec<_>>();
    assert_eq!(
        operands,
        [
            (SourceRole::Operator, "==".to_string()),
            (SourceRole::Operator, "!=".to_string())
        ]
    );
    keyed(&tree, "f.body.then[0]");
    keyed(&tree, "f.body.else[0]");
}

#[test]
fn prefix_postfix_and_ranges_are_operators() {
    let tree = tree_for("let f(a:int?, b:boolean) = { a? && !b }\nlet r = { 1..=3 }");
    valued(&tree, SourceRole::Operator, "?");
    valued(&tree, SourceRole::Operator, "!");
    valued(&tree, SourceRole::Operator, "..=");
}

#[test]
fn a_call_holds_its_callee_and_arguments() {
    let tree = tree_for("let f(x:int, y:int): int = { x + y }\nlet a = { f(1, (2)) }");
    let call = keyed(&tree, "a.value");
    assert_eq!(call.role, SourceRole::Call);
    assert_eq!(call.ty.as_deref(), Some("int"));
    assert_eq!(keyed(&tree, "a.value.callee").name.as_deref(), Some("f"));
    assert_eq!(keyed(&tree, "a.value.args[0]").value.as_deref(), Some("1"));
    assert_eq!(
        keyed(&tree, "a.value.args[1]").flags,
        [SourceFlag::Parenthesized]
    );
}

#[test]
fn matches_and_condition_lists_have_arms() {
    let tree = tree_for(
        "type Mode = light | dark\n\
         let m(k:Mode) = { if k is { Mode.dark => 1 light => 2 } }\n\
         let n(x:int) = { if x is { 1, 2 => \"low\" else => \"high\" } }\n\
         let l(x:int) = { if { x > 1 => 1 else => 2 } }",
    );
    let matching = keyed(&tree, "m.body");
    assert_eq!(matching.role, SourceRole::Match);
    assert_eq!(keyed(&tree, "m.body.subject").name.as_deref(), Some("k"));
    let dark = keyed(&tree, "m.body.is Mode.dark");
    assert_eq!(dark.role, SourceRole::MatchArm);
    assert_eq!(
        keyed(&tree, "m.body.is Mode.dark.pattern[0]").role,
        SourceRole::Case
    );
    assert_eq!(
        keyed(&tree, "m.body.is Mode.dark[0]").value.as_deref(),
        Some("1")
    );
    keyed(&tree, "m.body.is light");
    keyed(&tree, "n.body.is 1, 2.pattern[1]");
    keyed(&tree, "n.body.else[0]");
    let arm = keyed(&tree, "l.body.when x > 1");
    assert_eq!(arm.role, SourceRole::MatchArm);
    assert_eq!(parent(&tree, arm).role, SourceRole::Condition);
    keyed(&tree, "l.body.when x > 1.test");
}

#[test]
fn a_loop_holds_its_bindings_iterable_and_body() {
    let tree = tree_for("let xs = { 1 2 }\nlet a = { for x, i in xs { x } }");
    let looped = keyed(&tree, "a.value");
    assert_eq!(looped.role, SourceRole::Loop);
    assert_eq!(keyed(&tree, "a.value.x").role, SourceRole::Binding);
    assert_eq!(keyed(&tree, "a.value.i").role, SourceRole::Binding);
    assert_eq!(keyed(&tree, "a.value.in").name.as_deref(), Some("xs"));
    assert_eq!(keyed(&tree, "a.value[0]").name.as_deref(), Some("x"));
}

/// Spec: "A loop's written key".
#[test]
fn a_loop_holds_its_written_key_between_iterable_and_body() {
    let source = "type Member = { email: string }\n\
        let <MemberRow member: Member /> = <p />\n\
        let f(members: Member+) = { for m in members key m.email { <MemberRow member={m} /> } }";
    let tree = tree_for(source);
    let looped = keyed(&tree, "f.body");
    assert_eq!(looped.role, SourceRole::Loop);
    let key = keyed(&tree, "f.body.$key");
    assert_eq!(key.role, SourceRole::Member);
    assert_eq!(key.name.as_deref(), Some("email"));
    let object = children(&tree, key);
    assert_eq!(object.len(), 1);
    assert_eq!(object[0].role, SourceRole::Reference);
    assert_eq!(object[0].name.as_deref(), Some("m"));
    let order = children(&tree, looped)
        .into_iter()
        .map(|child| child.key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(order, ["f.body.m", "f.body.in", "f.body.$key", "f.body[0]"]);
}

#[test]
fn a_loop_without_a_key_has_no_key_slot() {
    let tree = tree_for("let xs = { 1 2 }\nlet a = { for x in xs { x } }");
    assert!(tree.nodes.iter().all(|node| !node.key.contains("$key")));
}

/// Spec: "A key clause".
#[test]
fn a_key_clause_refers_to_its_fields_by_position() {
    let source = "type Member = { key { workspace email } email: string workspace: string }";
    let tree = tree_for(source);
    let clause = keyed(&tree, "Member.$key");
    assert_eq!(clause.role, SourceRole::KeyClause);
    assert_eq!(text(source, clause), "key { workspace email }");
    let fields = children(&tree, clause);
    let spelled = fields
        .iter()
        .map(|field| (field.key.as_str(), field.role, field.name.as_deref()))
        .collect::<Vec<_>>();
    assert_eq!(
        spelled,
        [
            ("Member.$key[0]", SourceRole::Reference, Some("workspace")),
            ("Member.$key[1]", SourceRole::Reference, Some("email")),
        ]
    );
    for field in fields {
        assert_eq!(declaration(&tree, field).name, "Member");
    }
}

#[test]
fn an_inherited_key_field_refers_to_the_base_that_declares_it() {
    let source =
        "type Entity = { id: string }\ntype Member extends Entity = { key id name: string }";
    let tree = tree_for(source);
    let field = keyed(&tree, "Member.$key[0]");
    assert_eq!(field.name.as_deref(), Some("id"));
    assert_eq!(declaration(&tree, field).name, "Entity");
}

/// Spec: "A record keyed by a field named key".
#[test]
fn a_record_keyed_by_a_field_named_key_shares_no_key() {
    let tree = tree_for("type Pair = { key key key: string value: int }");
    assert_eq!(keyed(&tree, "Pair.$key").role, SourceRole::KeyClause);
    assert_eq!(keyed(&tree, "Pair.$key[0]").name.as_deref(), Some("key"));
    assert_eq!(keyed(&tree, "Pair.key").role, SourceRole::Field);
    assert!(tree.nodes.iter().all(|node| !node.key.contains('#')));
}

#[test]
fn a_provide_block_holds_its_overrides_and_body() {
    let tree = tree_for(
        "environment locale: string = \"en-US\"\nlet a() = { provide env.locale=\"fr-FR\" { env.locale } }",
    );
    let provided = keyed(&tree, "a.body");
    assert_eq!(provided.role, SourceRole::Provide);
    let locale = keyed(&tree, "a.body.env.locale");
    assert_eq!(locale.role, SourceRole::Attribute);
    assert_eq!(locale.name.as_deref(), Some("env.locale"));
    assert_eq!(keyed(&tree, "a.body[0]").role, SourceRole::Member);
}

/// Spec: an element's `env.` attributes are reported as its attributes.
#[test]
fn an_elements_env_attributes_are_its_attributes() {
    let tree = tree_for(
        "environment space: int = 4\nlet <Box gap:int /> = <div />\nlet a() = <Box env.space=8 gap=2 />",
    );
    let space = keyed(&tree, "a.body.env.space");
    assert_eq!(space.role, SourceRole::Attribute);
    assert_eq!(space.name.as_deref(), Some("env.space"));
    assert_eq!(keyed(&tree, "a.body.gap").role, SourceRole::Attribute);
}

#[test]
fn property_conditions_choose_attributes() {
    let tree = tree_for(
        "type Mode = light | dark\nlet <Panel mode:Mode /> = <div />\n\
         let f(on:boolean) = <Panel if on { mode=light } else { mode=dark } />",
    );
    let condition = keyed(&tree, "f.body.if[0]");
    assert_eq!(condition.role, SourceRole::Condition);
    assert_eq!(
        keyed(&tree, "f.body.if[0].then.mode").role,
        SourceRole::Attribute
    );
    assert_eq!(
        keyed(&tree, "f.body.if[0].else.mode").role,
        SourceRole::Attribute
    );
}

/// Spec: "A handler attribute".
#[test]
fn a_handler_attribute() {
    let tree = tree_for(
        "component <Button emits { Tapped {} } />\n\
         component <Counter emits { Done {} } /> = {\n\
           state { count:int = 0 }\n\
           <Button onTapped=<State.Update count={count + 1} /> />\n\
         }",
    );
    let handler = named(&tree, SourceRole::Attribute, "onTapped");
    assert_eq!(handler.flags, [SourceFlag::Handler]);
    let update = named(&tree, SourceRole::Element, "State.Update");
    assert_eq!(update.flags, [SourceFlag::StateUpdate]);
    assert_eq!(
        update.parent,
        keyed(&tree, "Counter.body.onTapped").parent.map(|_| {
            tree.nodes
                .iter()
                .position(|node| node.key == "Counter.body.onTapped")
                .unwrap() as u32
        })
    );
    let count = keyed(&tree, "Counter.body.onTapped.value.count.value.left");
    assert_eq!(count.name.as_deref(), Some("count"));
    assert_eq!(count.declaration, None);
}

#[test]
fn a_handler_of_a_library_component() {
    let (snapshot, _) = question_flow();
    let tree = snapshot
        .source_tree(&DocumentUri::from(FLOW))
        .expect("source tree");
    let step = keyed(&tree, "Flow.body.children[1].then[0]");
    assert_eq!(declaration(&tree, step).module, "flow/library/layout.nx");
    let handler = keyed(&tree, "Flow.body.children[1].then[0].onTextAnswered");
    assert_eq!(handler.flags, [SourceFlag::Handler]);
    let update = keyed(&tree, "Flow.body.children[1].then[0].onTextAnswered.value");
    assert_eq!(update.flags, [SourceFlag::StateUpdate]);
    // `action` names the handled action, a local binding of the handler.
    let action = keyed(
        &tree,
        "Flow.body.children[1].then[0].onTextAnswered.value.name.value.object.object",
    );
    assert_eq!(action.name.as_deref(), Some("action"));
    assert_eq!(action.declaration, None);
}

/// Spec: "Comments are nodes".
#[test]
fn comments_are_nodes() {
    let tree = tree_for("// The answer.\nlet a = 42 /* inline */\n<!-- markup -->");
    let comment = valued(&tree, SourceRole::Comment, "// The answer.");
    assert_eq!(comment.parent, None);
    assert_eq!(comment.key, "a:comment[0]");
    valued(&tree, SourceRole::Comment, "/* inline */");
    valued(&tree, SourceRole::Comment, "<!-- markup -->");
}

/// Spec: "A document that does not parse".
#[test]
fn a_document_that_does_not_parse() {
    let source = "let a = 1\n%%% not nx\nlet b = 2";
    let tree = tree_for(source);
    named(&tree, SourceRole::Declaration, "a");
    let unparsed = &nodes(&tree, SourceRole::Unparsed)[0];
    assert!(text(source, unparsed).contains("%%% not nx"));
    assert_eq!(unparsed.value.as_deref(), Some(text(source, unparsed)));
}

/// A name before a member's name is read as a modifier, and only `content` is one; anything else,
/// as a stray word mid-edit is, did not parse as part of the member.
#[test]
fn a_stray_modifier_is_unparsed() {
    let tree = tree_for("action Completed = { respondentring answered:int }");
    let answered = named(&tree, SourceRole::Field, "answered");
    assert!(answered.flags.is_empty());
    let stray = valued(&tree, SourceRole::Unparsed, "respondentring");
    assert_eq!(parent(&tree, stray).key, "Completed.answered");
}

/// An occurrence suffix belongs on a type, as in `T=int?`; on a case, which validation and the
/// checker reject, it is unparsed.
#[test]
fn a_suffix_on_a_case_is_unparsed() {
    let tree = tree_for(
        "type Mode = light | dark\nlet <Panel mode:Mode /> = <div />\nlet a = <Panel mode=dark? />",
    );
    let dark = named(&tree, SourceRole::Case, "dark");
    let suffix = valued(&tree, SourceRole::Unparsed, "?");
    assert_eq!(parent(&tree, suffix).key, dark.key);
}

/// Braces that hold only a region that did not parse are not `{}`: they are part of the region,
/// which takes the value's place.
#[test]
fn braces_around_an_unparsed_region_are_not_empty() {
    let tree = tree_for("type M = a | b\nlet f(k:M) = { if k is { @ => 1 } }");
    assert!(
        nodes(&tree, SourceRole::Empty).is_empty(),
        "{}",
        outline(&tree)
    );
    let unparsed = &nodes(&tree, SourceRole::Unparsed)[0];
    assert_eq!(unparsed.value.as_deref(), Some("{ if k is { @ => 1 } }"));
    assert_eq!(parent(&tree, unparsed).name.as_deref(), Some("f"));
}

/// The braces and parentheses around a member access's object belong to a node whatever the object
/// is, though a member access lists no braces: braces around a region that did not parse are part
/// of that region.
#[test]
fn a_wrapped_object_of_a_member_access_is_covered() {
    let tree = tree_for("let b = 1\nlet c = { {b}.title }\nlet d = { { @ }?.title }");
    let unparsed = nodes(&tree, SourceRole::Unparsed);
    let values = unparsed
        .iter()
        .map(|node| (node.value.as_deref(), parent(&tree, node).role))
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        [
            (Some("{b}"), SourceRole::Member),
            (Some("{ @ }"), SourceRole::Member)
        ]
    );
    let tree = tree_for("type Mode = light | dark\nlet a = { (1 + 2).x }\nlet b = { (Mode).dark }");
    assert_eq!(
        keyed(&tree, "a.value.object").flags,
        [SourceFlag::Parenthesized]
    );
    assert_eq!(keyed(&tree, "b.value").role, SourceRole::Case);
}

/// A pattern that is only a region that did not parse is that region, and `{}` holds the comments
/// inside it; either way the arm's children stay in order.
#[test]
fn a_pattern_that_did_not_parse_is_unparsed() {
    let tree = tree_for(
        "type Mode = light | dark\nlet <Panel title:string /> = <div />\n\
         let f(k:Mode) = <Panel if k is { light => { title=\"a\" } } />",
    );
    assert!(
        nodes(&tree, SourceRole::Empty).is_empty(),
        "{}",
        outline(&tree)
    );
    let unparsed = valued(&tree, SourceRole::Unparsed, "title=\"a\" ");
    assert_eq!(parent(&tree, unparsed).role, SourceRole::MatchArm);

    let tree = tree_for("let f(x:string?) = { if x is { { /* none */ } => 1 else => 2 } }");
    let comment = valued(&tree, SourceRole::Comment, "/* none */");
    assert_eq!(parent(&tree, comment).role, SourceRole::Empty);
}

/// A name, a value or a type the parser invents to recover is not in the source, so no node
/// stands for it.
#[test]
fn what_the_parser_invented_has_no_node() {
    for source in [
        "let b = <Card title= />",
        "let c = { 1 + }",
        "type UserId = ",
        "type Q = { a:int }\ncomponent <Integer extends Q max?: />",
        "let f(x:int) = { if x is { Mode. => 1 else => 2 } }",
        "let f(x:int) = { if x is { => 1 else => 2 } }",
        "let f(x:int) = { x. }",
        "let a = <Card ={1} />",
        "import \"./a.nx\"\nimport ",
        "import { , Card } from \"./ui.nx\"",
        "type M = a | ",
        "component <C emits {  } />",
        "type Note = { content body:string }\nlet a = <Note:markdown></Note>",
    ] {
        let tree = tree_for(source);
        for node in &tree.nodes {
            assert!(
                node.range.start_byte < node.range.end_byte && node.name.as_deref() != Some(""),
                "{source}\n{}",
                outline(&tree)
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The declaration table
// ---------------------------------------------------------------------------------------------

/// Spec: "A library type is described".
#[test]
fn a_library_type_is_described() {
    let (snapshot, _) = question_flow();
    let tree = snapshot
        .source_tree(&DocumentUri::from(FLOW))
        .expect("source tree");
    let entry = declaration(&tree, keyed(&tree, "roleQuestion.value"));
    assert_eq!(entry.module, "flow/library/questions.nx");
    assert_eq!(entry.range, None);
    let properties = entry
        .properties
        .iter()
        .map(|property| property.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        properties,
        [
            "id",
            "label",
            "help",
            "required",
            "requiredMessage",
            "allowsOther",
            "layout",
            "choices"
        ]
    );
    let property = |name: &str| {
        entry
            .properties
            .iter()
            .find(|property| property.name == name)
            .expect("property")
    };
    assert_eq!(property("required").default.as_deref(), Some("true"));
    assert!(property("required").flags.contains(&SourceFlag::Inherited));
    assert_eq!(
        property("help").flags,
        [SourceFlag::Optional, SourceFlag::Inherited]
    );
    assert_eq!(property("choices").flags, [SourceFlag::Content]);
    assert_eq!(property("choices").ty, "Choice+");
    assert_eq!(
        property("layout").default.as_deref(),
        Some("ChoiceLayout.list")
    );
    let bases = entry
        .bases
        .iter()
        .map(|base| tree.declarations[*base as usize].name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(bases, ["Question", "Node"]);
}

/// Spec: "A reference leads to its value".
#[test]
fn a_reference_leads_to_its_value() {
    let (snapshot, _) = question_flow();
    let tree = snapshot
        .source_tree(&DocumentUri::from(FLOW))
        .expect("source tree");
    let reference = tree
        .nodes
        .iter()
        .find(|node| {
            node.role == SourceRole::Reference && node.name.as_deref() == Some("teamSizeQuestion")
        })
        .expect("a reference to teamSizeQuestion");
    let entry = declaration(&tree, reference);
    assert_eq!(entry.name, "teamSizeQuestion");
    assert_eq!(entry.kind, SourceDeclarationKind::Value);
    let element = keyed(&tree, "teamSizeQuestion.value");
    assert_eq!(element.name.as_deref(), Some("Integer"));
    assert_eq!(entry.value_range.as_ref(), Some(&element.range));
    assert_eq!(entry.ty.as_deref(), Some("Integer"));
}

#[test]
fn a_component_lists_its_state_and_an_alias_its_type() {
    let tree = tree_for(
        "type Count = int\ncomponent <Counter\n  /// Where it starts.\n  start:Count = 0\n/> = {\n\
           state { count:int = {start} }\n  <div />\n}\nlet c = <Counter start=1 />",
    );
    let counter = declaration(&tree, named(&tree, SourceRole::Element, "Counter"));
    assert_eq!(counter.properties[0].name, "start");
    assert_eq!(counter.properties[0].ty, "Count");
    assert_eq!(counter.properties[0].default.as_deref(), Some("0"));
    assert_eq!(
        counter.properties[0].doc.as_deref(),
        Some("Where it starts.")
    );
    assert_eq!(counter.state[0].name, "count");
    // A default is the value as written, inside any braces around it.
    assert_eq!(counter.state[0].default.as_deref(), Some("start"));
    let alias = declaration(&tree, keyed(&tree, "Counter.start.type"));
    assert_eq!(alias.kind, SourceDeclarationKind::Alias);
    assert_eq!(alias.ty.as_deref(), Some("int"));
}

#[test]
fn a_standard_library_declaration_is_described() {
    let tree = tree_for(
        "import \"@nx/agent\"\nlet a = <Agent name=\"support\">Be brief.</Agent>\n\
         let lookup(): string = { \"x\" }\nlet t = <FunctionTool function={lookup} />",
    );
    let agent = declaration(&tree, named(&tree, SourceRole::Element, "Agent"));
    assert_eq!(agent.module, "@nx/agent/agent.nx");
    assert_eq!(agent.kind, SourceDeclarationKind::Record);
    // An entry from another module has no range in this document.
    assert_eq!(agent.range, None);
    assert!(
        agent
            .doc
            .as_deref()
            .is_some_and(|doc| doc.starts_with("A reusable definition of an agent")),
        "{:?}",
        agent.doc
    );
    let property = |entry: &SourceDeclaration, name: &str| {
        entry
            .properties
            .iter()
            .find(|property| property.name == name)
            .unwrap_or_else(|| panic!("{name} in {:?}", entry.properties))
            .clone()
    };
    assert_eq!(property(agent, "name").ty, "string");
    assert_eq!(property(agent, "model").flags, [SourceFlag::Optional]);
    assert_eq!(property(agent, "instructions").flags, [SourceFlag::Content]);
    assert!(property(agent, "instructions").doc.is_some());
    assert_eq!(
        named(&tree, SourceRole::Attribute, "instructions").flags,
        [SourceFlag::Content]
    );

    // A library declaration's bases are library entries too, and its inherited properties come
    // first.
    let tool = declaration(&tree, named(&tree, SourceRole::Element, "FunctionTool"));
    let bases = tool
        .bases
        .iter()
        .map(|base| &tree.declarations[*base as usize])
        .collect::<Vec<_>>();
    assert_eq!(bases.len(), 1);
    assert_eq!(
        (
            bases[0].name.as_str(),
            bases[0].module.as_str(),
            bases[0].range
        ),
        ("Tool", "@nx/agent/agent.nx", None)
    );
    let properties = tool
        .properties
        .iter()
        .map(|property| property.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(properties, ["name", "description", "function"]);
    assert_eq!(
        property(tool, "name").flags,
        [SourceFlag::Optional, SourceFlag::Inherited]
    );
}

/// Spec: "The type of an overridden value".
#[test]
fn a_value_with_units_says_what_an_unlisted_place_expects() {
    let tree = tree_for(
        "type Radius = float64 where >= 0.0 units { px }\n\
         type Opacity = float64 optional units { %=0.01 }\n\
         type Scale = { md: Radius = 4px }\n\
         environment radius: Scale = <Scale />\n\
         environment dim: Opacity = 1\n\
         environment gap: Radius = 14px\n\
         type Card = { pad: Radius  inner: Scale  steps?: Radius+  count: int = 1 }\n\
         component <Box content?: object* /> = { content }\n\
         let base = <Card pad=1px inner=<Scale md=2px /> />\n\
         let box = <Box env.radius.md=3px env.dim=50% />\n\
         let zero = <Box env.radius.md=0 />\n\
         let provided() = {provide env.radius.md=-5px { <Box /> }}\n\
         let update = <env.Update radius.md=6px gap=13px />\n\
         let part = <Card.Update pad=7px />\n\
         let changed = {base with { pad=9px  steps={10px 11px}  count=12  inner.md=8px }}\n\
         let read = {base with { pad={base.pad} }}\n",
    );
    let place = |value: &str| {
        let node = tree
            .nodes
            .iter()
            .find(|node| node.value.as_deref() == Some(value) && node.role == SourceRole::Literal);
        node.unwrap_or_else(|| panic!("{value}\n{}", outline(&tree)))
            .place
            .clone()
    };
    let radius = SourcePlace {
        ty: "float64 where >= 0.0".to_string(),
        bounds: Some(SourceBounds {
            min: Some(SourceNumber(0.0)),
            ..SourceBounds::default()
        }),
        units: vec![SourceUnit {
            name: "px".to_string(),
            factor: SourceNumber(1.0),
        }],
        units_optional: None,
    };
    for value in ["3px", "0", "-5px", "6px", "8px", "9px", "13px"] {
        assert_eq!(place(value), Some(radius.clone()), "{value}");
    }
    let steps = keyed(&tree, "changed.value.steps.value");
    assert_eq!(steps.place, Some(radius.clone()), "the items of a list");
    let read = keyed(&tree, "read.value.pad.value");
    assert_eq!(read.place, Some(radius), "a value read by name");
    let dim = place("50%").expect("50%");
    assert_eq!((dim.bounds, dim.units_optional), (None, Some(true)));
    // A declared property says so itself, and a type without units has nothing to say.
    for value in ["1px", "2px", "4px", "7px", "10px", "12"] {
        assert_eq!(place(value), None, "{value}");
    }
}

/// Spec: "Suffixed literals and units are described".
#[test]
fn numbers_with_units() {
    let tree = tree_for(
        "import { Duration, Opacity } from \"@nx/design\"\n\
         import \"@nx/color\" as c\n\
         type Length = | auto | px { value: float64 where >= 0.0 } units { px  in=96 }\n\
         type Brief = Duration where <= 500.0\n\
         type Fade = { time: Duration  steps?: Brief+  opacity: Opacity = 25%  width: Length }\n\
         let fade = <Fade time=1.5s steps={0.1s 20ms} width=2in />\n\
         let bright: c.Color = {c.oklch(70%, 50%, 0.5turn)}\n\
         let broken: Duration = 5px\n",
    );
    let unit = |name: &str, factor: f64| SourceUnit {
        name: name.to_string(),
        factor: SourceNumber(factor),
    };
    let literal = |value: &str| valued(&tree, SourceRole::Literal, value);

    let time = literal("1.5s");
    assert_eq!(time.suffix.as_deref(), Some("s"));
    assert_eq!(time.factor, Some(SourceNumber(1000.0)));
    assert_eq!(time.ty.as_deref(), Some("float64 where finite && >= 0.0"));
    assert_eq!((&time.name, time.declaration), (&None, None));
    assert_eq!(literal("20ms").factor, Some(SourceNumber(1.0)));
    assert_eq!(literal("25%").factor, Some(SourceNumber(0.01)));
    assert_eq!(literal("50%").factor, Some(SourceNumber(0.004)));

    let width = literal("2in");
    assert_eq!(width.name.as_deref(), Some("px"));
    assert_eq!(width.factor, Some(SourceNumber(96.0)));
    let length = declaration(&tree, width);
    assert_eq!(length.name, "Length");
    assert_eq!(length.cases[1].units, [unit("px", 1.0), unit("in", 96.0)]);

    // A suffix that means nothing at its site is still read.
    let broken = literal("5px");
    assert_eq!(
        (broken.suffix.as_deref(), broken.factor),
        (Some("px"), None)
    );

    let time = [unit("ms", 1.0), unit("s", 1000.0)];
    let fade = entry(&tree, "Fade");
    for (name, units) in [
        ("time", &time[..]),
        ("steps", &time),
        ("opacity", &[unit("%", 0.01)]),
        ("width", &[]),
    ] {
        let property = fade.properties.iter().find(|field| field.name == name);
        let property = property.expect(name);
        assert_eq!(property.units, units, "{name}");
        // The library's `Opacity` takes a plain number too.
        let optional = (name == "opacity").then_some(true);
        assert_eq!(property.units_optional, optional, "{name}");
    }
    assert_eq!(entry(&tree, "Brief").units, time);
    assert_eq!(entry(&tree, "broken").units, time);

    assert_eq!(
        keyed(&tree, "Length.px.$units").value.as_deref(),
        Some("units { px  in=96 }")
    );
    assert_eq!(
        nodes(&tree, SourceRole::Call)[0].color.as_deref(),
        Some(nx_value::color::swatch(
            nx_value::color::read(
                &nx_value::color::make_in(
                    nx_value::color::Space::from_case("oklch").expect("space"),
                    [0.7, 0.2, 180.0, 1.0]
                )
                .expect("color")
            )
            .expect("color")
        ))
        .as_deref()
    );
}

/// Spec: "Implicit cases are described".
#[test]
fn values_read_as_an_implicit_case() {
    let tree = tree_for(
        "import { Duration } from \"@nx/design\"\n\
         type Length =\n  | auto\n  | implicit px { value: float64 where >= 0.0 } units { px  in=96 }\n  \
         | percent { value: float64 } units { % }\n\
         type Insets = | implicit all { size: Length } | sides { x: Length  y: Length }\n\
         type Timed = { after: Duration }\n\
         type Hide extends Timed = | never | implicit later\n\
         type Card = { width: Length  padding: Insets  gaps: Length+  hide: Hide = never }\n\
         let size = 12\n\
         let card = <Card width=120 padding=20px gaps={1 50%} hide=1.5s />\n\
         let other = <Card width={size * 2} padding={<Length.px value=7 />} gaps={size} />\n",
    );
    let literal = |value: &str| valued(&tree, SourceRole::Literal, value);
    let read = |node: &SourceNode| {
        let case = node.implicit_case.as_ref()?;
        let union = &tree.declarations[case.declaration.expect("the union is listed") as usize];
        Some(format!("{}.{}", union.name, case.name))
    };

    let width = literal("120");
    assert_eq!(read(width).as_deref(), Some("Length.px"));
    assert_eq!((&width.name, width.declaration), (&None, None));
    assert_eq!(read(literal("1")).as_deref(), Some("Length.px"));
    // One that a suffix selects a case for is that case, and not the implicit one.
    assert_eq!(literal("50%").name.as_deref(), Some("percent"));
    assert_eq!(read(literal("50%")), None);

    // Its suffix keeps what it means at the field of the implicit case.
    let padding = literal("20px");
    assert_eq!(read(padding).as_deref(), Some("Insets.all"));
    assert_eq!(padding.name.as_deref(), Some("px"));
    assert_eq!(declaration(&tree, padding).name, "Length");
    let hide = literal("1.5s");
    assert_eq!(read(hide).as_deref(), Some("Hide.later"));
    assert_eq!(hide.factor, Some(SourceNumber(1000.0)));

    let cases = nodes(&tree, SourceRole::UnionCase).into_iter();
    let flagged = cases.filter(|case| case.flags == [SourceFlag::Implicit]);
    assert_eq!(
        flagged.map(|case| case.key.as_str()).collect::<Vec<_>>(),
        ["Length.px", "Insets.all", "Hide.later"]
    );

    // Each union says which case is implicit, with the field, and what types it.
    let implicit = |union: &str| {
        let cases = &entry(&tree, union).cases;
        let mut fields = cases.iter().filter_map(|case| case.implicit.as_ref());
        let field = fields.next().expect("an implicit case").clone();
        assert!(fields.next().is_none(), "{union} has one implicit case");
        field
    };
    assert_eq!(implicit("Length").name, "value");
    assert_eq!(
        implicit("Length").bounds.expect("bounds").min,
        Some(SourceNumber(0.0))
    );
    assert_eq!(implicit("Insets").ty, "Length");
    let after = implicit("Hide");
    assert_eq!(
        (after.name.as_str(), after.ty.as_str()),
        ("after", "Duration")
    );
    assert_eq!(after.units.len(), 2);

    // Nothing but what is written has a node.
    let names = |role| {
        nodes(&tree, role)
            .into_iter()
            .filter_map(|node| node.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(SourceRole::Element), ["Card", "Card", "Length.px"]);
    assert_eq!(names(SourceRole::Case), ["never"]);
    assert_eq!(nodes(&tree, SourceRole::Loop).len(), 0);
}

// ---------------------------------------------------------------------------------------------
// Coverage over the repository
// ---------------------------------------------------------------------------------------------

/// Spec: "Coverage over the repository" and "A forgotten construct fails the test".
#[test]
fn every_token_of_every_nx_file_belongs_to_a_node() {
    let root = repository().canonicalize().expect("repository root");
    let mut files = Vec::new();
    collect_nx_files(&root, &mut files);
    files.sort();
    assert!(files.len() > 50, "found only {} .nx files", files.len());

    let mut failures = Vec::new();
    for file in &files {
        let relative = file.strip_prefix(&root).expect("under the root");
        let source = std::fs::read_to_string(file).expect("readable .nx file");
        let uri = format!("nx://repo/{}", relative.display());
        let snapshot = WorkspaceSnapshot::from_documents(
            Option::<PathBuf>::None,
            vec![DocumentInput::new(uri.as_str(), source.as_str())],
        )
        .expect("snapshot");
        let tree = snapshot
            .source_tree(&DocumentUri::from(uri.as_str()))
            .expect("source tree");
        for violation in violations(&source, &tree) {
            failures.push(format!("{}: {violation}", relative.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "{} violations in {} files:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

/// Spec: "A document that does not parse", for documents mid-edit. The repository's files parse,
/// so the test above sees no error region; this one checks the same rules on deterministic edits of
/// a few of them, each cut short or with a token deleted.
#[test]
fn every_token_of_an_edited_nx_file_belongs_to_a_node() {
    let files = [
        "specs/ir-conformance/question-flow/library/questions.nx",
        "examples/nx/component.nx",
        "examples/nx/types.nx",
    ];
    let mut failures = Vec::new();
    let mut count = 0;
    for file in files {
        let source = std::fs::read_to_string(repository().join(file)).expect("readable .nx file");
        for (edit, edited) in edits(&source) {
            count += 1;
            let tree = snapshot_for(&edited)
                .source_tree(&DocumentUri::from(URI))
                .expect("source tree");
            for violation in violations(&edited, &tree) {
                failures.push(format!("{file} with {edit}: {violation}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} violations in {count} edits:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Edits of `source` as a document mid-edit holds them: every eleventh token deleted, and the
/// source cut short before every forty-first. Deleting a token leaves a name, a value or a
/// separator out, and a cut leaves a construct unclosed.
fn edits(source: &str) -> Vec<(String, String)> {
    let syntax = parse_str(source, "edited.nx").tree.expect("a syntax tree");
    let mut tokens = Vec::new();
    collect_leaves(syntax.root(), &mut tokens);
    let mut edits = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let (start, end) = (token.start_byte(), token.end_byte());
        if index % 41 == 0 {
            edits.push((
                format!("a cut at byte {start}"),
                source[..start].to_string(),
            ));
        }
        if index % 11 == 0 {
            let edited = format!("{}{}", &source[..start], &source[end..]);
            edits.push((
                format!("`{}` at byte {start} deleted", token.text()),
                edited,
            ));
        }
    }
    edits
}

fn collect_nx_files(directory: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            let skipped = name.starts_with('.')
                || matches!(
                    name.as_str(),
                    "node_modules" | "target" | "dist" | "bin" | "obj"
                );
            if !skipped {
                collect_nx_files(&path, into);
            }
        } else if name.ends_with(".nx") {
            into.push(path);
        }
    }
}

/// Task 2.2: the size and time of the answer for a program of the size a host runs. Run in
/// release to compare with the budget:
/// `cargo test -p nx-language-service --release --lib measure_question_flow -- --nocapture`.
#[test]
fn measure_question_flow_source_tree() {
    let (snapshot, _) = question_flow();
    let uri = DocumentUri::from(FLOW);
    let started = Instant::now();
    let tree = snapshot.source_tree(&uri).expect("source tree");
    let cold = started.elapsed();
    let started = Instant::now();
    let again = snapshot.source_tree(&uri).expect("source tree");
    let warm = started.elapsed();
    assert_eq!(tree, again);
    let json = serde_json::to_string(&tree).expect("serialize");
    println!(
        "question-flow main.nx source tree: {} nodes, {} declarations, {} bytes of JSON; \
         {:.1} ms with the workspace analysis, {:.1} ms after it",
        tree.nodes.len(),
        tree.declarations.len(),
        json.len(),
        cold.as_secs_f64() * 1000.0,
        warm.as_secs_f64() * 1000.0
    );
}

// ---------------------------------------------------------------------------------------------
// Visualizer declarations
// ---------------------------------------------------------------------------------------------

/// A survey library with visualizers, and a document that constructs one of its kinds.
const SURVEY: &str = r#"import "@nx/visualizer"

export type ImageUrl = string
export type Color = string
export type Choice = { value:string label:string imageUrl?:ImageUrl tint?:Color }

export abstract component <Question id:string label:string help?:string required:boolean = true />
export component <SingleChoice extends Question allowsOther:boolean = false
  content choices:Choice+ /> = { <Panel /> }
export component <MultiChoice extends Question /> = { <Panel /> }

visualizer Color = <ValueVisualizer format=color />
visualizer Choice = <ElementVisualizer title=label id=value idPosition=end icon="circle-dot" />
visualizer Question = <ElementVisualizer title=label id=id icon="list-checks">
  <PropertyVisualizer property=help format=id />
</ElementVisualizer>
visualizer SingleChoice = <ElementVisualizer icon="list">
  <PropertyVisualizer property=allowsOther />
</ElementVisualizer>
"#;

const SURVEY_FORM: &str = r#"import "./survey.nx"

let root() = {
  <SingleChoice id="role" label="Your role">
    <Choice value="eng" label="Engineer" />
  </SingleChoice>
}
"#;

const SURVEY_URI: &str = "nx://tenant/survey.nx";

fn survey_snapshot(extra: &[(&str, &str)]) -> WorkspaceSnapshot {
    let mut documents = vec![
        DocumentInput::new(SURVEY_URI, SURVEY).with_version(1),
        DocumentInput::new(URI, SURVEY_FORM).with_version(1),
    ];
    for (uri, source) in extra {
        documents.push(DocumentInput::new(*uri, *source).with_version(1));
    }
    WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, documents).expect("snapshot")
}

fn with_visualizers(snapshot: &WorkspaceSnapshot, modules: &[&str]) -> SourceTree {
    snapshot
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers {
                    include_unreferenced_declarations: false,
                    modules: modules.iter().map(|module| module.to_string()).collect(),
                }),
                ..SourceTreeOptions::default()
            },
        )
        .expect("source tree")
}

fn entry<'t>(tree: &'t SourceTree, name: &str) -> &'t SourceDeclaration {
    tree.declarations
        .iter()
        .find(|declaration| declaration.name == name)
        .unwrap_or_else(|| panic!("no entry for {name}: {:#?}", tree.declarations))
}

fn visualizer<'t>(tree: &'t SourceTree, name: &str) -> &'t SourceVisualizer {
    entry(tree, name)
        .visualizer
        .as_ref()
        .unwrap_or_else(|| panic!("{name} has no visualizer: {:#?}", entry(tree, name)))
}

fn property_names(visualizer: &SourceVisualizer) -> Vec<&str> {
    visualizer
        .properties
        .iter()
        .map(|property| property.name.as_str())
        .collect()
}

fn format_of<'t>(visualizer: &'t SourceVisualizer, property: &str) -> Option<&'t str> {
    visualizer
        .properties
        .iter()
        .find(|candidate| candidate.name == property)
        .unwrap_or_else(|| panic!("no property {property}"))
        .format
        .as_deref()
}

#[test]
fn a_visualizer_declaration_is_a_declaration_node() {
    let source = "import \"@nx/visualizer\"\ntype Choice = { label:string }\nvisualizer Choice = <ElementVisualizer title=label />\n";
    let tree = tree_for(source);
    let visualizer = keyed(&tree, "visualizer Choice");
    assert_eq!(visualizer.role, SourceRole::Declaration);
    assert_eq!(visualizer.name.as_deref(), Some("Choice"));
    assert!(
        visualizer.flags.contains(&SourceFlag::Visualizer),
        "{visualizer:?}"
    );
    assert_eq!(declaration(&tree, visualizer).name, "Choice");
    let element = named(&tree, SourceRole::Element, "ElementVisualizer");
    assert_eq!(declaration(&tree, element).name, "ElementVisualizer");
    let title = named(&tree, SourceRole::Attribute, "title");
    let label = named(&tree, SourceRole::Case, "label");
    assert_eq!(parent(&tree, label), title);
    assert_eq!(declaration(&tree, label).name, "Choice.Property");
}

#[test]
fn a_question_with_visualizers() {
    let tree = with_visualizers(&survey_snapshot(&[]), &[]);
    assert!(tree.missing_visualizer_modules.is_empty());
    let single = visualizer(&tree, "SingleChoice");
    // The title and id come from the base, and its own icon wins over the base's.
    assert_eq!(single.title.as_deref(), Some("label"));
    assert_eq!(single.id.as_deref(), Some("id"));
    assert_eq!(single.id_position.as_deref(), Some("start"));
    assert_eq!(single.icon.as_deref(), Some("list"));
    // The later visualizer's property visualizers first, then the base's, then the rest in
    // declaration order, every property once.
    assert_eq!(
        property_names(single),
        ["allowsOther", "help", "id", "label", "required", "choices"]
    );
    assert_eq!(format_of(single, "help"), Some("id"));
    assert_eq!(format_of(single, "allowsOther"), None);
}

#[test]
fn an_id_reads_where_its_position_puts_it() {
    let source = r#"import "@nx/visualizer"
type Step = { id:string title:string }
type Choice = { value:string label:string }
type Note = { text:string }
visualizer Step = <ElementVisualizer id=id />
visualizer Choice = <ElementVisualizer id=value idPosition=end />
visualizer Note = <ElementVisualizer idPosition=end />
let items = { <Step id="a" title="A" /> <Choice value="b" label="B" /> <Note text="c" /> }
"#;
    let tree = snapshot_for(source)
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers::default()),
                ..SourceTreeOptions::default()
            },
        )
        .expect("source tree");
    // Without `idPosition`, an id reads at the start.
    let step = visualizer(&tree, "Step");
    assert_eq!(step.id.as_deref(), Some("id"));
    assert_eq!(step.id_position.as_deref(), Some("start"));
    let choice = visualizer(&tree, "Choice");
    assert_eq!(choice.id.as_deref(), Some("value"));
    assert_eq!(choice.id_position.as_deref(), Some("end"));
    // A position with no id places nothing, so it is left out.
    let note = visualizer(&tree, "Note");
    assert_eq!(note.id, None);
    assert_eq!(note.id_position, None);
}

#[test]
fn inline_reaches_the_tree_as_written() {
    let source = r#"import "@nx/visualizer"
type Size = { width:int height:int }
type Spot = { x:int y:int }
type Plain = { a:int }
visualizer Size = <ElementVisualizer inline=true />
visualizer Spot = <ElementVisualizer inline=false />
let items = { <Size width=1 height=2 /> <Spot x=1 y=2 /> <Plain a=1 /> }
"#;
    let tree = snapshot_for(source)
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers::default()),
                ..SourceTreeOptions::default()
            },
        )
        .expect("source tree");
    assert_eq!(visualizer(&tree, "Size").inline, Some(true));
    assert_eq!(visualizer(&tree, "Spot").inline, Some(false));
    // Unset, a viewer decides by the value's size.
    assert_eq!(
        tree.declarations
            .iter()
            .find(|declaration| declaration.name == "Plain")
            .and_then(|declaration| declaration.visualizer.as_ref())
            .and_then(|visualizer| visualizer.inline),
        None
    );
}

#[test]
fn collapsed_is_inherited_and_overridden() {
    let source = r#"import "@nx/visualizer"
type Step = { id:string }
type Question extends Step = { title:string }
type Notice extends Step = { text:string }
type Plain = { a:int }
visualizer Step = <ElementVisualizer collapsed=true />
visualizer Question = <ElementVisualizer title=title />
visualizer Notice = <ElementVisualizer collapsed=false />
visualizer Plain = <ElementVisualizer />
let items = { <Question id="q" title="Q" /> <Notice id="n" text="N" /> <Plain a=1 /> }
"#;
    let tree = snapshot_for(source)
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers::default()),
                ..SourceTreeOptions::default()
            },
        )
        .expect("source tree");
    assert_eq!(visualizer(&tree, "Question").collapsed, Some(true));
    assert_eq!(visualizer(&tree, "Notice").collapsed, Some(false));
    assert_eq!(
        tree.declarations
            .iter()
            .find(|declaration| declaration.name == "Plain")
            .and_then(|declaration| declaration.visualizer.as_ref())
            .and_then(|visualizer| visualizer.collapsed),
        None
    );
}

#[test]
fn an_icon_is_inherited_through_extends() {
    let tree = with_visualizers(&survey_snapshot(&[]), &[]);
    assert_eq!(
        visualizer(&tree, "Question").icon.as_deref(),
        Some("list-checks")
    );
    // MultiChoice has no visualizer of its own, so it takes its base's.
    let form = r#"import "./survey.nx"
let root() = { <MultiChoice id="b" label="Pick" /> }
"#;
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new(SURVEY_URI, SURVEY).with_version(1),
            DocumentInput::new(URI, form).with_version(1),
        ],
    )
    .expect("snapshot");
    let tree = with_visualizers(&snapshot, &[]);
    let multi = visualizer(&tree, "MultiChoice");
    assert_eq!(multi.icon.as_deref(), Some("list-checks"));
    assert_eq!(multi.title.as_deref(), Some("label"));
}

#[test]
fn an_alias_formats_every_property_that_uses_it() {
    let tree = with_visualizers(&survey_snapshot(&[]), &[]);
    let choice = visualizer(&tree, "Choice");
    assert_eq!(format_of(choice, "tint"), Some("color"));
    assert_eq!(format_of(choice, "imageUrl"), None);
    // The alias comes along, though no node of the form names it.
    assert!(!tree.nodes.iter().any(|node| node
        .declaration
        .is_some_and(|at| tree.declarations[at as usize].name == "Color")));
    assert_eq!(visualizer(&tree, "Color").format.as_deref(), Some("color"));
}

#[test]
fn an_alias_formats_a_property_of_an_element_function() {
    // An element function's properties read as a component's: a string typed by an alias with a
    // visualizer takes its format, as a component's does.
    let form = r##"import "./survey.nx"
let <Glow tint:Color size:int /> = <Choice value="a" label="A" tint={tint} />
let root() = { <Glow tint="#EC4899" size=3 /> }
"##;
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new(SURVEY_URI, SURVEY).with_version(1),
            DocumentInput::new(URI, form).with_version(1),
        ],
    )
    .expect("snapshot");
    let tree = with_visualizers(&snapshot, &[]);
    let glow = visualizer(&tree, "Glow");
    assert_eq!(format_of(glow, "tint"), Some("color"));
    assert_eq!(format_of(glow, "size"), None);
}
#[test]
fn a_union_takes_a_union_visualizer() {
    let source = r#"import "@nx/visualizer"
type Size = small | large
visualizer Size = <ElementVisualizer />
"#;
    let snapshot = snapshot_for(source);
    let report = snapshot.diagnostics().expect("diagnostics");
    assert!(
        report
            .iter()
            .flat_map(|document| &document.diagnostics)
            .any(|diagnostic| diagnostic.code.as_deref() == Some("visualizer-record-mismatch")),
        "{report:#?}"
    );
}

#[test]
fn without_the_option_nothing_changes() {
    let snapshot = survey_snapshot(&[]);
    let tree = snapshot
        .source_tree(&DocumentUri::from(URI))
        .expect("source tree");
    assert!(tree
        .declarations
        .iter()
        .all(|declaration| declaration.visualizer.is_none()));
    assert!(!serde_json::to_string(&tree)
        .expect("serialize")
        .contains("\"visualizer\""));
}

#[test]
fn a_host_module_overrides_and_merges_property_visualizers() {
    let host = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer SingleChoice = <ElementVisualizer icon="list-todo" />
visualizer Question = <ElementVisualizer><PropertyVisualizer property=label format=id /></ElementVisualizer>
visualizer Choice = <ElementVisualizer>
  <PropertyVisualizer property=imageUrl format=id />
  <PropertyVisualizer property=tint format=id />
</ElementVisualizer>
"#;
    let snapshot = survey_snapshot(&[("nx://tenant/host.nx", host)]);
    let tree = with_visualizers(&snapshot, &["tenant/host.nx"]);
    assert!(tree.missing_visualizer_modules.is_empty());
    let single = visualizer(&tree, "SingleChoice");
    assert_eq!(single.icon.as_deref(), Some("list-todo"));
    // The host adds a property visualizer; the library's stays.
    assert_eq!(format_of(single, "label"), Some("id"));
    assert_eq!(format_of(single, "help"), Some("id"));
    let choice = visualizer(&tree, "Choice");
    assert_eq!(format_of(choice, "imageUrl"), Some("id"));
    // A property visualizer's format wins over the `color` its alias gives.
    assert_eq!(format_of(choice, "tint"), Some("id"));
}

#[test]
fn a_visualizer_declaration_with_an_error_does_not_apply() {
    let host = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer SingleChoice = <ElementVisualizer icon="host" title=lable />
visualizer Choice = <ElementVisualizer idPosition="start"><PropertyVisualizer property="value" format="id" /></ElementVisualizer>
"#;
    let snapshot = survey_snapshot(&[("nx://tenant/host.nx", host)]);
    let tree = with_visualizers(&snapshot, &["tenant/host.nx"]);
    // The misspelled host visualizer for SingleChoice contributes nothing, its icon included.
    assert_eq!(
        visualizer(&tree, "SingleChoice").icon.as_deref(),
        Some("list")
    );
    // A quoted position and format are type errors, so the library's end position still holds.
    let choice = visualizer(&tree, "Choice");
    assert_eq!(choice.id_position.as_deref(), Some("end"));
    assert_eq!(format_of(choice, "value"), None);
}

#[test]
fn two_property_visualizers_of_one_property_in_one_visualizer_merge() {
    let host = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer Choice = <ElementVisualizer>
  <PropertyVisualizer property=label format=id />
  <PropertyVisualizer property=label />
</ElementVisualizer>
"#;
    let snapshot = survey_snapshot(&[("nx://tenant/host.nx", host)]);
    let tree = with_visualizers(&snapshot, &["tenant/host.nx"]);
    let choice = visualizer(&tree, "Choice");
    assert_eq!(format_of(choice, "label"), Some("id"));
    assert_eq!(
        property_names(choice)
            .iter()
            .filter(|name| **name == "label")
            .count(),
        1
    );
}

#[test]
fn a_missing_host_module_is_listed() {
    let tree = with_visualizers(&survey_snapshot(&[]), &["nowhere.nx"]);
    assert_eq!(tree.missing_visualizer_modules, ["nowhere.nx"]);
    assert_eq!(
        visualizer(&tree, "SingleChoice").icon.as_deref(),
        Some("list")
    );
}

#[test]
fn an_unloaded_modules_visualizers_do_not_apply() {
    let stray = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer SingleChoice = <ElementVisualizer icon="stray" />
"#;
    let tree = with_visualizers(&survey_snapshot(&[("nx://tenant/stray.nx", stray)]), &[]);
    assert_eq!(
        visualizer(&tree, "SingleChoice").icon.as_deref(),
        Some("list")
    );
}

#[test]
fn duplicate_program_visualizers_apply_neither() {
    let a = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer Choice = <ElementVisualizer icon="a" />
export let a = 1
"#;
    let b = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer Choice = <ElementVisualizer icon="b" />
export let b = 1
"#;
    let form = format!("import \"./a.nx\"\nimport \"./b.nx\"\n{SURVEY_FORM}");
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new(SURVEY_URI, SURVEY).with_version(1),
            DocumentInput::new("nx://tenant/a.nx", a).with_version(1),
            DocumentInput::new("nx://tenant/b.nx", b).with_version(1),
            DocumentInput::new(URI, form.as_str()).with_version(1),
        ],
    )
    .expect("snapshot");
    let tree = with_visualizers(&snapshot, &[]);
    assert_eq!(
        visualizer(&tree, "Choice").icon.as_deref(),
        Some("circle-dot")
    );
    let report = snapshot.diagnostics().expect("diagnostics");
    let form_diagnostics = report
        .iter()
        .find(|document| document.uri.as_str() == URI)
        .expect("form diagnostics");
    assert!(
        form_diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_deref() == Some("duplicate-visualizer")),
        "{form_diagnostics:#?}"
    );
}

#[test]
fn the_second_of_two_visualizers_in_one_module_does_not_apply_when_the_first_has_errors() {
    let host = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer Choice = <ElementVisualizer icon="one" title=lable />
visualizer Choice = <ElementVisualizer icon="two" />
"#;
    let snapshot = survey_snapshot(&[("nx://tenant/host.nx", host)]);
    let tree = with_visualizers(&snapshot, &["tenant/host.nx"]);
    assert_eq!(
        visualizer(&tree, "Choice").icon.as_deref(),
        Some("circle-dot")
    );
}

#[test]
fn a_duplicate_with_errors_still_conflicts() {
    let a = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer Choice = <ElementVisualizer icon="a" title=lable />
export let a = 1
"#;
    let b = r#"import "@nx/visualizer"
import "./survey.nx"
visualizer Choice = <ElementVisualizer icon="b" />
export let b = 1
"#;
    let form = format!("import \"./a.nx\"\nimport \"./b.nx\"\n{SURVEY_FORM}");
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new(SURVEY_URI, SURVEY).with_version(1),
            DocumentInput::new("nx://tenant/a.nx", a).with_version(1),
            DocumentInput::new("nx://tenant/b.nx", b).with_version(1),
            DocumentInput::new(URI, form.as_str()).with_version(1),
        ],
    )
    .expect("snapshot");
    let tree = with_visualizers(&snapshot, &[]);
    assert_eq!(
        visualizer(&tree, "Choice").icon.as_deref(),
        Some("circle-dot")
    );
    let report = snapshot.diagnostics().expect("diagnostics");
    let form_diagnostics = report
        .iter()
        .find(|document| document.uri.as_str() == URI)
        .expect("form diagnostics");
    assert!(
        form_diagnostics
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.as_deref() == Some("duplicate-visualizer")),
        "{form_diagnostics:#?}"
    );
}

#[test]
fn visualizers_round_trip_through_json() {
    let tree = with_visualizers(&survey_snapshot(&[]), &[]);
    let json = serde_json::to_string(&tree).expect("serialize");
    let back: SourceTree = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, tree);
}

// ---------------------------------------------------------------------------------------------
// Editor hints
// ---------------------------------------------------------------------------------------------

/// A card library whose spacing alias has a range and choices, and a document that constructs a
/// card.
const CARDS: &str = r#"import "@nx/visualizer"

export type Spacing = int
export type Size = small | medium | large
export type Card = { title:string padding:Spacing = 8 gap?:Spacing size:Size = medium body?:string }

visualizer Spacing = <ValueVisualizer editor=field min=0 max=64>
  <ValueChoice value=4 label="xs" />
  <ValueChoice value=8 label="sm" />
  <ValueChoice value=16 label="md" />
</ValueVisualizer>
visualizer Card = <ElementVisualizer>
  <PropertyVisualizer property=gap max=32>
    <ValueChoice value=2 label="hair" />
  </PropertyVisualizer>
  <PropertyVisualizer property=title editor=field placeholder="Title">
    <ValueChoice value="Hi" />
    <ValueChoice value=3 />
  </PropertyVisualizer>
  <PropertyVisualizer property=size editor=dropdown />
  <PropertyVisualizer property=body multiline=true />
</ElementVisualizer>
"#;

fn cards_tree() -> SourceTree {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new("nx://tenant/cards.nx", CARDS).with_version(1),
            DocumentInput::new(
                URI,
                "import \"./cards.nx\"\n\nlet card = <Card title=\"Hi\" />\n",
            )
            .with_version(1),
        ],
    )
    .expect("snapshot");
    with_visualizers(&snapshot, &[])
}

fn editor_of<'t>(
    visualizer: &'t SourceVisualizer,
    property: &str,
) -> Option<&'t SourceEditorHints> {
    visualizer
        .properties
        .iter()
        .find(|candidate| candidate.name == property)
        .unwrap_or_else(|| panic!("no property {property}"))
        .editor
        .as_ref()
}

fn number_choice(text: &str, label: Option<&str>) -> SourceChoice {
    SourceChoice {
        value: SourceEditValue::Number {
            text: text.to_string(),
        },
        label: label.map(str::to_string),
    }
}

#[test]
fn an_aliass_hints_and_choices_reach_every_property_it_types() {
    let tree = cards_tree();
    let card = visualizer(&tree, "Card");
    let padding = editor_of(card, "padding").expect("padding's hints");
    assert_eq!(padding.kind.as_deref(), Some("field"));
    assert_eq!(padding.min, Some(SourceNumber(0.0)));
    assert_eq!(padding.max, Some(SourceNumber(64.0)));
    assert_eq!(
        padding.choices,
        vec![
            number_choice("4", Some("xs")),
            number_choice("8", Some("sm")),
            number_choice("16", Some("md")),
        ]
    );
    // The alias carries its own hints.
    let spacing = visualizer(&tree, "Spacing")
        .editor
        .as_ref()
        .expect("Spacing's hints");
    assert_eq!(spacing, padding);
}

#[test]
fn a_property_visualizer_overrides_one_hint_and_replaces_the_choices() {
    let tree = cards_tree();
    let gap = editor_of(visualizer(&tree, "Card"), "gap").expect("gap's hints");
    assert_eq!(gap.kind.as_deref(), Some("field"));
    assert_eq!(gap.min, Some(SourceNumber(0.0)));
    assert_eq!(gap.max, Some(SourceNumber(32.0)));
    assert_eq!(gap.choices, vec![number_choice("2", Some("hair"))]);
}

#[test]
fn a_mismatched_hint_is_left_out() {
    let tree = cards_tree();
    let card = visualizer(&tree, "Card");
    let title = editor_of(card, "title").expect("title's hints");
    assert_eq!(title.kind, None);
    assert_eq!(title.placeholder.as_deref(), Some("Title"));
    assert_eq!(
        title.choices,
        vec![SourceChoice {
            value: SourceEditValue::String {
                value: "Hi".to_string()
            },
            label: None,
        }]
    );
    assert_eq!(
        editor_of(card, "size").and_then(|hints| hints.kind.as_deref()),
        Some("dropdown")
    );
    assert_eq!(
        editor_of(card, "body").and_then(|hints| hints.multiline),
        Some(true)
    );
}

/// A library whose choices take every path: spellings, a mismatched set, an alias chain and
/// inheritance.
const CHOICES: &str = r#"import "@nx/visualizer"

export type Spacing = int
export type Gap = Spacing
export type Ratio = float64
export abstract type Base = { pad:Spacing = 8 }
export type Panel extends Base = {
  big:int = 0
  ratio:Ratio = 1
  gap:Gap = 4
  tight:Spacing = 2
}

visualizer Spacing = <ValueVisualizer>
  <ValueChoice value=4 label="xs" />
  <ValueChoice value=8 label="sm" />
</ValueVisualizer>
visualizer Ratio = <ValueVisualizer>
  <ValueChoice value=-2.5 />
  <ValueChoice value=0.1 />
</ValueVisualizer>
visualizer Base = <ElementVisualizer>
  <PropertyVisualizer property=pad>
    <ValueChoice value=6 label="base" />
  </PropertyVisualizer>
</ElementVisualizer>
visualizer Panel = <ElementVisualizer>
  <PropertyVisualizer property=big>
    <ValueChoice value=9007199254740993 />
    <ValueChoice value=-4 />
    <ValueChoice value=0x10 />
    <ValueChoice value=2.5 />
  </PropertyVisualizer>
  <PropertyVisualizer property=tight>
    <ValueChoice value="wide" />
  </PropertyVisualizer>
</ElementVisualizer>
"#;

fn choices_tree() -> SourceTree {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new("nx://tenant/choices.nx", CHOICES).with_version(1),
            DocumentInput::new(URI, "import \"./choices.nx\"\n\nlet panel = <Panel />\n")
                .with_version(1),
        ],
    )
    .expect("snapshot");
    with_visualizers(&snapshot, &[])
}

fn choice_texts(visualizer: &SourceVisualizer, property: &str) -> Vec<String> {
    editor_of(visualizer, property)
        .map(|hints| {
            hints
                .choices
                .iter()
                .map(|choice| match &choice.value {
                    SourceEditValue::Number { text } => text.clone(),
                    SourceEditValue::String { value } => format!("{value:?}"),
                    other => format!("{other:?}"),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn choices_keep_their_literals_and_a_whole_number_takes_no_fraction() {
    let tree = choices_tree();
    let panel = visualizer(&tree, "Panel");
    assert_eq!(
        choice_texts(panel, "big"),
        vec!["9007199254740993", "-4", "16"],
        "every digit, a sign, and a hex literal as its value; 2.5 is left out of an int"
    );
    assert_eq!(choice_texts(panel, "ratio"), vec!["-2.5", "0.1"]);
}

#[test]
fn choices_that_all_mismatch_leave_the_types_choices() {
    let tree = choices_tree();
    assert_eq!(
        choice_texts(visualizer(&tree, "Panel"), "tight"),
        vec!["4", "8"]
    );
}

#[test]
fn choices_reach_through_an_alias_chain_and_inheritance() {
    let tree = choices_tree();
    let panel = visualizer(&tree, "Panel");
    assert_eq!(choice_texts(panel, "gap"), vec!["4", "8"], "Gap = Spacing");
    assert_eq!(
        choice_texts(panel, "pad"),
        vec!["6"],
        "Base's property visualizer, inherited"
    );
}

#[test]
fn hints_round_trip_through_json() {
    let tree = cards_tree();
    let json = serde_json::to_string(&tree).expect("json");
    assert!(json.contains(r#""editor":{"kind":"field","min":0.0,"max":64.0,"choices":[{"value":{"kind":"number","text":"4"},"label":"xs"},{"value":{"kind":"number","text":"8"},"label":"sm"},{"value":{"kind":"number","text":"16"},"label":"md"}]}"#), "{json}");
    assert!(
        json.contains(r#""choices":[{"value":{"kind":"string","value":"Hi"}}]"#),
        "{json}"
    );
    let back: SourceTree = serde_json::from_str(&json).expect("back");
    assert_eq!(back, tree);
}

#[test]
fn the_types_of_unwritten_properties_are_listed() {
    let tree = cards_tree();
    let declaration = |name: &str| {
        tree.declarations
            .iter()
            .find(|candidate| candidate.name == name)
            .unwrap_or_else(|| panic!("{name} is listed"))
    };
    // The card writes only `title`, and a reader can still edit `size` with its cases.
    let size = declaration("Size");
    assert_eq!(
        size.cases
            .iter()
            .map(|case| case.name.as_str())
            .collect::<Vec<_>>(),
        vec!["small", "medium", "large"]
    );
    assert_eq!(declaration("Spacing").ty.as_deref(), Some("int"));
}

#[test]
fn a_union_cases_property_types_are_listed() {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new(
                "nx://tenant/extras.nx",
                "export type Strength = mild | bold\nexport type Shots = int\nexport type Extra = none | syrup { flavor:string strength:Strength = mild shots:Shots = 1 }\n",
            )
            .with_version(1),
            DocumentInput::new(
                URI,
                "import \"./extras.nx\"\n\nlet promo = <Extra.syrup flavor=\"mocha\" />\n",
            )
            .with_version(1),
        ],
    )
    .expect("snapshot");
    let tree = with_visualizers(&snapshot, &[]);
    let names: Vec<&str> = tree
        .declarations
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert!(names.contains(&"Strength"), "{names:?}");
    assert!(names.contains(&"Shots"), "{names:?}");
}

#[test]
fn an_aliass_chain_is_listed_to_its_end() {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![DocumentInput::new(
            URI,
            "type Mode = light | dark\ntype Theme = Mode\ntype Panel = { theme:Theme = light }\n\nlet panel = <Panel />\n",
        )
        .with_version(1)],
    )
    .expect("snapshot");
    let tree = with_visualizers(&snapshot, &[]);
    let names: Vec<&str> = tree
        .declarations
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert!(names.contains(&"Theme"), "{names:?}");
    assert!(names.contains(&"Mode"), "{names:?}");
}

fn hinted_tree(library: &str) -> SourceTree {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new("nx://tenant/hinted.nx", library).with_version(1),
            DocumentInput::new(URI, "import \"./hinted.nx\"\n\nlet box = <Box />\n")
                .with_version(1),
        ],
    )
    .expect("snapshot");
    with_visualizers(&snapshot, &[])
}

#[test]
fn a_mismatched_property_hint_leaves_the_aliass_in_force() {
    let tree = hinted_tree(
        r#"import "@nx/visualizer"

export type Width = int
export type Box = { width:Width = 1 }

visualizer Width = <ValueVisualizer editor=field min=0 max=10 />
visualizer Box = <ElementVisualizer>
  <PropertyVisualizer property=width editor=dropdown />
</ElementVisualizer>
"#,
    );
    let width = editor_of(visualizer(&tree, "Box"), "width").expect("width's hints");
    assert_eq!(width.kind.as_deref(), Some("field"));
    assert_eq!(width.max, Some(SourceNumber(10.0)));
}

#[test]
fn a_derived_visualizers_mismatched_hints_leave_its_bases_in_force() {
    let tree = hinted_tree(
        r#"import "@nx/visualizer"

export abstract type Base = { width:int = 1 }
export type Box extends Base = { tag?:string }

visualizer Base = <ElementVisualizer>
  <PropertyVisualizer property=width editor=field max=10>
    <ValueChoice value=4 />
    <ValueChoice value=8 />
  </PropertyVisualizer>
</ElementVisualizer>
visualizer Box = <ElementVisualizer>
  <PropertyVisualizer property=width editor=dropdown placeholder="Wide">
    <ValueChoice value="x" />
  </PropertyVisualizer>
</ElementVisualizer>
"#,
    );
    let box_ = visualizer(&tree, "Box");
    let width = editor_of(box_, "width").expect("width's hints");
    assert_eq!(
        width.kind.as_deref(),
        Some("field"),
        "Base's editor, not dropdown"
    );
    assert_eq!(width.max, Some(SourceNumber(10.0)));
    assert_eq!(width.placeholder, None, "a string's hint fits no int");
    assert_eq!(
        choice_texts(box_, "width"),
        vec!["4", "8"],
        "Base's choices, not \"x\""
    );
}

#[test]
fn an_empty_range_is_left_out() {
    let tree = hinted_tree(
        r#"import "@nx/visualizer"

export type Width = int
export type Box = { width:Width = 1 }

visualizer Width = <ValueVisualizer min=10 max=0 step=2 />
"#,
    );
    let width = editor_of(visualizer(&tree, "Box"), "width").expect("width's hints");
    assert_eq!((width.min, width.max), (None, None));
    assert_eq!(width.step, Some(SourceNumber(2.0)));
}

/// The `editor-hint-range` warnings of the library `hinted_tree` loads, each with the text it
/// marks.
fn merged_range_warnings_of(library: &str) -> Vec<(String, String)> {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new("nx://tenant/hinted.nx", library).with_version(1),
            DocumentInput::new(URI, "import \"./hinted.nx\"\n\nlet box = <Box />\n")
                .with_version(1),
        ],
    )
    .expect("snapshot");
    let report = snapshot.diagnostic_report().expect("diagnostics");
    report
        .documents
        .iter()
        .flat_map(|document| document.diagnostics.iter())
        .filter(|diagnostic| diagnostic.code.as_deref() == Some("editor-hint-range"))
        .map(|diagnostic| {
            let range = diagnostic.range;
            (
                library[range.start_byte as usize..range.end_byte as usize].to_string(),
                diagnostic.message.clone(),
            )
        })
        .collect()
}

#[test]
fn a_range_only_merging_empties_warns_where_it_is_written() {
    let warnings = merged_range_warnings_of(
        r#"import "@nx/visualizer"

export type Spacing = int
export type Box = { padding:Spacing = 8 gap:Spacing = 4 }

visualizer Spacing = <ValueVisualizer min=0 max=64 />
visualizer Box = <ElementVisualizer>
  <PropertyVisualizer property=padding min=100 />
  <PropertyVisualizer property=gap min=10 />
</ElementVisualizer>
"#,
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, "min=100");
    assert!(warnings[0].1.contains("'padding'"), "{}", warnings[0].1);
    assert!(warnings[0].1.contains("(100)") && warnings[0].1.contains("(64)"));
}

#[test]
fn a_derived_range_over_its_bases_warns_on_the_derived_one() {
    let warnings = merged_range_warnings_of(
        r#"import "@nx/visualizer"

export abstract type Base = { width:int = 1 }
export type Box extends Base = { tag?:string }

visualizer Base = <ElementVisualizer>
  <PropertyVisualizer property=width max=10 />
</ElementVisualizer>
visualizer Box = <ElementVisualizer>
  <PropertyVisualizer property=width min=20 />
</ElementVisualizer>
"#,
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].0, "min=20");
}

#[test]
fn an_elements_own_empty_range_warns_once() {
    let warnings = merged_range_warnings_of(
        r#"import "@nx/visualizer"

export type Box = { width:int = 1 }

visualizer Box = <ElementVisualizer>
  <PropertyVisualizer property=width min=20 max=10 />
</ElementVisualizer>
"#,
    );
    assert_eq!(warnings.len(), 1, "analysis's alone: {warnings:?}");
    assert_eq!(warnings[0].0, "min=20");
}

#[test]
fn a_hint_outside_the_constraint_warns_once_as_outside() {
    let warnings = merged_range_warnings_of(
        r#"import "@nx/visualizer"

export type Spacing = int where in 0..=64
export type Box = { padding:Spacing = 8 }

visualizer Spacing = <ValueVisualizer max=64 />
visualizer Box = <ElementVisualizer>
  <PropertyVisualizer property=padding min=100 />
</ElementVisualizer>
"#,
    );
    assert_eq!(warnings.len(), 1, "analysis's alone: {warnings:?}");
    assert_eq!(warnings[0].0, "min=100");
    assert!(
        warnings[0].1.contains("outside the constraint"),
        "{}",
        warnings[0].1
    );
}

#[test]
fn preview_metadata_resolves_inheritance_and_entry_overrides() {
    let source = "import \"@nx/visualizer\"\nabstract external component <Base/>\nexternal component <Derived extends Base/>\nvisualizer Base = <ElementVisualizer icon=\"frame\" preview=<PreviewVisualizer renderer=\"base.renderer\"/>/>\nvisualizer Derived = <ElementVisualizer icon=\"circle\"/>\n<Derived/>";
    let snapshot = snapshot_for(source);
    assert!(snapshot
        .diagnostics()
        .unwrap()
        .iter()
        .flat_map(|report| &report.diagnostics)
        .all(|d| d.severity != nx_program::NxSeverity::Error.into()));
    let tree = with_visualizers(&snapshot, &[]);
    assert_eq!(
        visualizer(&tree, "Derived")
            .preview
            .as_ref()
            .unwrap()
            .renderer,
        "base.renderer"
    );
    assert_eq!(visualizer(&tree, "Derived").icon.as_deref(), Some("circle"));
}

#[test]
fn a_label_names_its_own_kind_alone() {
    let source = "import \"@nx/visualizer\"\nabstract type Appearance = { }\ntype Focused extends Appearance = { }\ntype Split extends Appearance = { }\ntype Page = { appearance: Appearance }\nvisualizer Appearance = <ElementVisualizer icon=\"frame\" label=\"Look\"/>\nvisualizer Focused = <ElementVisualizer label=\"Focused\"/>\n<Page appearance=<Focused/>/>";
    let snapshot = snapshot_for(source);
    let tree = with_visualizers(&snapshot, &[]);
    assert_eq!(
        visualizer(&tree, "Appearance").label.as_deref(),
        Some("Look")
    );
    assert_eq!(
        visualizer(&tree, "Focused").label.as_deref(),
        Some("Focused")
    );
    assert_eq!(visualizer(&tree, "Focused").icon.as_deref(), Some("frame"));
    // A kind takes its base's icon but not its base's label.
    let split = tree.declarations.iter().find(|d| d.name == "Split");
    assert_eq!(
        split
            .and_then(|d| d.visualizer.as_ref())
            .and_then(|v| v.label.as_deref()),
        None
    );
}

#[test]
fn case_descriptions_follow_the_union_s_case_order_the_latest_winning() {
    let source = "import \"@nx/visualizer\"\ntype Kind =\n  | business\n  | person\n  | team\ntype Page = { kind: Kind }\nvisualizer Kind = <UnionVisualizer>\n  <CaseVisualizer case=person description=\"round mark\"/>\n  <CaseVisualizer case=business description=\"square mark\"/>\n  <CaseVisualizer case=person description=\"circle\"/>\n  <CaseVisualizer case=team description=\"together\"/>\n  <CaseVisualizer case=team description=\" \"/>\n</UnionVisualizer>\n<Page kind=person/>";
    let snapshot = snapshot_for(source);
    let report = snapshot.diagnostics().expect("diagnostics");
    let diagnostics = report
        .iter()
        .flat_map(|document| &document.diagnostics)
        .collect::<Vec<_>>();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let tree = with_visualizers(&snapshot, &[]);
    let descriptions = visualizer(&tree, "Kind")
        .cases
        .iter()
        .map(|case| (case.name.as_str(), case.description.as_str()))
        .collect::<Vec<_>>();
    // An empty description gives the case none, and clears one an earlier visualizer gave it.
    assert_eq!(
        descriptions,
        [("business", "square mark"), ("person", "circle")]
    );
}

#[test]
fn a_union_with_no_case_descriptions_has_no_visualizer() {
    let source = "import \"@nx/visualizer\"\ntype Kind =\n  | business\n  | person\ntype Page = { kind: Kind }\nvisualizer Kind = <UnionVisualizer/>\n<Page kind=person/>";
    let snapshot = snapshot_for(source);
    let tree = with_visualizers(&snapshot, &[]);
    assert!(entry(&tree, "Kind").visualizer.is_none());
}

#[test]
fn unreferenced_library_previews_are_opt_in_and_helper_icons_are_library_owned() {
    let snapshot = snapshot_for("import \"@nx/graphics\" as g\nlet root() = 42");
    let plain = with_visualizers(&snapshot, &[]);
    assert!(!plain.declarations.iter().any(|d| d.name == "Drawing"));
    let tree = snapshot
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers {
                    include_unreferenced_declarations: true,
                    ..SourceTreeVisualizers::default()
                }),
                ..SourceTreeOptions::default()
            },
        )
        .unwrap();
    assert_eq!(
        visualizer(&tree, "Drawing")
            .preview
            .as_ref()
            .unwrap()
            .renderer,
        "nx.graphics"
    );
    assert_eq!(visualizer(&tree, "Star").icon.as_deref(), Some("star"));
    assert_eq!(
        visualizer(&tree, "Rectangle").icon.as_deref(),
        Some("rectangle-horizontal")
    );
    assert_eq!(
        serde_json::from_value::<SourceTree>(serde_json::to_value(&tree).unwrap()).unwrap(),
        tree
    );
}

#[test]
fn entry_preview_metadata_overrides_the_library_without_losing_its_icon() {
    let snapshot = snapshot_for("import \"@nx/graphics\" as g\nimport \"@nx/visualizer\"\nvisualizer g.Drawing = <ElementVisualizer preview=<PreviewVisualizer renderer=\"other.renderer\"/>/>\n<g.Drawing viewBox=<g.Rect x=0 y=0 width=10 height=10/>/>");
    let tree = with_visualizers(&snapshot, &[]);
    assert_eq!(
        visualizer(&tree, "Drawing")
            .preview
            .as_ref()
            .unwrap()
            .renderer,
        "other.renderer"
    );
    assert_eq!(visualizer(&tree, "Drawing").icon.as_deref(), Some("frame"));
}

#[test]
fn inherited_preview_targets_built_inside_an_imported_helper_are_included() {
    let snapshot = WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, vec![
        DocumentInput::new(URI, "import \"./shapes.nx\"\nlet root() = { makeSquare() }"),
        DocumentInput::new("nx://tenant/shapes.nx", "import \"@nx/visualizer\"\nexport abstract type Shape = {}\nexport type Square extends Shape = { size:int }\nvisualizer Shape = <ElementVisualizer preview=<PreviewVisualizer renderer=\"app.shapes\"/>/>\nexport let makeSquare():Square = <Square size=2/>"),
    ]).unwrap();
    let tree = snapshot
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers {
                    include_unreferenced_declarations: true,
                    ..SourceTreeVisualizers::default()
                }),
                ..SourceTreeOptions::default()
            },
        )
        .unwrap();
    assert_eq!(
        visualizer(&tree, "Square")
            .preview
            .as_ref()
            .unwrap()
            .renderer,
        "app.shapes"
    );
    assert_eq!(entry(&tree, "Square").module, "tenant/shapes.nx");
}

#[test]
fn unreferenced_host_visualizers_do_not_add_unloaded_library_targets() {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![
            DocumentInput::new(URI, "42").with_version(1),
            DocumentInput::new(
                "nx://tenant/host.nx",
                r#"import "@nx/graphics" as g
import "@nx/visualizer"
visualizer g.Drawing = <ElementVisualizer icon="host-frame"/>
visualizer g.Rectangle = <ElementVisualizer icon="host-rect"/>"#,
            )
            .with_version(1),
        ],
    )
    .unwrap();
    let tree = snapshot
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers {
                    include_unreferenced_declarations: true,
                    modules: vec!["tenant/host.nx".into()],
                }),
                ..SourceTreeOptions::default()
            },
        )
        .unwrap();
    assert!(!tree
        .declarations
        .iter()
        .any(|d| d.module.starts_with("@nx/graphics/")));
}

// ---- Value constraints --------------------------------------------------------------------------

#[test]
fn a_constrained_property_carries_its_bounds_through_aliases_too() {
    let tree = tree_for(
        "type Unit = float64 where >= 0.0 && < 1.0
type Count = int where > 0
type Paint = { opacity: float64 where in 0.0..=1.0 layer: Unit counts: Count* plain: float64 }
let paint = <Paint opacity=0.5 layer=0.25 counts={ 1 2 } plain=3.0 />
",
    );
    let paint = entry(&tree, "Paint");
    let property = |name: &str| {
        paint
            .properties
            .iter()
            .find(|property| property.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    assert_eq!(property("opacity").ty, "float64 where in 0.0..=1.0");
    assert_eq!(
        property("opacity").bounds,
        Some(SourceBounds {
            min: Some(SourceNumber(0.0)),
            max: Some(SourceNumber(1.0)),
            min_exclusive: None,
            max_exclusive: None,
        })
    );
    let layer = SourceBounds {
        min: Some(SourceNumber(0.0)),
        max: Some(SourceNumber(1.0)),
        min_exclusive: None,
        max_exclusive: Some(true),
    };
    assert_eq!(property("layer").bounds, Some(layer.clone()));
    // An integer's exclusive end reads as the inclusive one next to it, for a sequence's items too.
    assert_eq!(
        property("counts").bounds,
        Some(SourceBounds {
            min: Some(SourceNumber(1.0)),
            ..SourceBounds::default()
        })
    );
    assert_eq!(property("plain").bounds, None);
    let json = serde_json::to_value(property("layer")).unwrap();
    assert_eq!(
        json["bounds"],
        serde_json::json!({ "min": 0.0, "max": 1.0, "maxExclusive": true })
    );
    assert_eq!(entry(&tree, "Unit").bounds, Some(layer));
}

#[test]
fn a_constrained_alias_and_value_carry_their_bounds() {
    let tree = tree_for(
        "type Unit = float64 where >= 0.0 && < 1.0
let half: Unit = 0.5
let shown = <Show value={half} />
type Show = { value: Unit }
",
    );
    let unit = entry(&tree, "Unit");
    assert_eq!(unit.ty.as_deref(), Some("float64 where >= 0.0 && < 1.0"));
    assert_eq!(
        unit.bounds.as_ref().and_then(|bounds| bounds.max_exclusive),
        Some(true)
    );
    let half = entry(&tree, "half");
    assert_eq!(half.bounds, unit.bounds);
}

#[test]
fn a_constraint_on_an_alias_of_a_plain_number_carries_its_bounds() {
    let tree = tree_for(
        "type Weight = int
type Heavy = Weight where >= 10
type Load = { w: Weight where in 1..=1000 h: Heavy plain: Weight }
let load = <Load w=5 h=20 plain=3 />
",
    );
    let at_least_ten = SourceBounds {
        min: Some(SourceNumber(10.0)),
        ..SourceBounds::default()
    };
    assert_eq!(entry(&tree, "Weight").bounds, None);
    assert_eq!(entry(&tree, "Heavy").bounds, Some(at_least_ten.clone()));
    let load = entry(&tree, "Load");
    let property = |name: &str| {
        load.properties
            .iter()
            .find(|property| property.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    assert_eq!(
        property("w").bounds,
        Some(SourceBounds {
            min: Some(SourceNumber(1.0)),
            max: Some(SourceNumber(1000.0)),
            ..SourceBounds::default()
        })
    );
    assert_eq!(property("h").bounds, Some(at_least_ten));
    assert_eq!(property("plain").bounds, None);
}

#[test]
fn a_union_case_property_carries_its_bounds() {
    let tree = tree_for(
        "type Shape =
  | dot { radius: float64 where > 0.0 }
  | plain { size: float64 }
let shape = Shape.dot { radius: 1.0 }
",
    );
    let shape = entry(&tree, "Shape");
    let case = |name: &str| {
        shape
            .cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    assert_eq!(
        case("dot").properties[0].bounds,
        Some(SourceBounds {
            min: Some(SourceNumber(0.0)),
            min_exclusive: Some(true),
            ..SourceBounds::default()
        })
    );
    assert_eq!(case("plain").properties[0].bounds, None);
}

#[test]
fn a_numeric_pattern_is_one_literal_spelled_as_written() {
    let tree = tree_for(
        "let band(x: float64) = { if x is { in 0.0..0.5 => \"low\" > 0.5 && <= 1.0 => \"high\" else => \"off\" } }\n",
    );
    let values = tree
        .nodes
        .iter()
        .filter(|node| node.role == SourceRole::Literal && node.key.contains(".pattern["))
        .map(|node| node.value.clone().unwrap_or_default())
        .collect::<Vec<_>>();
    assert_eq!(values, ["in 0.0..0.5", "> 0.5 && <= 1.0"]);
}

fn single_document_tree(source: &str) -> SourceTree {
    let snapshot = WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![DocumentInput::new(URI, source).with_version(1)],
    )
    .expect("snapshot");
    with_visualizers(&snapshot, &[])
}

fn property<'t>(visualizer: &'t SourceVisualizer, name: &str) -> &'t SourcePropertyVisualizer {
    visualizer
        .properties
        .iter()
        .find(|candidate| candidate.name == name)
        .unwrap_or_else(|| panic!("no property {name}"))
}

#[test]
fn labels_reach_the_reader() {
    let source = r#"import "@nx/visualizer"
type Box = { x:float64 width:float64 fill?:string }
visualizer Box = <ElementVisualizer><PropertyVisualizer property=width label="Width" /><PropertyVisualizer property=fill label="Fill" /></ElementVisualizer>
let root() = { <Box x=1 width=2 /> }
"#;
    let tree = single_document_tree(source);
    let box_ = visualizer(&tree, "Box");
    let width = property(box_, "width");
    assert_eq!(width.label.as_deref(), Some("Width"));
    let fill = property(box_, "fill");
    assert_eq!(fill.label.as_deref(), Some("Fill"));
    assert_eq!(property(box_, "x").label, None);
}

#[test]
fn an_element_functions_visualizer_reaches_the_reader() {
    let source = r#"import "@nx/visualizer"
type Shape = { points:int }
let <Star cx:float64 points:int = 5 /> = <Shape points={points} />
visualizer Star = <FunctionVisualizer icon="star"><PropertyVisualizer property=points label="Points" /><PropertyVisualizer property=cx label="Center X" /></FunctionVisualizer>
let root() = { <Star cx=1 /> }
"#;
    let tree = single_document_tree(source);
    let star = visualizer(&tree, "Star");
    assert_eq!(star.icon.as_deref(), Some("star"));
    assert_eq!(property_names(star), vec!["points", "cx"]);
    assert_eq!(property(star, "cx").label.as_deref(), Some("Center X"));
}

#[test]
fn a_derived_visualizer_relabels_one_property() {
    let source = r#"import "@nx/visualizer"
abstract type Base = { x:float64 }
type Derived extends Base = { y:float64 }
visualizer Base = <ElementVisualizer><PropertyVisualizer property=x label="X" /></ElementVisualizer>
visualizer Derived = <ElementVisualizer><PropertyVisualizer property=x label="Left" /></ElementVisualizer>
let root() = { <Derived x=1 y=2 /> }
"#;
    let tree = single_document_tree(source);
    let derived = visualizer(&tree, "Derived");
    let x = property(derived, "x");
    assert_eq!(x.label.as_deref(), Some("Left"));
}

#[test]
fn every_graphics_property_has_a_label() {
    let snapshot = snapshot_for("import \"@nx/graphics\" as g\nlet root() = 42");
    let tree = snapshot
        .source_tree_with_options(
            &DocumentUri::from(URI),
            &SourceTreeOptions {
                visualizers: Some(SourceTreeVisualizers {
                    include_unreferenced_declarations: true,
                    ..SourceTreeVisualizers::default()
                }),
                ..SourceTreeOptions::default()
            },
        )
        .unwrap();
    let elements = [
        "Drawing",
        "Group",
        "Rectangle",
        "Circle",
        "Ellipse",
        "Line",
        "Polyline",
        "Polygon",
        "Path",
        "Text",
        "RegularPolygon",
        "Star",
        "Arrow",
        "Arc",
        "RingSector",
    ];
    for name in elements {
        let visualizer = visualizer(&tree, name);
        for property in &visualizer.properties {
            assert!(
                property.label.is_some(),
                "{name}.{} has no label: {property:#?}",
                property.name
            );
        }
    }
}

/// A hex color literal is the sRGB case of `Color`, not one of the `float32` channels it lowers to.
///
/// Found from the DrawnUI fiddle, where the literal's node came back typed `float32`.
#[test]
fn a_color_literal_is_typed_as_a_color() {
    let tree = tree_for(
        r#"import "@nx/color" as colors
let accent: colors.Color = #2E7D32
"#,
    );
    let literal = valued(&tree, SourceRole::Literal, "#2E7D32");
    assert_eq!(literal.ty.as_deref(), Some("Color.srgb"));
}

/// Hover inside a hex color literal describes the color, not a `float32` channel, as the source
/// tree does.
#[test]
fn hover_in_a_color_literal_is_not_a_channel() {
    let source = "import \"@nx/color\" as colors\nlet accent: colors.Color = #2E7D32\n";
    let snapshot = snapshot_for(source);
    let start = source.lines().nth(1).unwrap().find("#2E").unwrap() as u32;
    // The first character, one inside, and the last.
    for character in [start, start + 3, start + 6] {
        let hover = snapshot
            .hover(&DocumentUri::from(URI), TextPosition::new(1, character))
            .expect("hover")
            .expect("hover at the literal");
        assert!(
            hover.contents.contains("Color.srgb") && !hover.contents.contains("float32"),
            "hover at {character} describes {}",
            hover.contents
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Property spreads
// ---------------------------------------------------------------------------------------------

const SPREADS: &str = r#"abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />
external component <Pressable extends UIElement enabled: boolean = true content child?: UIElement />
let look = <Pressable.Props.Update enabled=false />
component <Tag extends UIElement label: string /> = {
  <Pressable ...look opacity=0.5 if label == "" { ...props } />
}
"#;

/// Spec: "A spread in the source tree".
#[test]
fn a_spread_is_a_node_of_its_own_with_the_names_it_sets() {
    let tree = tree_for(SPREADS);
    let spreads = nodes(&tree, SourceRole::Spread);
    let [look, props] = spreads.as_slice() else {
        panic!("two spreads:\n{}", outline(&tree));
    };
    let element = named(&tree, SourceRole::Element, "Pressable");
    assert_eq!(text(SPREADS, look), "...look");
    assert_eq!(look.key, format!("{}.$spread[0]", element.key));
    assert_eq!(props.key, format!("{}.if[0].then.$spread[1]", element.key));
    // An update record may hold each of its fields, and `opacity` is written after.
    assert!(look.sets.is_empty(), "{:?}", look.sets);
    assert_eq!(look.may_set, ["grow", "enabled", "child"]);
    assert_eq!(props.sets, ["opacity", "grow"]);
    assert!(props.may_set.is_empty(), "{:?}", props.may_set);

    // It would only sometimes set `opacity`, so nothing is sure to come back without the attribute.
    assert!(look.overridden.is_empty(), "{:?}", look.overridden);

    let operand = children(&tree, look);
    let [operand] = operand.as_slice() else {
        panic!("one operand:\n{}", outline(&tree));
    };
    assert_eq!(operand.role, SourceRole::Reference);
    assert_eq!(operand.name.as_deref(), Some("look"));
    // `props` refers to the component whose props it is.
    let operand = children(&tree, props)[0];
    let target = operand.declaration.expect("a declaration") as usize;
    assert_eq!(tree.declarations[target].name, "Tag");
}

#[test]
fn a_spread_of_an_expression_holds_it() {
    let source = "type Look = { a: int }\nlet look(n: int): Look = { <Look a={n} /> }\n\
                  let box = <view ...{look(1)} b=2 />\n";
    let tree = tree_for(source);
    let spread = nodes(&tree, SourceRole::Spread)[0];
    assert_eq!(text(source, spread), "...{look(1)}");
    assert_eq!(spread.sets, ["a"]);
    let tree = tree_for(&source.replace("b=2", "a=2"));
    let spread = nodes(&tree, SourceRole::Spread)[0];
    assert!(spread.sets.is_empty(), "{:?}", spread.sets);
    assert_eq!(spread.overridden, ["a"]);
    assert_eq!(children(&tree, spread)[0].role, SourceRole::Call);
}

const MARKS: &str = r#"type State = idle | busy
type Base = { note?: string }
type Mark extends Base = (at: float64, state: State = idle, label?: string)
type Pair = (from: Mark, to: Mark)
type Move extends Base = | none | rotate(degrees: float64, about: Pair) | shift { by: float64 }
type Corner = (x: float64, y: float64)
type Track = { marks?: Mark+  move?: Move  pair?: Pair  corner?: Corner }
"#;

/// The keys, with what each node is, refers to and holds, apart from how it is written.
fn meanings(tree: &SourceTree) -> Vec<String> {
    let mut found = (tree.nodes.iter())
        .map(|node| {
            let declaration = node
                .declaration
                .map(|index| &tree.declarations[index as usize].name);
            let value = (&node.value, &node.color, &node.ty);
            format!("{} {:?} {declaration:?} {value:?}", node.key, node.role)
        })
        .collect::<Vec<_>>();
    found.sort();
    found
}

#[test]
fn a_construction_by_position_is_the_element_that_names_the_fields() {
    let types = MARKS.replace("corner?: Corner", "corner?: Place")
        + "type Place = | implicit at(corner: Corner) | center\n";
    let short = format!(
        "{types}let root() = <Track marks={{(0, busy) Mark(1, idle, \"a\")}} \
         move=rotate(45, ((0, idle), (1, busy))) corner=(1, -2) />"
    );
    let long = format!(
        "{types}let root() = <Track marks={{<Mark at=0 state=busy /> <Mark at=1 state=idle label=\"a\" />}} \
         move=<Move.rotate degrees=45 about=<Pair from=<Mark at=0 state=idle /> to=<Mark at=1 state=busy /> /> /> \
         corner=<Corner x=1 y=-2 /> />"
    );
    let tree = tree_for(&short);
    assert_eq!(violations(&short, &tree), Vec::<String>::new());
    assert_eq!(meanings(&tree), meanings(&tree_for(&long)));

    let positional = |node: &&SourceNode| node.flags.contains(&SourceFlag::Positional);
    let elements = nodes(&tree, SourceRole::Element);
    let elements: Vec<_> = elements.into_iter().filter(positional).collect();
    let written: Vec<_> = (elements.iter())
        .map(|node| (text(&short, node), node.name.as_deref()))
        .collect();
    assert_eq!(
        written,
        [
            ("(0, busy)", None),
            ("Mark(1, idle, \"a\")", Some("Mark")),
            ("rotate(45, ((0, idle), (1, busy)))", Some("rotate")),
            ("((0, idle), (1, busy))", None),
            ("(0, idle)", None),
            ("(1, busy)", None),
            ("(1, -2)", None),
        ]
    );
    let values = children(&tree, elements[2]);
    let values: Vec<_> = (values.into_iter())
        .map(|node| (node.name.as_deref(), text(&short, node), positional(&node)))
        .collect();
    assert_eq!(
        values,
        [
            (Some("degrees"), "45", true),
            (Some("about"), "((0, idle), (1, busy))", true)
        ]
    );
    assert_eq!(declaration(&tree, elements[2]).name, "Move");
}

#[test]
fn a_declaration_says_which_position_each_property_has() {
    let source = format!("{MARKS}let root() = <Track move={{rotate(1, (Mark(1), Mark(2)))}} />");
    let tree = tree_for(&source);
    let positions = |properties: &[SourceProperty]| {
        (properties.iter())
            .map(|property| (property.name.clone(), property.position))
            .collect::<Vec<_>>()
    };
    let expect = |expected: &[(&str, Option<u32>)]| {
        (expected.iter())
            .map(|(name, position)| (name.to_string(), *position))
            .collect::<Vec<_>>()
    };
    let mark = entry(&tree, "Mark");
    assert_eq!(mark.positional, Some(true));
    assert_eq!(
        positions(&mark.properties),
        expect(&[
            ("note", None),
            ("at", Some(0)),
            ("state", Some(1)),
            ("label", Some(2))
        ])
    );
    let track = entry(&tree, "Track");
    assert_eq!(track.positional, None);
    assert!(track
        .properties
        .iter()
        .all(|property| property.position.is_none()));
    let union = entry(&tree, "Move");
    assert_eq!(union.positional, None);
    let cases: Vec<_> = (union.cases.iter())
        .map(|case| {
            (
                case.name.as_str(),
                case.positional,
                positions(&case.properties),
            )
        })
        .collect();
    assert_eq!(
        cases,
        [
            ("none", None, vec![]),
            (
                "rotate",
                Some(true),
                expect(&[("degrees", Some(0)), ("about", Some(1))])
            ),
            ("shift", None, expect(&[("by", None)])),
        ]
    );
}

#[test]
fn values_that_construct_nothing_known_are_an_element_that_refers_to_nothing() {
    let source = format!("{MARKS}let area(x: float64) = x\nlet root() = {{ (1, 2) area(1) }}");
    let tree = tree_for(&source);
    assert_eq!(violations(&source, &tree), Vec::<String>::new());
    let element = keyed(&tree, "root.body[0]");
    assert_eq!(
        (element.role, element.declaration),
        (SourceRole::Element, None)
    );
    let values = children(&tree, element);
    let values: Vec<_> = (values.iter())
        .map(|node| (node.key.as_str(), node.name.as_deref()))
        .collect();
    assert_eq!(
        values,
        [("root.body[0][0]", None), ("root.body[0][1]", None)]
    );
    assert_eq!(keyed(&tree, "root.body[1]").role, SourceRole::Call);
}
