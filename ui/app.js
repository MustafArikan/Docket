import { bindDesktop } from './desktop.js';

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
  const tabs = $$(".tab");
  const cacheToggle = $("#cacheToggle");
  const cacheLegend = $(".legend-cache");
  const settingsButton = $('[data-action="settings"]');
  const settingsPopover = $("#settingsPopover");
  const settingsChart = $('[data-setting="chart"]');
  const settingsCache = $('[data-setting="cache"]');
  const settingsOpaque = $('[data-setting="opaque"]');
  const settingsLight = $('[data-setting="light"]');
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
    light: false
  };

  for (const key of ['opaque', 'light']) {
    try { state[key] = localStorage.getItem('docket.' + key) === 'true'; } catch {}
  }

  function applyAppearance() {
    document.body.classList.toggle('is-opaque', state.opaque);
    document.documentElement.dataset.theme = state.light ? 'light' : 'dark';
    settingsOpaque.setAttribute('aria-pressed', String(state.opaque));
    settingsLight.setAttribute('aria-pressed', String(state.light));
  }

  for (const [key, button] of [['opaque', settingsOpaque], ['light', settingsLight]]) {
    button.addEventListener('click', () => {
      state[key] = !state[key];
      applyAppearance();
      try { localStorage.setItem('docket.' + key, String(state[key])); }
      catch { showToast('Tercih kaydedilemedi · bu oturumda uygulanıyor'); }
    });
  }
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
    if (!bar || !bar._sample) return;
    const sample = bar._sample;
    chartTip.innerHTML = `
      <strong>${bar._title} · ${formatSegment(sample.total)}</strong>
      <span>input ${formatSegment(sample.input)} · output ${formatSegment(sample.output)} · reasoning ${formatSegment(sample.reasoning)}</span>
    `;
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
    const firstRow = $(".popover-row", settingsPopover);
    if (firstRow) firstRow.focus();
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
  renderChart();
  applyChartState();
  applyCacheState();
  tabs.forEach((tab) => { tab.tabIndex = tab.classList.contains("is-active") ? 0 : -1; });

  // Top bar
  let refreshing = false;
  function refresh(notify) {
    if (refreshing) return;
    refreshing = true;
    if (notify) refreshButton.classList.add("is-spinning");
    widget.setAttribute("aria-busy", "true");
    window.setTimeout(() => {
      refreshButton.classList.remove("is-spinning");
      widget.removeAttribute("aria-busy");
      updateClock();
      refreshing = false;
      if (notify) showToast("Örnek görünüm yenilendi · canlı kaynak bağlı değil");
    }, 550);
  }
  refreshButton.addEventListener("click", () => refresh(true));
  window.setInterval(() => refresh(false), 60_000);

  if (desktop) {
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

  $('[data-action="connect-claude"]').addEventListener("click", () => {
    showToast("Claude bağlantı akışı bu mockup'ın kapsamı dışında");
  });

  $('[data-action="connect-gemini"]').addEventListener("click", () => {
    showToast("Gemini bağlantı akışı bu mockup'ın kapsamı dışında");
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
