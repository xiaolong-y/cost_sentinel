# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Build Commands

```bash
cargo build --release          # Build optimized binary
cargo build                    # Build debug binary
cargo test                     # Run all tests
cargo test cost::tests         # Run tests in a specific module
```

Binary output: `./target/release/cost_sentinel`

## CLI Usage

```bash
cost_sentinel demo                        # Show demo HUD
cost_sentinel usage                       # Show real Claude Code usage from transcripts
cost_sentinel monthly                     # Show monthly cumulative usage
cost_sentinel record <in> <out> <ctx>     # Record token usage manually
cost_sentinel show                        # Show current session state
cost_sentinel reset                       # Reset session
cost_sentinel --budget 50 --model sonnet demo  # Custom budget/model
```

## Architecture

Cost Sentinel reads Claude Code's transcript files (`~/.claude/projects/**/*.jsonl`) to track real usage data across sessions.

### Module Responsibilities

- **cost.rs**: Integer-based pricing calculations using `MicroCents` (1 cent = 1000 micro-cents) to avoid floating-point errors. Contains `Model` enum (Opus4, Sonnet4, Haiku) with pricing constants and `CostState` for tracking.

- **transcript.rs**: Parses Claude Code's JSONL transcript files. Extracts token usage (`input_tokens`, `output_tokens`, `cache_creation_input_tokens`, `cache_read_input_tokens`) and aggregates by time periods (session/week/month). Uses chrono for date math.

- **render.rs**: Zero-allocation HUD rendering using static buffers and ANSI escape codes. Unicode block characters for progress bars. Color thresholds: green (>50%), yellow (25-50%), red (<25%) for budget; inverted for context usage.

- **parser.rs**: Parses various Claude Code output formats (JSON, key=value, natural language) to extract token counts. Used for manual recording.

- **persistence.rs**: JSON file storage at `$XDG_STATE_HOME/cost_sentinel/session.json`.

### Data Flow

1. Transcript files are parsed from `~/.claude/projects/` directories
2. Token usage extracted from assistant messages with `type: "assistant"`
3. Timestamps parsed (RFC3339) to filter by session/week/month
4. Model detected from message content for breakdown stats

### Claude Code Status Line Integration

The tool integrates with Claude Code's status line feature via `~/.claude/cost-statusline.sh`. The script receives JSON via stdin containing:
```json
{
  "cost": {"total_cost_usd": 4.82},
  "context_window": {"total_input_tokens": 79773, "total_output_tokens": 47105, "context_window_size": 200000},
  "model": {"display_name": "Opus 4.5"}
}
```

### Time Period Calculations

- **Session**: Since 4pm ET (21:00 UTC) daily reset
- **Week**: Since Sunday 11am ET (16:00 UTC) - matches Anthropic's weekly reset
- **Month**: Since 1st of current month

### Plan Tier Limits (estimates)

Token output limits for usage percentage estimation:
- Pro: ~6M/week total
- Max $100: ~25M/week total
- Max $200: ~60M/week total
