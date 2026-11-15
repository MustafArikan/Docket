import assert from 'node:assert/strict';
import test from 'node:test';
import { bindDesktop } from '../ui/desktop.js';

// The DOM and IPC are external boundaries; the real binder owns state and dispatch.
class Button extends EventTarget {
  disabled = false;
  attributes = new Map([['aria-pressed', 'false']]);
  setAttribute(name, value) { this.attributes.set(name, value); }
  getAttribute(name) { return this.attributes.get(name); }
  removeAttribute(name) { this.attributes.delete(name); }
  click() { if (!this.disabled) this.dispatchEvent(new Event('click')); }
}

const controls = () => ({ pinButton: new Button(), topButton: new Button(), hideButton: new Button(), quitButton: new Button(), dragRegions: [] });
const snapshot = pinned => ({ pinned, alwaysOnTop: false, canAlwaysOnTop: true });
const tick = () => new Promise(resolve => setImmediate(resolve));

test('initial pin state comes from Rust, not the HTML default', async () => {
  const buttons = controls();
  await bindDesktop({ invoke: async command => {
    assert.equal(command, 'get_window_state');
    return snapshot(true);
  } }, buttons, () => {});
  assert.equal(buttons.pinButton.getAttribute('aria-pressed'), 'true');
  assert.equal(buttons.pinButton.disabled, false);
});

test('pin waits for acknowledgement and a double click sends only one command', async () => {
  const buttons = controls();
  const sent = [];
  let acknowledge;
  await bindDesktop({ invoke: async (command, args) => {
    if (command === 'get_window_state') return snapshot(false);
    sent.push([command, args]);
    return new Promise(resolve => { acknowledge = resolve; });
  } }, buttons, () => {});
  buttons.pinButton.click();
  buttons.pinButton.click();
  assert.deepEqual(sent, [['set_pinned', { pinned: true }]]);
  assert.equal(buttons.pinButton.getAttribute('aria-pressed'), 'false');
  assert.equal(buttons.pinButton.disabled, true);
  acknowledge(true);
  await tick();
  assert.equal(buttons.pinButton.getAttribute('aria-pressed'), 'true');
  assert.equal(buttons.pinButton.disabled, false);
});

test('failed pin preserves state, shows error and allows retry', async () => {
  const buttons = controls();
  const messages = [];
  await bindDesktop({ invoke: async command => {
    if (command === 'get_window_state') return snapshot(true);
    throw new Error('IPC unavailable');
  } }, buttons, message => messages.push(message));
  buttons.pinButton.click();
  await tick();
  assert.equal(buttons.pinButton.getAttribute('aria-pressed'), 'true');
  assert.equal(buttons.pinButton.disabled, false);
  assert.equal(messages.length, 1);
  assert.match(messages[0], /tekrar deneyin/i);
});

test('initial IPC failure leaves pin disabled instead of inventing state', async () => {
  const buttons = controls();
  const messages = [];
  await bindDesktop({ invoke: async () => { throw new Error('offline'); } }, buttons, m => messages.push(m));
  assert.equal(buttons.pinButton.disabled, true);
  assert.equal(messages.length, 1);
});

test('hide and exit dispatch distinct native commands and recover from errors', async () => {
  const buttons = controls();
  const sent = [];
  const messages = [];
  await bindDesktop({ invoke: async command => {
    if (command === 'get_window_state') return snapshot(false);
    sent.push(command);
    throw new Error('window operation failed');
  } }, buttons, m => messages.push(m));
  buttons.hideButton.click();
  buttons.quitButton.click();
  await tick();
  assert.deepEqual(sent, ['hide_widget', 'quit_widget']);
  assert.equal(buttons.hideButton.disabled, false);
  assert.equal(buttons.quitButton.disabled, false);
  assert.equal(messages.length, 2);
});

test('pin locks the drag regions until it is released', async () => {
  const buttons = { ...controls(), topButton: new Button(), dragRegions: [new Button()] };
  buttons.dragRegions[0].setAttribute('data-tauri-drag-region', '');
  await bindDesktop({ invoke: async (command, args) => {
    if (command === 'get_window_state') return { pinned: false, alwaysOnTop: false, canAlwaysOnTop: true };
    return args.pinned;
  } }, buttons, () => {});
  buttons.pinButton.click();
  await tick();
  assert.equal(buttons.dragRegions[0].getAttribute('data-tauri-drag-region'), undefined);
  buttons.pinButton.click();
  await tick();
  assert.equal(buttons.dragRegions[0].getAttribute('data-tauri-drag-region'), '');
});

test('always on top waits for native acknowledgement and suppresses double click', async () => {
  const buttons = { ...controls(), topButton: new Button(), dragRegions: [] };
  const sent = [];
  let acknowledge;
  await bindDesktop({ invoke: async (command, args) => {
    if (command === 'get_window_state') return { pinned: false, alwaysOnTop: false, canAlwaysOnTop: true };
    sent.push([command, args]);
    return new Promise(resolve => { acknowledge = resolve; });
  } }, buttons, () => {});
  buttons.topButton.click(); buttons.topButton.click();
  assert.deepEqual(sent, [['set_always_on_top', { enabled: true }]]);
  assert.equal(buttons.topButton.getAttribute('aria-pressed'), 'false');
  acknowledge(true);
  await tick();
  assert.equal(buttons.topButton.getAttribute('aria-pressed'), 'true');
});

test('unverified platform leaves always on top disabled', async () => {
  const buttons = { ...controls(), topButton: new Button(), dragRegions: [] };
  await bindDesktop({ invoke: async () => ({
    pinned: false, alwaysOnTop: false, canAlwaysOnTop: false
  }) }, buttons, () => {});
  assert.equal(buttons.topButton.disabled, true);
});
