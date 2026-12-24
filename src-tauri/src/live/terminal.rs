//! Runs `/compact` in an agent's own tmux pane. Wayland has no synthetic input and TIOCSTI is
//! disabled, so tmux is the only way to type into another terminal.
//! Limitation: unsent draft text in the agent's prompt gets "/compact" appended; TUI prompts
//! (Claude, Grok, agy) draw different chrome and placeholders, so capture-pane cannot tell a draft
//! apart reliably, and clearing it (C-u) could destroy the user's text.
use std::{process::Stdio, time::Duration};

use tokio::process::Command;

const MAX_ANCESTORS: usize = 64;
const TMUX_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) type Panes = Vec<(String, u32)>;

/// `tmux list-panes -a -F '#{pane_id} #{pane_pid}'` lines; anything else is dropped.
fn parse_panes(output: &str) -> Panes {
    output
        .lines()
        .filter_map(|line| {
            let (id, pid) = line.split_once(' ')?;
            Some((id.to_owned(), pid.trim().parse().ok()?)).filter(|(id, _)| valid_pane(id))
        })
        .collect()
}

pub(super) fn valid_pane(id: &str) -> bool {
    (2..=12).contains(&id.len())
        && id.starts_with('%')
        && id[1..].bytes().all(|byte| byte.is_ascii_digit())
}

/// The pane whose shell is `pid` itself or one of its ancestors.
pub(super) fn find_pane(pid: u32, panes: &[(String, u32)], parent: impl Fn(u32) -> Option<u32>) -> Option<String> {
    let mut pid = pid;
    for _ in 0..MAX_ANCESTORS {
        if let Some((id, _)) = panes.iter().find(|(_, pane_pid)| *pane_pid == pid) {
            return Some(id.clone());
        }
        pid = parent(pid).filter(|&next| next > 1 && next != pid)?;
    }
    None
}

pub(super) fn parent_pid(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name before ')' may contain spaces; ppid is the second field after it.
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

async fn tmux(args: &[&str]) -> Option<String> {
    let output = Command::new("tmux")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(TMUX_TIMEOUT, output).await.ok()?.ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// No tmux binary or no server means no panes.
pub(super) async fn list_panes() -> Panes {
    tmux(&["list-panes", "-a", "-F", "#{pane_id} #{pane_pid}"])
        .await
        .map(|output| parse_panes(&output))
        .unwrap_or_default()
}

pub(super) async fn send_compact(pane: &str) -> Result<(), String> {
    let failed = || "Could not send the command to the tmux pane.".to_owned();
    if !valid_pane(pane) {
        return Err(failed());
    }
    tmux(&["send-keys", "-t", pane, "-l", "/compact"]).await.ok_or_else(failed)?;
    // A gap keeps TUIs with paste detection from turning Enter into a newline inside the prompt.
    tokio::time::sleep(Duration::from_millis(150)).await;
    tmux(&["send-keys", "-t", pane, "Enter"]).await.ok_or_else(failed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_ids_are_only_percent_digits() {
        assert!(valid_pane("%0") && valid_pane("%123"));
        for bad in ["", "%", "0", "%1;", "%-1", "%1 ", "main:0", "%12345678901234"] {
            assert!(!valid_pane(bad), "{bad}");
        }
        assert_eq!(
            parse_panes("%1 100\n%2 200\nbad 300\n%3 x\n%4;rm 400\n\n"),
            vec![("%1".into(), 100), ("%2".into(), 200)]
        );
    }

    #[test]
    fn walks_ancestors_until_a_pane_shell_matches() {
        // 500 (agent) -> 400 (node) -> 300 (pane shell) -> 1
        let parents = |pid| match pid {
            500 => Some(400),
            400 => Some(300),
            300 => Some(1),
            _ => None,
        };
        let panes = parse_panes("%7 999\n%3 300\n");
        assert_eq!(find_pane(500, &panes, parents).as_deref(), Some("%3"));
        assert_eq!(find_pane(300, &panes, parents).as_deref(), Some("%3"));
        assert_eq!(find_pane(500, &parse_panes("%7 999\n"), parents), None, "reaches init: not in tmux");
        assert_eq!(find_pane(500, &[], parents), None);
        assert_eq!(find_pane(5, &panes, |pid| Some(pid)), None, "a self-parent loop ends");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_the_parent_of_a_real_process() {
        assert_eq!(parent_pid(std::process::id()), Some(std::os::unix::process::parent_id()));
        assert_eq!(parent_pid(u32::MAX), None);
    }
}
