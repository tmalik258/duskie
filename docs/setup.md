# Setting up Duskie

Duskie works on its own after install. Each item below turns on more of it. The same list is in the app. The first-run welcome looks around first (your documents, the Ollama models you have, Claude Code) and **Set it all up** applies what you tick. **Settings > Home > Setup** shows what is left, with the exact command for anything missing. **Run** opens a PowerShell window with that command so you can watch it, and **Check again** (or waiting a few seconds) turns finished items green. Duskie only installs or changes things when you press a button, and backs up Claude Code's settings before it adds anything.

## 1. AI (optional)

| What | Command | Unlocks |
| --- | --- | --- |
| Claude Code | `irm https://claude.ai/install.ps1 \| iex`, then run `claude` once to sign in | Chat, drafts and skills with your Claude plan |
| Ollama | `winget install -e --id Ollama.Ollama`. **Install** in Duskie also starts Ollama and downloads the chat model below | Free local AI on this PC |
| Local chat model | Picked for your PC: `ollama pull qwen3:8b` (5.2 GB) with an 8 GB+ graphics card, `qwen3:4b` (2.5 GB) with a 6 GB+ card or 16 GB of memory, otherwise `qwen2.5:3b-instruct-q4_K_M` (1.9 GB) on a 4 GB card or lighter | Answers that never leave the PC |
| Search model | `ollama pull nomic-embed-text` (about 270 MB) | Search by meaning after enabling semantic search in Settings > Privacy and data |
| Anthropic API key (optional) | `setx ANTHROPIC_API_KEY "your-key"`, then restart Duskie | Pay as you go instead of a Claude plan |

Duskie talks to Ollama at `127.0.0.1:11434`, so "Expose Ollama to the network" can stay off.

## 2. Connections

| What | Where | Unlocks |
| --- | --- | --- |
| Claude Code hooks | Settings > Connections > Claude Code > **Add for me** (merges into `~/.claude/settings.json`, keeps your own hooks, saves a dated backup next to it) | Know when a session finishes or waits; allow or deny its permission requests from the island |
| Duskie tools in Claude Code | Settings > Connections > Claude Code > **Add for me** (runs `claude mcp add` with your token) | Claude Code can search your history, notify you and open links |
| Composio | Settings > Connections > **Connect Composio**. Your browser opens; sign in and press Allow, the same as Claude's Composio connector. Every app already connected in your Composio account (Google Calendar, Gmail, Slack, Jira, Fathom and more) works right away. To add one more, use **Add** under the list, or paste a consumer key (`ck_...`) under Other ways to connect | Meeting reminders, the morning brief, follow-ups from Fathom notes, and reading your apps in Ask mode |
| Browser extension | Settings > Connections > Browser > **Install** next to your browser. Duskie copies the extension folder path and opens the browser's extensions page: turn on Developer mode, click Load unpacked, paste. The extension pairs on its own and the island asks you to Allow it | Page summaries, form help, duplicate tabs, saved sessions |
| Folders to search | Settings > Privacy and data > Search: tick the folders Duskie found | Search inside your documents and notes |
| Voice (optional) | Push-to-talk in Ask. About 205 MB of models when needed. | Turn on the wake word and spoken answers in Settings > AI > Voice |

## 3. Tools

Recommended, in one go:

```powershell
winget install -e --id GitHub.cli --accept-source-agreements; winget install -e --id Git.Git --accept-source-agreements; winget install -e --id Microsoft.VisualStudioCode --accept-source-agreements; winget install -e --id UB-Mannheim.TesseractOCR --accept-source-agreements
```

Then sign in to GitHub once:

```powershell
gh auth login
```

| Tool | Package | Unlocks |
| --- | --- | --- |
| GitHub CLI | `GitHub.cli` | GitHub lookups when requested in Ask |
| Git | `Git.Git` | Git commands when requested in Ask |
| Code editor | `Microsoft.VisualStudioCode` | Open files in your editor. Cursor, VS Code, Antigravity, Windsurf, VSCodium, Zed, JetBrains IDEs and Visual Studio are found on their own; pick one in Settings > Apps > Code editor |
| Tesseract | `UB-Mannheim.TesseractOCR` | Copy text out of screenshots |
| Poppler (optional) | `oschwartz10612.Poppler` | Summarize PDFs |
| Pandoc (optional) | `JohnMacFarlane.Pandoc` | Summarize Word files, convert documents |
| FFmpeg (optional) | `Gyan.FFmpeg` | Convert videos and audio |
| ImageMagick (optional) | `ImageMagick.ImageMagick` | Convert and resize images |
| LibreOffice (optional) | `TheDocumentFoundation.LibreOffice` | Convert Office files to PDF |

Install any of them with `winget install -e --id <package>`. Duskie picks up new tools without a restart.

### Copy text from a screenshot

1. Install Tesseract, from **Settings > Home > Setup** or with `winget install -e --id UB-Mannheim.TesseractOCR`.
2. Press Win+PrtScn, or save a screenshot with the Snipping Tool.
3. The island shows **Screenshot taken**. Choose **Copy text**, then paste anywhere. If Duskie says "No text found", Tesseract could not read any words in the picture.

If something is missing:

- **No suggestion at all**: Duskie watches the `Screenshots` folder inside your Pictures folder, so the screenshot has to be saved there. Also check that **Screenshots** is on in Settings > Skills.
- **The suggestion has no Copy text**: Duskie has not found Tesseract. Press **Check again** in Settings > Home > Setup. Duskie looks for it on your `PATH` and in `C:\Program Files\Tesseract-OCR`, where the installer puts it by default.

## Shortcuts

These work anywhere in Windows. Change them in **Settings > Home > Shortcuts**, under **Anywhere**.

| Shortcut | Default |
| --- | --- |
| Ask | Ctrl+Space |
| Talk (push-to-talk) | Ctrl+Alt+Space |
| Clipboard history | Ctrl+Alt+V |

The same list has the other shortcuts, such as **Accept the suggestion** and **Stop or Not now**.

- **Change one**: click its keys. When the button says **Press keys...**, press the new combination. Esc cancels.
- **Turn one off**: press **Off** next to it. **On** brings back the same keys.
- **Go back to the default**: there is no reset button. Click the keys and press the default from the table again.

If Duskie shows **Also used by** next to a shortcut, another app or Windows commonly uses those keys too. Ctrl+Space, for example, also opens suggestions in VS Code.

## Composio and the local model

With Composio on, the local model can read your connected apps in Ask mode, for example "what Jira issues are assigned to me?" or "any unread Slack messages from the client?". When Ask proposes an action that changes data, it asks for approval.

Small models work best with one clear request at a time. If answers cut off or ignore the tools, give Ollama a bigger context window, then restart Ollama:

```powershell
setx OLLAMA_CONTEXT_LENGTH 16384
```

## Codex

Duskie works with OpenAI's Codex CLI the same way as Claude Code, for people who use it instead or as well. Install it from Settings > Home > Setup (`npm install -g @openai/codex`) and run `codex` once to sign in. Then:

- **Chat**: Codex is in Settings > AI next to Claude Code. It runs read-only in an empty folder.
- **Notifications and tools**: Settings > Connections > Codex > Add for me adds a `notify` script and Duskie's MCP server to `~/.codex/config.toml` (backed up first), so the island tells you when a Codex turn is done.

## Supported versions

Duskie checks for these when it starts a session and says so plainly when something is too old.

| What | Supported | Needs |
| --- | --- | --- |
| Windows | Windows 11, and Windows 10 22H2 | The island is a tinted capsule on both; nothing behind it is blurred. |
| Claude Code | A current release (`claude update` keeps it there) | `--input-format stream-json`, `--permission-prompt-tool` and `--resume`. An older CLI shows "Claude Code is too old for this" with the command to update. |
| Codex | A release with `codex app-server` (`npm install -g @openai/codex@latest`) | The app server's `thread/start`, `thread/resume` and `turn/steer`. Older versions fall back to `codex exec` in Ask. |
| Ollama | 0.5 or newer | `/api/ps` for the model's context size, and `keep_alive`. |
| Code editors | Cursor, VS Code, VSCodium, Antigravity, Windsurf, Zed, JetBrains IDEs (2023 or newer) and Visual Studio 2019 or newer | Found from Windows' list of installed apps; files open with the editor's own command line. |

## Gmail

Settings > Home > Notifications > Gmail > Connect Gmail opens Google in your browser. Allow read access to mail and come back. New mail is then checked every 20 to 90 seconds while Duskie runs, and only mail that needs you becomes a card. Disconnect signs out and deletes the saved sign-in.

Builds that do not include a Google sign-in show "not set up in this build yet". To try it with your own Google client, set `DUSKIE_GOOGLE_CLIENT_ID` (and `DUSKIE_GOOGLE_CLIENT_SECRET` if the client has one) before starting Duskie.
