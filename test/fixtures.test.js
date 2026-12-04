import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

// The fixtures are recorded from JavaScriptCore (tools/record-fixtures.sh) and
// hold the Rust core to what JavaScript answered. V8 giving the same answers
// is what makes them JavaScript's semantics and not one engine's.
test('Node gives the recorded answers', () => {
  const recorded = readFileSync('test/fixtures/javascript.json', 'utf8');
  const answered = execFileSync(
    process.execPath,
    ['tools/record-fixtures.js'],
    {
      encoding: 'utf8',
    }
  );
  assert.deepEqual(JSON.parse(answered), JSON.parse(recorded));
});
