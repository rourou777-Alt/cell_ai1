# Cell AI

Cell AI contains two independent Rust applications:

- The root crate is a Bevy cell simulation with a bounded TCP/JSON-lines
  interface.
- `forge/` is a separate Ollama-powered generator for original Bevy games.
- A web interface (`ui/`) provides a clean, classic UI to drive Forge without
  the command line.

Generated games are outputs, not inputs to Forge. They are not stored as
templates in this repository; neither application requires a generated game to
build.

## Repository layout

```text
assets/                 Simulation configuration
src/                    Cell simulation
  cell/                 Cell components, behavior, memory, reproduction
  core/                 Tick timing and deterministic random generator
  mission/              Mission goal and fitness
  net/                  TCP server, protocol, client dispatcher
  render/               Bevy visualization
  world/                Grid, resources, pheromones
python/                 Standard-library TCP client and analysis helpers
forge/                  Standalone game generator crate
  src/
    assets.rs           Wikimedia Commons media search and download
    bevy_agent.rs       Orchestration: concept, generation, correction, Godot
    bevy_builder.rs     Prompts and project file writing
    bevy_cheatsheet.rs  Bevy 0.19 API reference for the model
    bevy_verify.rs      Static checks, cargo check, runtime test
    concept.rs          Game concept generation from the player's description
    diagnostic.rs       Error log analysis with AI Gateway support
    godot.rs            Godot 4 port generation and headless validation
    llm.rs              Ollama calls, streaming, cache, AI Gateway
    memoire.rs          Persistent stats, correction lessons, media history
    search.rs           DuckDuckGo and docs.rs web search
    util.rs             Shared utilities (hashing, RNG, dates, safe paths)
ui/                     React + Vite web interface
server.mjs              Node.js API bridge between the UI and Forge CLI
index.html              Vite entry point
```

The root `Cargo.toml` and `forge/Cargo.toml` intentionally remain separate.
Run Forge with `--manifest-path forge/Cargo.toml`; a generated Bevy project is
written to `template_bevy` by default.

## Build and run the simulation

From the repository root:

```powershell
cargo check
cargo test
cargo run -- --headless
```

The default configuration listens only on `127.0.0.1:7878`. Use
`--config <path>` to select another RON configuration. Remote listening is
disabled by default because the TCP protocol does not authenticate clients.

The optional Python client can drive the simulation with:

```powershell
python python/client.py
```

## Generate a game with Forge

Start the local Ollama service in a separate terminal:

```powershell
ollama serve
```

Then run Forge from the repository root:

```powershell
cargo run --manifest-path forge/Cargo.toml -- "Jeu de plateforme original : sauter par-dessus des obstacles et atteindre l'arrivée"
```

Forge generates the requested gameplay rather than using a previously
generated game as a template. It uses online media and documentation according
to its configured validation rules. The first Bevy build can take significantly
longer than later builds because dependencies must be compiled.

### Command-line options

| Option | Description |
|--------|-------------|
| `--sortie <dir>` | Output directory for the Bevy project (default: `template_bevy`) |
| `--modele <name>` | Ollama model to use (default: `qwen2.5-coder:7b`) |
| `--web` | Also search DuckDuckGo and docs.rs for Bevy documentation |
| `--lancer` | Run the generated game after validation |
| `--valider-avec-godot` | Generate and validate a Godot 4 port after Bevy |
| `--sortie-godot <dir>` | Output directory for the Godot project (default: `jeu_godot`) |
| `--godot-bin <path>` | Path to the Godot 4 executable |
| `--memoire <dir>` | Memory and cache directory (default: `.forge`) |
| `--erreurs <file>` | Diagnose error logs instead of generating a game |
| `--passerelle-ia <url>` | AI Gateway URL (OpenAI-compatible) as alternative to Ollama |
| `--cle-passerelle <key>` | API key for the AI Gateway |
| `--modele-passerelle <name>` | Model name on the AI Gateway |

### Media handling

Forge downloads reusable images and audio from Wikimedia Commons (CC0 or
CC-BY only). After a game is successfully generated, the media files are kept
in the project's `assets/` folder, but their source links (title, author,
license, page URL) are recorded in Forge's memory (`memoire.json`) so you can
always trace where each asset came from.

### Error log diagnostics

Forge can analyze its own error logs and explain the cause:

```powershell
cargo run --manifest-path forge/Cargo.toml -- --erreurs forge-test.log
```

This reads the log file, sends it to the configured model (Ollama or AI
Gateway), and prints a structured diagnosis with cause, proposed fix, and
severity.

### AI Gateway

Instead of a local Ollama instance, Forge can use any OpenAI-compatible API
gateway:

```powershell
cargo run --manifest-path forge/Cargo.toml -- "mon jeu" \
  --passerelle-ia https://api.example.com/v1/chat/completions \
  --cle-passerelle sk-xxx \
  --modele-passerelle gpt-4o
```

## Web interface

A clean, minimal web UI is available to drive Forge without the terminal.

### Prerequisites

- Node.js 18+ and npm
- Rust toolchain with `cargo`
- Ollama running locally (or an AI Gateway configured in the UI)

### Running the UI

Install dependencies and start both the API server and the dev server:

```powershell
npm install
npm run server   # terminal 1: API bridge on localhost:3001
npm run dev      # terminal 2: Vite dev server on localhost:5173
```

Open `http://localhost:5173` in your browser. The interface has three tabs:

- **Generation**: describe your game, set options, and click "Forger le jeu"
- **Diagnostic**: paste error logs and get an AI-powered diagnosis
- **Memory**: view statistics, correction lessons, and media history

### Production build

```powershell
npm run build
```

Outputs static files to `dist/`. Serve them with any static server and run
`npm run server` for the API bridge.

## Validation

```powershell
cargo fmt --manifest-path forge/Cargo.toml -- --check
cargo check --manifest-path forge/Cargo.toml --tests
cargo clippy --manifest-path forge/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path forge/Cargo.toml
```

On Windows, Rust's MSVC target also needs Visual Studio Build Tools with the
Desktop development with C++ workload and a Windows SDK; without `link.exe`,
`cargo test` and executable builds cannot link.

## Publishing to GitHub

This repository is ready for GitHub. To push it:

```powershell
git init
git add .
git commit -m "Initial commit: Cell AI + Forge game generator + web UI"
git remote add origin https://github.com/your-username/cell-ai.git
git push -u origin main
```
