import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { EventEmitter } from 'node:events';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const root = fileURLToPath(new URL('../', import.meta.url));
export const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

class CDP extends EventEmitter {
  id = 0;
  pending = new Map();

  constructor(chrome) {
    super();
    this.input = chrome.stdio[3];
    this.output = chrome.stdio[4];
    let buffer = '';
    this.output.setEncoding('utf8');
    this.output.on('data', data => {
      buffer += data;
      let end;
      while ((end = buffer.indexOf('\0')) !== -1) {
        const message = JSON.parse(buffer.slice(0, end));
        buffer = buffer.slice(end + 1);
        if (!message.id) { this.emit('event', message); continue; }
        const pending = this.pending.get(message.id);
        if (!pending) continue;
        this.pending.delete(message.id);
        clearTimeout(pending.timer);
        if (message.error) pending.reject(new Error(JSON.stringify(message.error)));
        else pending.resolve(message.result);
      }
    });
  }

  async send(method, params = {}) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`CDP timed out: ${method}`));
      }, 10000);
      this.pending.set(id, { resolve, reject, timer });
      const sessionId = method.startsWith('Browser.') || method.startsWith('Target.') ? undefined : this.sessionId;
      this.input.write(JSON.stringify({ id, method, params, sessionId }) + '\0');
    });
  }

  close() {
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(new Error('CDP closed'));
    }
    this.pending.clear();
    this.input.end();
  }
}

export async function openBrowser() {
  const candidates = [
    process.env.CHROME_PATH,
    path.join(process.env.ProgramFiles || 'C:/Program Files', 'Google/Chrome/Application/chrome.exe'),
    path.join(process.env['ProgramFiles(x86)'] || 'C:/Program Files (x86)', 'Microsoft/Edge/Application/msedge.exe'),
    '/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
  ];
  const executable = candidates.find(candidate => candidate && existsSync(candidate));
  if (!executable) throw new Error('Chrome/Chromium bulunamadı. CHROME_PATH değişkenine tarayıcı yolunu yazın.');

  const profile = await mkdtemp(path.join(tmpdir(), 'docket-browser-'));
  const files = { '/': 'index.html', '/index.html': 'index.html', '/styles.css': 'styles.css', '/app.js': 'app.js', '/boot.js': 'boot.js', '/desktop.js': 'desktop.js', '/live.js': 'live.js' };
  const server = createServer(async (request, response) => {
    try {
      const file = files[new URL(request.url, 'http://localhost').pathname];
      if (!file) { response.writeHead(404).end(); return; }
      const type = file.endsWith('.js') ? 'text/javascript' : file.endsWith('.css') ? 'text/css' : 'text/html';
      response.writeHead(200, { 'Content-Type': `${type}; charset=utf-8` });
      response.end(await readFile(path.join(root, 'ui', file)));
    } catch {
      response.writeHead(500).end();
    }
  });
  let chrome;
  let cdp;
  async function close() {
    try { if (cdp) await cdp.send('Browser.close'); } catch {}
    cdp?.close();
    if (chrome && chrome.exitCode === null) {
      chrome.kill();
      for (let i = 0; i < 20 && chrome.exitCode === null; i++) await sleep(100);
    }
    await new Promise(resolve => { server.close(resolve); server.closeAllConnections(); });
    // Only the profile created by this run is removed, never a user's browser profile.
    if (path.dirname(profile) === path.resolve(tmpdir()) && path.basename(profile).startsWith('docket-browser-')) {
      await rm(profile, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
    }
  }

  try {
    await new Promise((resolve, reject) => {
      server.once('error', reject);
      server.listen(0, '127.0.0.1', resolve);
    });
    const origin = `http://127.0.0.1:${server.address().port}`;
    chrome = spawn(executable, [
      // This disposable test browser serves only this repo's UI; nested Windows sandboxes block its renderer.
      '--headless=new', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage', '--no-first-run',
      '--no-default-browser-check', '--disable-extensions', '--remote-debugging-pipe',
      `--user-data-dir=${profile}`, 'about:blank'
    ], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'], windowsHide: true });
    cdp = new CDP(chrome);
    chrome.on('error', () => cdp.close());
    const { targetInfos } = await cdp.send('Target.getTargets');
    const page = targetInfos.find(target => target.type === 'page');
    if (!page) throw new Error('Tarayıcı sayfası bulunamadı.');
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId: page.targetId, flatten: true });
    cdp.sessionId = sessionId;
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');

    // Computed styles and layout can lag one frame behind DOM/viewport changes on slower runners (Windows, macOS);
    // wait for two frames (bounded, since rAF may be throttled) so reads never see the previous state.
    const settle = 'new Promise(done => { const t = setTimeout(done, 150); requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(t); done(); })); })';
    async function evaluate(expression) {
      await cdp.send('Runtime.evaluate', { expression: settle, awaitPromise: true });
      const result = await cdp.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
      return result.result.value;
    }
    async function load({ width = 416, height = 760, query = '?embed=1' } = {}) {
      await cdp.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
      // Page.navigate can return before the new document commits; the marker keeps the old page's bars from passing the wait.
      await evaluate('window.__docketStale = true');
      await cdp.send('Page.navigate', { url: origin + '/index.html' + query });
      for (let i = 0; i < 100; i++) {
        if (await evaluate('!window.__docketStale && document.querySelectorAll(".bar").length === 24').catch(() => false)) {
          await evaluate('document.fonts.ready.then(() => true)');
          return;
        }
        await sleep(50);
      }
      throw new Error('Arayüz ilk çizimi tamamlanamadı.');
    }
    return { cdp, evaluate, load, close, origin };
  } catch (error) {
    await close();
    throw error;
  }
}
