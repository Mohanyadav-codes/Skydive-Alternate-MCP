# Using voice in Branch 0.6.1

## Give Codex one desktop grant

1. In the normal Branch window choose **Voice**.
2. Type or record “Open Chrome and search Google for Spotify.” Choose **Send to Codex**. This grants access automatically. The local CLI uses your signed-in account to decide which tools to call. No extra Branch approval or window sharing is needed.
3. Try another command in the same panel. The grant carries over. Each send starts a new Codex turn with its own conversation, so include the target app in each instruction.
4. End the grant using **Revoke access** or **F8**. Closing the command panel leaves the grant active. Closing Branch ends it. The timer expires after 30 minutes. A later Send is a new authorization and reconnects automatically.

This gives access to visible user-level windows through Windows accessibility. The agent can see window titles and accessible text, edit files via apps, and send messages. Use it only on a trusted desktop. It cannot elevate privileges or see pixels. Some applications expose few controls.

## Try it without a microphone

Open **Branch.exe → Voice → Try sample**. Windows generates an English sentence in memory and local Whisper transcribes it. Expect “Open Branch Lab and press the Add one button once.” Check the words before sending. **Clear** discards the draft. You can type or edit a command, even without Whisper.

## Send from the normal Branch window

**From the normal Branch window** choose **Send to Codex**. This runs a new turn through the signed-in CLI and uses that account's allowance. Branch grants access automatically. The sample opens a disposable lab and presses Add one. Verify **Count 1** in the lab. The reply appears in the same command panel.

**From a connected Codex or Claude Code conversation** use [MCP setup](CONNECT.md). Open **Voice** in the window showing that client's **MCP session** and PID. Choose **Try sample** or record, review the transcript, then click **Send to agent**. Within 90 seconds, ask the client to do the following.

> Call branch_listen once. Handle the submitted command with Branch tools only. Stop on denial, timeout or uncertainty. Verify the result with a fresh scan. Call branch_reply with the same command_id and a brief answer.

An MCP client must call the tool to collect a message. You can also ask first and send within the 40-second wait. A waiting request occupies the session, so share an existing target before asking. For the lab sample start with nothing shared. **Withdraw** removes an undelivered command. **Revoke access** cancels the wait and clears the share and pending reply. It cannot retract delivered text or undo completed actions.

## Try Chrome

Record or type “Open Chrome and search Google for Spotify.” Choose **Send to Codex** and check the result in the new Chrome window. This sends the query to Google. Codex receives a launch receipt and can use the active desktop grant for further requested actions.

## Speak and listen

1. Select **Record**. Wait for **Listening**, speak one English command, then click **Finish**. Recording ends automatically at 20 seconds. **Stop** discards active recording. If recording fails, check the default Windows input and desktop microphone permission.
2. Review the transcript and choose the send button. The optional **Ctrl + Alt + Space** shortcut starts or finishes recording from another app. Enable it in just one Branch window at a time. It never sends a command.
3. Use **Read aloud** on a reply, or enable **Speak replies** ahead of time. Windows reads plain text using the default speech voice. **Stop** interrupts playback.

## Local requirements

Keep BranchVoice.exe and BranchLab.exe next to Branch.exe. Use Windows x64 with WebView2, .NET Framework 4.8 and an installed English Windows voice. For standalone sending, install the Codex Windows CLI and check `codex login status`. Use the MCP route for a different client.

The ZIP excludes Whisper binaries and model weights. Branch looks first for a trusted whisper.cpp build at `whisper/whisper-cli.exe` beside Branch.exe, with its runtime DLLs and either `ggml-base.en-q5_1.bin` or `ggml-small.en.bin` in the same directory. It can also reuse the local Cutdeck and Hyperframes Whisper installations. It does not download anything. Use a build that supports WAV from stdin and text on stdout.

## What leaves the machine

Branch pipes a 16 kHz mono clip to the local recognizer without saving a recording. No audio is sent through MCP. The reviewed text, accessible labels from the shared window and tool results can go to the connected provider. Keep credentials and private content out of commands and shared windows. The agent cannot activate the microphone. Replies are limited to one per current command, expire after five minutes if pending and may play aloud when enabled. No screen capture or continuous listening is used.

## Integration test

From this directory run `python tests/mcp_session.py Branch.exe --voice` on an unlocked Windows desktop. The scripted client uses local synthesized speech and a disposable lab. It tests the voice tools, approval and denial, replay protection, cancellation, client isolation and the separate voice turn's share prompt. It uses no model credits, live microphone or speaker playback.
