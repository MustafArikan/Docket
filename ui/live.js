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
        ? error : "Action failed. Check the connection and the state of the request.");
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
      const idle = session.message === "Idle" && !approvals.length;
      const button = action("Compact", "btn-small live-compact", () => {
        if (idle) send("send_compact_to_terminal", data, key, "Sent /compact to the terminal.");
      });
      button.disabled = busy.has(key) || !idle;
      button.title = idle ? "Types /compact into the session's tmux pane" : "Available when the session is idle";
      button.setAttribute("aria-label", `Compact the ${providerNames[session.provider]} session in its terminal`);
      header.append(button);
    } else if (!session.canCompact && command && context !== null && context >= 50) {
      const button = action(`Copy ${command}`, "btn-small live-compact", async () => {
        showToast(await copyText(command)
          ? `Copied ${command}, paste it in the terminal`
          : `Could not copy · type ${command} in ${providerNames[session.provider]}`);
      });
      button.setAttribute("aria-label", `Copy the ${providerNames[session.provider]} compact command (${command})`);
      header.append(button);
    } else if (session.canCompact) {
      const button = action("Compact", "btn-small live-compact", () => send("compact_live_session", data, key, session.provider === "codex" ? "Compact requested." : "Compact finished."));
      button.disabled = busy.has(key);
      if (context !== null && context >= 50) {
        header.append(button);
      } else {
        const menu = element("details", "live-session-menu", "");
        const trigger = element("summary", "row-menu-btn", "");
        trigger.setAttribute("aria-label", `Actions for ${session.title}`);
        trigger.append(icon("more"));
        menu.append(trigger, button);
        header.append(menu);
      }
    }
    if (session.model) {
      if (session.provider === "codex") {
        const model = element("details", "live-session-model", "");
        const modelLabel = element("summary", "", session.model);
        modelLabel.setAttribute("aria-label", `${session.model} · Change model`);
        model.append(modelLabel, element("p", "", "To change the model, open the model picker in Codex. In the terminal, use /model."));
        row.append(model);
      } else {
        row.append(element("p", "live-session-model", session.model));
      }
    }
    if (!session.placeholder) {
      const known = context !== null;
      const line = element("p", "live-session-model live-session-context", known ? `Context ${Math.round(context)}%` : "Context unknown");
      line.setAttribute("aria-label", known ? `Context ${Math.round(context)} percent used` : "Context use unknown");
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
      ["Working directory", approval.cwd],
      ["Command", approval.command],
      ["Resource", approval.resource]
    ].filter(([, value]) => value && value !== question);
    if (targets.length) {
      const details = element("details", "live-approval-target", "");
      details.append(element("summary", "", "Request details"));
      for (const [label, value] of targets) {
        details.append(element("p", "live-approval-question", `${label} · ${value}`));
      }
      card.append(details);
    }

    const controls = element("div", "decision-actions", "");
    const reply = decision => send("answer_live_approval", {
      provider: approval.provider, id: approval.id, decision
    }, key, "Decision sent.");
    // Deny-only hooks (Grok): "Continue" hands the call back to the agent's own terminal prompt.
    const denyOnly = approval.canAccept === false;
    const accept = action(denyOnly ? "Continue" : "Allow once", "btn-primary", () => reply("accept"));
    const reject = action("Decline", "btn-danger", () => reply("decline"));
    accept.disabled = busy.has(key);
    reject.disabled = busy.has(key);
    controls.append(accept, reject);
    card.append(controls);
    if (denyOnly) card.append(element("p", "live-approval-question", "Continue: answer the prompt in the terminal."));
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
    const disconnected = snapshot?.message || "No live provider connection.";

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
      rows.push(sessionRow({provider, id: sessionId, title: "No session details", placeholder: true}, pending));
    }
    sessionList.replaceChildren(...rows);
    sessionCount.textContent = sessions.length ? `${sessions.length} active` : "";
    setStatus(sessionStatus, sessions.length ? "" : connected ? "No active sessions." : disconnected);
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

  // "Approval scope" lives in Docket's native settings so hook scripts read it from docket.alive.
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
        showToast(next.approvalScope === "risky" ? "Only risky tool calls will be asked" : "All tool calls will be asked");
      } catch (error) {
        showToast(typeof error === "string" && error.length < 180 ? error : "Could not save the approval scope.");
      } finally {
        toggle.disabled = false;
      }
    });
  }
}
