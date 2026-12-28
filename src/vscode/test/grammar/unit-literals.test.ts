// A number with a unit is a number and a unit, and `units` is a keyword only where it starts a
// clause.
import { expect } from 'chai';
import type { IGrammar } from 'vscode-textmate';
import { loadGrammar, scopesForSubstring } from './helpers.js';

describe('NX unit literals', function () {
  let grammar: IGrammar;

  before(async function () {
    grammar = await loadGrammar();
    expect(grammar).to.exist;
  });

  function scopes(line: string, text: string): string[] {
    return scopesForSubstring(line, grammar.tokenizeLine(line, null).tokens, text);
  }

  for (const [line, number, unit] of [
    ['let x: Opacity = 50%', '50', '%'],
    ['let x = {50%}', '50', '%'],
    ['let x = { d + 1.5s + 50ms }', '1.5', 's'],
    ['let x = { d + 1.5s + 50ms }', '50', 'ms'],
    ['let x = { d * 25% }', '25', '%'],
    ['let x = <Box width=12px />', '12', 'px'],
    ['let x = <Box turn=-90deg />', '90', 'deg'],
    ['let x = <Grid columns={1fr 2fr} />', '2', 'fr'],
    ['let x = {c.hsl(0.5turn, 40%, 60%)}', '0.5', 'turn'],
    ['let x = {c.hsl(0.5turn, 40%, 60%)}', '40', '%'],
    ['let x = {0s..=1.5e3ms}', '1.5e3', 'ms'],
    ['let x = {if yes { 5% } else { 7in }}', '5', '%'],
    ['let x = {if yes { 5% } else { 7in }}', '7', 'in'],
    ['type Box = { gap: Spacing = 8px }', '8', 'px'],
  ] as const) {
    it(`scopes \`${number}${unit}\` in \`${line}\``, function () {
      expect(scopes(line, number).join(' ')).to.include('constant.numeric');
      // The unit is found by the token that starts right after the number.
      const { tokens } = grammar.tokenizeLine(line, null);
      const at = line.indexOf(`${number}${unit}`) + number.length;
      const token = tokens.find((candidate) => candidate.startIndex === at && candidate.endIndex === at + unit.length);
      expect(token?.scopes).to.include('keyword.other.unit.nx');
    });
  }

  it('keeps a remainder an operator', function () {
    for (const line of ['let x = {n % 2}', 'let x = {10 % n}', 'let x = {10 %3}']) {
      expect(scopes(line, '%')).to.include('keyword.operator.arithmetic.nx');
      expect(scopes(line, '%')).to.not.include('keyword.other.unit.nx');
    }
  });

  it('keeps numbers without a unit as they were', function () {
    expect(scopes('let x = {0xFF}', '0xFF')).to.include('constant.numeric.hex.nx');
    expect(scopes('let x = {1.5e3}', '1.5e3')).to.include('constant.numeric.float.nx');
    expect(scopes('let x = {blue600 h2o}', 'blue600')).to.not.include('keyword.other.unit.nx');
    expect(scopes('let x: Color = #12ab34', '#12ab34')).to.include('constant.other.color.nx');
  });

  it('leaves element text alone', function () {
    expect(scopes('<p>Save 50% today</p>', '50%').join(' ')).to.not.include('keyword.other.unit');
  });

  for (const line of [
    'type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }',
    'type Length = px { value: float64 } units { ms  s=1000 } | auto',
  ]) {
    it(`scopes the clause in \`${line}\``, function () {
      expect(scopes(line, 'units')).to.include('keyword.other.units.nx');
      expect(scopes(line, 'ms')).to.include('keyword.other.unit.nx');
      expect(scopes(line, '1000').join(' ')).to.include('constant.numeric');
      expect(scopes(line, 'where').join(' ')).to.not.include('meta.type.units.nx');
    });
  }

  it('scopes a clause of a case on its own line, and a percentage', function () {
    let state = grammar.tokenizeLine('type Length =', null).ruleStack;
    const line = '  | percent { value: float64 } units { %=0.01 }';
    const { tokens, ruleStack } = grammar.tokenizeLine(line, state);
    expect(scopesForSubstring(line, tokens, 'units')).to.include('keyword.other.units.nx');
    expect(scopesForSubstring(line, tokens, '%')).to.include('keyword.other.unit.nx');
    expect(scopesForSubstring(line, tokens, '0.01')).to.include('constant.numeric.float.nx');
    state = ruleStack;
    const next = '  | auto';
    expect(scopesForSubstring(next, grammar.tokenizeLine(next, state).tokens, 'auto')).to.include(
      'entity.name.type.union.case.nx'
    );
  });

  it('scopes `optional` only before a clause', function () {
    const line = 'type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }';
    expect(scopes(line, 'optional')).to.include('storage.modifier.optional.nx');
    expect(scopes(line, 'units')).to.include('keyword.other.units.nx');
    for (const other of ['type Field = { optional: boolean }', 'type A = | optional | none', 'let optional = 3']) {
      expect(scopes(other, 'optional')).to.not.include('storage.modifier.optional.nx');
    }
  });

  it('keeps `units` a name elsewhere', function () {
    for (const line of [
      'type Order = { units: int }',
      'let units = 3',
      'let total = {units * 2}',
      'type U = | units { count: int }',
    ]) {
      expect(scopes(line, 'units')).to.not.include('keyword.other.units.nx');
    }
  });

  it('scopes what hover says a number stands for', function () {
    const line = '(number) 1500: float64 where finite && >= 0.0';
    expect(scopes(line, '1500')).to.include('constant.numeric.nx');
    expect(scopes(line, 'float64')).to.include('support.type.primitive.nx');
    expect(scopes(line, 'where')).to.include('keyword.other.where.nx');
  });
});
