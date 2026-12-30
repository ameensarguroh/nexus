# NEXUS

A compact, native Windows desktop AI assistant built with **Tauri 2**, **React**, **TypeScript**, and **Rust**.

NEXUS connects directly to cloud AI providers using your own API keys—stored securely in **Windows Credential Manager**—with zero local model bloat.

## Features

- **Multi-Provider AI Support** — Configure API keys for **Google AI Studio (Gemini)**, **Groq**, **OpenAI**, and **OpenRouter** inside **Settings → AI Providers & API Keys**.
- **In-Chat Model Picker** — Switch providers and models mid-conversation right from the chat header (`Auto | Quick | Balanced | Deep`).
- **Live Tokens & Rate Limits Monitor** — Tracks token usage (Today / 24h / 7d), rolling 60s **RPM / TPM**, average latency, and live provider `x-ratelimit-*` headers (remaining requests/tokens & reset times) with 5s auto-refresh.
- **Google Workspace Integration** — OAuth PKCE sync for **Google Calendar**, **Google Tasks**, and **Google Drive** (single-folder scope).
- **Live Weather (Open-Meteo API)** — Real-time temperature, conditions, feels-like, humidity, wind, and city search with no API key required.
- **Namaz Times & Adhkar (AlAdhan API)** — Upcoming prayer countdown in the header, full daily schedule, Hijri date, and context-aware Surah/Tasbeeh/Adhkar guidance.
- **World Clock & Mini Calendar** — Click the **Time** in the top bar for live timezones (UAE, India, Armenia, UK, US), or click the **Date** for an interactive monthly calendar popup.
- **Workspace & Persistence** — Projects, Tasks, Calendar, Notes, Memory Centre, Approval Centre, local file access controls, and SQLite backup/restore/reset.

## Tech Stack

- **Desktop Shell:** Tauri 2 (Rust + WebView2)
- **Frontend:** React 19, TypeScript, Vite, Tailwind CSS v4, Lucide Icons, Motion
- **Backend:** Rust, `tokio`, `reqwest` (rustls), `rusqlite` (bundled SQLite), `keyring` (Windows Credential Manager)
- **External Free APIs:** Open-Meteo (Weather & Geocoding), AlAdhan (Prayer Times & Hijri Date)

## Prerequisites

- **Node.js** 18+ & **npm**
- **Rust** toolchain (`stable-x86_64-pc-windows-msvc`)
- **Visual Studio Build Tools 2022** with **Desktop development with C++** (MSVC + Windows SDK)
- **WebView2** runtime (pre-installed on Windows 11)

## Getting Started

```powershell
# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev

# Build compact release desktop installers (.exe / .msi)
npm run tauri build
```

Release installers are generated at:
- `src-tauri/target/release/bundle/nsis/NEXUS_0.1.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/NEXUS_0.1.0_x64_en-US.msi`

## Configuration & Security

- **AI API Keys** are entered directly inside the app under **Settings → AI Providers & API Keys** and stored encrypted in Windows Credential Manager. No keys are hardcoded or committed.
- **Google OAuth (Optional):** Place your Desktop OAuth client JSON at `%APPDATA%\com.nexus.desktop\google_oauth_client.json` (or `api.json` in the project root during development). Both filenames are ignored by Git.
- **Local Database:** Stored at `%APPDATA%\com.nexus.desktop\nexus.db`.
