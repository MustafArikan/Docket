# Product notes

## Who it is for

Developers who run several coding agents and want one place to see what is left of each plan, which contexts are filling up, and which sessions are waiting for an answer.

## Rules

- **Never invent a number.** A missing window reads "no data" or "no window", never zero. A reading from before the last reset is marked stale.
- **Never approve on its own.** With no answer, Docket makes no decision and the agent uses its own permission flow.
- **Official local sources only.** No scraping of unofficial APIs and no stored credentials. Each agent has its own adapter.
- **Order follows urgency:** limits, token activity, then sessions with their pending approvals.
- **An approval card says what is being asked.** The tool and the command, file or resource stay visible; other details can be expanded.

## Window

- 416 px wide by default, 400 to 420 px allowed. It scrolls vertically and never horizontally.
- Unpinned, it hides when it loses focus. Pinned, it stays open and its position and size are locked.
- Closing hides the panel; only Quit ends the app.
- Launching Docket again shows the existing panel, so it works without a tray.
- Theme, palette and opacity are remembered. Pinning, always on top and position are not yet.

## Accessibility

Everything works from the keyboard with visible focus. Escape closes the open menu first, then the panel. Reduced-motion settings are respected.
