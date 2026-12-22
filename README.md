# Branch 0.6.1 · Windows desktop engine with voice and MCP

**Use Codex across apps** by opening **Voice**, typing or recording a command and choosing **Send to Codex**. Sending grants desktop access automatically. Codex decides and executes the steps without further Branch approval or window sharing. Access is reused for up to 30 minutes. A subsequent Send reconnects automatically if access has expired or been revoked. Press **F8**, choose **Revoke access** or close Branch to stop. Each Send is a new authorization.

**No screen capture.** Branch uses Windows UI Automation (UIA) control metadata. WebView2 renders the interface. This is an unsigned development build for Windows x64.

**Voice** uses local Whisper for English dictation. Open [VOICE.md](VOICE.md) for setup, the microphone-free sample and the two ways to send a command. The shortcut and spoken replies start off. Only a local user can start recording.

**Agent integration** is optional. See [CONNECT.md](CONNECT.md) for the nine tools and permissions. No windows are shared on startup. Desktop control lets the agent read window titles and accessible labels and make changes through apps without further Branch prompts. The provider can receive this content. Close sensitive windows first. Use the default single-window mode for narrower access.

## A two-minute test

1. Run **Branch.exe**. Under **Apps & windows**, click **Branch Lab**, confirm and leave the new window open. The lab data is disposable.
2. Click Refresh if the lab is missing. Pick **Branch Lab** in Target window, go to **Inspector** and click **Scan tree**.
3. Filter for **Pin note**. Pick the checkbox row with a green dot. Click Toggle, then Run once. Check the lab and Branch's status line. A completed action clears the scan.
4. Scan again. Choose the **Note** edit control with a green dot. Enter some new text and choose Replace text. Confirm and check the lab.
5. Scan again and try **Add one**. Press button should increment the counter. Scan again and search for **Count 1**. A button may do anything its app supports, so Branch reports dispatch only.
6. Search for **Protected control**. No action or password should be available. **Stop & clear** terminates the UIA worker and discards the target list. Refresh starts a new session. Closing the lab discards test data.

After that, try inspecting a non-sensitive Notepad window. Standard text editors sometimes expose a document instead of an editable value. Empty, partial or read-only results can reflect what the app exposes, privilege boundaries or virtualization. Restore minimized windows and scan again. Do not run as administrator.

## Mouse and keyboard

1. Scan Branch Lab. In Inspector, filter for Note, select the editable field and choose **Queue this control**. In **Input queue**, confirm the field is selected under **Focus control**, then click **Add to queue**.
2. Choose **Type text**, enter Hello Mohan and add the step. Add **Press key or shortcut** with Ctrl+A, then another Type text step with a different message. Click **Review & run**, check the target and order, then **Run once**. Let go of the mouse and keyboard. The lab should contain only the second message.
3. Scan again. Choose **Click control** with Add one to click its center. To try physical pointer operations use the green pad at approximately 20% of client width and 70% of client height in an unresized lab. Coordinates are physical pixels from the upper-left corner of the client area, excluding borders and title bar. Scroll ticks are signed. Drag stays inside one target. Check the text below the pad.
4. To test cancellation, queue Wait for 2500 ms then a click. Press **F8** during the wait. Input sequences also stop on physical keyboard or pointer activity, lost foreground focus or a disconnected worker. The target can still receive manual input. Stop does not undo earlier actions.

Sequences use one live scan and one target. Each run allows up to 24 steps and has an 8-second input budget. Wait and Hold and release take 1 to 3000 ms, with 5500 ms combined. Key holds automatically release. Use Ctrl, Alt or Shift with a letter, digit or named key. F8 is reserved during execution. Switching and closing shortcuts are restricted. Re-scan after running or refreshing. The status line reports dispatched steps, not proof of app-specific outcomes.

## Apps and windows

Launch Branch Lab, Notepad or a trusted local executable by absolute path without arguments. Confirm the executable before starting. No shell is used. Some applications forward startup to an existing process. Refresh and choose the actual window in that case. Processes lists executable names and PIDs. Click a process with a visible window to select it. Other processes are read-only.

Select a window to switch to it, minimize, maximize, restore, move, resize or request a normal close. Sizes include borders and coordinates are desktop pixels. Windows can round by a pixel or two on scaled displays or enforce a minimum size. Save prompts and foreground restrictions remain under Windows control. Refresh after external changes. Close never forces a process to exit.

## Boundaries

- Enumeration reads top-level window titles and process IDs. Only Scan tree walks the selected window. The inspector reads names, roles, automation IDs and states. Names can contain personal information even when a normal value isn't read. Password masking relies on the target correctly reporting UIA password flags. Keep sensitive windows closed during testing.
- Protection against stale controls uses a live element reference, selected window and process, parent chain and property checks. Run once operates on the real application. The confirmation dialog is a UI guard, not authentication. No unattended access or general MCP endpoint is provided.
- Scans have soft bounds of 500 controls, depth 28 and 8 seconds. Providers may omit controls or stop responding. A 12-second worker timeout and Stop & clear can end pending work. Neither undoes an action the target already received.
- Global F8 and raw device notifications are registered only during a native input run. Branch checks for activity without logging what you type. A real app can respond to a single keystroke, so only run reviewed steps in a trusted, non-sensitive window. Coordinate input does not identify a control's purpose. Keyboard actions check the currently focused UIA element for password protection. Window and focus checks reduce but cannot eliminate timing races. File management, system settings, speech and model integration remain separate.

## Source and validation

The Tauri shell hosts a plain HTML/CSS/JS interface. src/main.rs manages a subprocess over private stdio pipes. src/engine.rs owns the COM session, control walker and UIA patterns. src/desktop.rs implements process discovery, launch and window operations. src/input.rs validates the queue and dispatches native input. Commands are windows, processes, launch, window, scan, act, sequence and clear. The process holds one snapshot in memory. No listening network port.

From this folder in PowerShell, with stable Rust MSVC, the Windows SDK, Microsoft C++ Build Tools, .NET Framework 4.8 and WebView2 installed:

```powershell
cargo build --locked --release
Copy-Item -LiteralPath target/release/branch.exe -Destination Branch.exe
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /out:BranchLab.exe tests/Lab.cs
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:exe /platform:x64 "/reference:$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\WPF\System.Speech.dll" /out:BranchVoice.exe src/Voice.cs
python tests/mcp_session.py Branch.exe --voice
python tests/smoke.py
python tests/desktop.py
```

The Python 3 tests open their own lab and target that PID. The desktop test takes foreground control, moves your real pointer and sends keyboard input. Keep the machine unlocked and idle. A takeover or loss of focus will deliberately interrupt it. Both scripts use the release worker without third-party Python packages or screenshots.
