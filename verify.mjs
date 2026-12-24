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
    assert.equal(layout.overflow, false, `${width}px horizontal overflow`);
    assert.equal(layout.width, Math.min(layout.availableWidth, 416));
    assert.equal(layout.scrollable, true, 'A short window must scroll vertically');
    assert.equal(layout.demo, true, 'The sample-data notice must show at every size');
  }
  await load();
  assert.equal(await evaluate('document.querySelectorAll("#agentLimits .limit-row").length'), 6, 'The demo must show six agents');
  assert.equal(await evaluate('document.querySelector(".disconnected, [data-action^=connect-]")'), null, 'Demo connect buttons are gone');
  assert.match(await text('[data-decision="compact"] .decision-purpose'), /goal[\s\S]*31%/);
  assert.match(await text('[data-decision="approval"] .decision-purpose'), /Verify/);
  assert.match(await text('[data-decision="approval"] .decision-context'), /if approved the tests run/);
  assert.equal(await text('#chartTotal'), '12.3M');
  await click('.tab[data-range="7d"]');
  assert.equal(await evaluate('document.querySelectorAll(".bar").length'), 7);
  assert.equal(await text('#chartTotal'), '68M');
  await click('#cacheToggle');
  assert.equal(await evaluate('document.querySelectorAll(".seg-cache").length'), 7);
  await click('#chartToggle');
  assert.equal(await evaluate('document.querySelector("#chartBody").hidden'), true);
  await click('[data-action="settings"]');
  assert.equal(await evaluate('document.activeElement.dataset.palette'), 'signal');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowLeft' });
  assert.equal(await evaluate('document.activeElement.dataset.palette'), 'amber');
  assert.equal(await evaluate('document.querySelectorAll(".palette-option").length'), 3, 'There must be three palettes');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowRight' });
  assert.equal(await evaluate('document.activeElement.dataset.palette'), 'signal');
  assert.equal(await evaluate('document.documentElement.dataset.palette'), 'signal');
  assert.equal(await evaluate('document.querySelector(".palette-option[data-palette=signal]").getAttribute("aria-checked")'), 'true');
  assert.equal(await evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()`), '#73cfe9');
  assert.equal(await evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--in').trim()`), '#73cfe9', 'Chart input tone must follow the palette');
  assert.equal(await evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--reason').trim()`), '#c3b1e6', 'Chart reasoning tone must follow the palette');
  assert.equal(await evaluate(`getComputedStyle(document.querySelector('.limit-cell.is-low strong')).color`), 'rgb(234, 180, 107)', 'Warning color must stay amber on every palette');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowRight' });
  assert.equal(await evaluate('document.activeElement.dataset.palette'), 'moss');
  assert.equal(await evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()`), '#a9c47f');
  assert.equal(await evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--out').trim()`), '#b3c987');
  assert.equal(await evaluate(`getComputedStyle(document.querySelector('.limit-cell.is-low strong')).color`), 'rgb(230, 176, 106)');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowLeft' });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowLeft' });
  assert.equal(await evaluate('document.documentElement.dataset.palette'), 'amber');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  assert.equal(await evaluate('document.querySelector("#settingsPopover").hidden'), true);
  assert.equal(await evaluate('document.activeElement.dataset.action'), 'settings');

  await click('[data-menu-session="oc-build"]');
  assert.equal(await evaluate('document.querySelector("#rowMenu").hidden'), false);
  assert.equal(await evaluate(`(() => {
    const r = document.querySelector('#rowMenu').getBoundingClientRect();
    return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight;
  })()`), true, 'The session menu must stay inside the viewport');
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape' });
  assert.equal(await evaluate('document.activeElement.dataset.menuSession'), 'oc-build');
  await click('[data-action="compact"]');
  await sleep(1100);
  assert.match(await text('[data-decision="compact"] .decision-message'), /Demo compact/);

  // Only the native IPC boundary is substituted; the actual UI and event handlers run.
  await cdp.send('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.nativeCalls = [];
    window.scheduled = [];
    window.copied = [];
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: async text => { window.copied.push(text); } } });
    window.codexUsage = {
      quota: {status:'partial', data:{primary:{usedPercent:100, windowDurationMins:300, resetsAt:1795690800}, secondary:null}},
      agents: [
        {id:'codex', fiveHour:{usedPercent:100, resetsAt:1795690800, stale:false}, weekly:null, observedAt:1795680000},
        {id:'claude', fiveHour:{usedPercent:40, resetsAt:1000, stale:true}, weekly:{usedPercent:10.4, resetsAt:1795690800, stale:false}, observedAt:900},
        {id:'cursor', fiveHour:null, weekly:null, observedAt:null},
        {id:'antigravity', fiveHour:null, weekly:{usedPercent:25, resetsAt:1795690800, stale:false}, observedAt:1795680000},
        {id:'opencode', fiveHour:null, weekly:null, free:{blockedUntil:1795690800, lastHitAt:1795680000, todayRequests:3, todayTokens:1200}, observedAt:null},
        {id:'grok', fiveHour:null, weekly:null, period:{usedPercent:11, resetsAt:1795690800, stale:false}, observedAt:1795680000},
        {id:'gemini', fiveHour:{usedPercent:1}}
      ],
      usage: {status:'partial', data:Array.from({length:24}, (_, hour) => ({
        timestamp:1795680000 + hour * 3600,
        tokens:hour === 23 ? 1200 : hour === 22 ? 0 : null,
        models:hour === 23 ? {"gpt-a":700, "gpt-b":350, "OpenCode · deepseek":150} : {}
      }))}
    };
    window.setInterval = (callback, interval) => window.scheduled.push({callback, interval});
    window.liveProviders = {
      status:'available',
      providers:[{id:'codex',status:'available'}],
      sessions:[
        {id:'codex-123',provider:'codex',title:'<b>Project review</b>',project:'docket',model:'gpt-6.2-sol',canCompact:true,contextPercent:49},
        {id:'codex-123',provider:'opencode',title:'Build',model:'claude-sonnet-4-6',canCompact:true,contextPercent:50},
        {id:'claude-1',provider:'claude',title:'Claude',canCompact:false,contextPercent:99,terminalCompact:true,message:'Idle'},
        {id:'gemini-1',provider:'gemini',title:'Gemini',canCompact:true,contextPercent:'90'},
        {id:'cursor-1',provider:'cursor',title:'Cursor Agent',project:'docket',model:'claude-sonnet-4-6',canCompact:false},
        {id:'antigravity-1',provider:'antigravity',title:'Antigravity CLI',project:'docket',model:'gemini-3',message:'idle',contextPercent:74,canCompact:false},
        {id:'grok-1',provider:'grok',title:'Grok Plan',project:'home',model:'grok-4.7',message:'Idle',contextPercent:12,canCompact:false}
      ],
      approvals:[
        {id:'approval-1',provider:'codex',sessionId:'codex-123',title:'Command approval',reason:'<b>Run the tests?</b>',command:'<code>cargo test</code>'},
        {id:'approval-2',provider:'antigravity',sessionId:'unlisted',title:'Resource approval',resource:'/tmp/target'},
        {id:'approval-3',provider:'claude',sessionId:'claude-1',title:'Bash',command:'npm test',cwd:'/work/docket'},
        {id:'approval-4',provider:'grok',sessionId:'grok-1',title:'run_command',command:'rm -rf build',canAccept:false}
      ]
    };
    window.__TAURI__ = { core: { invoke: async (command, args) => {
      window.nativeCalls.push({command, args});
      if (command === 'get_window_state') return {pinned:false, alwaysOnTop:false, canAlwaysOnTop:true};
      if (command === 'set_pinned') return args.pinned;
      if (command === 'set_always_on_top') return args.enabled;
      if (command === 'get_codex_usage') {
        if (window.codexUsageError) throw new Error('Offline');
        return window.codexUsage;
      }
      if (command === 'get_live_provider_state') return window.liveProviders;
      if (command === 'get_live_provider_settings') return {codexSocket:'',openCodeUrl:''};
      if (command === 'answer_live_approval') window.liveProviders = {
        ...window.liveProviders, approvals:window.liveProviders.approvals.filter(approval => approval.id !== args.id)
      };
      if (command === 'compact_live_session') return;
      if (command === 'send_compact_to_terminal') return;
      if (command === 'set_live_provider_settings') return;
    } } };
  ` });
  await load();
  assert.equal(await evaluate('window.nativeCalls.filter(c => c.command === "get_codex_usage").length'), 1);
  assert.equal(await text('#liveSessionList .session-title'), '<b>Project review</b>');
  assert.equal(await text('#liveSessionList .session-sub'), 'Codex · docket');
  assert.equal(await text('.live-session-model summary'), 'gpt-6.2-sol');
  await click('.live-session-model summary');
  assert.match(await text('.live-session-model p'), /\/model/);
  assert.equal(await text('#liveSessionList > li:nth-child(2) .live-session-model'), 'claude-sonnet-4-6');
  assert.equal(await evaluate('document.querySelectorAll("#liveSessionList .session-sub").length'), 8);
  assert.equal(await evaluate('Array.from(document.querySelectorAll("#liveSessionList .session-sub")).some(row => row.textContent === "Cursor · docket")'), true);
  assert.equal(await evaluate('Array.from(document.querySelectorAll("#liveSessionList > li")).find(row => row.querySelector(".session-title")?.textContent === "Cursor Agent").querySelector("use").getAttribute("href")'), '#i-cursor');
  assert.equal(await evaluate('Array.from(document.querySelectorAll("#liveSessionList .session-sub")).some(row => row.textContent === "Antigravity · docket · idle")'), true);
  const liveRow = title => `Array.from(document.querySelectorAll("#liveSessionList > li")).find(row => row.querySelector(".session-title")?.textContent === ${JSON.stringify(title)})`;
  const rowText = (title, selector) => evaluate(`${liveRow(title)}.querySelector(${JSON.stringify(selector)})?.textContent ?? null`);
  const rowButtons = title => evaluate(`Array.from(${liveRow(title)}.querySelectorAll(".session button"), b => b.textContent)`);
  assert.deepEqual(await evaluate('Array.from(document.querySelectorAll("#liveSessionList .live-session-context"), p => p.textContent)'),
    ['Context 49%', 'Context 50%', 'Context 99%', 'Context unknown', 'Context unknown', 'Context 74%', 'Context 12%'],
    'Every session shows its context; unknown values are never invented; approval-only rows have no context line');
  assert.deepEqual(await rowButtons('<b>Project review</b>'), ['Compact'], 'Below 50%: compact is in the ⋯ menu');
  assert.equal(await evaluate(`${liveRow('<b>Project review</b>')}.querySelector(".live-session-menu .live-compact") !== null`), true);
  assert.equal(await evaluate(`${liveRow('Build')}.querySelector(".session > .live-compact")?.textContent`), 'Compact', '50% and up: compact is visible');
  assert.deepEqual(await rowButtons('Claude'), ['Compact'], 'Agent in a tmux pane: direct compact');
  assert.equal(await evaluate(`${liveRow('Claude')}.querySelector(".live-compact").disabled`), true, 'No compact while an approval is pending');
  assert.equal(await evaluate(`${liveRow('Claude')}.querySelector(".live-compact").title`), 'Available when the session is idle');
  assert.deepEqual(await rowButtons('Antigravity CLI'), ['Copy /compact']);
  assert.deepEqual(await rowButtons('Cursor Agent'), [], 'Cursor context is unknown: no button');
  await evaluate(`${liveRow('Antigravity CLI')}.querySelector(".live-compact").click()`);
  await sleep(50);
  assert.equal(await text('#toast'), 'Copied /compact, paste it in the terminal');
  assert.deepEqual(await evaluate('window.copied'), ['/compact']);
  await evaluate(`window.savedLive = window.liveProviders; window.liveProviders = {...window.liveProviders, approvals: window.liveProviders.approvals.filter(a => a.id !== 'approval-3')};
    window.scheduled.find(t => t.interval === 5000).callback()`);
  await sleep(50);
  assert.equal(await evaluate(`${liveRow('Claude')}.querySelector(".live-compact").disabled`), false, 'Idle with no approvals: enabled');
  await evaluate(`${liveRow('Claude')}.querySelector(".live-compact").click()`);
  await sleep(50);
  assert.deepEqual(await evaluate('window.nativeCalls.find(c => c.command === "send_compact_to_terminal").args'), {provider:'claude', id:'claude-1'});
  assert.equal(await text('#toast'), 'Sent /compact to the terminal.');
  await evaluate(`window.liveProviders = {...window.liveProviders, sessions: window.liveProviders.sessions.map(s => s.id === 'claude-1' ? {...s, message: 'Working'} : s)};
    window.scheduled.find(t => t.interval === 5000).callback()`);
  await sleep(50);
  assert.equal(await evaluate(`${liveRow('Claude')}.querySelector(".live-compact").disabled`), true, 'Disabled while working');
  await evaluate('window.liveProviders = window.savedLive; window.scheduled.find(t => t.interval === 5000).callback()');
  await sleep(50);
  await sleep(3100); // let the toast expire so later checks see a silent refresh
  assert.equal(await evaluate('window.nativeCalls.some(c => c.command === "compact_live_session")'), false, 'The copy button makes no IPC call');
  assert.equal(await rowText('Antigravity CLI', '.live-session-context'), 'Context 74%');
  const grokRow = 'Array.from(document.querySelectorAll("#liveSessionList > li")).find(row => row.querySelector(".session-title")?.textContent === "Grok Plan")';
  assert.equal(await evaluate(`${grokRow}.querySelector(".live-session-context").textContent`), 'Context 12%');
  assert.equal(await evaluate(`${grokRow}.querySelector(".session-sub").textContent`), 'Grok · home · Idle');
  assert.deepEqual(await evaluate(`Array.from(${grokRow}.querySelectorAll("button"), b => b.textContent)`), ['Continue', 'Decline'], 'Grok cannot approve: Continue defers to the terminal, no compact');
  assert.match(await evaluate(`${grokRow}.querySelector(".live-approval").textContent`), /Grok · run_command[\s\S]*Continue: answer the prompt in the terminal/);
  await evaluate('window.liveProviders.sessions.reverse(); window.scheduled.find(t => t.interval === 5000).callback()');
  assert.equal(await text('#liveSessionList .session-title'), '<b>Project review</b>');
  assert.equal(await text('#liveSessionCount'), '7 active');
  assert.equal(await evaluate('document.querySelector("#decisionList").offsetHeight'), 0);
  assert.equal(await text('#chartTotal'), '1,200');
  assert.equal(await evaluate('document.querySelectorAll("#chart .bar").length'), 24);
  assert.equal(await evaluate('document.querySelectorAll("#chart .bar.is-missing").length'), 22);
  assert.deepEqual(await evaluate('Array.from(document.querySelector("#chartModel").options, option => option.text)'), [
    'All models', 'OpenCode · deepseek', 'gpt-a', 'gpt-b'
  ]);
  const selectModel = value => evaluate(`(() => {
    const select = document.querySelector('#chartModel');
    select.value = ${JSON.stringify(value)};
    select.dispatchEvent(new Event('change'));
  })()`);
  const hoverLastHour = () => evaluate(`document.querySelector('#chart .bar:last-child')
    .dispatchEvent(new MouseEvent('mouseover', {bubbles: true}))`);
  await hoverLastHour();
  assert.match(await text('#chartTip strong'), /1,200 tokens/);
  assert.match(await text('#chartTip'), /gpt-a · 700 token/);
  assert.match(await text('#chartTip'), /gpt-b · 350 token/);
  assert.match(await text('#chartTip'), /OpenCode · deepseek · 150 token/);
  await selectModel('model:gpt-a');
  assert.equal(await text('#chartTotal'), '700');
  await hoverLastHour();
  assert.match(await text('#chartTip'), /gpt-a · 700 token/);
  assert.doesNotMatch(await text('#chartTip'), /gpt-b/);
  assert.equal(await evaluate('document.querySelectorAll("#chart .bar.is-missing").length'), 22);
  await selectModel('model:OpenCode · deepseek');
  assert.equal(await text('#chartTotal'), '150');
  const limitRow = (agent, cell) => `#agentLimits [data-agent="${agent}"] .limit-cell:nth-of-type(${cell})`;
  assert.deepEqual(await evaluate('Array.from(document.querySelectorAll("#agentLimits .limit-row"), row => row.dataset.agent)'),
    ['codex', 'claude', 'cursor', 'antigravity', 'opencode', 'grok'], 'Only known agents, in the order Rust sends');
  assert.equal(await text(`${limitRow('codex', 1)} strong`), '0%');
  assert.match(await evaluate(`document.querySelector('${limitRow('codex', 1)}').className`), /is-low/);
  assert.equal(await text(`${limitRow('codex', 2)} .limit-foot`), 'no data', 'A missing window must not show 0');
  assert.match(await evaluate(`document.querySelector('${limitRow('claude', 1)}').className`), /is-stale/);
  assert.equal(await text(`${limitRow('claude', 1)} .limit-foot`), 'stale');
  assert.match(await evaluate(`document.querySelector('${limitRow('claude', 1)}').getAttribute('aria-label')`), /out of date/);
  assert.equal(await text(`${limitRow('claude', 2)} strong`), '90%');
  assert.match(await text('#agentLimits [data-agent="cursor"] .limit-empty'), /No limit data/);
  assert.equal(await text(`${limitRow('antigravity', 1)} .limit-foot`), 'no window');
  assert.equal(await text(`${limitRow('antigravity', 2)} strong`), '75%');
  assert.match(await text('#agentLimits [data-agent="opencode"] .limit-empty'), /^Free limit reached · reopens .+$/);
  assert.match(await evaluate(`document.querySelector('#agentLimits [data-agent="opencode"] .limit-empty').className`), /is-blocked/);
  assert.equal(await text(`${limitRow('grok', 1)} .limit-label`), 'period');
  assert.equal(await text(`${limitRow('grok', 1)} strong`), '89%');
  assert.equal(await text(`${limitRow('grok', 2)} .limit-label`), '5h/week');
  assert.equal(await text(`${limitRow('grok', 2)} .limit-foot`), 'no window');
  assert.equal(await evaluate('getComputedStyle(document.querySelector(".tabs")).display'), 'none');
  assert.ok(await evaluate('document.querySelector("[data-setting=opaque]")'), 'The opaque option must exist');
  assert.ok(await evaluate('document.querySelector("[data-setting=light]")'), 'The theme option must exist');
  await evaluate('window.scheduled.find(t => t.interval === 60000).callback()');
  await sleep(650);
  assert.equal(await evaluate('window.nativeCalls.filter(c => c.command === "get_codex_usage").length'), 2);
  assert.equal(await text('#chartTotal'), '150', 'Refresh must keep the selected model');
  await selectModel('');
  assert.equal(await text('#chartTotal'), '1,200');
  assert.equal(await evaluate('document.querySelector("#toast").hidden'), true, 'Automatic refresh must be silent');
  assert.equal(await evaluate('document.querySelector("#liveDecisionList")'), null);
  await click('[data-action="settings"]');
  assert.equal(await evaluate('document.querySelector("[data-setting=approval-scope]").getAttribute("aria-pressed")'), 'false', 'Approval scope defaults to all');
  await click('[data-setting="approval-scope"]');
  assert.equal(await evaluate('document.querySelector("[data-setting=approval-scope]").getAttribute("aria-pressed")'), 'true');
  assert.deepEqual(await evaluate('window.nativeCalls.find(c => c.command === "set_live_provider_settings").args'),
    {settings:{codexSocket:'', openCodeUrl:'', approvalScope:'risky'}});
  await click('[data-action="settings"]');
  const pending = '#liveSessionList > li:first-child';
  assert.equal(await text(`${pending} .live-approval-question`), '<b>Run the tests?</b>');
  assert.equal(await evaluate(`document.querySelector('${pending} .live-approval-target').open`), false);
  await click(`${pending} .live-approval-target summary`);
  assert.match(await text(`${pending} .live-approval-target`), /<code>cargo test<\/code>/);
  assert.equal(await text('#liveSessionList > li:last-child .live-approval-question'), '/tmp/target');
  assert.equal(await evaluate('new Set(Array.from(document.querySelectorAll(".live-provider-icon use"), icon => icon.getAttribute("href"))).size'), 7);
  await click(`${pending} .btn-primary`);
  assert.equal(await evaluate(`window.nativeCalls.some(c => c.command === 'answer_live_approval' &&
    c.args.provider === 'codex' && c.args.id === 'approval-1' && c.args.decision === 'accept')`), true);
  const claudeRow = 'Array.from(document.querySelectorAll("#liveSessionList > li")).find(row => row.querySelector(".session-title")?.textContent === "Claude")';
  assert.equal(await evaluate(`${claudeRow}.querySelector(".live-approval-tool").textContent`), 'Claude · Bash', 'A hook approval must show provider and tool');
  assert.equal(await evaluate(`${claudeRow}.querySelector(".live-approval-question").textContent`), 'npm test');
  assert.deepEqual(await evaluate(`Array.from(${claudeRow}.querySelectorAll(".decision-actions button"), b => b.textContent)`), ['Allow once', 'Decline']);
  await evaluate(`${claudeRow}.querySelector(".btn-danger").click()`);
  await sleep(100);
  assert.equal(await evaluate(`window.nativeCalls.some(c => c.command === 'answer_live_approval' &&
    c.args.provider === 'claude' && c.args.id === 'approval-3' && c.args.decision === 'decline')`), true);
  assert.equal(await evaluate(`${claudeRow}.querySelector(".live-approval")`), null, 'An answered approval card must go away');
  const menu = `${pending} .live-session-menu`;
  assert.equal(await evaluate(`document.querySelector('${menu}').open`), false);
  await evaluate(`document.querySelector('${menu} summary').focus()`);
  await cdp.send('Input.dispatchKeyEvent', {
    type:'keyDown', key:'Enter', code:'Enter', windowsVirtualKeyCode:13, text:'\r'
  });
  assert.equal(await evaluate(`document.querySelector('${menu}').open`), true);
  await cdp.send('Input.dispatchKeyEvent', {type:'keyDown', key:'Escape'});
  assert.equal(await evaluate(`document.querySelector('${menu}').open`), false);
  assert.equal(await evaluate(`document.activeElement.matches('${menu} summary')`), true);
  await click(`${menu} summary`);
  await click(`${menu} button`);
  assert.equal(await evaluate(`window.nativeCalls.some(c => c.command === 'compact_live_session' &&
    c.args.provider === 'codex' && c.args.id === 'codex-123')`), true);
  await click('#liveSessionList > li:nth-child(2) .live-compact');
  assert.equal(await evaluate(`window.nativeCalls.some(c => c.command === 'compact_live_session' &&
    c.args.provider === 'opencode' && c.args.id === 'codex-123')`), true);
  assert.equal(await evaluate('document.querySelector("#liveSessionList > li:nth-child(3) .session button").textContent'), 'Compact',
    'Claude in a tmux pane: Docket sends /compact (rows outside tmux copy it)');
  assert.equal(await evaluate('document.querySelector("#liveSessionList > li:nth-child(4) .live-session-menu").open'), false);
  await evaluate('window.codexUsageError = true; window.liveProviders = null');
  await cdp.send('Emulation.setDeviceMetricsOverride', { width: 416, height: 260, deviceScaleFactor: 1, mobile: false });
  await evaluate('window.scrollTo(0, document.documentElement.scrollHeight)');
  await click('[data-action="refresh"]');
  await sleep(650);
  assert.match(await text('#toast'), /Could not read usage data/);
  assert.equal(await evaluate(`(() => {
    const bounds = document.querySelector('#toast').getBoundingClientRect();
    return bounds.top >= 0 && bounds.top < 64 && bounds.bottom <= innerHeight;
  })()`), true, 'The toast must be visible in a short window regardless of scroll');
  await cdp.send('Emulation.setDeviceMetricsOverride', { width: 416, height: 760, deviceScaleFactor: 1, mobile: false });
  assert.doesNotMatch(await text('#usageStatus'), /Last read/);
  assert.equal(await text('#chartTotal'), '1,200', 'The previous reading must be kept');
  assert.match(await text('#quotaStatus'), /Could not read limits/);
  assert.equal(await evaluate('document.querySelectorAll("#agentLimits .limit-row").length'), 6, 'The last known limits must be kept');
  assert.equal(await text('#liveSessionCount'), '', 'Old sessions must be hidden while disconnected');
  assert.match(await text('#liveSessionStatus'), /No live provider connection/);
  await evaluate(`(() => {
    window.codexUsageError = false;
    window.liveProviders = {status:'available',sessions:[],approvals:[]};
    window.codexUsage = {quota:{status:'unavailable',data:null},usage:{status:'available',data:[
      ...window.codexUsage.usage.data.slice(0,-1), {timestamp:1795762800,tokens:1800,models:{'gpt-a':1800}}
    ]}};
  })()`);
  await click('[data-action="refresh"]');
  assert.equal(await text('#chartTotal'), '1,800');
  assert.match(await text('#liveSessionStatus'), /No active sessions/);
  assert.doesNotMatch(await text('#quotaStatus'), /Last read/);
  assert.equal(await evaluate('document.querySelector("#providerSettings")'), null);
  await click('[data-action="settings"]');
  await click('[data-setting="opaque"]');
  await click('[data-setting="light"]');
  assert.equal(await evaluate('document.documentElement.dataset.theme'), 'light');
  assert.equal(await evaluate('document.body.classList.contains("is-opaque")'), true);
  assert.equal(await evaluate('getComputedStyle(document.querySelector("#widget")).backgroundColor'), 'rgb(250, 247, 240)');
  await click('.palette-option[data-palette="signal"]');
  await load();
  assert.equal(await evaluate('document.documentElement.dataset.theme'), 'light', 'The theme must survive a restart');
  assert.equal(await evaluate('document.documentElement.dataset.palette'), 'signal', 'The palette must survive a restart');
  assert.equal(await evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--in').trim()`), '#1f5f9e', 'The light palette must change the chart too');
  assert.equal(await evaluate('document.body.classList.contains("is-opaque")'), true);
  assert.equal(await evaluate('getComputedStyle(document.querySelector("#widget")).backgroundColor'), 'rgb(250, 251, 253)');
  await click('[data-action="settings"]');
  assert.equal(await evaluate('document.activeElement.dataset.palette'), 'signal');
  await click('.palette-option[data-palette="amber"]');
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
  assert.deepEqual(errors, [], 'There must be no JavaScript runtime errors');
  console.log('PASS: 400/416/420 px, scrolling, sample notice, chart, menu/focus/Escape, desktop IPC.');
} finally {
  await browser.close();
}
