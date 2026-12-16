<p align="center">
  <img src="assets/mascot.png" width="140" height="140" alt="Duskie's mascot at idle">
</p>

<h1 align="center">Duskie</h1>

<p align="center">
  Duskie is a free, open-source desktop companion for Windows 10 and 11.<br>
  Press <kbd>Ctrl</kbd>+<kbd>Space</kbd> to find apps and files, reuse copied text, or run a quick action. Duskie lives in a small island at the top of your screen, and its everyday features work with AI turned off.
</p>

<p align="center">
  <a href="https://github.com/tmalik258/duskie/releases/latest"><b>Download</b></a> ·
  <a href="docs/setup.md">Setup</a> ·
  <a href="docs/privacy.md">Privacy</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <a href="https://github.com/tmalik258/duskie/actions/workflows/ci.yml"><img src="https://github.com/tmalik258/duskie/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
</p>

## What it is

Duskie lives in a small island at the top of your screen with an animated mascot. It watches for moments where it can help (a download finishing, a dev server starting, an error on the clipboard, a meeting about to begin) and offers the next useful action. Safe actions can run on their own; everything else waits for one click, and anything destructive always asks.

- **Local-first.** Events, history and settings stay on your PC. AI and online services are only used for what you turn on.
- **Works without AI.** Rules handle the everyday moments. Add Claude Code, the Anthropic API, Codex or a local model through Ollama for answers, drafts and multi-step tasks.
- **Yours to shape.** Switch skills on, off or to automatic, record your own shortcuts, and write your own skills in YAML.

## Windows Registry assistance in v0.4.0 (in review)

Open **Ask → Windows Registry** to inspect a value, preview a change or open **Recovery history**. Try asking whether Explorer hides file extensions. For private paths, enter them directly in the Registry panel. Chat messages still follow your selected model and privacy settings.

- **Local review.** A model can look up five numeric appearance and Explorer preferences, and suggest a new number. It cannot approve anything. The local panel supports custom paths, individual values, and creating, moving, renaming or deleting supported keys in the 64-bit view of HKCU and HKLM. Enter a complete destination for moves. Create missing parents first.
- **Approvals.** A review expires after two minutes. Key and service changes require typing CHANGE. Windows may request administrator approval and an additional system-wide review. The helper uses the same Windows account as the backup. It refuses large reviews or a different account.
- **Protection.** Credential stores and known secrets are blocked. Windows security, startup, boot and recovery targets are protected. Driver and service edits are limited to bounded TCP, DNS, file-sharing and time settings. Unsupported types, links, volatile keys, nonstandard permissions, ambiguous names and oversized branches can block an operation. The limits include 128 keys and a 1 MiB data budget. Avoid entering secrets, including in binary data. Generic shell checks are not a sandbox for arbitrary external programs.
- **Recovery.** Duskie encrypts backups for this Windows user under the local app data folder in Duskie/RegistryHistory. These files are separate from chat history. Keep backups for 30 days or pin them indefinitely. Unpinning an expired backup removes it. Undo shows the proposed result, preserves newer entries and asks for separate confirmation before replacing conflicts. Changes with unverified outcomes cannot be undone automatically.

## What's new in v0.3.2

- The idle mascot is 34 px again, with no background glow. Opening the island, Ask or Settings brings the gradient back.
- Duskie waits for about 10 seconds of sustained interaction before holding routine alerts. Only pending deliveries count beside the mascot. After 15 seconds without meaningful input, one alert appears normally or several appear together. Hover for details.
- Windows counts input events locally without identifying keys. Casual scrolling, pointer movement and calendar entries alone do not trigger a hold. Call detection looks for supported in-call buttons in desktop apps and paired browsers. Localized, hidden or unavailable controls can mean missed calls. No audio is recorded for this check.
- Time-sensitive alerts can interrupt active work. Focus, fullscreen and detected calls keep them silent. Pause stops alerts and sensing.

## What's new in v0.3.1

- **Pick up where you left off.** Search in Ask without losing your query, attach multiple files, or filter History to Live conversations.
- **Control what gets saved.** Turn off Live history to keep spoken exchanges out of saved chats. Review the number of matching chats before clearing them.
- **Choose how Duskie works.** Adjust voice controls, record shortcuts, and turn individual skills on or off in Settings.
- **Switch models when you hit a limit.** Ask shows which alternatives run on your PC and which send your chat out.

See the [full changelog](CHANGELOG.md#031---2026-12-15).

## Install

1. Download the latest installer from [Releases](https://github.com/tmalik258/duskie/releases/latest):
   - `Duskie_x.y.z_x64-setup.exe` for most people.
   - `Duskie_x.y.z_x64_en-US.msi` for managed or scripted installs.
2. Run it. Duskie starts in the island at the top of the screen and walks you through setup.

Duskie runs on Windows 10 and 11 (64-bit). The installer sets up the WebView2 runtime if it is missing.

### "Windows protected your PC"

The installers are not code signed yet, so Microsoft Defender SmartScreen may stop the first run with a blue "Windows protected your PC" window. To continue, click **More info**, check that the file name is the Duskie installer you downloaded, then click **Run anyway**. This warning fades as more people install a release, and goes away once releases are signed.

To check the download first, compare its hash with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\Duskie_x.y.z_x64-setup.exe -Algorithm SHA256
```

Updates come to the island on their own (Settings > Home > Tell me about new versions) and are checked against `SHA256SUMS.txt` before they run. See [CHANGELOG.md](CHANGELOG.md) for what changed in each release.

## Things to try

- **Revisit clipboard history.** Press **Ctrl+Alt+V**, or open Ask with **Ctrl+Space**, type `/clipboard`, and select **Clipboard history**. Type to filter recent copied text, then click an entry or press **Enter** to copy it again. Duskie keeps detected secrets out of history.
- **Download a file.** The moment it finishes, the island offers Open, Show in folder, Copy file, and conversions that fit the file (images to WebP, PNG or JPG; videos to MP4 or MP3; Office files to PDF; archives extracted) when ffmpeg, ImageMagick, LibreOffice or tar are installed.
- **Start a dev server** (`pnpm dev`, `uvicorn`, `python -m http.server`, also from WSL). Within a second it offers Chrome, Incognito, Zen, Edge, Firefox or your default browser, and FastAPI docs for Python servers. The browser you pick moves to the front next time.
- **Copy an `EADDRINUSE` error.** It offers to free the port.
- **Copy a password or API key.** The clipboard clears itself after 30 seconds.
- **Go fullscreen** (video, game, slides). The island hides and comes back after.
- **Settings > Skills**: switch skills on or off, or set them to Auto. Destructive actions always ask.
- **Your own skills**: drop YAML files into the folder shown in Settings > Found on this PC (format in `skills/README.md`).
- **Press Ctrl+Space** (or the search button on the island) and the island becomes Ask mode: type a command or ask anything, and the answer streams right there. Attach the app you were in or your clipboard with the chips; "This PC only" keeps the chat on a local model. Esc or a click elsewhere folds it back; the conversation stays for next time.
- **Copy an error or stack trace.** The island offers Explain and fix, which asks AI with the error attached.
- **Coding tool alerts**: add the hooks in Settings > AI to opt in. Duskie can tell you when Claude Code or Codex finishes, or when Claude Code needs your input.
- **Undo**: files Duskie creates (conversions, extracted folders) can be sent to the Recycle Bin from the island or Settings > History for 24 hours.
- **Low disk or memory**: the island warns once and offers Storage settings or Task Manager.
- **Step away** for 5 minutes and suggestions wait for you instead of expiring unseen.
- **Browser**: press Install next to your browser in Settings > Connections; Duskie opens the extensions page with the folder path copied, and the extension pairs on its own. Too many tabs offer cleanup, Upwork jobs offer a proposal draft.
- **Screenshots** (Win+PrtScn): Copy, Copy text (with Tesseract), Show in folder.
- **Search my stuff**: type in Ask mode and pick Search. Choose folders under Settings > Privacy and data. For semantic search, enable **Search by meaning** there and install the `nomic-embed-text` model in Ollama.
- **Claude Code can use Duskie** through MCP: press Add for me in Settings > Connections.
- **What's on my screen?**: pick it in Ask mode, or turn on the Screenshot chip to send one with your next question. Duskie only captures when you ask.
- **Voice**: use the mic button in Ask or the Talk shortcut for push-to-talk. Turn on the wake word or spoken replies in Settings > AI > Voice. Speech models are prepared when you use voice.
- **Settings** open inside the island (tray, the island's Settings button, or "Open settings" in Ask mode).
- **Meetings**: connect Composio in Settings > Connections, then Google Calendar or Outlook. A few minutes before a meeting the island offers Join call and Prep with AI; afterwards it offers to draft the follow-up from your Fathom notes (connect Fathom too). Suggestions wait quietly while you are in a meeting.
- **Morning brief**: the first time you sit down each day, one card with yesterday’s time and your upcoming meetings. Plan my day hands it to your AI.
- **End of day**: a time summary to paste into your standup.
- **Learns**: three Not nows in a row quiet a skill for a while; **Always do this** on a suggestion makes it automatic (see Settings > Skills > Automations). Low-priority suggestions are saved for later instead of popping up; a small number on the island shows how many.
- **Shortcuts** for Talk, Accept, Not now, Ask about the screen, Clipboard history, Pause and Settings. Record your own in Settings > Home > Shortcuts.

## Setup

Duskie works on its own after install. The first-run welcome looks around (documents, Ollama models, Claude Code) and **Set it all up** applies what you tick. **Settings > Home > Setup** shows what is left, with the exact command for anything missing. The full checklist is in [docs/setup.md](docs/setup.md). The short version for AI:

```powershell
# Claude Code: answers come from your own Claude subscription
irm https://claude.ai/install.ps1 | iex
claude   # sign in once

# Local model through Ollama (stays on this PC)
winget install Ollama.Ollama
ollama pull qwen3:4b   # Duskie picks qwen3:8b (8 GB+), 4b (6 GB+), or qwen2.5:3b-instruct-q4_K_M (4 GB)

# Or the Anthropic API
setx ANTHROPIC_API_KEY "your-key"
```

SemIf (optional) can rank suggestions from WSL. Install it there, then enable background ranking in Settings > AI > Ranking and set its command, for example `wsl.exe -d Ubuntu-22.04 -- /home/you/semif/.venv/bin/semif-score`.

## Privacy

Duskie runs on your PC and keeps its data there. Passwords and API keys you copy are never stored, password managers are ignored from the start, and you can exclude any app or site. Screenshots are only taken when you ask. Details in [docs/privacy.md](docs/privacy.md).

## Development

### Prerequisites

- Windows 10 or 11
- Rust (stable) with the MSVC toolchain
- Node.js 22+ and pnpm 12.8.1 (pinned in `package.json`; `corepack enable`)

### Run

```powershell
pnpm install
pnpm dev          # Next.js + Tauri ("Duskie Dev"), debug Rust build
pnpm dev:fresh    # wipe Duskie Dev data, then `pnpm dev` (first-run welcome again)
```

`pnpm dev` uses [`apps/desktop/src-tauri/tauri.dev.conf.json`](apps/desktop/src-tauri/tauri.dev.conf.json) so the debug app is a separate product from the installed one:

| | Production (`pnpm build` / installer) | Dev (`pnpm dev`) |
| --- | --- | --- |
| Product name | Duskie | Duskie Dev |
| Identifier | `app.duskie.desktop` | `app.duskie.desktop.dev` |
| Settings, DB, skills | `%APPDATA%\app.duskie.desktop\` | `%APPDATA%\app.duskie.desktop.dev\` |
| Extension, local AI files | `%LOCALAPPDATA%\app.duskie.desktop\` | `%LOCALAPPDATA%\app.duskie.desktop.dev\` |
| Credential Manager service | Duskie | Duskie Dev |

You can run both at once. `pnpm dev:fresh` only deletes the **dev** folders and Duskie Dev secrets; it refuses to touch production. Work log (`Documents\Duskie\worklog.md`) stays shared.

Preview only the UI in a browser, with a mock core instead of Rust:

```powershell
pnpm web          # then open http://localhost:3002/island/ and use the island's Settings button
```

In the browser preview, `window.sidekickMock.go("success")` switches mascot states from the console.

### Checks

CI runs the same:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm lint
pnpm typecheck
pnpm --filter desktop build
```

### Build an installer

```powershell
pnpm build        # NSIS and MSI installers under target/release/bundle
```

Releases are built by GitHub Actions from a version tag; see [docs/releasing.md](docs/releasing.md).

### Stack

| Layer | Choice |
| --- | --- |
| Shell | Tauri 2 (Rust) |
| UI | Next.js 16 static export, React 19, TypeScript, Tailwind CSS v4, Motion, Zustand |
| Storage | SQLite (`rusqlite`, bundled) |
| Async | tokio |
| Voice | sherpa-onnx (wake word, speech to text, Supertonic speech), on this PC |
| Lint | clippy, rustfmt, Biome |

### Repository layout

```text
apps/desktop/            Next.js UI (island, Ask mode, settings) + src-tauri (the app)
  src/app/               routes: /island, /settings
  src/components/        Island, Creature mascot, Ask panel, settings
  src/lib/               bridge to Rust, browser mock, store, sounds
  src-tauri/src/         commands, pipeline, island window, tray, updates
crates/core/             event envelope, bus, mascot state machine, settings, storage
crates/sensors/          downloads, ports, clipboard, window, Claude Code hooks, disk and memory, away
crates/skills/           YAML skill engine
crates/actions/          built-in actions and detection of installed browsers and tools
crates/ai/               AI providers (Claude Code, Codex, local, Anthropic API), router, SemIf decisions
crates/voice/            Hey Duskie wake word, live speech to text, Supertonic speech
skills/                  built-in skills
assets/                  app icon, README mascot, and social preview
```

## Contributing

Want to help improve Duskie? Start with the [contributing guide](CONTRIBUTING.md) or pick up a [good first issue](https://github.com/tmalik258/duskie/labels/good%20first%20issue). Bug reports, ideas and pull requests are welcome. See [the architecture guide](docs/architecture.md) for how the app is built.

## License

MIT, see [LICENSE](LICENSE).

Credits:

- UI sounds: [SND](https://snd.dev/) by Dentsu Inc. and Starryworks Inc., installed from npm (`snd-lib`) and copied into `apps/desktop/public/sounds` at build time. Free to use; copyright of the audio belongs to the credited sound designers.
- Interface icons: [Solar](https://www.figma.com/community/file/1166831539721848736) by 480 Design, CC BY 4.0, via Iconify.
- The WebGL mascot is original to this project. The image above comes from Duskie’s idle animation.
