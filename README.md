# Cost Sentinel

Real-time Claude Code Cost HUD - A beautiful, persistent cost tracker for monitoring your Claude API usage.

```
╭─────────────────────────────────────────────────────────────╮
│ opus │ ⚡$0.08 │ 💰$2.34 │ 🔋▓▓▓░░ 67% │ 📊45% ctx │
╰─────────────────────────────────────────────────────────────╯
```

## Features

- **Model indicator**: Shows active model (opus/snnt/hiku)
- **Turn cost**: Cost of the last exchange
- **Session cost**: Cumulative spending for the session
- **Budget tank**: Visual progress bar with animated drain
- **Context usage**: Context window utilization percentage
- **Color coding**: Green/yellow/red based on thresholds
- **Zero-allocation rendering**: Optimized for <1μs render time

## Installation

```bash
# Clone and build
git clone <repo>
cd cost_sentinel
cargo build --release

# Binary is at ./target/release/cost_sentinel
```

## Usage

### Standalone

```bash
# Show demo HUD
./target/release/cost_sentinel demo

# With custom budget and model
./target/release/cost_sentinel --budget 50 --model sonnet demo

# Record token usage (for manual tracking)
./target/release/cost_sentinel record 1500 800 45000
#                                      ↑     ↑    ↑
#                               input output context

# Show current session
./target/release/cost_sentinel show

# Reset session
./target/release/cost_sentinel reset

# With animation
./target/release/cost_sentinel --animate demo
```

### With Claude Code Wrapper

```bash
# Use the wrapper script
./claude-wrapper.sh --cs-demo              # Show demo
./claude-wrapper.sh --cs-budget 50 [args]  # Set budget
./claude-wrapper.sh --cs-model sonnet      # Set model
./claude-wrapper.sh --cs-show              # Show session
./claude-wrapper.sh --cs-reset             # Reset session

# Or set environment variables
export COST_SENTINEL_BUDGET=50.00
export COST_SENTINEL_MODEL=opus
./claude-wrapper.sh "your prompt"
```

## Pricing (as of 2024)

| Model | Input (per 1K tokens) | Output (per 1K tokens) |
|-------|----------------------|------------------------|
| Opus 4 | $0.015 | $0.075 |
| Sonnet 4 | $0.003 | $0.015 |
| Haiku | $0.00025 | $0.00125 |

## Color Thresholds

**Budget remaining (higher is better):**
- Green: > 50% remaining
- Yellow: 25-50% remaining
- Red: < 25% remaining

**Context usage (lower is better):**
- Green: < 50% used
- Yellow: 50-75% used
- Red: > 75% used

## Architecture

```
src/
├── main.rs           # CLI entry point
├── cost.rs           # Pricing calculations (integer arithmetic)
├── render.rs         # HUD rendering with ANSI codes
├── parser.rs         # Token count extraction
└── persistence.rs    # Session state (JSON file)
```

## Session Data

Session state is stored at:
- Linux/macOS: `$XDG_STATE_HOME/cost_sentinel/session.json` or `~/.local/state/cost_sentinel/session.json`

## Performance

- Zero heap allocation in render path
- Integer arithmetic for cost calculations (no floats)
- Static lookup tables for progress bar rendering
- Single buffered stdout write per render
- Target render time: <1μs (excluding animation)

## Dependencies

Minimal dependencies (Rust stable):
- `serde` + `serde_json` for persistence only

## License

MIT
