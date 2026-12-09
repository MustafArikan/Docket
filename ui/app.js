import { bindDesktop } from './desktop.js';
import { bindLiveProviders } from './live.js';

(() => {
  "use strict";

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));

  const params = new URLSearchParams(window.location.search);
  const desktop = window.__TAURI__?.core;
  if (params.get("embed") === "1" || desktop) document.body.classList.add("embed");
  if (desktop) {
    document.body.classList.add("desktop");
    document.querySelectorAll('[data-desktop-only]').forEach(el => { el.hidden = false; });
  }

  const widget = $("#widget");
  const toast = $("#toast");
  const clockEls = $$("[data-clock]");
  const decisionList = $("#decisionList");
  const decisionCount = $("#decisionCount");
  const sessionMeta = $("#sessionMeta");
  const chart = $("#chart");
  const chartAxis = $("#chartAxis");
  const chartTotal = $("#chartTotal");
  const chartTotalLabel = $("#chartTotalLabel");
  const chartDelta = $("#chartDelta");
  const chartTip = $("#chartTip");
  const chartWrap = $("#chartWrap");
  const chartBody = $("#chartBody");
  const chartToggle = $("#chartToggle");
  const chartModel = $("#chartModel");
  const tabs = $$(".tab");
  const cacheToggle = $("#cacheToggle");
  const cacheLegend = $(".legend-cache");
  const settingsButton = $('[data-action="settings"]');
  const settingsPopover = $("#settingsPopover");
  const settingsChart = $('[data-setting="chart"]');
  const settingsCache = $('[data-setting="cache"]');
  const settingsOpaque = $('[data-setting="opaque"]');
  const settingsLight = $('[data-setting="light"]');
  const paletteButtons = $$('.palette-option', settingsPopover);
  const paletteGroup = $('.palette-options', settingsPopover);
  const PALETTES = ['amber', 'signal', 'moss']; // Keep in sync with boot.js.
  const pinButton = $('[data-action="pin"]');
  const refreshButton = $('[data-action="refresh"]');
  const rowMenu = $("#rowMenu");
  const rowMenuHead = $("#rowMenuHead");
  const menuBridgeTag = $("#menuBridgeTag");
  let activeMenuSession = null;
  let activeMenuTrigger = null;
  let toastTimer = null;
  let toastHideTimer = null;

  const state = {
    range: "24h",
    cache: false,
    chartOpen: true,
    settingsOpen: false,
    opaque: false,
    light: false,
    palette: document.documentElement.dataset.palette
  };

  for (const key of ['opaque', 'light']) {
    try { state[key] = localStorage.getItem('docket.' + key) === 'true'; } catch {}
  }
  try {
    const palette = localStorage.getItem('docket.palette');
    if (PALETTES.includes(palette)) state.palette = palette;
  } catch {}

  function applyAppearance() {
    document.body.classList.toggle('is-opaque', state.opaque);
    document.documentElement.dataset.theme = state.light ? 'light' : 'dark';
    document.documentElement.dataset.palette = state.palette;
    settingsOpaque.setAttribute('aria-pressed', String(state.opaque));
    settingsLight.setAttribute('aria-pressed', String(state.light));
    paletteButtons.forEach((button) => {
      const selected = button.dataset.palette === state.palette;
      button.setAttribute('aria-checked', String(selected));
      button.tabIndex = selected ? 0 : -1;
    });
  }

  function setPalette(palette) {
    if (!PALETTES.includes(palette) || state.palette === palette) return;
    state.palette = palette;
    applyAppearance();
    try { localStorage.setItem('docket.palette', palette); }
    catch { showToast('Palet kaydedilemedi · bu oturumda uygulanıyor'); }
  }

  for (const [key, button] of [['opaque', settingsOpaque], ['light', settingsLight]]) {
    button.addEventListener('click', () => {
      state[key] = !state[key];
      applyAppearance();
      try { localStorage.setItem('docket.' + key, String(state[key])); }
      catch { showToast('Tercih kaydedilemedi · bu oturumda uygulanıyor'); }
    });
  }
  paletteButtons.forEach((button) => {
    button.addEventListener('click', () => setPalette(button.dataset.palette));
  });
  paletteGroup.addEventListener('keydown', (event) => {
    if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const current = PALETTES.indexOf(state.palette);
    let next = current;
    if (event.key === "ArrowLeft" || event.key === "ArrowUp") next = (current - 1 + PALETTES.length) % PALETTES.length;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") next = (current + 1) % PALETTES.length;
    if (event.key === "Home") next = 0;
    if (event.key === "End") next = PALETTES.length - 1;
    setPalette(PALETTES[next]);
    paletteButtons[next].focus();
  });
  applyAppearance();

  const chartData = {
    "24h": {
      values: [0.18, 0.14, 0.11, 0.09, 0.12, 0.21, 0.38, 0.57, 0.72, 0.84, 0.93, 0.76, 0.65, 0.81, 1.04, 0.96, 0.78, 0.69, 0.55, 0.44, 0.36, 0.31, 0.27, 0.35],
      labels: ["00", "06", "12", "18", "24"],
      labelMode: "hour",
      labelPrefix: "son 24s",
      delta: "18",
      deltaDir: "up",
      deltaNote: "düne göre"
    },
    "7g": {
      values: [8.2, 7.4, 9.1, 6.8, 11.2, 12.4, 12.9],
      labels: ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"],
      labelMode: "day",
      labelPrefix: "son 7g",
      delta: "7",
      deltaDir: "up",
      deltaNote: "geçen haftaya"
    },
    "30g": {
      values: Array.from({ length: 30 }, (_, i) => 7.2 + 2.8 * Math.abs(Math.sin(i * 1.57))),
      labels: ["1", "8", "15", "22", "30"],
      labelMode: "date",
      labelPrefix: "son 30g",
      delta: "4",
      deltaDir: "down",
      deltaNote: "önceki 30g"
    }
  };

  function formatMillion(value) {
    return new Intl.NumberFormat("tr-TR", { maximumFractionDigits: 1 }).format(value) + "M";
  }

  function formatSegment(value) {
    if (value < 1) return Math.round(value * 1000) + "k";
    return new Intl.NumberFormat("tr-TR", { maximumFractionDigits: 2 }).format(value) + "M";
  }

  function makeSamples(values) {
    return values.map((value, i) => {
      const input = value * (0.66 + 0.045 * Math.sin(i * 1.7));
      const output = value * (0.22 - 0.025 * Math.sin(i * 1.3));
      const reasoning = Math.max(value - input - output, value * 0.08);
      const cache = value * (0.18 + 0.06 * (i % 4));
      return {
        total: value,
        input,
        output,
        reasoning,
        cache
      };
    });
  }

  function formatBarTitle(dataset, index) {
    if (dataset.labelMode === "hour") {
      return String(index).padStart(2, "0") + ":00";
    }
    if (dataset.labelMode === "day") {
      return dataset.labels[index] || "gün";
    }
    return (index + 1) + " Kas";
  }

  function renderChart() {
    const dataset = chartData[state.range];
    const samples = makeSamples(dataset.values);
    const max = Math.max(...samples.map((sample) => sample.total));
    const total = samples.reduce((sum, sample) => sum + sample.total, 0);

    chart.dataset.range = state.range;
    chart.setAttribute(
      "aria-label",
      `${dataset.labelPrefix} token kullanımı, toplam ${formatMillion(total)}. Giriş, çıkış ve reasoning katmanları.`
    );

    chart.innerHTML = samples.map((sample, index) => {
      const height = Math.max(4, (sample.total / max) * 100);
      const cacheSegment = state.cache
        ? `<span class="seg seg-cache" style="--share:${sample.cache}"></span>`
        : "";
      return `
        <span class="bar" style="--h:${height.toFixed(2)}%" data-index="${index}">
          <span class="seg seg-input" style="--share:${sample.input}"></span>
          <span class="seg seg-output" style="--share:${sample.output}"></span>
          <span class="seg seg-reason" style="--share:${sample.reasoning}"></span>
          ${cacheSegment}
        </span>
      `;
    }).join("");

    chartTotal.textContent = formatMillion(total);
    chartTotalLabel.textContent = "token · " + dataset.labelPrefix;
    const arrow = dataset.deltaDir === "down" ? "i-arrow-down" : "i-arrow-up";
    chartDelta.innerHTML = `
      <svg class="icon"><use href="#${arrow}"></use></svg>
      <span>%${dataset.delta}</span>
      <span class="delta-note">${dataset.deltaNote}</span>
    `;

    chartAxis.innerHTML = dataset.labels.map((label) => `<span>${label}</span>`).join("");

    $$(".bar", chart).forEach((bar) => {
      const index = Number(bar.dataset.index);
      bar._sample = samples[index];
      bar._title = formatBarTitle(dataset, index);
    });
  }

  function showChartTip(bar) {
    if (bar._usageTip) {
      const title = document.createElement("strong");
      title.textContent = bar._usageTip.title;
      chartTip.replaceChildren(title, ...bar._usageTip.models.map(label => {
        const line = document.createElement("span");
        line.textContent = label;
        return line;
      }));
    } else {
      const sample = bar._sample;
      if (!sample) return;
      chartTip.innerHTML = `
        <strong>${bar._title} · ${formatSegment(sample.total)}</strong>
        <span>input ${formatSegment(sample.input)} · output ${formatSegment(sample.output)} · reasoning ${formatSegment(sample.reasoning)}</span>
      `;
    }
    chartTip.hidden = false;

    const barRect = bar.getBoundingClientRect();
    const wrapRect = chartWrap.getBoundingClientRect();
    const tipWidth = chartTip.offsetWidth;
    const rawLeft = barRect.left - wrapRect.left + barRect.width / 2;
    const left = Math.min(Math.max(rawLeft, tipWidth / 2 + 2), wrapRect.width - tipWidth / 2 - 2);
    const top = Math.max(4, barRect.top - wrapRect.top - 8);

    chartTip.style.left = left + "px";
    chartTip.style.top = top + "px";
  }

  function hideChartTip() {
    chartTip.hidden = true;
  }

  const countFormat = new Intl.NumberFormat("tr-TR");
  const hourFormat = new Intl.DateTimeFormat("tr-TR", { hour: "2-digit", minute: "2-digit" });
  const dayFormat = new Intl.DateTimeFormat("tr-TR", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const dateTimeFormat = new Intl.DateTimeFormat("tr-TR", {
    day: "numeric", month: "short", hour: "2-digit", minute: "2-digit"
  });
  let lastUsage;

  function updateSource(result, previous, status, unavailable, partial) {
    if (!result?.data) {
      status.textContent = unavailable;
      return previous;
    }
    status.textContent = result.status === "partial" ? partial : "";
    return { data: result.data };
  }

  const agentNames = { codex: "Codex", claude: "Claude Code", cursor: "Cursor", antigravity: "Antigravity", opencode: "OpenCode", grok: "Grok" };
  // Why a provider has no numbers; unknown values are never shown as 0.
  const agentEmpty = {
    codex: "Limit verisi yok · Codex kotası okunamadı",
    claude: "Limit verisi yok · statusLine bekleniyor",
    cursor: "Limit verisi yok · Cursor sunmuyor",
    antigravity: "Limit verisi yok · agy usage okunamadı",
    opencode: "Kendi limiti yok · sağlayıcınınkini kullanır",
    grok: "Limit verisi yok · grok usage okunamadı"
  };
  // Grok has one plan-wide window (`period`); its 5-hour/weekly slot is `none`.
  const windowNames = { fiveHour: ["5s", "5 saatlik"], weekly: ["hafta", "Haftalık"], period: ["dönem", "Dönemlik"], none: ["5s/hafta", "5 saatlik ve haftalık"] };
  let lastAgents;

  function formatReset(seconds) {
    const time = seconds * 1000;
    return Math.abs(time - Date.now()) < 86_400_000 ? hourFormat.format(time) : dayFormat.format(time);
  }

  function limitCell(agent, key) {
    const [short, long] = key === "period" && agent.periodName ? [agent.periodName, agent.periodName] : windowNames[key];
    const window = agent[key];
    const cell = document.createElement("div");
    cell.className = "limit-cell";
    cell.setAttribute("role", "group");
    cell.innerHTML = `
      <div class="limit-top"><span class="limit-label"></span><strong></strong></div>
      <div class="meter" aria-hidden="true"><span></span></div>
      <div class="limit-foot"></div>`;
    $(".limit-label", cell).textContent = short;
    if (!window) {
      // Antigravity documents only a weekly bucket; elsewhere a missing window means no reading yet.
      const none = (agent.id === "antigravity" && key === "fiveHour") || key === "none" ? "pencere yok" : "veri yok";
      cell.classList.add("is-empty");
      $("strong", cell).textContent = "—";
      $(".limit-foot", cell).textContent = none;
      cell.setAttribute("aria-label", `${long} limit: ${none}`);
      return cell;
    }
    const remaining = Math.round(Math.max(0, Math.min(100, 100 - window.usedPercent)));
    const reset = window.resetsAt == null ? null : formatReset(window.resetsAt);
    $("strong", cell).textContent = `%${remaining}`;
    $(".meter span", cell).style.width = `${remaining}%`;
    if (window.stale) {
      cell.classList.add("is-stale");
      $(".limit-foot", cell).textContent = "eski veri";
      if (reset) $(".limit-foot", cell).title = `${reset} itibarıyla sıfırlandı`;
      cell.setAttribute("aria-label", `${long} limit: son okumada yüzde ${remaining} kalmıştı; pencere sıfırlandı, güncel değil`);
    } else {
      if (remaining <= 20) cell.classList.add("is-low");
      $(".limit-foot", cell).textContent = reset ?? "sıfırlanma ?";
      if (reset) $(".limit-foot", cell).title = `Sıfırlanma ${reset}`;
      cell.setAttribute("aria-label", `${long} limit: yüzde ${remaining} kaldı${reset ? `, sıfırlanma ${reset}` : ""}`);
    }
    return cell;
  }

  // Turkish locative suffix for a clock time, as read aloud ("14:30'da", "09:05'te", "14:00'te").
  function atSuffix(seconds) {
    const date = new Date(seconds * 1000);
    const n = date.getMinutes() || date.getHours() % 12 || 12;
    return n % 10 ? ["", "de", "de", "te", "te", "te", "da", "de", "de", "da"][n % 10] : { 10: "da", 20: "de", 30: "da", 40: "ta", 50: "de" }[n];
  }

  // OpenCode Zen free tier publishes no size or window, so only local facts and never a percentage.
  function freeLimitText(free) {
    if (free.blockedUntil) return `Ücretsiz limit doldu · ${formatReset(free.blockedUntil)}'${atSuffix(free.blockedUntil)} açılır`;
    const hit = free.lastHitAt ? ` · son takılma ${dayFormat.format(free.lastHitAt * 1000)}` : "";
    return `Zen free · limit yayınlanmamış · bugün ${countFormat.format(free.todayRequests)} istek, ${countFormat.format(free.todayTokens)} token${hit}`;
  }

  function renderAgentLimits(agents) {
    const list = $("#agentLimits");
    list.replaceChildren(...agents.filter(agent => agentNames[agent.id]).map(agent => {
      const row = document.createElement("li");
      row.className = "limit-row";
      row.dataset.agent = agent.id;
      row.innerHTML = `<span class="limit-agent"><svg class="icon" aria-hidden="true"><use></use></svg><span></span></span>`;
      $("use", row).setAttribute("href", `#i-${agent.id}`);
      $(".limit-agent span", row).textContent = agentNames[agent.id];
      if (agent.period) {
        row.append(limitCell(agent, "period"), limitCell(agent, "none"));
      } else if (agent.fiveHour || agent.weekly) {
        row.append(limitCell(agent, "fiveHour"), limitCell(agent, "weekly"));
      } else {
        const empty = document.createElement("p");
        empty.className = "limit-empty";
        empty.textContent = agent.free ? freeLimitText(agent.free) : agentEmpty[agent.id];
        empty.classList.toggle("is-blocked", Boolean(agent.free?.blockedUntil));
        row.append(empty);
      }
      return row;
    }));
    list.hidden = !list.children.length;
  }

  function renderUsageChart() {
    hideChartTip();
    const data = lastUsage?.data ?? [];
    const getModels = ({models}) => models ?? {};
    const models = [...new Set(data.flatMap(point => Object.keys(getModels(point))))].sort();
    const options = [
      new Option("Tüm modeller", ""),
      ...models.map(model => new Option(model, `model:${model}`))
    ];
    const selection = chartModel.value;
    if (options.length !== chartModel.options.length ||
        options.some((option, index) => option.value !== chartModel.options[index].value)) {
      chartModel.replaceChildren(...options);
      chartModel.value = options.some(option => option.value === selection) ? selection : "";
    }
    chartModel.hidden = models.length === 0;
    const model = chartModel.value ? chartModel.value.slice("model:".length) : null;
    const points = model === null ? data : data.map(point => {
      const models = getModels(point);
      const tokens = point.tokens == null ? null : Object.hasOwn(models, model) ? models[model] : 0;
      return {...point, tokens};
    });
    const counts = points.flatMap(({tokens}) => tokens == null ? [] : [tokens]);
    $(".chart-kpi").hidden = chartWrap.hidden = !counts.length;
    if (!counts.length) return;
    const max = Math.max(1, ...counts);
    const total = countFormat.format(counts.reduce((sum, count) => sum + count, 0));
    chartTotal.textContent = total;
    chartTotalLabel.textContent = "kayıtlı token · son 24 saat";
    chart.setAttribute("aria-label", `${chartModel.selectedOptions[0].text}: son 24 saatte kaydedilen ${total} token. ${counts.length} saatte veri var.`);
    chart.replaceChildren(...points.map(({timestamp, tokens}, index) => {
      const bar = document.createElement("span");
      bar.className = tokens == null ? "bar is-missing" : "bar";
      const height = tokens == null ? "2px" : `max(1px, ${(tokens / max) * 100}%)`;
      bar.style.setProperty("--h", height);
      const hourModels = getModels(data[index]);
      const breakdown = tokens == null ? [] : model === null
        ? Object.entries(hourModels).sort(([, a], [, b]) => b - a)
        : [[model, tokens]];
      bar._usageTip = {
        title: `${dateTimeFormat.format(timestamp * 1000)} · ${tokens == null ? "Veri yok" : countFormat.format(tokens) + " token"}`,
        models: breakdown.map(([name, count]) => `${name} · ${countFormat.format(count)} token`)
      };
      return bar;
    }));
    chartAxis.replaceChildren(...[0, 6, 12, 18, 23].map(index => {
      const label = document.createElement("span");
      label.textContent = hourFormat.format(points[index].timestamp * 1000);
      return label;
    }));
  }

  chartModel.addEventListener("change", renderUsageChart);

  function setRange(range) {
    if (!chartData[range] || state.range === range) return;
    state.range = range;
    tabs.forEach((tab) => {
      const selected = tab.dataset.range === range;
      tab.classList.toggle("is-active", selected);
      tab.setAttribute("aria-selected", String(selected));
      tab.tabIndex = selected ? 0 : -1;
    });
    hideChartTip();
    renderChart();
  }

  function applyChartState() {
    chartBody.hidden = !state.chartOpen;
    chartToggle.setAttribute("aria-expanded", String(state.chartOpen));
    settingsChart.setAttribute("aria-pressed", String(state.chartOpen));
  }

  function applyCacheState() {
    cacheToggle.setAttribute("aria-checked", String(state.cache));
    settingsCache.setAttribute("aria-pressed", String(state.cache));
    cacheLegend.hidden = !state.cache;
    hideChartTip();
    renderChart();
  }

  function showToast(message) {
    clearTimeout(toastTimer);
    clearTimeout(toastHideTimer);
    toast.textContent = message;
    toast.hidden = false;
    requestAnimationFrame(() => toast.classList.add("is-visible"));
    toastTimer = setTimeout(() => {
      toast.classList.remove("is-visible");
      toastHideTimer = setTimeout(() => { toast.hidden = true; }, 220);
    }, 2800);
  }

  function updateClock() {
    const now = new Date();
    const day = new Intl.DateTimeFormat("tr-TR", { day: "numeric", month: "short" })
      .format(now)
      .replace(/\./g, "");
    const time = now.toLocaleTimeString("tr-TR", { hour: "2-digit", minute: "2-digit" });
    clockEls.forEach((el) => {
      el.textContent = el.classList.contains("clock") ? `${day} · ${time}` : time;
      el.dateTime = now.toISOString();
    });
  }

  function updateDecisionCount() {
    const count = $$(".decision:not(.is-resolved)", decisionList).length;
    const sessionCount = $$(".session").length;
    decisionCount.textContent = count ? `${count} bekliyor` : "temiz";
    sessionMeta.textContent = count ? `${sessionCount} açık · ${count} karar` : `${sessionCount} açık`;
  }

  function updateSessionContext(sessionId, value, stateLabel) {
    const row = $(`[data-session="${sessionId}"]`);
    if (!row) return;
    const fill = $(".ctx-bar i", row);
    const number = $(".ctx-num", row);
    const stateEl = $(".state", row);
    fill.style.width = value + "%";
    fill.classList.toggle("is-high", value >= 80);
    fill.classList.toggle("is-mid", value >= 60 && value < 80);
    number.textContent = value + "%";
    number.classList.toggle("is-high", value >= 80);
    const ctx = $(".ctx", row);
    if (ctx) ctx.setAttribute("aria-label", `Bağlam yüzde ${value} dolu`);
    if (stateEl) {
      stateEl.textContent = stateLabel || stateEl.textContent;
      stateEl.classList.toggle("state-live", stateLabel === "çalışıyor");
      stateEl.classList.toggle("state-warn", stateLabel === "bekliyor");
    }
  }

  function resolveCompact(rejected) {
    const decision = $('[data-decision="compact"]');
    if (!decision || decision.classList.contains("is-resolved")) return;
    const copy = $(".decision-message", decision);
    const context = $(".decision-context", decision);
    const chip = $(".pct-chip", decision);
    const actions = $(".decision-actions", decision);

    if (rejected) {
      decision.classList.add("is-resolved");
      if (copy) copy.textContent = "Compact reddedildi · sonra sorulacak";
      if (chip) chip.textContent = "%87";
      if (actions) actions.hidden = true;
      updateDecisionCount();
      showToast("Compact reddedildi · oturum olduğu gibi kalıyor");
      return;
    }

    $$("button", actions).forEach((button) => { button.disabled = true; });
    const primary = $('[data-action="compact"]', actions);
    if (primary) primary.textContent = "Compact ediliyor…";

    setTimeout(() => {
      decision.classList.add("is-resolved");
      if (copy) copy.textContent = "Örnek compact tamam · bağlam %31";
      if (context) context.textContent = "51k / 163k token · eşik altı";
      if (chip) chip.textContent = "%31";
      if (actions) actions.hidden = true;
      const flag = $('[data-session="oc-build"] .session-flag');
      if (flag) flag.remove();
      updateSessionContext("oc-build", 31, "çalışıyor");
      updateDecisionCount();
      showToast("OpenCode compact edildi · bağlam %87 → %31");
    }, 950);
  }

  function openRowMenu(trigger) {
    const row = trigger.closest(".session");
    if (!row) return;
    activeMenuSession = {
      id: row.dataset.session,
      agent: row.dataset.agent,
      name: row.dataset.name,
      state: row.dataset.state
    };
    activeMenuTrigger = trigger;
    rowMenuHead.textContent = `${activeMenuSession.agent} · ${activeMenuSession.name}`;
    const isBridged = activeMenuSession.agent !== "OpenCode";
    menuBridgeTag.hidden = !isBridged;
    rowMenu.hidden = false;
    positionRowMenu(trigger);
    const firstItem = $(".row-popover-item", rowMenu);
    if (firstItem) firstItem.focus();
  }

  function positionRowMenu(trigger) {
    const rect = trigger.getBoundingClientRect();
    const menuWidth = 168;
    const menuHeight = rowMenu.offsetHeight || 90;
    const margin = 8;
    let left = Math.min(rect.right - menuWidth, window.innerWidth - menuWidth - margin);
    left = Math.max(margin, left);
    let top = rect.bottom + 4;
    if (top + menuHeight > window.innerHeight - margin) {
      top = rect.top - menuHeight - 4;
    }
    top = Math.max(margin, top);
    rowMenu.style.left = left + "px";
    rowMenu.style.top = top + "px";
  }

  function closeRowMenu(returnFocus) {
    if (rowMenu.hidden) return;
    rowMenu.hidden = true;
    activeMenuSession = null;
    if (returnFocus && activeMenuTrigger) activeMenuTrigger.focus();
    activeMenuTrigger = null;
  }

  function openSettings() {
    settingsPopover.hidden = false;
    settingsButton.setAttribute("aria-expanded", "true");
    state.settingsOpen = true;
    const selected = $('.palette-option[aria-checked="true"]', settingsPopover) || $(".popover-row", settingsPopover);
    if (selected) selected.focus();
  }

  function closeSettings(returnFocus) {
    if (settingsPopover.hidden) return;
    settingsPopover.hidden = true;
    settingsButton.setAttribute("aria-expanded", "false");
    state.settingsOpen = false;
    if (returnFocus) settingsButton.focus();
  }

  // Initial paint
  updateClock();
  updateDecisionCount();
  applyChartState();
  if (desktop) {
    renderUsageChart();
  } else {
    applyCacheState();
  }
  tabs.forEach((tab) => { tab.tabIndex = tab.classList.contains("is-active") ? 0 : -1; });

  const refreshProviders = desktop && bindLiveProviders(desktop, showToast);
  if (!desktop) {
    const now = Math.floor(Date.now() / 1000);
    renderAgentLimits([
      { id: "codex", fiveHour: { usedPercent: 38, resetsAt: now + 8040 }, weekly: { usedPercent: 16, resetsAt: now + 345600 } },
      { id: "claude", fiveHour: { usedPercent: 86, resetsAt: now + 3720 }, weekly: { usedPercent: 43, resetsAt: now + 194400 } },
      { id: "cursor" },
      { id: "antigravity", weekly: { usedPercent: 26, resetsAt: now - 1800, stale: true } },
      { id: "grok", period: { usedPercent: 11, resetsAt: now + 1_296_000 } },
      { id: "opencode" }
    ]);
  }

  // Top bar
  let refreshing = false;
  async function refresh(notify) {
    if (refreshing) return;
    refreshing = true;
    if (notify) refreshButton.classList.add("is-spinning");
    widget.setAttribute("aria-busy", "true");
    try {
      if (desktop) {
        const [snapshot] = await Promise.all([
          desktop.invoke("get_codex_usage").catch(() => null),
          refreshProviders()
        ]);
        if (Array.isArray(snapshot?.agents)) lastAgents = snapshot.agents;
        $("#quotaStatus").textContent = !snapshot ? "Limitler alınamadı · son bilinen değerler gösteriliyor."
          : lastAgents.length ? "" : "Bu makinede kodlama ajanı bulunamadı.";
        lastUsage = updateSource(snapshot?.usage, lastUsage, $("#usageStatus"),
          "Saatlik kullanım kaydı alınamadı.", "Bazı kullanım kayıtları doğrulanamadı.");
        renderAgentLimits(lastAgents ?? []);
        renderUsageChart();
        if (notify) showToast(snapshot?.quota?.data || snapshot?.usage?.data
          ? "Kullanım verisi güncellendi" : "Kullanım verisi alınamadı");
      } else {
        await new Promise(resolve => window.setTimeout(resolve, 550));
        if (notify) showToast("Örnek görünüm yenilendi · canlı kaynak bağlı değil");
      }
    } finally {
      refreshButton.classList.remove("is-spinning");
      widget.removeAttribute("aria-busy");
      updateClock();
      refreshing = false;
    }
  }
  refreshButton.addEventListener("click", () => refresh(true));
  window.setInterval(() => refresh(false), 60_000);

  if (desktop) {
    void refresh(false);
    void bindDesktop(desktop, {
      pinButton,
      topButton: $('[data-action="always-on-top"]'),
      hideButton: $('[data-action="hide"]'),
      quitButton: $('[data-action="quit"]'),
      dragRegions: $$('[data-tauri-drag-region]')
    }, showToast);
  } else {
    pinButton.addEventListener("click", () => {
      const pinned = pinButton.getAttribute("aria-pressed") === "true";
      pinButton.setAttribute("aria-pressed", String(!pinned));
      showToast("Örnek görünüm · sabitleme masaüstü uygulamasında çalışır");
    });
  }

  settingsButton.addEventListener("click", (event) => {
    event.stopPropagation();
    if (state.settingsOpen) closeSettings(true);
    else openSettings();
  });

  settingsPopover.addEventListener("click", (event) => event.stopPropagation());

  settingsChart.addEventListener("click", () => {
    state.chartOpen = !state.chartOpen;
    applyChartState();
    showToast(state.chartOpen ? "Token grafiği açıldı" : "Token grafiği gizlendi");
  });

  settingsCache.addEventListener("click", () => {
    state.cache = !state.cache;
    applyCacheState();
    showToast(state.cache ? "Cache tokenları grafiğe eklendi" : "Cache tokenları gizlendi");
  });

  // Decisions
  $('[data-action="compact"]').addEventListener("click", () => resolveCompact(false));
  $('[data-action="reject-compact"]').addEventListener("click", () => resolveCompact(true));

  $$('[data-action="approve-once"], [data-action="approve-always"], [data-action="reject-approval"]').forEach((button) => {
    button.addEventListener("click", () => {
      showToast("Codex köprüsü bağlı değil · önce Codex adapter'ını bağla");
    });
  });

  // Chart controls
  chartToggle.addEventListener("click", () => {
    state.chartOpen = !state.chartOpen;
    applyChartState();
  });

  cacheToggle.addEventListener("click", () => {
    state.cache = !state.cache;
    applyCacheState();
  });

  tabs.forEach((tab) => {
    tab.addEventListener("click", () => setRange(tab.dataset.range));
  });

  $(".tabs").addEventListener("keydown", (event) => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const currentIndex = tabs.indexOf(document.activeElement);
    let nextIndex = currentIndex;
    if (event.key === "ArrowLeft") nextIndex = (currentIndex - 1 + tabs.length) % tabs.length;
    if (event.key === "ArrowRight") nextIndex = (currentIndex + 1) % tabs.length;
    if (event.key === "Home") nextIndex = 0;
    if (event.key === "End") nextIndex = tabs.length - 1;
    const next = tabs[nextIndex];
    setRange(next.dataset.range);
    next.focus();
  });

  chart.addEventListener("mouseover", (event) => {
    const bar = event.target.closest(".bar");
    if (bar) showChartTip(bar);
  });
  chart.addEventListener("mouseleave", hideChartTip);

  // Session action menus
  $$(".row-menu-btn").forEach((button) => {
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      if (activeMenuTrigger === button) {
        closeRowMenu(false);
        return;
      }
      openRowMenu(button);
    });
  });

  rowMenu.addEventListener("click", (event) => {
    event.stopPropagation();
    const item = event.target.closest("[data-menu-action]");
    if (!item || !activeMenuSession) return;
    const action = item.dataset.menuAction;
    if (action === "compact") {
      if (activeMenuSession.agent === "OpenCode") {
        showToast(`Compact isteği · ${activeMenuSession.agent} ${activeMenuSession.name} (temsili)`);
      } else {
        showToast(`${activeMenuSession.agent} köprüsü gerekli · compact gönderilemedi`);
      }
    }
    if (action === "stop") {
      if (activeMenuSession.state === "çalışıyor") {
        showToast(`Durdurma isteği · ${activeMenuSession.agent} ${activeMenuSession.name} (temsili)`);
      } else {
        showToast("Oturum zaten boşta");
      }
    }
    closeRowMenu(true);
  });

  document.addEventListener("click", (event) => {
    if (!settingsPopover.hidden && !settingsPopover.contains(event.target) && !settingsButton.contains(event.target)) {
      closeSettings(false);
    }
    if (!rowMenu.hidden && !rowMenu.contains(event.target)) {
      closeRowMenu(false);
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (!rowMenu.hidden) {
      closeRowMenu(true);
      return;
    }
    if (!settingsPopover.hidden) {
      closeSettings(true);
      return;
    }
    if (desktop) $('[data-action="hide"]').click();
  });

  window.addEventListener("resize", () => {
    closeRowMenu(false);
    closeSettings(false);
  });

  window.addEventListener("scroll", () => closeRowMenu(false), true);
})();
