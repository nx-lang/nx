//! The schema a session sends: types by kind with module and namespace, and fields with value
//! kind, occurrence, content flag and action type, built from linked IR modules.
//!
//! <para>Types are keyed here by [`TypeKey`], an index into the schema. A session gives a type
//! its wire id when it first uses it, so the keys never appear on the wire.</para>
//!
//! <para>Element types merge the element shapes of every module in link order. A module's element
//! shapes are read from its `nx-ir` templates section (`ir-templates`).</para>

use std::collections::{HashMap, HashSet};

use nx_ir::{kinds, IrItem, NxIrArtifact};

use crate::wire::{
    namespace, occurrence, type_kind, value_kind, FieldEntry, TypeEntry, FIELD_FLAG_CONTENT,
    TYPE_FLAG_UPDATE,
};

/// The name of the reserved type of a markup formula, in host form and in the schema.
pub const CONTENT_TYPE: &str = "$content";

/// An element shape: a tag and the property names used on it.
pub type Shape = (String, Vec<String>);

/// A type's index in its schema.
pub type TypeKey = usize;

/// What a field's declared type says about its items, beyond the wire's value kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared {
    Any,
    Bool,
    Int,
    Float,
    /// `float32`, whose static entries a consumer reads rounded to the nearest `float32`.
    Float32,
    Str,
    Function,
    Nominal(TypeKey),
}

/// The int a float is written as at a position whose declared item type is `hint`, or `None`
/// when it is written as a float.
///
/// <para>At a position that does not say `float` or `float32`, an integral float from `-2^53` to
/// `2^53` is written as that int, so the written tag depends on the number alone and a runtime
/// whose numbers have no int or float variant writes the same cells. `-0.0`, NaN, the infinities
/// and every other float stay floats.</para>
pub fn float_as_int(value: f64, hint: Declared) -> Option<i64> {
    const LIMIT: f64 = 9_007_199_254_740_992.0;
    if matches!(hint, Declared::Float | Declared::Float32) {
        return None;
    }
    let integral = value.is_finite() && value.trunc() == value && value.abs() <= LIMIT;
    let negative_zero = value == 0.0 && value.is_sign_negative();
    (integral && !negative_zero).then_some(value as i64)
}

/// A field of a schema type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaField {
    pub name: String,
    pub value_kind: u32,
    pub occurrence: u32,
    pub content: bool,
    /// The action type of a handler field.
    pub action: Option<TypeKey>,
    /// The declared item type, which tells a constant case from a string.
    pub declared: Declared,
}

impl SchemaField {
    /// A field of kind any and occurrence one, as an element's properties are.
    pub fn any(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value_kind: value_kind::ANY,
            occurrence: occurrence::ONE,
            content: false,
            action: None,
            declared: Declared::Any,
        }
    }

    /// An element's content field: kind any, occurrence `*`.
    pub fn element_content() -> Self {
        Self {
            name: "content".to_string(),
            value_kind: value_kind::ANY,
            occurrence: occurrence::ZERO_OR_MORE,
            content: true,
            action: None,
            declared: Declared::Any,
        }
    }
}

/// A type of the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaType {
    pub kind: u32,
    /// An update record: `empty` on a field reads back as present and empty.
    pub update: bool,
    /// The declaring module's identity, `None` for an element.
    pub module: Option<String>,
    /// The declaration name, `Union.case` for a union case, the tag for an element.
    pub name: String,
    pub ns: u32,
    pub union: Option<TypeKey>,
    pub case: Option<u32>,
    pub fields: Vec<SchemaField>,
    /// A union's case names in declaration order.
    pub cases: Vec<String>,
    /// A union's constant flags, parallel to `cases`.
    pub constant_cases: Vec<bool>,
}

impl SchemaType {
    /// A record type with the given fields.
    pub fn record(module: &str, name: &str, fields: Vec<SchemaField>) -> Self {
        Self {
            kind: type_kind::RECORD,
            update: false,
            module: Some(module.to_string()),
            name: name.to_string(),
            ns: namespace::HTML,
            union: None,
            case: None,
            fields,
            cases: Vec::new(),
            constant_cases: Vec::new(),
        }
    }

    /// The index of the field with this name.
    pub fn field_index(&self, name: &str) -> Option<u32> {
        self.fields
            .iter()
            .position(|field| field.name == name)
            .map(|index| index as u32)
    }

    /// True for a type whose values are always nodes.
    pub fn is_node_kind(&self) -> bool {
        matches!(
            self.kind,
            type_kind::ELEMENT
                | type_kind::EXTERNAL_COMPONENT
                | type_kind::AUTHORED_COMPONENT
                | type_kind::CONTENT
        )
    }
}

/// The schema of a linked program.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    types: Vec<SchemaType>,
    by_name: HashMap<String, Vec<TypeKey>>,
    by_module_name: HashMap<(String, String), TypeKey>,
    /// Each module's element shapes: `(tag, property names)` in first-use order.
    module_shapes: Vec<(String, Vec<Shape>)>,
    /// The merged shape per tag: modules in link order.
    merged_shapes: HashMap<String, Vec<String>>,
    elements: HashMap<(u32, String), TypeKey>,
    /// The reserved `$content` type, made on first use.
    content: Option<TypeKey>,
}

/// An error building a schema from IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError(pub String);

impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SchemaError {}

fn malformed<T>(message: impl Into<String>) -> Result<T, SchemaError> {
    Err(SchemaError(message.into()))
}

fn int(item: Option<&IrItem>, what: &str) -> Result<i64, SchemaError> {
    item.and_then(IrItem::as_int)
        .ok_or_else(|| SchemaError(format!("{what} is not an integer")))
}

fn list<'a>(item: Option<&'a IrItem>, what: &str) -> Result<&'a [IrItem], SchemaError> {
    item.and_then(IrItem::as_list)
        .ok_or_else(|| SchemaError(format!("{what} is not a list")))
}

fn string(module: &NxIrArtifact, index: i64) -> Result<&str, SchemaError> {
    usize::try_from(index)
        .ok()
        .and_then(|index| module.strings.get(index))
        .map(String::as_str)
        .ok_or_else(|| SchemaError(format!("string {index} is out of range")))
}

/// The order a program's modules link in: the entry, then each module the first time a module
/// table names it, depth first in table order, then the images the entry does not reach (a
/// module only another entrypoint names) in the order given.
///
/// `modules` holds every image of the program; the result indexes it and names each image once.
pub fn link_order(modules: &[NxIrArtifact], entry: &str) -> Vec<usize> {
    fn visit(modules: &[NxIrArtifact], identity: &str, order: &mut Vec<usize>) {
        let Some(index) = modules.iter().position(|module| {
            module
                .modules
                .first()
                .is_some_and(|m| m.identity == identity)
        }) else {
            return;
        };
        if order.contains(&index) {
            return;
        }
        order.push(index);
        for entry in modules[index].modules.iter().skip(1) {
            visit(modules, &entry.identity, order);
        }
    }
    let mut order = Vec::new();
    visit(modules, entry, &mut order);
    for index in 0..modules.len() {
        if !order.contains(&index) {
            order.push(index);
        }
    }
    order
}

/// The ids a producer has given out, as [`Schema::send_type`] reads and gives them.
pub trait TypeIds {
    /// The wire id of a type the producer has sent or is sending.
    fn sent(&self, key: TypeKey) -> Option<u32>;
    /// Gives a type the next wire id. `fields` is how many fields its entry lists.
    fn assign(&mut self, key: TypeKey, fields: usize) -> u32;
    /// The id of a string, given in order of first use.
    fn string(&mut self, text: &str) -> u32;
}

/// The value rules every producer shares: which type a named record has, which union a constant
/// case belongs to, and the order types and their strings get ids in.
impl Schema {
    /// The type a record named `name` has: the hinted one when it has that name, or the first
    /// declared record, case or component of that name.
    pub fn resolve_type(&self, name: &str, hint: Declared) -> Option<TypeKey> {
        if let Declared::Nominal(key) = hint {
            let ty = self.get(key);
            if ty.name == name && ty.kind != type_kind::UNION {
                return Some(key);
            }
        }
        self.by_name(name)
            .iter()
            .copied()
            .find(|key| self.get(*key).kind != type_kind::UNION)
    }

    /// The union a constant case named `case` belongs to, and the case's index, where the
    /// field's declared type is that union. Anywhere else a case is its name as a string.
    pub fn resolve_case(&self, case: &str, hint: Declared) -> Option<(TypeKey, u32)> {
        let Declared::Nominal(key) = hint else {
            return None;
        };
        let ty = self.get(key);
        if ty.kind != type_kind::UNION {
            return None;
        }
        let index = ty.cases.iter().position(|candidate| candidate == case)?;
        ty.constant_cases
            .get(index)
            .copied()
            .unwrap_or(false)
            .then_some((key, u32::try_from(index).unwrap_or(u32::MAX)))
    }

    /// Gives `key` its wire id, if it has none, and appends its entry to `entries`.
    ///
    /// <para>A type gets its id after the types its entry names: its union, then the action type
    /// of each field in field order. The entry's strings then get theirs: the module, the name,
    /// each field's name and each case. `in_progress` holds the types being sent; a type that
    /// names itself through its union or an action type has no order and is refused.</para>
    pub fn send_type(
        &self,
        key: TypeKey,
        ids: &mut dyn TypeIds,
        in_progress: &mut HashSet<TypeKey>,
        entries: &mut Vec<TypeEntry>,
    ) -> Result<u32, SchemaError> {
        if let Some(id) = ids.sent(key) {
            return Ok(id);
        }
        let ty = self.get(key);
        if !in_progress.insert(key) {
            return malformed(format!(
                "type {} names itself through its union or an action type",
                ty.name
            ));
        }
        if let Some(union) = ty.union {
            self.send_type(union, ids, in_progress, entries)?;
        }
        for field in &ty.fields {
            if let Some(action) = field.action {
                self.send_type(action, ids, in_progress, entries)?;
            }
        }
        let id = ids.assign(key, ty.fields.len());
        entries.push(self.type_entry(key, id, ids)?);
        in_progress.remove(&key);
        Ok(id)
    }

    /// The entry of a type that has the wire id `id`, with every field the type now has. The
    /// types it names must have ids already.
    pub fn type_entry(
        &self,
        key: TypeKey,
        id: u32,
        ids: &mut dyn TypeIds,
    ) -> Result<TypeEntry, SchemaError> {
        let ty = self.get(key);
        let sent = |ids: &dyn TypeIds, named: TypeKey| match ids.sent(named) {
            Some(id) => Ok(id),
            None => malformed(format!(
                "type {} is named before it was sent",
                self.get(named).name
            )),
        };
        let module = ty.module.as_deref().map(|module| ids.string(module));
        let name = ids.string(&ty.name);
        let mut fields = Vec::with_capacity(ty.fields.len());
        for field in &ty.fields {
            let name = ids.string(&field.name);
            fields.push(FieldEntry {
                name,
                value_kind: field.value_kind,
                occurrence: field.occurrence,
                flags: if field.content { FIELD_FLAG_CONTENT } else { 0 },
                action_type: field.action.map(|action| sent(ids, action)).transpose()?,
            });
        }
        let cases = ty.cases.iter().map(|case| ids.string(case)).collect();
        Ok(TypeEntry {
            id,
            kind: ty.kind,
            flags: if ty.update { TYPE_FLAG_UPDATE } else { 0 },
            module,
            name,
            ns: ty.ns,
            union: ty.union.map(|union| sent(ids, union)).transpose()?,
            case: ty.case,
            fields,
            cases,
        })
    }
}

impl Schema {
    /// An empty schema, for a host-built session or a test.
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the schema of a program from its modules, in link order.
    pub fn from_modules(modules: &[&NxIrArtifact]) -> Result<Self, SchemaError> {
        let mut schema = Schema::new();
        let uses_environment = modules.iter().any(|module| {
            module
                .required_features
                .iter()
                .any(|feature| feature == nx_ir::NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1)
        });
        // Pass 1: a key for every record, union, union case with fields and component.
        let mut pending = Vec::new();
        for (module_index, module) in modules.iter().enumerate() {
            let identity = module
                .modules
                .first()
                .map(|entry| entry.identity.clone())
                .ok_or_else(|| SchemaError("a module has an empty module table".into()))?;
            for declaration in &module.declarations {
                let entry = list(Some(declaration), "a declaration")?;
                let kind = int(entry.first(), "a declaration kind")?;
                let name = string(module, int(entry.get(1), "a declaration name")?)?.to_string();
                match kind {
                    kinds::declaration::RECORD => {
                        let update = !list(entry.get(5), "an update target")?.is_empty();
                        let mut ty = SchemaType::record(&identity, &name, Vec::new());
                        ty.update = update;
                        let key = schema.declare(ty);
                        pending.push((module_index, key, Pending::Fields(entry.get(2).cloned())));
                    }
                    kinds::declaration::COMPONENT => {
                        let flags = int(entry.get(5), "component flags")?;
                        let kind = if flags & kinds::component::EXTERNAL != 0 {
                            type_kind::EXTERNAL_COMPONENT
                        } else {
                            type_kind::AUTHORED_COMPONENT
                        };
                        let mut ty = SchemaType::record(&identity, &name, Vec::new());
                        ty.kind = kind;
                        let key = schema.declare(ty);
                        pending.push((
                            module_index,
                            key,
                            Pending::Component {
                                props: entry.get(2).cloned(),
                                emits: entry.get(6).cloned(),
                                env: uses_environment && kind == type_kind::AUTHORED_COMPONENT,
                            },
                        ));
                    }
                    kinds::declaration::UNION => {
                        let cases = list(entry.get(2), "union cases")?;
                        let mut ty = SchemaType::record(&identity, &name, Vec::new());
                        ty.kind = type_kind::UNION;
                        for case in cases {
                            let case = list(Some(case), "a union case")?;
                            ty.cases.push(
                                string(module, int(case.first(), "a case name")?)?.to_string(),
                            );
                            ty.constant_cases
                                .push(int(case.get(2), "a case's constant flag")? != 0);
                        }
                        let union_key = schema.declare(ty);
                        for (index, case) in cases.iter().enumerate() {
                            let case = list(Some(case), "a union case")?;
                            if int(case.get(2), "a case's constant flag")? != 0 {
                                continue;
                            }
                            let case_name =
                                string(module, int(case.first(), "a case name")?)?.to_string();
                            let mut ty = SchemaType::record(
                                &identity,
                                &format!("{name}.{case_name}"),
                                Vec::new(),
                            );
                            ty.kind = type_kind::UNION_CASE;
                            ty.union = Some(union_key);
                            ty.case = Some(index as u32);
                            let key = schema.declare(ty);
                            pending.push((
                                module_index,
                                key,
                                Pending::Fields(case.get(1).cloned()),
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
        // Pass 2: fields, now that every nominal type has a key.
        for (module_index, key, what) in pending {
            let module = modules[module_index];
            let fields = match what {
                Pending::Fields(fields) => schema.fields(module, fields.as_ref())?,
                Pending::Component { props, emits, env } => {
                    let mut fields = schema.fields(module, props.as_ref())?;
                    for emit in list(emits.as_ref(), "component emits")? {
                        let emit = list(Some(emit), "an emit")?;
                        let emit_name = string(module, int(emit.first(), "an emit name")?)?;
                        let action = schema.reference(module, emit.get(1))?;
                        fields.push(SchemaField {
                            name: format!("on{emit_name}"),
                            value_kind: value_kind::HANDLER,
                            occurrence: occurrence::OPTIONAL,
                            content: false,
                            action,
                            declared: Declared::Any,
                        });
                    }
                    if env {
                        fields.push(SchemaField {
                            name: "$env".to_string(),
                            value_kind: value_kind::RECORD,
                            occurrence: occurrence::ZERO_OR_MORE,
                            content: false,
                            action: None,
                            declared: Declared::Any,
                        });
                    }
                    fields
                }
            };
            schema.types[key].fields = fields;
        }
        // Pass 3: value kinds of nominal fields, which need every type's kind.
        for key in 0..schema.types.len() {
            for index in 0..schema.types[key].fields.len() {
                if let Declared::Nominal(target) = schema.types[key].fields[index].declared {
                    let kind = schema.nominal_value_kind(target);
                    schema.types[key].fields[index].value_kind = kind;
                }
            }
        }
        for module in modules {
            let identity = module.modules[0].identity.clone();
            let shapes = element_shapes(module)?;
            schema.add_module_shapes(&identity, shapes);
        }
        Ok(schema)
    }

    fn nominal_value_kind(&self, target: TypeKey) -> u32 {
        let ty = &self.types[target];
        match ty.kind {
            type_kind::RECORD | type_kind::UNION_CASE => value_kind::RECORD,
            type_kind::UNION => {
                if ty.constant_cases.iter().all(|c| *c) {
                    value_kind::CASE
                } else if ty.constant_cases.iter().all(|c| !*c) {
                    value_kind::RECORD
                } else {
                    value_kind::ANY
                }
            }
            _ => value_kind::NODE,
        }
    }

    fn reference(
        &self,
        module: &NxIrArtifact,
        item: Option<&IrItem>,
    ) -> Result<Option<TypeKey>, SchemaError> {
        let reference = list(item, "a reference")?;
        if reference.is_empty() {
            return Ok(None);
        }
        let slot = int(reference.first(), "a module slot")?;
        let name = string(module, int(reference.get(1), "a reference name")?)?;
        let identity = usize::try_from(slot)
            .ok()
            .and_then(|slot| module.modules.get(slot))
            .map(|entry| entry.identity.clone())
            .ok_or_else(|| SchemaError(format!("module slot {slot} is out of range")))?;
        Ok(self
            .by_module_name
            .get(&(identity, name.to_string()))
            .copied())
    }

    fn fields(
        &self,
        module: &NxIrArtifact,
        fields: Option<&IrItem>,
    ) -> Result<Vec<SchemaField>, SchemaError> {
        let mut out = Vec::new();
        for field in list(fields, "a field list")? {
            let field = list(Some(field), "a field")?;
            let name = string(module, int(field.first(), "a field name")?)?.to_string();
            let (declared, occurrence) =
                self.declared(module, int(field.get(1), "a field type")?, 0)?;
            let flags = int(field.get(3), "field flags")?;
            out.push(SchemaField {
                name,
                value_kind: declared_value_kind(declared),
                occurrence,
                content: flags & kinds::field::CONTENT != 0,
                action: None,
                declared,
            });
        }
        Ok(out)
    }

    /// The declared item type and occurrence of a module's type entry.
    fn declared(
        &self,
        module: &NxIrArtifact,
        index: i64,
        depth: usize,
    ) -> Result<(Declared, u32), SchemaError> {
        if depth > 64 {
            return malformed("a type nests too deep");
        }
        let entry = usize::try_from(index)
            .ok()
            .and_then(|index| module.types.get(index))
            .ok_or_else(|| SchemaError(format!("type {index} is out of range")))?;
        let entry = list(Some(entry), "a type")?;
        Ok(match int(entry.first(), "a type kind")? {
            kinds::ty::PRIMITIVE => {
                let declared = match string(module, int(entry.get(1), "a primitive name")?)? {
                    "boolean" => Declared::Bool,
                    "int" | "int32" | "int64" => Declared::Int,
                    "float32" => Declared::Float32,
                    "float64" => Declared::Float,
                    "string" => Declared::Str,
                    _ => Declared::Any,
                };
                (declared, occurrence::ONE)
            }
            kinds::ty::NOMINAL => {
                let reference = IrItem::List(entry[1..].to_vec());
                let declared = self
                    .reference(module, Some(&reference))?
                    .map_or(Declared::Any, Declared::Nominal);
                (declared, occurrence::ONE)
            }
            kinds::ty::SEQ => {
                let (declared, _) =
                    self.declared(module, int(entry.get(1), "a seq item")?, depth + 1)?;
                let cell = int(entry.get(2), "a seq occurrence")?;
                (
                    declared,
                    u32::try_from(cell).unwrap_or(occurrence::ZERO_OR_MORE),
                )
            }
            kinds::ty::FUNCTION | kinds::ty::ANY_FUNCTION => (Declared::Function, occurrence::ONE),
            kinds::ty::CONSTRAINED => {
                self.declared(module, int(entry.get(1), "a constrained base")?, depth + 1)?
            }
            other => return malformed(format!("unknown type kind {other}")),
        })
    }

    /// Adds a type and returns its key.
    pub fn declare(&mut self, ty: SchemaType) -> TypeKey {
        let key = self.types.len();
        self.by_name.entry(ty.name.clone()).or_default().push(key);
        if let Some(module) = &ty.module {
            self.by_module_name
                .insert((module.clone(), ty.name.clone()), key);
        }
        self.types.push(ty);
        key
    }

    /// Adds one module's element shapes, after those of the modules linked before it.
    pub fn add_module_shapes(&mut self, module: &str, shapes: Vec<Shape>) {
        for (tag, names) in &shapes {
            let merged = self.merged_shapes.entry(tag.clone()).or_default();
            for name in names {
                if !merged.contains(name) {
                    merged.push(name.clone());
                }
            }
        }
        self.module_shapes.push((module.to_string(), shapes));
    }

    /// The type with this key.
    pub fn get(&self, key: TypeKey) -> &SchemaType {
        &self.types[key]
    }

    /// The number of types, element types made so far included.
    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    /// The types with this name, in link order.
    pub fn by_name(&self, name: &str) -> &[TypeKey] {
        self.by_name.get(name).map_or(&[], Vec::as_slice)
    }

    /// The type a module declares with this name.
    pub fn by_module_name(&self, module: &str, name: &str) -> Option<TypeKey> {
        self.by_module_name
            .get(&(module.to_string(), name.to_string()))
            .copied()
    }

    /// True when some module uses this tag as an element.
    pub fn is_element_tag(&self, tag: &str) -> bool {
        self.merged_shapes.contains_key(tag)
    }

    /// The merged element shape of a tag.
    pub fn merged_shape(&self, tag: &str) -> Option<&[String]> {
        self.merged_shapes.get(tag).map(Vec::as_slice)
    }

    /// A module's element shape for a tag.
    pub fn module_shape(&self, module: &str, tag: &str) -> Option<&[String]> {
        self.module_shapes
            .iter()
            .find(|(identity, _)| identity == module)
            .and_then(|(_, shapes)| shapes.iter().find(|(t, _)| t == tag))
            .map(|(_, names)| names.as_slice())
    }

    /// The reserved `$content` type of a markup formula, made on first request: kind `6`, module
    /// `none`, and the fields `module`, `declaration`, `node`, `fingerprint`, `locals`, `$env`,
    /// `around` and `token`, in that order.
    pub fn content_type(&mut self) -> TypeKey {
        if let Some(key) = self.content {
            return key;
        }
        let field =
            |name: &str, value_kind: u32, occurrence: u32, declared: Declared| SchemaField {
                name: name.to_string(),
                value_kind,
                occurrence,
                content: false,
                action: None,
                declared,
            };
        let key = self.types.len();
        self.types.push(SchemaType {
            kind: type_kind::CONTENT,
            update: false,
            module: None,
            name: CONTENT_TYPE.to_string(),
            ns: namespace::HTML,
            union: None,
            case: None,
            fields: vec![
                field("module", value_kind::STRING, occurrence::ONE, Declared::Str),
                field(
                    "declaration",
                    value_kind::STRING,
                    occurrence::ONE,
                    Declared::Str,
                ),
                field("node", value_kind::INT, occurrence::ONE, Declared::Int),
                field(
                    "fingerprint",
                    value_kind::STRING,
                    occurrence::ONE,
                    Declared::Str,
                ),
                field("locals", value_kind::ANY, occurrence::ONE, Declared::Any),
                field(
                    "$env",
                    value_kind::RECORD,
                    occurrence::ZERO_OR_MORE,
                    Declared::Any,
                ),
                field(
                    "around",
                    value_kind::RECORD,
                    occurrence::ZERO_OR_MORE,
                    Declared::Any,
                ),
                field(
                    "token",
                    value_kind::STRING,
                    occurrence::OPTIONAL,
                    Declared::Str,
                ),
            ],
            cases: Vec::new(),
            constant_cases: Vec::new(),
        });
        self.content = Some(key);
        key
    }

    /// The element type for a tag in a namespace, when one has been declared.
    pub fn find_element_type(&self, ns: u32, tag: &str) -> Option<TypeKey> {
        self.elements.get(&(ns, tag.to_string())).copied()
    }

    /// The element type of a namespace and tag, made on first request from the merged shape.
    pub fn element_type(&mut self, ns: u32, tag: &str) -> TypeKey {
        if let Some(key) = self.elements.get(&(ns, tag.to_string())) {
            return *key;
        }
        let fields = self
            .merged_shapes
            .get(tag)
            .map(|names| names.iter().map(|name| element_field(name)).collect())
            .unwrap_or_default();
        let key = self.types.len();
        self.types.push(SchemaType {
            kind: type_kind::ELEMENT,
            update: false,
            module: None,
            name: tag.to_string(),
            ns,
            union: None,
            case: None,
            fields,
            cases: Vec::new(),
            constant_cases: Vec::new(),
        });
        self.elements.insert((ns, tag.to_string()), key);
        key
    }

    /// The index of an element type's field, appending the field when the type lacks it, which
    /// extends the type.
    pub fn element_field(&mut self, key: TypeKey, name: &str) -> u32 {
        if let Some(index) = self.types[key].field_index(name) {
            return index;
        }
        self.types[key].fields.push(element_field(name));
        (self.types[key].fields.len() - 1) as u32
    }
}

enum Pending {
    Fields(Option<IrItem>),
    Component {
        props: Option<IrItem>,
        emits: Option<IrItem>,
        env: bool,
    },
}

fn element_field(name: &str) -> SchemaField {
    if name == "content" {
        SchemaField::element_content()
    } else {
        SchemaField::any(name)
    }
}

fn declared_value_kind(declared: Declared) -> u32 {
    match declared {
        Declared::Any => value_kind::ANY,
        Declared::Bool => value_kind::BOOL,
        Declared::Int => value_kind::INT,
        Declared::Float | Declared::Float32 => value_kind::FLOAT,
        Declared::Str => value_kind::STRING,
        Declared::Function => value_kind::FUNCTION,
        // Settled in pass 3.
        Declared::Nominal(_) => value_kind::ANY,
    }
}

/// A module's element shapes, from its templates section: one shape per tag in the order tags are
/// first used, each listing property names in the order they are first used (`ir-templates`).
pub fn element_shapes(module: &NxIrArtifact) -> Result<Vec<Shape>, SchemaError> {
    let Some(section) = &module.templates else {
        return malformed(format!(
            "module {} has no templates section",
            module.modules.first().map_or("", |m| m.identity.as_str())
        ));
    };
    section
        .shapes
        .iter()
        .map(|shape| {
            let tag = string(module, i64::from(shape.tag))?.to_string();
            let names = shape
                .names
                .iter()
                .map(|name| string(module, i64::from(*name)).map(str::to_string))
                .collect::<Result<_, _>>()?;
            Ok((tag, names))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{float_as_int, Declared};

    #[test]
    fn a_float_at_an_untyped_position_is_an_int_when_its_value_is_one() {
        let untyped = |value: f64| float_as_int(value, Declared::Any);
        assert_eq!(untyped(1.0), Some(1));
        assert_eq!(untyped(-3.0), Some(-3));
        assert_eq!(untyped(0.0), Some(0));
        assert_eq!(untyped(9_007_199_254_740_992.0), Some(1 << 53));
        assert_eq!(untyped(-9_007_199_254_740_992.0), Some(-(1 << 53)));
        // What stays a float: a fraction, negative zero, NaN, the infinities and an integral
        // float beyond 2^53.
        assert_eq!(untyped(1.5), None);
        assert_eq!(untyped(-0.0), None);
        assert_eq!(untyped(f64::NAN), None);
        assert_eq!(untyped(f64::INFINITY), None);
        assert_eq!(untyped(f64::NEG_INFINITY), None);
        assert_eq!(untyped(9_007_199_254_740_994.0), None);
        // Every position that names no float is untyped.
        assert_eq!(float_as_int(1.0, Declared::Str), Some(1));
        assert_eq!(float_as_int(1.0, Declared::Nominal(0)), Some(1));
    }

    #[test]
    fn a_float_at_a_float_position_stays_a_float() {
        assert_eq!(float_as_int(1.0, Declared::Float), None);
        assert_eq!(float_as_int(1.0, Declared::Float32), None);
    }
}
