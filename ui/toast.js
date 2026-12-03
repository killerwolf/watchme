// The message shown inside the panel when a notification cannot be sent.

let toast = null;
let timer = null;

export function showFallbackNotification(message, kind) {
  toast?.remove();
  clearTimeout(timer);

  // Built through the DOM rather than innerHTML: `message` can carry a
  // process name, so text controlled by any local process.
  toast = document.createElement('div');
  toast.className = kind === 'error' ? 'toast toast--error' : 'toast';
  toast.setAttribute('role', 'status');
  const text = document.createElement('span');
  text.className = 'toast__text';
  text.textContent = message;
  toast.append(text);
  document.body.append(toast);

  timer = setTimeout(() => {
    toast?.remove();
    toast = null;
  }, 4000);
}

// Modules keep their names to themselves; this one stays reachable for manual
// smoke testing.
window.showFallbackNotification = showFallbackNotification;
