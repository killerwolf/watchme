// The process list. It draws the view the core sends: already filtered, sorted
// and worded.

import { setWatched } from './api.js';

const $ = (id) => document.getElementById(id);

// Rows are reused across refreshes. Rebuilding the table every two seconds
// threw away scroll position and could drop a click that landed mid-refresh.
const rendered = new Map();

const keyOf = (row) => `${row.pid}:${row.started}`;

export function renderState(view) {
  renderRows([...view.watched.rows, ...view.others.rows]);

  const isEmpty = view.empty !== null;
  $('process-empty').hidden = !isEmpty;
  $('table-scroll').hidden = isEmpty;
  if (isEmpty) {
    setText($('process-empty-title'), view.empty.title);
    setText($('process-empty-hint'), view.empty.hint);
  }

  $('watch-pill').hidden = view.watched.rows.length === 0;
  setText($('watch-pill-text'), view.watched.heading);
  setText($('status-text'), view.notice ?? view.status);
}

function setText(node, text) {
  if (node.textContent !== text) {
    node.textContent = text;
  }
}

function createRow(key) {
  const row = document.createElement('tr');

  const checkCell = document.createElement('td');
  checkCell.className = 'cell-check';
  const checkbox = document.createElement('input');
  checkbox.type = 'checkbox';
  checkbox.addEventListener('change', () => {
    const { process } = rendered.get(key);
    process.watched = checkbox.checked;
    row.classList.toggle('is-watched', checkbox.checked);
    setWatched(process, checkbox.checked);
  });
  checkCell.append(checkbox);

  const pid = document.createElement('td');
  pid.className = 'cell-pid';

  const name = document.createElement('td');
  name.className = 'cell-name';

  // The command is truncated at the head rather than the tail, so the span
  // carries the text and the cell owns the ellipsis. See styles.css.
  const command = document.createElement('td');
  command.className = 'cell-cmd';
  const commandText = document.createElement('span');
  command.append(commandText);

  row.append(checkCell, pid, name, command);
  return { row, checkbox, pid, name, command, commandText, process: null };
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
  }
  entry.row.classList.toggle('is-watched', process.watched);
  // Never fight the user for the control they are currently toggling.
  if (entry.checkbox.checked !== process.watched) {
    entry.checkbox.checked = process.watched;
  }
}

function renderRows(processes) {
  const body = $('process-table-body');
  const seen = new Set();
  // insertBefore() on a subtree containing the active element blurs it, so
  // keyboard toggling would lose its place on every reorder.
  const focused = document.activeElement;
  let restoreFocus = false;
  let previous = null;

  for (const process of processes) {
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
    const expected = previous ? previous.nextSibling : body.firstChild;
    if (expected !== entry.row) {
      restoreFocus ||= entry.row.contains(focused);
      body.insertBefore(entry.row, expected);
    }
    previous = entry.row;
  }

  if (restoreFocus && document.activeElement !== focused) {
    focused.focus({ preventScroll: true });
  }

  for (const [key, entry] of rendered) {
    if (!seen.has(key)) {
      entry.row.remove();
      rendered.delete(key);
    }
  }
}
