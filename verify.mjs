import assert from 'node:assert/strict';
import { openBrowser, sleep } from './tests/browser.mjs';

const browser = await openBrowser();
const { cdp, evaluate, load } = browser;
const click = selector => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
const text = selector => evaluate(`document.querySelector(${JSON.stringify(selector)}).textContent`);
const errors = [];
cdp.on('event', message => {
  if (message.method === 'Runtime.exceptionThrown') errors.push(message.params.exceptionDetails);
});

try {
  for (const width of [400, 416, 420]) {
    await load({ width, height: 400 });
    const layout = await evaluate(`({
      width: document.querySelector('#widget').getBoundingClientRect().width,
      availableWidth: document.documentElement.clientWidth,
      overflow: document.documentElement.scrollWidth > innerWidth,
      scrollable: document.documentElement.scrollHeight > innerHeight,
      demo: getComputedStyle(document.querySelector('.demo-notice')).display !== 'none'
    })`);
    assert.equal(layout.overflow, false, `${width}px yatay taşma`);
    assert.equal(layout.width, Math.min(layout.availableWidth, 416));
    assert.equal(layout.scrollable, true, 'Kısa ekran dikey kaydırılmalı');
    assert.equal(layout.demo, true, 'Örnek veri etiketi her boyutta görünmeli');
  }
  await load();
  assert.match(await text('[data-decision="compact"] .decision-purpose'), /amaç[\s\S]*%31/);
  assert.match(await text('[data-decision="approval"] .decision-purpose'), /doğrulamak/);
  assert.match(await text('[data-decision="approval"] .decision-context'), /onaylarsan test çalışır/);
  assert.equal(await text('#chartTotal'), '12,3M');
  await click('.tab[data-range="7g"]');
  assert.equal(await evaluate('document.querySelectorAll(".bar").length'), 7);
  assert.equal(await text('#chartTotal'), '68M');
  await click('#cacheToggle');
  assert.equal(await evaluate('document.querySelectorAll(".seg-cache").length'), 7);
  await click('#chartToggle');
  assert.equal(await evaluate('document.querySelector("#chartBody").hidden'), true);
  await click('[data-action="settings"]');
  assert.equal(await evaluate('document.activeElement.dataset.setting'), 'chart');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  assert.equal(await evaluate('document.querySelector("#settingsPopover").hidden'), true);
  assert.equal(await evaluate('document.activeElement.dataset.action'), 'settings');

  await click('[data-menu-session="oc-build"]');
  assert.equal(await evaluate('document.querySelector("#rowMenu").hidden'), false);
  assert.equal(await evaluate(`(() => {
    const r = document.querySelector('#rowMenu').getBoundingClientRect();
    return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight;
  })()`), true, 'Oturum menüsü viewport içinde kalmalı');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  assert.equal(await evaluate('document.activeElement.dataset.menuSession'), 'oc-build');
  await click('[data-action="compact"]');
  await sleep(1100);
  assert.match(await text('[data-decision="compact"] .decision-message'), /Örnek compact/);

  // Only the native IPC boundary is substituted; the actual UI and event handlers run.
  await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.nativeCalls = [];
    window.scheduled = [];
    window.setInterval = (callback, interval) => window.scheduled.push({callback, interval});
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      window.nativeCalls.push({command, args});
      if (command === 'get_window_state') return {pinned:false, alwaysOnTop:false, canAlwaysOnTop:true};
      if (command === 'set_pinned') return args.pinned;
      if (command === 'set_always_on_top') return args.enabled;
    } } };
  ` });
  await load();
  assert.ok(await evaluate('document.querySelector("[data-setting=opaque]")'), 'Opak seçeneği bulunmalı');
  assert.ok(await evaluate('document.querySelector("[data-setting=light]")'), 'Tema seçeneği bulunmalı');
  await evaluate('window.scheduled.find(t => t.interval === 60000).callback()');
  await sleep(650);
  assert.equal(await evaluate('document.querySelector("#toast").hidden'), true, 'Otomatik yenileme sessiz olmalı');
  await click('[data-action="refresh"]');
  await sleep(650);
  assert.match(await text('#toast'), /Örnek görünüm yenilendi/);
  await click('[data-action="settings"]');
  await click('[data-setting="opaque"]');
  await click('[data-setting="light"]');
  assert.equal(await evaluate('document.documentElement.dataset.theme'), 'light');
  assert.equal(await evaluate('document.body.classList.contains("is-opaque")'), true);
  assert.equal(await evaluate('getComputedStyle(document.querySelector("#widget")).backgroundColor'), 'rgb(250, 247, 240)');
  await load();
  assert.equal(await evaluate('document.documentElement.dataset.theme'), 'light', 'Tema yeniden açılışta korunmalı');
  assert.equal(await evaluate('document.body.classList.contains("is-opaque")'), true);
  await click('[data-action="settings"]');
  await click('[data-setting="opaque"]');
  await click('[data-setting="light"]');
  await cdp.send('Input.dispatchKeyEvent', {type:'keyDown', key:'Escape'});
  await click('[data-action="pin"]');
  assert.equal(await evaluate('document.querySelector("[data-action=pin]").getAttribute("aria-pressed")'), 'true');
  assert.equal(await evaluate('document.querySelectorAll("[data-tauri-drag-region]").length'), 0);
  await click('[data-action="settings"]');
  await click('[data-action="always-on-top"]');
  assert.equal(await evaluate('document.querySelector("[data-action=always-on-top]").getAttribute("aria-pressed")'), 'true');
  await cdp.send('Input.dispatchKeyEvent', {type:'keyDown',key:'Escape'});
  await click('[data-action="settings"]');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  assert.equal(await evaluate('window.nativeCalls.filter(c => c.command === "hide_widget").length'), 0);
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  assert.equal(await evaluate('window.nativeCalls.filter(c => c.command === "hide_widget").length'), 1);
  await click('[data-action="settings"]');
  await click('[data-action="quit"]');
  assert.equal(await evaluate('window.nativeCalls.filter(c => c.command === "quit_widget").length'), 1);
  assert.deepEqual(errors, [], 'JavaScript çalışma zamanı hatası olmamalı');
  console.log('PASS: 400/416/420 px, kaydırma, örnek etiketi, grafik, menü/odak/Escape, masaüstü IPC.');
} finally {
  await browser.close();
}
