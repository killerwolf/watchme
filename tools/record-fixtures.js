// Records what the JavaScript implementation of WatchMe 0.12.0 answers, so the
// Rust core can be held to it. Run by tools/record-fixtures.sh inside
// JavaScriptCore, the engine WKWebView uses; plain ES2020, no module system,
// so Node can run the very same file.
//
// Every input is synthetic: real command lines can carry secrets.

const processes = [
  [8841, 'cargo', '/Users/dev/.cargo/bin/cargo build --release'],
  [9120, 'ffmpeg', 'ffmpeg -i rushes.mov -c:v libx264 master.mp4'],
  [561, 'Finder', '/System/Library/CoreServices/Finder.app/Finder'],
  [1, 'launchd', '/sbin/launchd'],
  [7713, 'node', 'node /Users/dev/app/node_modules/.bin/vite'],
  [7714, 'node', 'node --test test/*.test.js'],
  [77, 'Node Helper (GPU)', ''],
  [2210, 'postgres', 'postgres: checkpointer'],
  [6021, 'python3', 'python3 manage.py migrate'],
  [300, 'Électron', '/Applications/Électron.app/É'],
  [301, 'electron', 'İstanbul ΣΊΣΥΦΟΣ'],
  [302, '😀 app', '/Applications/😀.app'],
  [303, 'a_b-c.d', '[kworker/0:1]'],
  [304, '', 'nameless'],
].map(([pid, name, cmd]) => ({ pid, name, cmd }));

// renderer.js, listProcesses(): the filter field.
function filterPids(value) {
  const filterValue = value.trim().toLowerCase();
  return processes
    .filter(
      (proc) =>
        filterValue === '' ||
        proc.name.toLowerCase().includes(filterValue) ||
        proc.cmd.toLowerCase().includes(filterValue)
    )
    .map((proc) => proc.pid);
}

const filters = [
  '',
  '   ',
  'node',
  'NODE',
  '  Node ',
  '﻿node ',
  '\u0085node',
  'é',
  'É',
  'É',
  'i̇stanbul',
  'İ',
  'σίσυφος',
  'ΣΊΣΥΦΟΣ',
  '😀',
  'helper (',
  '.*',
  'zzz',
  '--test',
  '/',
];

// renderer.js, compilePrefilter(): new RegExp(source.trim(), 'i') tested on the
// name, then on the command.
function prefilterPids(source) {
  const trimmed = source.trim();
  if (!trimmed) {
    return processes.map((proc) => proc.pid);
  }
  let pattern;
  try {
    pattern = new RegExp(trimmed, 'i');
  } catch {
    return null;
  }
  return processes
    .filter((proc) => pattern.test(proc.name) || pattern.test(proc.cmd))
    .map((proc) => proc.pid);
}

const expressions = [
  '',
  '  ',
  'node|cargo|python',
  '^node$',
  '^(?!.*Helper).*node',
  '^(?!.*(Helper|postgres)).+$',
  '(?<=cargo )build',
  '(?<!/)node\\b',
  '(?<word>no)de \\k<word>',
  '(n)o\\1?de',
  '\\bnode\\b',
  '[^]',
  '[]',
  '.',
  '^.$',
  '^.. app$',
  '^\\W',
  '\\u00e9',
  '\\xe9',
  'é',
  'É',
  '^\\u{1F600}',
  'a{',
  '{1',
  'x{,3}',
  ']',
  '}',
  '\\-',
  '\\_',
  '\\1',
  '\\8',
  '\\a',
  '\\c',
  '\\cA',
  '[\\c]',
  '[a-\\d]',
  '[\\w-z]',
  'a{0}',
  '^\\S+$',
  '^\\s*$',
  '\\0',
  '\\07',
  '(?=n)*node',
  '(?=n)+',
  '(?:)',
  '()',
  'n(?:o(?:d(?:e)?)?)?$',
  '\\d{3,}',
  '\\p{L}',
  '\\u{61}',
  '[[:alpha:]]',
  'node(?=\\s--test)',
  'straße',
  'K',
  'σ',
  '^İ',
  '[а-я]',
  '[^😀]{2}app',
  '\\ud83d',
  '[\\u{61}]$',
  '\\\\u{2}',
  '\\/',
  '\\.',
  '[😀]',
  '^[^x]$',
  // U+017F is left out on purpose: JavaScriptCore on macOS 13 folds it to `s`
  // without the `u` flag, which the specification and V8 do not.
  // Modifiers such as (?i:…) are left out too: newer JavaScript accepts them,
  // the one on macOS 13 does not.
  // refused
  '(',
  ')',
  '[',
  '*',
  '+',
  '?',
  'a**',
  '(?<n>a)(?<n>b)',
  '\\',
  '[b-a]',
  '(?',
  '(?<=a)*',
  'a{2,1}',
  '(?<1>a)',
  '(?<n>a)\\k<m>',
  'node|(cargo',
  '(?P<n>a)',
].map((source) => ({ source, pids: prefilterPids(source) }));

// renderer.js, listProcesses(): localeCompare on the name, then the PID.
const names = [
  'cargo',
  'Finder',
  'launchd',
  'Cargo',
  'CARGO',
  'node',
  'Node',
  'node 2',
  'node-2',
  'node_2',
  'node.2',
  'node2',
  'node10',
  '_node',
  '-bash',
  'bash',
  '.hidden',
  '(sd-pam)',
  '[kworker]',
  'Électron',
  'électron',
  'electron',
  'Electron',
  'élan',
  'zsh',
  'Zoom',
  'ångström',
  'Ångström',
  'ñandu',
  'nandu',
  'œuvre',
  'oeuvre',
  'straße',
  'strasse',
  '日本',
  'яндекс',
  'αβγ',
  '😀',
  '',
  ' ',
  'a b',
  'ab',
  'a-b',
  'a_b',
  "a'b",
  'a+b',
  'a(b',
  'com.apple.WebKit.GPU',
  'com.apple.webkit.gpu',
  'com.apple.WebKit',
  'Google Chrome He',
  'Google Chrome',
  'GoogleUpdater',
  '1password',
  '3proxy',
  'mds_stores',
  'mds',
  'mdworker',
  'mdworker_shared',
  'distnoted',
  'UserEventAgent',
  'loginwindow',
];

const fixtures = {
  processes,
  filters: filters.map((value) => ({
    value,
    shown: value.trim().toLowerCase(),
    pids: filterPids(value),
  })),
  expressions,
  // Same name twice: the PID decides, so the sort never depends on input order.
  sorted: names
    .map((name, index) => ({ name, pid: 1000 - index }))
    .concat([{ name: 'node', pid: 5 }])
    .sort((a, b) => a.name.localeCompare(b.name) || a.pid - b.pid),
};

const text = JSON.stringify(fixtures, null, 1);
if (typeof process === 'object') {
  console.log(text);
} else {
  // osascript prints what run() returns.
  globalThis.run = () => text;
}
