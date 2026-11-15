import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { openBrowser, root } from './tests/browser.mjs';

const output = path.resolve(process.env.OUTPUT_DIR || path.join(root, 'artifacts'));
await mkdir(output, { recursive: true });
const browser = await openBrowser();
try {
  for (const [name, options] of [
    ['widget', { width: 416, height: 760 }],
    ['short', { width: 400, height: 400 }],
    ['board', { width: 1440, height: 900, query: '' }]
  ]) {
    await browser.load(options);
    const shot = await browser.cdp.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
    const file = path.join(output, `${name}.png`);
    await writeFile(file, Buffer.from(shot.data, 'base64'));
    console.log(file);
  }

  await browser.load({ width: 416, height: 760 });
  await browser.evaluate(`(async () => {
    document.querySelector('#decisions').scrollIntoView({ block: 'start' });
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  })()`);
  const decisionsShot = await browser.cdp.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
  const decisionsFile = path.join(output, 'decisions.png');
  await writeFile(decisionsFile, Buffer.from(decisionsShot.data, 'base64'));
  console.log(decisionsFile);
} finally {
  await browser.close();
}
