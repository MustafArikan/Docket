import { mkdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { isAbsolute, join } from "node:path";

export default {
  id: "docket.presence",
  setup(api) {
    const config = process.platform === "darwin"
      ? join(homedir(), "Library", "Application Support")
      : process.platform === "win32"
        ? process.env.APPDATA
        : process.env.XDG_CONFIG_HOME || join(homedir(), ".config");
    if (!config || !isAbsolute(config)) return;

    const directory = join(config, "docket", "opencode-presence");
    mkdirSync(directory, { recursive: true, mode: 0o700 });
    const report = join(directory, `${process.pid}.json`);
    const temporary = report + ".tmp";
    let pending = false;
    let stopped = false;

    function remove(path) {
      try {
        rmSync(path, { force: true });
      } catch {
        // Docket expires heartbeats even if cleanup fails.
      }
    }

    async function publish() {
      if (pending) return;
      pending = true;
      try {
        const route = api.ui.router.current();
        if (route.type !== "session" || !/^ses_[a-zA-Z0-9_-]{1,124}$/.test(route.sessionID)) {
          remove(report);
          return;
        }
        const sessionId = route.sessionID;
        const { pid, hostname, urls, paths } = await api.client.server.info({
          signal: AbortSignal.timeout(1_000),
        });
        if (stopped) return;
        const current = api.ui.router.current();
        if (current.type !== "session" || current.sessionID !== sessionId) {
          remove(report);
          return;
        }
        const server = { pid, hostname, urls, paths: { tmp: paths.tmp } };
        writeFileSync(temporary, JSON.stringify({ server, sessionId, observedAt: Date.now() }), {
          flag: "wx",
          mode: 0o600,
        });
        renameSync(temporary, report);
      } catch {
        if (!stopped) {
          remove(temporary);
          remove(report);
        }
      } finally {
        pending = false;
      }
    }

    const interval = setInterval(publish, 2_000);
    interval.unref();
    void publish();
    return () => {
      stopped = true;
      clearInterval(interval);
      remove(temporary);
      remove(report);
    };
  },
};
