// Keys: `key` is a declaration keyword where it starts a record's key clause and a control keyword
// after a loop's iterable. Everywhere else it is a name.
import { expect } from 'chai';
import type { IGrammar } from 'vscode-textmate';
import { expectScopes, loadGrammar, scopesAt, scopesForSubstring, tokenizeLines } from './helpers.js';

describe('NX keys', function () {
  let grammar: IGrammar;

  before(async function () {
    grammar = await loadGrammar();
    expect(grammar).to.exist;
  });

  function scopes(line: string, substring: string, occurrence = 1): string[] {
    const { tokens } = grammar.tokenizeLine(line, null);
    return scopesForSubstring(line, tokens, substring, occurrence);
  }

  it('scopes a braced key clause and its fields', function () {
    const line = 'type Member = { key { workspace email } email: string workspace: string }';
    expectScopes(scopes(line, 'key'), 'key').toInclude('keyword.declaration.key.nx');
    expectScopes(scopes(line, 'workspace'), 'workspace').toInclude('variable.other.property.nx');
    expectScopes(scopes(line, 'email'), 'email').toInclude('variable.other.property.nx');
    expectScopes(scopes(line, 'string', -1), 'the last field type').toInclude('support.type.primitive.nx');
  });

  it('scopes a single-field key clause on its own line', function () {
    const result = tokenizeLines(grammar, [
      'type Member = {',
      '  key email',
      '',
      '  email: string',
      '}',
    ]);
    expectScopes(scopesAt(result, 'key email', 'key'), 'key').toInclude('keyword.declaration.key.nx');
    expectScopes(scopesAt(result, 'key email', 'email'), 'email').toInclude('variable.other.property.nx');
    expectScopes(scopesAt(result, 'email: string', 'email'), 'the field').toInclude('variable.other.property.nx');
  });

  it('keeps a field named key a field, first or later', function () {
    const line = 'type Pair = { key: string value: int }';
    expectScopes(scopes(line, 'key'), 'key')
      .toInclude('variable.other.property.nx')
      .toNotInclude('keyword.declaration.key.nx');
    const keyed = 'type Pair = { key key key: string }';
    expectScopes(scopes(keyed, 'key', 1), 'the clause').toInclude('keyword.declaration.key.nx');
    expectScopes(scopes(keyed, 'key', 2), 'the key field').toInclude('variable.other.property.nx');
    expectScopes(scopes(keyed, 'key', 3), 'the field').toInclude('variable.other.property.nx');
  });

  it('scopes a loop key', function () {
    const line = 'let f = for m in members key m.email { <Row member={m} /> }';
    expectScopes(scopes(line, 'key'), 'key').toInclude('keyword.control.key.nx');
    expectScopes(scopes(line, 'm', 1), 'm').toInclude('variable.other.readwrite.nx');
    expectScopes(scopes(line, 'members'), 'members').toInclude('variable.other.readwrite.nx');
    expectScopes(scopes(line, 'Row'), 'the body').toInclude('meta.control.loop.value.nx');
  });

  it('scopes a braced loop key, and the next brace is the body', function () {
    const line = 'let f = for m in ms key { m.workspace m.email } { <li /> }';
    expectScopes(scopes(line, 'key'), 'key').toInclude('keyword.control.key.nx');
    expectScopes(scopes(line, 'm.workspace'), 'm.workspace').toInclude('variable.other.readwrite.nx');
    expectScopes(scopes(line, 'li'), 'li').toInclude('meta.control.loop.value.nx', 'entity.name.tag.nx');
  });

  it('scopes a loop key in element position', function () {
    const result = tokenizeLines(grammar, [
      'component <List ms: Member+ /> = {',
      '  <ul>',
      '    for m in ms key m.email {',
      '      <li />',
      '    }',
      '  </ul>',
      '}',
    ]);
    expectScopes(scopesAt(result, 'for m in', 'key'), 'key').toInclude('keyword.control.key.nx');
    // The loop is scoped as the grammar scopes the same loop without a key.
    const li = scopesAt(result, '<li />', 'li');
    expect(li.some(scope => scope.startsWith('meta.control.loop.')), li.join(', ')).to.equal(true);
  });

  it('keeps the body scoped after a key on a continuation line', function () {
    const result = tokenizeLines(grammar, [
      'let f(ms: Member+) = {',
      '  for m in ms',
      '    key m.email',
      '  {',
      '    <li />',
      '  }',
      '}',
    ]);
    expectScopes(scopesAt(result, '<li />', 'li'), 'li').toInclude('meta.control.loop.value.nx', 'entity.name.tag.nx');
  });

  it('keeps key a name everywhere else', function () {
    const cases: [string, string, number][] = [
      ['let k = { pair.key }', 'key', 1],
      ['let r = <Row key={item.id} />', 'key', 1],
      ['let p = <p>The key is under the mat</p>', 'key', 1],
      ['let a = for k in key { k }', 'key', 1],
      ['let b = for key in keys { key }', 'key', 1],
      ['let b = for key in keys { key }', 'key', 3],
      ['let c = for m in pair.key { m }', 'key', 1],
      ['let d = for m in xs ?? key { m }', 'key', 1],
    ];
    for (const [line, substring, occurrence] of cases) {
      expectScopes(scopes(line, substring, occurrence), `${substring} in ${line}`)
        .toNotInclude('keyword.control.key.nx', 'keyword.declaration.key.nx');
    }
    for (const line of ['let a = for k in key { k }', 'let c = for m in pair.key { m }', 'let d = for m in xs ?? key { m }']) {
      const { tokens } = grammar.tokenizeLine(line, null);
      const body = line.lastIndexOf('m }') >= 0 ? line.lastIndexOf('m }') : line.lastIndexOf('k }');
      const token = tokens.find(t => t.startIndex <= body && body < t.endIndex);
      expect(token?.scopes ?? [], line).to.include('meta.control.loop.value.nx');
      const brace = tokens.find(t => t.startIndex === line.indexOf('{'));
      expect(brace?.scopes ?? [], `${line}: the first brace opens the body`).to.include('punctuation.section.block.begin.nx');
    }
  });
});
