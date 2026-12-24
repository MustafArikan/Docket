// Starts an installed Docket for real: node smoke.mjs <path to the executable>
// Passes when the panel loads and reaches Rust, and a second launch hands over to the first.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, statSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

const home = os.homedir();
const [config, cache] = {
  win32: [process.env.APPDATA, process.env.LOCALAPPDATA],
  darwin: [path.join(home, 'Library/Application Support'), path.join(home, 'Library/Caches')]
}[process.platform] ?? [process.env.XDG_CONFIG_HOME || path.join(home, '.config'), process.env.XDG_CACHE_HOME || path.join(home, '.cache')];
const heartbeat = path.join(config, 'dev.mustafarikan.docket/approvals/docket.alive');
const usage = path.join(cache, 'docket/usage.json'); // Written only when the loaded panel asks for usage.
const modified = file => { try { return statSync(file).mtimeMs; } catch { return 0; } };

async function until(check, seconds, message) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(250)) if (check()) return;
  assert.fail(message);
}

function launch() {
  const child = spawn(process.argv[2], { stdio: 'inherit' });
  child.on('error', error => { console.error(error.message); child.failed = true; });
  return child;
}
const running = child => !child.failed && child.exitCode === null && child.signalCode === null;

const started = Date.now();
const first = launch();
let second;
try {
  await until(() => !running(first) || (modified(heartbeat) >= started && modified(usage) >= started), 90,
    `Panel did not load (heartbeat: ${modified(heartbeat) >= started}, usage: ${modified(usage) >= started})`);
  assert.ok(running(first), 'Docket exited during startup');
  second = launch();
  await until(() => !running(second), 20, 'A second launch must exit and show the running panel');
  await sleep(4000);
  assert.ok(running(first), 'The first instance must survive a second launch');
  assert.ok(Date.now() - modified(heartbeat) < 10_000, 'The heartbeat must keep running');

  const shot = path.resolve('artifacts', `smoke-${process.platform}.png`);
  mkdirSync(path.dirname(shot), { recursive: true });
  try {
    if (process.platform === 'darwin') execFileSync('screencapture', ['-x', shot]);
    else if (process.platform === 'win32') execFileSync('powershell', ['-NoProfile', '-Command', `
      Add-Type -AssemblyName System.Windows.Forms,System.Drawing
      $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
      $i = New-Object Drawing.Bitmap $b.Width, $b.Height
      [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
      $i.Save('${shot}')`]);
    else execFileSync('import', ['-window', 'root', shot]);
  } catch (error) {
    console.warn(`No screenshot: ${error.message}`); // For people to look at; not part of the check.
  }
  console.log('PASS: panel loaded, second launch handed over, still running.');
} finally {
  first.kill();
  second?.kill();
}
