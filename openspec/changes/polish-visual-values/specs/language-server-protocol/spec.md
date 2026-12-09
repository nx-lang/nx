## MODIFIED Requirements

### Requirement: Rust NX language server initializes over LSP
The repository SHALL provide a standalone Rust `nx-lsp` server that speaks Language Server Protocol
over stdio for editor clients. During initialization, the server SHALL advertise full-document text
synchronization, diagnostics through publish diagnostics, document symbols, hover, and completion
capabilities for NX documents, the completion capability with the trigger characters `:`, `<` and
`.`.

#### Scenario: LSP initialize advertises MVP capabilities
- **WHEN** an LSP client sends `initialize` to `nx-lsp`
- **THEN** the server SHALL respond successfully
- **AND** the response SHALL advertise full-document text synchronization, document symbol, hover,
  and completion capabilities

#### Scenario: Completion trigger characters
- **WHEN** an LSP client sends `initialize` to `nx-lsp`
- **THEN** the completion capability SHALL list the trigger characters `:`, `<` and `.`

### Requirement: Language server adapts editor query requests
The language server SHALL implement document symbol, hover, and completion requests by delegating
to the Rust language-service APIs and translating results into LSP response types. A completion
request's `context.triggerCharacter`, when the client sends one, SHALL reach the language service as
the request's trigger character.

#### Scenario: Document symbol request returns NX declarations
- **WHEN** an LSP client requests `textDocument/documentSymbol` for an open NX document
- **THEN** the server SHALL return symbols produced by the language service for that document

#### Scenario: Hover request returns language-service hover content
- **WHEN** an LSP client requests `textDocument/hover` over known NX syntax
- **THEN** the server SHALL return the hover content produced by the language service

#### Scenario: Completion request returns language-service completions
- **WHEN** an LSP client requests `textDocument/completion` in a supported NX context
- **THEN** the server SHALL return the completion items produced by the language service

#### Scenario: A typed dot in text completes nothing
- **WHEN** an LSP client requests `textDocument/completion` right after `Done.` in an element's text
  content, with `context.triggerCharacter` set to `.`
- **THEN** the server SHALL return no completion items
