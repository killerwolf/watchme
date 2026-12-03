import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

const files = readdirSync('ui').map((name) => [
  name,
  readFileSync(`ui/${name}`, 'utf8'),
]);
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));

test('the page loads nothing remote and opens no connection', () => {
  for (const [name, text] of files) {
    const loads = text.match(
      /(?:src|href|url)\s*[=(]\s*["']?\s*(?:https?:)?\/\/|@import|\bfetch\s*\(|XMLHttpRequest|WebSocket|EventSource|sendBeacon|RTCPeerConnection|import\s*\(/g
    );
    assert.equal(loads, null, name);
  }
});

test('everything the page refers to is shipped with it', () => {
  const names = new Set(files.map(([name]) => name));
  const html = files.find(([name]) => name === 'index.html')[1];
  for (const [, target] of html.matchAll(/(?:src|href)="([^"#]+)"/g)) {
    assert.ok(names.has(target), target);
  }
  for (const [name, text] of files) {
    for (const [, target] of text.matchAll(/from '\.\/([^']+)'/g)) {
      assert.ok(names.has(target), `${name} imports ${target}`);
    }
  }
  assert.equal(config.build.frontendDist, '../ui');
});

test('process names never become markup', () => {
  for (const [name, text] of files) {
    assert.doesNotMatch(
      text,
      /\.(inner|outer)HTML|insertAdjacentHTML|document\.write/,
      name
    );
  }
});

test('the page calls the commands the core offers, and no other', () => {
  const api = files.find(([name]) => name === 'api.js')[1];
  const app = readFileSync('src-tauri/src/app.rs', 'utf8');
  const called = [...api.matchAll(/invoke\('([a-z_]+)'/g)].map((m) => m[1]);
  const offered = [...app.matchAll(/ipc::([a-z_]+),/g)].map((m) => m[1]);
  assert.deepEqual(called.sort(), offered.sort());
});

test('the content security policy lets nothing out', () => {
  const { csp } = config.app.security;
  assert.match(csp, /default-src 'none'/);
  assert.match(csp, /connect-src ipc:;/);
  assert.doesNotMatch(csp, /https?:|wss?:|\*|unsafe-/);
  assert.equal(config.build.devUrl, undefined);
  const html = files.find(([name]) => name === 'index.html')[1];
  assert.doesNotMatch(html, /Content-Security-Policy|<style|\sstyle=/);
});

test('the page may only listen, and move or zoom its window', () => {
  assert.deepEqual(readdirSync('src-tauri/capabilities'), ['default.json']);
  const { permissions, windows, remote } = JSON.parse(
    readFileSync('src-tauri/capabilities/default.json', 'utf8')
  );
  assert.deepEqual(windows, ['main']);
  assert.equal(remote, undefined);
  assert.deepEqual(permissions, [
    'core:event:allow-listen',
    'core:event:allow-unlisten',
    'core:window:allow-start-dragging',
    'core:window:allow-internal-toggle-maximize',
  ]);
});
