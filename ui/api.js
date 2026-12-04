// Everything the page can ask of the Rust core, and everything it hears back.
// The contract is src-tauri/src/ipc.rs.

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

export const setView = (query, listOpen) =>
  invoke('set_view', { query, listOpen });

export const setWatched = ({ pid, started, name }, watched) =>
  invoke('set_watched', { id: { pid, started }, name, watched });

export const getPreferences = () => invoke('get_preferences');

export const checkExpression = (source) =>
  invoke('check_expression', { source });

export const savePreferences = (patch) => invoke('save_preferences', { patch });

export const dismiss = () => invoke('dismiss');

export const quit = () => invoke('quit');

export const onState = (handler) =>
  listen('state', ({ payload }) => handler(payload));

export const onToast = (handler) =>
  listen('toast', ({ payload }) => handler(payload));

export const onShown = (handler) => listen('shown', handler);
