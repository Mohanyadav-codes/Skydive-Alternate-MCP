# Connect Branch to a local MCP client

**Branch 0.6.1 · Windows x64 · developer preview**

## Desktop control

The quickest path is **Branch.exe → Voice → Send to Codex**. Sending grants desktop control automatically and runs the instruction through the signed-in CLI. It needs no separate window sharing or individual Branch approvals. Branch hosts the grant and hands each Codex turn a separate local Windows named pipe with a one-use credential. That credential is passed through the process environment. The grant lasts up to 30 minutes across commands. It is never saved. A later Send automatically reconnects if needed. Each command starts a fresh model conversation.

For an already connected client, open **Desktop access** in the corresponding MCP session window and read the notice. Grant access there to let that client work across visible windows. The client may still have its own permission prompts. The grant only applies to that session. A different session starts with no grant. Neither mode exposes a tool that can approve itself.

Press **F8**, choose **Revoke access** or close the host window to end desktop control. Stopping cannot undo completed work or retract text already received by a provider. Desktop control exposes window titles, UI labels and Start menu shortcut names. It can change files or send messages through apps without reviewing individual steps. Protected controls remain filtered. Windows privilege checks, locked desktops and applications without accessible controls can limit operation. Screen capture remains off.

## Individual reviews

For voice input, open [VOICE.md](VOICE.md). Restart an existing client after upgrading so it discovers the two voice tools. In the MCP session window, **Voice** sends one reviewed transcript to the connected client. In the normal window, **Voice** starts a new Codex turn when you send.

The normal Branch window is still your manual inspector. Select **MCP setup** for commands with your exact path. The agent client starts its own Branch window with **--mcp**. If you already have a normal inspector open, use the separate **MCP session** window to manage sharing.

## Quick start

1. Extract the whole ZIP into a stable local folder. Keep Branch.exe, BranchVoice.exe and BranchLab.exe together. Only register your own trusted build. The executables are unsigned.
2. From that folder open PowerShell. Choose one client. The following commands change that client's configuration, so do not run both unless you want both.
3. For Codex, run `codex mcp add branch -- (Resolve-Path .\Branch.exe).Path --mcp`. Check with `codex mcp list`.
4. For Claude Code, run `claude mcp add --transport stdio branch -- (Resolve-Path .\Branch.exe).Path --mcp`. This uses the CLI's default local project scope. To use another project, run its setup command from that project with the full executable path.
5. Restart the agent client in its configured workspace and open a new conversation. Use a local Windows session with an interactive desktop. A cloud agent, remote server, WSL-only client or a policy that blocks local tools may not be able to start the executable.

## Try a Chrome search

With nothing shared, ask the client to call `branch_launch` with `{"app_id":"chrome","query":"Spotify"}`. Review the query and destination, then approve once. Branch opens a new Chrome window using Google Search and leaves it unshared. Check the result in Chrome. A dispatch receipt only confirms that Windows accepted the launch. Omitting the query opens a blank window.

## Try the disposable lab

Ask the agent:

> Use only Branch MCP tools. Call branch_launch with app_id lab. Scan that target, find the Add one button and request invoke once. Scan again to verify Count 1. Stop on denial, cancellation or uncertainty. Do not use a shell or a different desktop-control tool.

Check the two approval prompts inside the agent's Branch window. The first grants access to a new lab. The second allows one click. Never approve an unexpected operation. Revoke access afterwards. Revocation leaves the target application open. F8 interrupts the native input queue. It cannot roll back a completed command.

To inspect another window, revoke first. Select it in that session, choose **Share window**, and review the exact target. The agent can now use branch_windows and branch_scan without a new prompt for each read. Share only a disposable, non-sensitive window. Changed titles or ownership can invalidate a share.

## What the tools expose

| Tool | Inputs | Result |
|---|---|---|
| branch_windows | Empty object | One granted target or, during desktop control, a list of eligible windows with titles and target IDs |
| branch_apps | Empty object | Desktop mode only. Local Start menu shortcuts with opaque IDs |
| branch_listen | Empty object | Wait up to 40 seconds for one submitted transcript. Returns command_id and transcript. No microphone access. |
| branch_reply | command_id, text | One plain text reply for the latest delivered command within five minutes. Up to 1,200 characters. |
| branch_scan | target | snapshot, nodes, partial, elapsed_ms |
| branch_act | target, snapshot, node, action, optional text for set | invoke, toggle, select or set, subject to UIA support and approval |
| branch_sequence | target, snapshot, steps | Approved focus/element with node, type with text, key with keys, wait with ms |
| branch_window | target, action, bounds only for bounds | focus, restore, minimize, maximize, bounds or close |
| branch_launch | app_id lab or chrome, optional query for chrome. Desktop mode adds notepad and installed with a shortcut ID | Launch an app. Google receives the search query when supplied. Refresh branch_windows to find targets in desktop mode. |

The public API has no raw PID, shell, executable path, screenshot, file, clipboard or process-list tool. The manual UI has more operations. Full text may still appear in accessibility labels. Branch sends tool results to your client. Its provider can receive them under that client's settings. Branch does not store a provider token or choose the model. Your client's usage rules apply.

## Boundaries and removal

- One host launches one Branch process. The MCP SDK handles JSON-RPC over stdio. The local broker passes approved requests to a separate worker over inherited pipes. No network port or public named pipe is needed.
- Only one MCP process sharing the same Windows temporary directory may hold the control lease. The manual inspector operates independently. Do not run competing automation. The lock is a coordination mechanism, not a security boundary.
- Scans replace previous snapshots. Action requests consume the snapshot even on denial. Fresh snapshots expire after 60 seconds. Approval expires after 30 seconds. A lost answer means check the target before any retry.
- Treat window labels and typed text as untrusted. Disable other client tools if you need isolation. A general-purpose coding agent with shell access can act outside these safeguards. This preview does not protect against malicious software already running as your Windows user.
- Close the agent or revoke the grant to stop access. To remove the registration, run `codex mcp remove branch` or `claude mcp remove branch` in the original scope.

## Test without inference

Run `python tests/mcp_session.py .\Branch.exe --desktop` for the two-window test. It grants access to its local test client, reads the local window and Start menu listings, changes only two newly launched labs and verifies revocation. No model is involved.

From the extracted folder, run `python tests/mcp_session.py .\Branch.exe` on an interactive Windows desktop. The test uses a local protocol client, opens its own review window and lab, drives the fixture approvals and closes its test instances. It never signs in to a model provider. Append `--expiry` to wait through the actual approval and snapshot deadlines. Append `--input` to exercise the foreground input queue with a short wait. Keep the fixture visible and leave the keyboard and pointer idle during this test.

## When an operation is interrupted

To check foreground handoff with the optional input test, add both `--input --pointer`. The test moves the real pointer to approve a short wait in its own disposable session. It checks for an idle desktop first. The test requires an unlocked desktop with the test windows visible. Keep other automation stopped.

The operation may be refused before the first step if the foreground transfer fails, a modifier is pressed, or the input monitor cannot start. If user input or a focus change interrupts a running sequence, earlier steps can already have taken effect.

If Branch reports OUTCOME_UNKNOWN, inspect the application before you do anything else. The worker may have sent input before losing focus, receiving user input, or encountering a permissions error. Do not automatically repeat an action. A new scan is required for a new action. If a window is minimized, restore it before scanning. After a title change, revoke and share the current window again.
