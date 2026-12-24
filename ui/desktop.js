export async function bindDesktop(core, { pinButton, topButton, hideButton, quitButton, dragRegions = [] }, showToast) {
  pinButton.disabled = true;
  topButton.disabled = true;

  for (const [button, command] of [[hideButton, 'hide_widget'], [quitButton, 'quit_widget']]) {
    button.addEventListener('click', async () => {
      if (button.disabled) return;
      button.disabled = true;
      try {
        await core.invoke(command);
      } catch {
        showToast('Window action failed · try again.');
      } finally {
        button.disabled = false;
      }
    });
  }

  function applyPinned(pinned) {
    if (typeof pinned !== 'boolean') throw new Error('Invalid pin state');
    pinButton.setAttribute('aria-pressed', String(pinned));
    pinButton.setAttribute('aria-label', pinned ? 'Unpin' : 'Pin panel');
    pinButton.title = pinned ? 'Unpin' : 'Pin';
    for (const region of dragRegions) {
      if (pinned) region.removeAttribute('data-tauri-drag-region');
      else region.setAttribute('data-tauri-drag-region', '');
    }
  }

  function applyTop(enabled) {
    if (typeof enabled !== 'boolean') throw new Error('Invalid window state');
    topButton.setAttribute('aria-pressed', String(enabled));
  }

  try {
    const state = await core.invoke('get_window_state');
    applyPinned(state.pinned);
    applyTop(state.alwaysOnTop);
    pinButton.disabled = false;
    topButton.disabled = state.canAlwaysOnTop !== true;
    if (topButton.disabled) topButton.title = 'Not yet verified on this platform';
  } catch {
    showToast('Could not read the window state · reopen the app.');
    return;
  }

  for (const [button, command, argument, apply] of [
    [pinButton, 'set_pinned', 'pinned', applyPinned],
    [topButton, 'set_always_on_top', 'enabled', applyTop]
  ]) {
    button.addEventListener('click', async () => {
      if (button.disabled) return;
      button.disabled = true;
      try {
        const enabled = await core.invoke(command, {
          [argument]: button.getAttribute('aria-pressed') !== 'true'
        });
        apply(enabled);
        showToast(command === 'set_pinned'
          ? (enabled ? 'Panel pinned · position locked' : 'Panel unpinned')
          : (enabled ? 'Shown above other apps' : 'No longer shown above other apps'));
      } catch {
        showToast('Could not change the window setting · try again.');
      } finally {
        button.disabled = false;
      }
      });
  }
}
