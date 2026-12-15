/**
 * ESLint rule: no fixed text in the markup of a component. Text nodes, text attributes
 * (label, title, placeholder, alt…) and the strings an expression in them shows ({'Brani'},
 * label={playing ? 'Pausa' : 'Riproduci'}) must come from the messages of web/messages instead
 * (docs/i18n.md). A text made of digits and symbols passes.
 */

// Attributes and props that hold text for people: alt, aria-label, title, subtitle, the text of a
// Tooltip, the description of a Dialog, the error and hint of a TextField, closeLabel, valueText…
// but not aria-labelledby, whose value is a list of ids.
const textAttribute =
  /^(alt|label|title|subtitle|text|description|error|hint|placeholder|aria-(label|description|placeholder|roledescription|valuetext))$|[a-z](Label|Text|Title|Placeholder|Description)$/;
const letter = /\p{L}/u;
// The name of the app is the same in every language.
const allowed = new Set(['melodico']);

/** @param {string} text */
const isFixed = (text) => letter.test(text) && !allowed.has(text.trim());

/**
 * The string literals an expression can show: itself, both branches of a condition, both sides of
 * ||, ?? and +, the parts of a template, the result of an arrow. Arguments of calls are not shown text
 * (m.x({ kind: 'album' }), formatNumber(n, 'en')), so they pass.
 * @param {any} node
 * @returns {{ node: any, text: string }[]}
 */
function shownStrings(node) {
  switch (node?.type) {
    case 'Literal':
      return typeof node.value === 'string' ? [{ node, text: node.value }] : [];
    case 'TemplateLiteral':
      return [
        { node, text: node.quasis.map((/** @type {any} */ q) => q.value.cooked).join('…') },
        ...node.expressions.flatMap(shownStrings)
      ];
    case 'ConditionalExpression':
      return [...shownStrings(node.consequent), ...shownStrings(node.alternate)];
    case 'BinaryExpression':
      if (node.operator !== '+') return [];
    // falls through: a sum shows both sides, as || and ?? do
    case 'LogicalExpression':
      return [...shownStrings(node.left), ...shownStrings(node.right)];
    case 'ArrowFunctionExpression':
      return node.body.type === 'BlockStatement' ? [] : shownStrings(node.body);
    case 'TSAsExpression':
    case 'TSNonNullExpression':
    case 'TSSatisfiesExpression':
      return shownStrings(node.expression);
    default:
      return [];
  }
}

/** @type {import('eslint').Rule.RuleModule} */
export default {
  meta: {
    type: 'problem',
    docs: { description: 'Text in components comes from the translated messages' },
    messages: { fixed: 'Fixed text "{{text}}": add a message to web/messages (docs/i18n.md).' },
    schema: []
  },
  create(context) {
    /** @param {any} node @param {string} text */
    const report = (node, text) =>
      context.report({ node, messageId: 'fixed', data: { text: text.trim() } });
    /** @param {any} expression */
    const checkExpression = (expression) => {
      for (const { node, text } of shownStrings(expression)) if (isFixed(text)) report(node, text);
    };
    return {
      /** @param {any} node svelte-eslint-parser's SvelteText */
      SvelteText(node) {
        if (node.parent.type !== 'SvelteStyleElement' && isFixed(node.value))
          report(node, node.value);
      },
      /** @param {any} node svelte-eslint-parser's SvelteMustacheTag: {expression} in the markup */
      SvelteMustacheTag(node) {
        // Inside an attribute or a directive the attribute decides (below).
        if (node.kind === 'text' && !/Attribute|Directive/.test(node.parent.type))
          checkExpression(node.expression);
      },
      /** @param {any} node svelte-eslint-parser's SvelteAttribute */
      SvelteAttribute(node) {
        if (!textAttribute.test(node.key.name)) return;
        for (const part of node.value) {
          if (part.type === 'SvelteLiteral' && isFixed(part.value)) report(part, part.value);
          if (part.type === 'SvelteMustacheTag') checkExpression(part.expression);
        }
      }
    };
  }
};
