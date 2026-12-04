import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const css = readFileSync('ui/styles.css', 'utf8');
const html = readFileSync('ui/index.html', 'utf8');

function tokens(block) {
  return Object.fromEntries(
    [...block.matchAll(/--([a-z-]+):\s*(#[0-9a-f]{6});/g)].map((m) => [
      m[1],
      m[2],
    ])
  );
}

const roots = [...css.matchAll(/:root \{([^}]*)\}/g)].map((m) => m[1]);
const light = tokens(roots[0]);
const dark = { ...light, ...tokens(roots[1]) };

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const c = Number.parseInt(hex.slice(at, at + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a, b) {
  const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
}

const TEXT = [
  ['text', 'bg'],
  ['text', 'raised'],
  ['text', 'row-watched-hover'],
  ['text-muted', 'bg'],
  ['text-muted', 'raised'],
  ['text-muted', 'sunken'],
  ['text-muted', 'track'],
  ['text-muted', 'row-watched'],
  ['text-muted', 'row-watched-hover'],
  ['danger', 'bg'],
  ['danger', 'raised'],
  ['on-accent', 'accent'],
  ['on-toast', 'toast'],
  ['on-toast', 'danger-toast'],
];
const SHAPES = [
  ['outline', 'bg'],
  ['outline', 'raised'],
  ['accent', 'bg'],
  ['accent', 'raised'],
  ['accent', 'sunken'],
  ['accent', 'row-watched'],
  ['toast-edge', 'bg'],
];

for (const [name, palette] of Object.entries({ light, dark })) {
  test(`the ${name} palette is readable`, () => {
    for (const [pairs, least] of [
      [TEXT, 4.5],
      [SHAPES, 3],
    ]) {
      for (const [front, back] of pairs) {
        const ratio = contrast(palette[front], palette[back]);
        assert.ok(ratio >= least, `${front} on ${back}: ${ratio.toFixed(2)}`);
      }
    }
  });
}

test('no text is smaller than 12px', () => {
  const sizes = [...css.matchAll(/font(?:-size)?:[^;]*?([\d.]+)px/g)];
  assert.ok(sizes.length > 5);
  for (const [rule, size] of sizes) {
    assert.ok(Number(size) >= 12, rule);
  }
});

test('the list stays a table, with a header for every column', () => {
  assert.match(html, /<table[^>]*aria-label="Processes"/);
  assert.equal(html.match(/<th scope="col">/g).length, 3);
  assert.doesNotMatch(css, /\.(process|section|process-table) \{[^}]*display:/);
});
