// The Preferences tab. Nothing applies before Save.

import { checkExpression, getPreferences, savePreferences } from './api.js';

const $ = (id) => document.getElementById(id);
const SWITCHES = ['autoLaunch', 'desktopNotifications', 'notificationSound'];

export async function loadPreferences() {
  const preferences = await getPreferences();
  for (const id of SWITCHES) {
    $(id).checked = preferences[id];
  }
  $('prefilterRegex').value = preferences.prefilterRegex;
  await validate();
}

export function setUpPreferences() {
  $('prefilterRegex').addEventListener('input', validate);
  $('savePreferences').addEventListener('click', save);
}

// Answers can come back out of order; only the last question counts.
let lastCheck = 0;

async function validate() {
  lastCheck += 1;
  const check = lastCheck;
  const message = await checkExpression($('prefilterRegex').value);
  if (check === lastCheck) {
    showError(message);
  }
}

function showError(message) {
  const error = $('prefilterRegex-error');
  error.hidden = message === null;
  error.textContent = message ?? '';
  if (message === null) {
    $('prefilterRegex').removeAttribute('aria-invalid');
  } else {
    $('prefilterRegex').setAttribute('aria-invalid', 'true');
  }
}

async function save() {
  const patch = { prefilterRegex: $('prefilterRegex').value };
  for (const id of SWITCHES) {
    patch[id] = $(id).checked;
  }
  lastCheck += 1;
  const { outcome, message } = await savePreferences(patch);
  if (outcome === 'invalid') {
    showError(message);
    $('prefilterRegex').focus();
    return;
  }
  showError(null);
  if (outcome === 'saved') {
    flashSaved();
  }
}

let savedTimer = null;

function flashSaved() {
  $('prefs-saved').textContent = 'Saved';
  clearTimeout(savedTimer);
  savedTimer = setTimeout(() => {
    $('prefs-saved').textContent = '';
  }, 1800);
}
