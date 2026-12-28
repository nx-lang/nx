// Tokenization tests for records declared with parentheses and written by position.
import { expect } from 'chai';
import type { IGrammar } from 'vscode-textmate';
import { expectScopes, loadGrammar, scopesAt, scopesForSubstring, tokenizeLines } from './helpers.js';

const CASE = 'variable.other.enummember.nx';
const PROPERTY = 'variable.other.property.nx';

describe('NX positional records', function () {
  let grammar: IGrammar;

  before(async function () {
    grammar = await loadGrammar();
    expect(grammar).to.exist;
  });

  it('scopes a declaration on one line', function () {
    const line = 'export type Step extends Base = (seconds: float64, state?: State = idle)';
    const lines = tokenizeLines(grammar, [line, 'let step: Step = (1, idle)']);
    expectScopes(scopesAt(lines, line, 'Step'), 'the name').toInclude('entity.name.type.nx');
    expectScopes(scopesAt(lines, line, 'Base'), 'the base').toInclude('entity.name.type.nx');
    expectScopes(scopesAt(lines, line, 'seconds'), 'a field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, line, 'state'), 'an optional field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, line, 'float64'), 'a primitive').toInclude('support.type.primitive.nx');
    expectScopes(scopesAt(lines, line, 'State'), 'a type').toInclude('entity.name.type.nx');
    expectScopes(scopesAt(lines, line, 'idle'), 'a default').toInclude(CASE);
    expectScopes(scopesAt(lines, 'let step: Step = (1, idle)', 'let'), 'what follows').toInclude('keyword.declaration.let.nx');
  });

  it('scopes a field as the parameter of a function', function () {
    const [fn, record] = tokenizeLines(grammar, ['let f(a: int = 1, b?: Kind) = 1', 'type R = (a: int = 1, b?: Kind)']);
    for (const text of ['a: ', 'int', '1', 'b?', 'Kind']) {
      const own = (scopes: string[]): string[] => scopes.filter(scope => !scope.startsWith('meta.') && scope !== 'source.nx');
      expect(own(scopesForSubstring(record!.line, record!.tokens, text)), text)
        .to.deep.equal(own(scopesForSubstring(fn!.line, fn!.tokens, text)));
    }
  });

  it('scopes a declaration over several lines', function () {
    const lines = tokenizeLines(grammar, ['type Option = (', '  value: string,', '  enabled: boolean = true /// On.', ')', 'type Next = { a: int }']);
    expectScopes(scopesAt(lines, '  value: string,', 'value'), 'a field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, '  enabled: boolean = true /// On.', 'enabled'), 'a field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, 'type Next = { a: int }', 'Next'), 'what follows')
      .toInclude('entity.name.type.nx')
      .toInclude('meta.definition.type.record.nx');
  });

  it('scopes the cases of a union', function () {
    const line = 'type Turn = rotate(degrees: float64) | implicit scale(by: float64) units { x } | none';
    const lines = tokenizeLines(grammar, [line, 'type Other =', '  | move(by: Offset)', '  | none']);
    for (const name of ['rotate', 'scale', 'none']) {
      expectScopes(scopesAt(lines, line, name), name).toInclude('entity.name.type.union.case.nx');
    }
    expectScopes(scopesAt(lines, line, 'degrees'), 'a field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, line, 'by'), 'a field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, '  | move(by: Offset)', 'by'), 'a field').toInclude(PROPERTY);
    expectScopes(scopesAt(lines, '  | move(by: Offset)', 'Offset'), 'a type').toInclude('entity.name.type.nx');
  });

  it('keeps an alias of a parenthesized type', function () {
    const line = 'type Rows = (<function Item:Contact />: DrawnNode)+';
    const [only] = tokenizeLines(grammar, [line]);
    expect(scopesForSubstring(line, only!.tokens, 'DrawnNode')).to.include('entity.name.type.nx');
    expect(scopesForSubstring(line, only!.tokens, '(')).to.include('punctuation.definition.type.group.nx');
  });

  it('scopes unbraced values as the values of attributes', function () {
    const line = '<Shape at=(10, -5) turn=rotate(45, about) stop=(50%, #dc2626) label=("a", <B c=(1, {n + 1}) />) last=idle />';
    const { tokens } = grammar.tokenizeLine(line, null);
    for (const number of ['10', '-5', '45', '50%', '#dc2626']) {
      const scopes = scopesForSubstring(line, tokens, number);
      expect(scopes.some(scope => scope.startsWith('constant.')), number).to.equal(true);
    }
    for (const name of ['rotate', 'about', 'idle']) {
      expect(scopesForSubstring(line, tokens, name), name).to.include(CASE);
    }
    expect(scopesForSubstring(line, tokens, '"a"')).to.include('string.quoted.double.nx');
    for (const attribute of ['at', 'turn', 'stop', 'label', 'last']) {
      expect(scopesForSubstring(line, tokens, ` ${attribute}=`.trim()), attribute).to.include('entity.other.attribute-name.nx');
    }
  });

  it('scopes braced values over several lines, and what follows them', function () {
    const lines = tokenizeLines(grammar, [
      '<Shape',
      '  points={',
      '    (0, #f00)',
      '    (1, idle)',
      '    Stop(2, State.idle)',
      '  }',
      '  fill=none',
      '/>',
      'let after = 1'
    ]);
    const braced = tokenizeLines(grammar, ['<Shape points={ 0 #f00 idle } />']);
    const alone = (text: string) => scopesAt(braced, '<Shape points={ 0 #f00 idle } />', text).at(-1);
    expect(scopesAt(lines, '    (0, #f00)', '0').at(-1)).to.equal(alone('0'));
    expect(scopesAt(lines, '    (0, #f00)', '#f00').at(-1)).to.equal(alone('#f00'));
    expect(scopesAt(lines, '    (1, idle)', 'idle').at(-1)).to.equal(alone('idle'));
    expectScopes(scopesAt(lines, '  fill=none', 'none'), 'the next attribute').toInclude(CASE);
    expectScopes(scopesAt(lines, 'let after = 1', 'let'), 'the next declaration').toInclude('keyword.declaration.let.nx');
  });

  it('scopes a construction of a value that runs over lines', function () {
    const lines = tokenizeLines(grammar, ['let stop: Stop = (', '  0,', '  idle', ')', 'let after = none']);
    expectScopes(scopesAt(lines, '  idle', 'idle'), 'a case').toInclude(CASE);
    expectScopes(scopesAt(lines, 'let after = none', 'after'), 'the next name').toInclude('entity.name.variable.nx');
  });
});
