//! Spike only (feature `census`): counts the constructions an evaluation makes and classifies what
//! each one's properties and content depend on, to estimate how much of a rendered tree a
//! template-with-holes representation would hold as static structure.

use crate::eval::{Cx, Machine};
use crate::module::Node;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// What a value expression depends on, from least to most dynamic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dep {
    /// Literals only: fixed when the image is compiled.
    Literal,
    /// Top-level values and functions applied to literals: fixed once per program.
    Program,
    /// Reads the environment (design tokens, color mode): changes rarely.
    Env,
    /// Reads locals: props, state, loop items, parameters.
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prop {
    Value(Dep),
    Handler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Child {
    /// A construction written in place: part of the parent's template.
    Node,
    /// Literal text.
    Text,
    /// `if`, `if is`, `for`: a structural hole.
    Control,
    /// A call of an element function: a nested template, inserted.
    Call,
    /// Any other expression: a value hole (text or nodes computed at run time).
    Hole(Dep),
}

#[derive(Debug, Clone)]
pub struct Info {
    pub label: String,
    pub props: Vec<(String, Prop)>,
    pub children: Vec<Child>,
    /// The node indices of the children that are constructions written in place.
    pub template_children: Vec<u32>,
}

#[derive(Debug, Default)]
pub struct Census {
    pub entries: HashMap<(Arc<str>, u32), (u64, Info)>,
}

static CENSUS: Mutex<Option<Census>> = Mutex::new(None);

pub fn start() {
    *CENSUS.lock().unwrap() = Some(Census::default());
}

pub fn stop() -> Census {
    CENSUS.lock().unwrap().take().unwrap_or_default()
}

pub(crate) fn observe(machine: &Machine<'_>, cx: Cx, index: u32) {
    let mut guard = CENSUS.lock().unwrap();
    let Some(census) = guard.as_mut() else {
        return;
    };
    let Ok(node) = machine.node(cx, index) else {
        return;
    };
    let (label, properties, content): (String, &[(Option<Arc<str>>, u32)], &[u32]) = match node {
        Node::Record(c) => (
            format!("record {}", c.target.name),
            &c.properties,
            &c.content,
        ),
        Node::Component(c) => (format!("<{}>", c.target.name), &c.properties, &c.content),
        Node::Element(e) => (format!("<{}>", e.tag), &e.properties, &e.content),
        Node::UnionCase(c) if !c.properties.is_empty() || !c.content.is_empty() => (
            format!("{}.{}", c.union.name, c.case),
            &c.properties,
            &c.content,
        ),
        _ => return,
    };
    let key = (machine.program.identity(cx.module), index);
    if let Some(entry) = census.entries.get_mut(&key) {
        entry.0 += 1;
        return;
    }
    let props = properties
        .iter()
        .map(|(name, value)| {
            let name = name.as_deref().unwrap_or("$spread").to_string();
            let prop = match machine.node(cx, *value) {
                Ok(Node::ActionHandler(_)) => Prop::Handler,
                _ => Prop::Value(dep(machine, cx, *value)),
            };
            (name, prop)
        })
        .collect();
    let mut children = Vec::new();
    let mut template_children = Vec::new();
    // A prop whose value is a construction written in place (`content=<Card ... />`, or a list
    // of them) holds part of the same template.
    for (_, value) in properties.iter() {
        let mut items = vec![*value];
        if let Ok(Node::Array(list)) = machine.node(cx, *value) {
            items = list.to_vec();
        }
        for item in items {
            if matches!(
                machine.node(cx, item),
                Ok(Node::Record(_) | Node::Component(_) | Node::Element(_))
            ) {
                template_children.push(item);
            }
        }
    }
    for child in content {
        let class = child_class(machine, cx, *child, &mut template_children);
        children.push(class);
    }
    census.entries.insert(
        key,
        (
            1,
            Info {
                label,
                props,
                children,
                template_children,
            },
        ),
    );
}

fn child_class(machine: &Machine<'_>, cx: Cx, index: u32, template: &mut Vec<u32>) -> Child {
    match machine.node(cx, index) {
        Ok(Node::Record(_) | Node::Component(_) | Node::Element(_) | Node::UnionCase(_)) => {
            template.push(index);
            Child::Node
        }
        Ok(Node::Bool(_) | Node::String(_) | Node::Number(_)) => Child::Text,
        Ok(Node::Text { .. }) if dep(machine, cx, index) == Dep::Literal => Child::Text,
        Ok(Node::If { .. } | Node::IfIs { .. } | Node::For(_)) => Child::Control,
        Ok(Node::Call { .. } | Node::NamedCall { .. }) => Child::Call,
        // A provide around a construction keeps the construction in the template; the overrides
        // are evaluated as the template is.
        Ok(Node::EnvProvide { body, .. }) => child_class(machine, cx, *body, template),
        _ => Child::Hole(dep(machine, cx, index)),
    }
}

fn dep(machine: &Machine<'_>, cx: Cx, index: u32) -> Dep {
    let mut seen = HashSet::new();
    dep_inner(machine, cx, index, &mut seen)
}

fn dep_inner(machine: &Machine<'_>, cx: Cx, index: u32, seen: &mut HashSet<u32>) -> Dep {
    if !seen.insert(index) {
        return Dep::Literal;
    }
    let Ok(node) = machine.node(cx, index) else {
        return Dep::Local;
    };
    let mut all = |nodes: &mut dyn Iterator<Item = u32>| {
        nodes.fold(Dep::Literal, |acc, n| {
            acc.max(dep_inner(machine, cx, n, seen))
        })
    };
    match node {
        Node::Bool(_) | Node::String(_) | Node::Number(_) | Node::Interval(_) => Dep::Literal,
        Node::Slot { .. } => Dep::Local,
        Node::Reference(_) => Dep::Program,
        Node::EnvRead(_) => Dep::Env,
        Node::ActionHandler(_) => Dep::Literal,
        Node::Binary { lhs, rhs, .. } => all(&mut [*lhs, *rhs].into_iter()),
        Node::Unary { operand, .. }
        | Node::Text { operand, .. }
        | Node::Exists(operand)
        | Node::Check { operand, .. } => all(&mut [*operand].into_iter()),
        Node::Member { base, .. } => all(&mut [*base].into_iter()),
        Node::Coalesce(a, b) => all(&mut [*a, *b].into_iter()),
        Node::Call { callee, args } => {
            let mut nodes: Vec<u32> = vec![*callee];
            nodes.extend(args.iter().flatten().copied());
            all(&mut nodes.into_iter())
        }
        Node::NamedCall { callee, args } => {
            let mut nodes: Vec<u32> = vec![*callee];
            nodes.extend(args.iter().map(|(_, n)| *n));
            all(&mut nodes.into_iter())
        }
        Node::StandardColor { args, .. } | Node::StandardMath { args, .. } => {
            all(&mut args.iter().copied())
        }
        Node::Intrinsic { args, .. } => all(&mut args.iter().copied()),
        Node::If {
            condition,
            then,
            otherwise,
        } => {
            let mut nodes = vec![*condition, *then];
            nodes.extend(otherwise.iter().copied());
            all(&mut nodes.into_iter())
        }
        Node::IfIs {
            scrutinee,
            arms,
            otherwise,
        } => {
            let mut nodes = vec![*scrutinee];
            for arm in arms.iter() {
                nodes.extend(arm.patterns.iter().copied());
                nodes.push(arm.body);
            }
            nodes.extend(otherwise.iter().copied());
            all(&mut nodes.into_iter())
        }
        Node::Array(items) => all(&mut items.iter().copied()),
        Node::For(f) => all(&mut [f.iterable, f.body].into_iter()),
        Node::Record(c) | Node::Component(c) => {
            let mut nodes: Vec<u32> = c.properties.iter().map(|(_, n)| *n).collect();
            nodes.extend(c.content.iter().copied());
            all(&mut nodes.into_iter())
        }
        Node::UnionCase(c) => {
            let mut nodes: Vec<u32> = c.properties.iter().map(|(_, n)| *n).collect();
            nodes.extend(c.content.iter().copied());
            all(&mut nodes.into_iter())
        }
        Node::Element(e) => {
            let mut nodes: Vec<u32> = e.properties.iter().map(|(_, n)| *n).collect();
            nodes.extend(e.content.iter().copied());
            all(&mut nodes.into_iter())
        }
        Node::EnvProvide { overrides, body } => {
            let mut nodes: Vec<u32> = overrides.iter().map(|o| o.value).collect();
            nodes.push(*body);
            all(&mut nodes.into_iter()).max(Dep::Env)
        }
        Node::EnvUpdate { overrides, base } => {
            let mut nodes: Vec<u32> = overrides.iter().map(|o| o.value).collect();
            nodes.extend(base.iter().copied());
            all(&mut nodes.into_iter())
        }
    }
}
