const providerNames = {
  codex: "Codex",
  opencode: "OpenCode",
  claude: "Claude",
  cursor: "Cursor",
  gemini: "Gemini",
  antigravity: "Antigravity",
  grok: "Grok"
};

// These agents compact only from their own prompt; verified: Claude/Grok/agy `/compact`, Cursor 1.6+ `/summarize`.
const compactCommands = {
  claude: "/compact",
  grok: "/compact",
  antigravity: "/compact",
  cursor: "/summarize"
};

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const field = document.createElement("textarea");
    field.value = text;
    field.setAttribute("readonly", "");
    field.style.position = "fixed";
    field.style.opacity = "0";
    document.body.append(field);
    field.select();
    const copied = document.execCommand("copy");
    field.remove();
    return copied;
  }
}

function element(tag, className, value) {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = value;
  return node;
}

function action(label, className, click) {
  const button = element("button", `btn ${className}`, label);
  button.type = "button";
  button.addEventListener("click", click);
  return button;
}

function icon(name, className = "icon") {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS(svg.namespaceURI, "use");
  svg.setAttribute("class", className);
  svg.setAttribute("aria-hidden", "true");
  use.setAttribute("href", `#i-${name}`);
  svg.append(use);
  return svg;
}

function sessionKey(provider, id) {
  return JSON.stringify(["session", provider, id]);
}

export function bindLiveProviders(desktop, showToast) {
  const sessionList = document.querySelector("#liveSessionList");
  const sessionCount = document.querySelector("#liveSessionCount");
  const sessionStatus = document.querySelector("#liveSessionStatus");
  const busy = new Set();
  const answered = new Set();
  let loading;
  let lastSnapshot;
  let sessionOrder = [];

  function setStatus(node, message) {
    node.hidden = !message;
    node.textContent = message;
  }

  async function send(command, data, key, success) {
    if (busy.has(key) || answered.has(key)) return;
    busy.add(key);
    render(lastSnapshot);
    try {
      await desktop.invoke(command, data);
      if (command === "answer_live_approval") answered.add(key);
      showToast(success);
    } catch (error) {
      showToast(typeof error === "string" && error.length < 180
        ? error : "İşlem tamamlanamadı. Bağlantıyı ve isteğin durumunu kontrol et.");
    } finally {
      busy.delete(key);
      render(lastSnapshot);
      await loading;
      await refresh();
    }
  }

  function sessionRow(session, approvals = []) {
    const row = element("li", "live-session", "");
    const header = element("div", "session", "");
    const copy = element("div", "session-copy", "");
    const title = element("div", "session-title", session.title);
    title.title = session.title;
    const details = [providerNames[session.provider], session.project, session.message].filter(Boolean).join(" · ");
    const caption = element("div", "session-sub", details);
    caption.title = details;
    copy.append(title, caption);
    const identity = element("div", "live-session-identity", "");
    identity.append(icon(session.provider, "icon live-provider-icon"), copy);
    header.append(identity);
    row.append(header);

    const key = sessionKey(session.provider, session.id);
    const data = {provider: session.provider, id: session.id};
    const context = Number.isFinite(session.contextPercent) && session.contextPercent >= 0 && session.contextPercent <= 100
      ? session.contextPercent : null;
    const command = compactCommands[session.provider];
    if (!session.canCompact && command === "/compact" && session.terminalCompact && context !== null && context >= 50) {
      // Docket types /compact into the agent's tmux pane; Rust re-checks idle state and the pane.
      const idle = session.message === "Boşta" && !approvals.length;
      const button = action("Compact et", "btn-small live-compact", () => {
        if (idle) send("send_compact_to_terminal", data, key, "/compact terminale gönderildi.");
      });
      button.disabled = busy.has(key) || !idle;
      button.title = idle ? "/compact komutunu oturumun tmux paneline gönderir" : "Oturum boşta olunca compact edilebilir";
      button.setAttribute("aria-label", `${providerNames[session.provider]} oturumunu terminalde compact et`);
      header.append(button);
    } else if (!session.canCompact && command && context !== null && context >= 50) {
      const button = action(`${command} kopyala`, "btn-small live-compact", async () => {
        showToast(await copyText(command)
          ? `${command} komutu kopyalandı, terminale yapıştır`
          : `Kopyalanamadı · ${providerNames[session.provider]} içinde ${command} yaz`);
      });
      button.setAttribute("aria-label", `${providerNames[session.provider]} compact komutunu (${command}) kopyala`);
      header.append(button);
    } else if (session.canCompact) {
      const button = action("Compact et", "btn-small live-compact", () => send("compact_live_session", data, key, session.provider === "codex" ? "Compact isteği gönderildi." : "Compact tamamlandı."));
      button.disabled = busy.has(key);
      if (context !== null && context >= 50) {
        header.append(button);
      } else {
        const menu = element("details", "live-session-menu", "");
        const trigger = element("summary", "row-menu-btn", "");
        trigger.setAttribute("aria-label", `${session.title} oturumu aksiyonları`);
        trigger.append(icon("more"));
        menu.append(trigger, button);
        header.append(menu);
      }
    }
    if (session.model) {
      if (session.provider === "codex") {
        const model = element("details", "live-session-model", "");
        const modelLabel = element("summary", "", session.model);
        modelLabel.setAttribute("aria-label", `${session.model} · Model değiştirme`);
        model.append(modelLabel, element("p", "", "Modeli değiştirmek için Codex’te model seçiciyi aç. Terminalde /model komutunu kullan."));
        row.append(model);
      } else {
        row.append(element("p", "live-session-model", session.model));
      }
    }
    if (!session.placeholder) {
      const known = context !== null;
      const line = element("p", "live-session-model live-session-context", known ? `Bağlam %${Math.round(context)}` : "Bağlam bilinmiyor");
      line.setAttribute("aria-label", known ? `Bağlam kullanımı yüzde ${Math.round(context)}` : "Bağlam kullanımı bilinmiyor");
      row.append(line);
    }
    for (const approval of approvals) row.append(approvalCard(approval));
    return row;
  }

  function approvalCard(approval) {
    const key = approvalKey(approval);
    const card = element("div", "live-approval", "");
    const question = approval.reason || approval.command || approval.resource || approval.title;
    const tool = [providerNames[approval.provider] ?? approval.provider, approval.title].join(" · ");
    card.append(element("p", "live-approval-tool", tool), element("p", "live-approval-question", question));

    const targets = [
      ["Çalışma dizini", approval.cwd],
      ["Komut", approval.command],
      ["Kaynak", approval.resource]
    ].filter(([, value]) => value && value !== question);
    if (targets.length) {
      const details = element("details", "live-approval-target", "");
      details.append(element("summary", "", "İstek ayrıntıları"));
      for (const [label, value] of targets) {
        details.append(element("p", "live-approval-question", `${label} · ${value}`));
      }
      card.append(details);
    }

    const controls = element("div", "decision-actions", "");
    const reply = decision => send("answer_live_approval", {
      provider: approval.provider, id: approval.id, decision
    }, key, "Karar gönderildi.");
    // Deny-only hooks (Grok): "Devam" hands the call back to the agent's own terminal prompt.
    const denyOnly = approval.canAccept === false;
    const accept = action(denyOnly ? "Devam" : "Bir kez izin ver", "btn-primary", () => reply("accept"));
    const reject = action("Reddet", "btn-danger", () => reply("decline"));
    accept.disabled = busy.has(key);
    reject.disabled = busy.has(key);
    controls.append(accept, reject);
    card.append(controls);
    if (denyOnly) card.append(element("p", "live-approval-question", "Devam: izin terminalde verilir."));
    return card;
  }

  function approvalKey(approval) {
    return JSON.stringify(["approval", approval.provider, approval.id]);
  }

  function render(snapshot) {
    const bySession = new Map((snapshot?.sessions ?? []).map(session =>
      [sessionKey(session.provider, session.id), session]));
    const sessions = [];
    for (const key of sessionOrder) {
      if (bySession.has(key)) {
        sessions.push(bySession.get(key));
        bySession.delete(key);
      }
    }
    sessions.push(...bySession.values());
    sessionOrder = sessions.map(session => sessionKey(session.provider, session.id));
    const approvals = (snapshot?.approvals ?? []).filter(item => !answered.has(approvalKey(item)));
    const connected = snapshot?.status === "available" ||
      snapshot?.providers?.some(provider => provider.status === "available");
    const disconnected = snapshot?.message || "Canlı sağlayıcı bağlantısı yok.";

    const approvalsBySession = new Map();
    for (const approval of approvals) {
      const key = sessionKey(approval.provider, approval.sessionId);
      if (!approvalsBySession.has(key)) approvalsBySession.set(key, []);
      approvalsBySession.get(key).push(approval);
    }
    const rows = sessions.map(session => {
      const key = sessionKey(session.provider, session.id);
      const row = sessionRow(session, approvalsBySession.get(key));
      approvalsBySession.delete(key);
      return row;
    });
    for (const pending of approvalsBySession.values()) {
      const {provider, sessionId} = pending[0];
      rows.push(sessionRow({provider, id: sessionId, title: "Oturum bilgisi yok", placeholder: true}, pending));
    }
    sessionList.replaceChildren(...rows);
    sessionCount.textContent = sessions.length ? `${sessions.length} aktif` : "";
    setStatus(sessionStatus, sessions.length ? "" : connected ? "Aktif oturum yok." : disconnected);
  }

  sessionList.addEventListener("keydown", event => {
    const menu = event.target.closest(".live-session-menu[open]");
    if (event.key !== "Escape" || !menu) return;
    event.stopPropagation();
    menu.open = false;
    menu.querySelector("summary").focus();
  });

  function refresh() {
    if (loading) return loading;
    loading = desktop.invoke("get_live_provider_state").catch(() => null).then(snapshot => {
      // Leave keyboard focus in place while a poll returns identical rows.
      if (JSON.stringify(snapshot) === JSON.stringify(lastSnapshot)) return;
      if (snapshot) {
        const pending = new Set((snapshot.approvals ?? []).map(approvalKey));
        for (const key of answered) if (!pending.has(key)) answered.delete(key);
      }
      lastSnapshot = snapshot;
      render(snapshot);
    }).finally(() => { loading = null; });
    return loading;
  }

  bindApprovalScope();
  window.setInterval(refresh, 5000);
  return refresh;

  // "Onay kapsamı" lives in Docket's native settings so hook scripts read it from docket.alive.
  async function bindApprovalScope() {
    const toggle = document.querySelector('[data-setting="approval-scope"]');
    if (!toggle) return;
    toggle.disabled = true;
    let settings;
    try {
      settings = await desktop.invoke("get_live_provider_settings");
    } catch {
      return;
    }
    const apply = () => toggle.setAttribute("aria-pressed", String(settings.approvalScope === "risky"));
    apply();
    toggle.disabled = false;
    toggle.addEventListener("click", async () => {
      if (toggle.disabled) return;
      toggle.disabled = true;
      const next = {...settings, approvalScope: settings.approvalScope === "risky" ? "all" : "risky"};
      try {
        await desktop.invoke("set_live_provider_settings", {settings: next});
        settings = next;
        apply();
        showToast(next.approvalScope === "risky" ? "Yalnızca riskli araç çağrıları sorulacak" : "Tüm araç çağrıları sorulacak");
      } catch (error) {
        showToast(typeof error === "string" && error.length < 180 ? error : "Onay kapsamı kaydedilemedi.");
      } finally {
        toggle.disabled = false;
      }
    });
  }
}
