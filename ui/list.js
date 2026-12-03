// The process list. It draws the view the core sends: already filtered, sorted
// and worded.

import { setWatched } from './api.js';

const $ = (id) => document.getElementById(id);

// Rows are reused across refreshes. Rebuilding the table every two seconds
// threw away scroll position and could drop a click that landed mid-refresh.
const rendered = new Map();

const keyOf = (row) => `${row.pid}:${row.started}`;

let announceNext = false;

// The status bar changes on its own every few seconds, so it is read out only
// after something the user did.
export function announceNextState() {
  announceNext = true;
}

export function renderState(view) {
  renderRows(view);

  const isEmpty = view.empty !== null;
  $('process-empty').hidden = !isEmpty;
  $('table-scroll').hidden = isEmpty;
  if (isEmpty) {
    setText($('process-empty-title'), view.empty.title);
    setText($('process-empty-hint'), view.empty.hint);
    $('empty-clear').hidden = !view.empty.filtered;
  }

  setText($('status-text'), view.status);
  setText($('notice'), view.notice ?? '');
  if (announceNext) {
    announceNext = false;
    setText($('announcement'), view.status);
  }
}

function setText(node, text) {
  if (node.textContent !== text) {
    node.textContent = text;
  }
}

function element(tag, className, ...children) {
  const node = document.createElement(tag);
  node.className = className;
  node.append(...children);
  return node;
}

function createRow(key) {
  const checkbox = element('input', 'check');
  checkbox.type = 'checkbox';
  const name = element('span', 'name');
  // The command is truncated at the head rather than the tail. See styles.css.
  const commandText = element('span', 'cmd__text');
  const commandClip = element('span', 'cmd__clip', commandText);
  const command = element('span', 'cmd', commandClip);
  const pid = element('td', 'cell-pid');
  const row = element(
    'tr',
    'process',
    element('td', 'cell-check', checkbox),
    element('td', 'cell-main', name, command),
    pid
  );

  checkbox.addEventListener('change', () => {
    const { process } = rendered.get(key);
    process.watched = checkbox.checked;
    row.classList.toggle('is-watched', checkbox.checked);
    announceNextState();
    setWatched(process, checkbox.checked);
  });

  return {
    row,
    checkbox,
    pid,
    name,
    command,
    commandClip,
    commandText,
    process: null,
  };
}

function updateRow(entry, process) {
  entry.process = process;
  setText(entry.pid, String(process.pid));
  if (entry.name.textContent !== process.name) {
    entry.name.textContent = process.name;
    entry.name.title = process.name;
    entry.checkbox.setAttribute('aria-label', `Watch ${process.name}`);
  }
  if (entry.commandText.textContent !== process.cmd) {
    entry.commandText.textContent = process.cmd;
    entry.command.title = process.cmd;
    uncut.add(entry);
  }
  entry.row.classList.toggle('is-watched', process.watched);
  // Never fight the user for the control they are currently toggling.
  if (entry.checkbox.checked !== process.watched) {
    entry.checkbox.checked = process.watched;
  }
}

// Rows whose command has not been measured since it changed.
const uncut = new Set();

// All the reads, then all the writes: the page is laid out once.
function cutCommands(entries) {
  const cuts = [...entries].map(({ command, commandClip, commandText }) => {
    const room = command.clientWidth;
    const full = commandText.getBoundingClientRect().width;
    if (full <= room) {
      return [command, commandClip, null];
    }
    // The font is monospaced: no character is cut in two, and one makes room
    // for the ellipsis.
    const character = full / commandText.textContent.length;
    const width = (Math.floor(room / character) - 1) * character;
    return [command, commandClip, width];
  });
  for (const [command, clip, width] of cuts) {
    command.classList.toggle('is-cut', width !== null);
    clip.style.width = width === null ? '' : `${Math.max(width, 0)}px`;
  }
}

new ResizeObserver(() => cutCommands(rendered.values())).observe(
  $('table-scroll')
);

function renderRows(view) {
  // insertBefore() on a subtree containing the active element blurs it, so
  // keyboard toggling would lose its place on every reorder.
  const focused = document.activeElement;
  const seen = new Set();
  renderSection('watched', view.watched, seen);
  renderSection('other', view.others, seen);

  for (const [key, entry] of rendered) {
    if (!seen.has(key)) {
      entry.row.remove();
      rendered.delete(key);
    }
  }
  cutCommands(uncut);
  uncut.clear();
  if (document.activeElement !== focused && focused.isConnected) {
    focused.focus({ preventScroll: true });
  }
}

function renderSection(name, { heading, rows }, seen) {
  const body = $(`${name}-rows`);
  body.hidden = rows.length === 0;
  setText($(`${name}-heading`), heading);

  let previous = body.firstElementChild;
  for (const process of rows) {
    const key = keyOf(process);
    seen.add(key);
    let entry = rendered.get(key);
    if (!entry) {
      entry = createRow(key);
      rendered.set(key, entry);
    }
    updateRow(entry, process);

    // Move into place only when the order actually changed, so rows the user
    // is hovering or clicking are left alone.
    if (previous.nextElementSibling !== entry.row) {
      previous.after(entry.row);
    }
    previous = entry.row;
  }
}
