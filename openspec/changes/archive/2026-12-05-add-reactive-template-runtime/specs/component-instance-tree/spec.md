## ADDED Requirements

### Requirement: The instance tree is retired
The Rust IR runtime SHALL NOT provide an instance tree: no `InstanceTree`, no visits, passes or keys
chosen by a host, and no `take_changes`. A program whose components use other components SHALL be run
as a session of `reactive-runtime`, which places component instances itself and reports what changed
as a value stream. This capability SHALL keep only this requirement, so that its name still leads a
reader to its replacement.

#### Scenario: A host composes nothing itself
- **WHEN** a Rust host runs a program whose `Page` renders a `Card` that renders a `Counter`
- **THEN** it SHALL start one session and apply its batches, and SHALL visit no descriptor

## REMOVED Requirements

### Requirement: The Rust runtime exports an instance tree over a linked program
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "The Rust runtime runs a program in two modes of one engine". A host starts a `Session` and applies its batches; whether a name is an authored component is in the stream schema's type kinds.

### Requirement: A node is one use of an authored component at one place in the output
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "An authored component is an instance with prop and state cells". The session places instances itself, so a host chooses no keys and makes no visits.

### Requirement: Props flow down and state stays with the node
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "An authored component is an instance with prop and state cells" and "Every hole is a tracked computation with an equality cutoff". Props are cells, so descriptors are no longer compared.

### Requirement: A pass drops the nodes whose places left the output
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "`if`, `for`, `provide` and sequences at a block position are blocks". Content is dropped when its block drops it; there are no passes and no settled flag.

### Requirement: A handler runs against the instance whose body bound it
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "A dispatch runs each handler against its owner and routes what it returns". A token names its handler for as long as the handler stays equal, so no pass is needed between dispatches.

### Requirement: An emitted action is carried to the handler the parent bound
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "A dispatch runs each handler against its owner and routes what it returns".

### Requirement: A change to the tree is all or nothing
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "A failed call changes nothing". `atomically` has no replacement, since a flush is already one change.

### Requirement: A handler bound outside any component is reported as inert
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: a handler the root entrypoint binds has a token, and what it returns is a host effect, as `component-action-handlers` routes it.

### Requirement: The instance tree is validated from NX source
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "The session is validated against ordinary evaluation". Rewrite each tree test as a session script against the model.

### Requirement: The tree bounds how deeply component instances nest
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "An authored component is an instance with prop and state cells" keeps `max_component_depth`, and "Guards are always on" adds `max_instance_depth`.

### Requirement: A kept child is rebound to its parent's new handlers
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: Nothing replaces it. A kept instance reads its parent's cells directly, and a handler keeps its identity while it stays equal, so there is nothing to rebind.

### Requirement: Each node renders in the environment of its place
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "Every position has an environment, and a provide block is a scope of override cells". `Session::set_environment` replaces the tree's.

### Requirement: A change to a root value reaches only the nodes that read it
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "An environment value is computed by the computation that reads it". The unit that runs again is a hole, not a node.

### Requirement: A node handed a new descriptor renders again only when a prop it read changed
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "An authored component is an instance with prop and state cells". Each prop is a cell with its own readers.

### Requirement: The tree keeps derived results across renders
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "The session keeps derived results across flushes". Operation charging of checks is gone, since a session counts fuel.

### Requirement: A change notifies only the computations that read it
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "A flush runs each stale computation once, in tree order".

### Requirement: The tree reports a change set to the host
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `value-stream`: the session's batches say what changed, by node and field. `take_changes`, `TreeChanges` and `is_settled` are removed with no shim.

### Requirement: A handler runs in its creator's current environment with the overrides it captured
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. A host no longer
walks output, chooses keys and visits descriptors; it applies a value stream.
**Migration**: `reactive-runtime`: "A handler is made by a computation that reads exactly what the handler captures" and "A dispatch runs each handler against its owner and routes what it returns".

### Requirement: A handler made by deferred markup runs against the instance that built it
**Reason**: `InstanceTree` is replaced outright by the reactive template runtime. `place-scoped-environment`
added this requirement for the tree: the recorded builder node, the formula `token` a tree render
wrote and resolved, and the rule for a formula a host supplied. A session has none of them. Deferred
markup is a fragment, a fragment's instance holds the scope that made it, and a session sends no
formula.
**Migration**: `reactive-runtime`: "A handler is made by a computation that reads exactly what the handler captures" (a handler made by a hole of a fragment another instance placed belongs to the scope that made the fragment, and a dispatch runs it against that scope's owner) and "A dispatch runs each handler against its owner and routes what it returns". The scenarios "A tap in placed markup patches the builder" and "A handler does not capture the place another body gave it" replace this requirement's.
