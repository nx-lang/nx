// Tokenization tests for spreads in a property list: `...look`, beside `<function ... />`.
import type { IGrammar } from 'vscode-textmate';
import { expectScopes, loadGrammar, scopesAt, tokenizeLines } from './helpers.js';

describe('NX property spreads', function () {
  let grammar: IGrammar;

  before(async function () {
    grammar = await loadGrammar();
  });

  it('scopes the dots as an operator and the operand as an expression', function () {
    const result = tokenizeLines(grammar, [
      'let a = <Box ...theme.card padding=24 />',
      'let b = <Box padding={theme.card} />',
      'let c = <Box ...env.look gap=2 />',
      'let d = <Box ...{cardLook(12)} gap=2 />',
      'let e = <Box title="A" ...wide tone=quiet ...{wide} />',
      'type View = <function ... />: object'
    ]);

    expectScopes(scopesAt(result, 'let a', '...'), '...').toInclude('keyword.operator.spread.nx');
    expectScopes(scopesAt(result, 'let a', 'theme.card'), 'theme.card').toInclude('entity.name.qualifier.nx');
    expectScopes(scopesAt(result, 'let b', 'theme.card'), 'theme.card').toInclude('entity.name.qualifier.nx');
    expectScopes(scopesAt(result, 'let a', 'padding'), 'padding').toInclude('entity.other.attribute-name.nx');
    expectScopes(scopesAt(result, 'let c', 'env'), 'env').toInclude('support.variable.env.nx');
    expectScopes(scopesAt(result, 'let c', 'gap'), 'gap').toInclude('entity.other.attribute-name.nx');
    expectScopes(scopesAt(result, 'let d', '...'), '...').toInclude('keyword.operator.spread.nx');
    expectScopes(scopesAt(result, 'let d', '12'), '12').toInclude('meta.values-braced-expression.nx');
    expectScopes(scopesAt(result, 'let d', 'gap'), 'gap')
      .toInclude('entity.other.attribute-name.nx')
      .toNotInclude('meta.attribute.spread.nx');
    expectScopes(scopesAt(result, 'let e', '...'), '...').toInclude('keyword.operator.spread.nx');
    expectScopes(scopesAt(result, 'let e', 'wide'), 'wide').toInclude('entity.name.qualifier.nx');
    expectScopes(scopesAt(result, 'let e', '...', 2), '...').toInclude('keyword.operator.spread.nx');
    expectScopes(scopesAt(result, 'type View', '...'), '...')
      .toInclude('punctuation.definition.parameters.ellipsis.nx')
      .toNotInclude('keyword.operator.spread.nx');
  });

  it('scopes a spread on its own line, in a condition and in text', function () {
    const result = tokenizeLines(grammar, [
      'let a = <Box',
      '  ...first',
      '  if isWide { ...second gap=2 }',
      '/>',
      'let b = <Text>Hello <Bold ...third /> there</Text>'
    ]);

    for (const [line, operand] of [['  ...first', 'first'], ['  if', 'second'], ['let b', 'third']] as const) {
      expectScopes(scopesAt(result, line, '...'), `... of ${operand}`).toInclude('keyword.operator.spread.nx');
      expectScopes(scopesAt(result, line, operand), operand).toInclude('entity.name.qualifier.nx');
    }
    expectScopes(scopesAt(result, '  if', 'gap'), 'gap').toInclude('entity.other.attribute-name.nx');
  });
});
