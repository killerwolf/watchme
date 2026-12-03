// Wires the page: tabs, filter field, quit button. Everything else comes from
// the core as a `state` event.

import {
  dismiss,
  onShown,
  onState,
  onToast,
  quit,
  setView,
} from './api.js';
import { renderState } from './list.js';
import { loadPreferences, setUpPreferences } from './preferences.js';
import { showFallbackNotification } from './toast.js';

const filter = document.getElementById('filter-input');
const filterClear = document.getElementById('filter-clear');
const tabs = [...document.querySelectorAll('[role="tab"]')];

let activeTab = 'processes';

const refresh = () => setView(filter.value, activeTab === 'processes');

function activateTab(name) {
  activeTab = name;
  for (const tab of tabs) {
    const isActive = tab.dataset.tab === name;
    tab.classList.toggle('is-active', isActive);
    tab.setAttribute('aria-selected', String(isActive));
    document
      .getElementById(tab.getAttribute('aria-controls'))
      .classList.toggle('is-active', isActive);
  }
  refresh();
  if (name === 'preferences') {
    loadPreferences();
  }
}

for (const tab of tabs) {
  tab.addEventListener('click', () => activateTab(tab.dataset.tab));
}

let filterTimer = null;

filter.addEventListener('input', () => {
  clearTimeout(filterTimer);
  filterTimer = setTimeout(applyFilter, 200);
});

function applyFilter() {
  filterClear.hidden = filter.value === '';
  refresh();
}

function clearFilter() {
  clearTimeout(filterTimer);
  filter.value = '';
  filter.focus();
  applyFilter();
}

// Escape clears the filter, then closes the panel.
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || event.isComposing) {
    return;
  }
  event.preventDefault();
  if (event.target === filter && filter.value !== '') {
    clearFilter();
  } else {
    dismiss();
  }
});

filterClear.addEventListener('click', clearFilter);
document.getElementById('quit-app-button').addEventListener('click', quit);
setUpPreferences();

await Promise.all([
  onShown(() => {
    if (activeTab === 'processes') {
      filter.focus({ preventScroll: true });
    }
  }),
  onState(renderState),
  onToast(({ message, kind }) => showFallbackNotification(message, kind)),
]);
activateTab('processes');
