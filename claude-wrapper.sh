#!/bin/bash
# Claude Code wrapper with Cost Sentinel HUD
# Usage: ./claude-wrapper.sh [claude args...]

set -e

# Configuration
COST_SENTINEL="${COST_SENTINEL:-$(dirname "$0")/target/release/cost_sentinel}"
BUDGET="${COST_SENTINEL_BUDGET:-10.00}"
MODEL="${COST_SENTINEL_MODEL:-opus}"

# Check if cost_sentinel exists
if [ ! -x "$COST_SENTINEL" ]; then
    echo "Error: cost_sentinel not found at $COST_SENTINEL"
    echo "Please build with: cargo build --release"
    exit 1
fi

# Function to display HUD after response
show_hud() {
    local input_tokens="$1"
    local output_tokens="$2"
    local context_tokens="$3"

    "$COST_SENTINEL" --budget "$BUDGET" --model "$MODEL" --animate \
        record "$input_tokens" "$output_tokens" "$context_tokens"
}

# Simple wrapper mode: just run claude and show HUD with estimated tokens
# In a more sophisticated setup, we'd parse the actual output
run_claude() {
    # Run claude and capture output
    local output
    output=$(claude "$@" 2>&1)
    local exit_code=$?

    # Print the output
    echo "$output"

    # Try to parse token usage from output
    # Look for patterns like "input_tokens": 1234 or similar
    local input_tokens output_tokens context_tokens

    input_tokens=$(echo "$output" | grep -oE '"input_tokens":\s*[0-9]+' | grep -oE '[0-9]+' | tail -1)
    output_tokens=$(echo "$output" | grep -oE '"output_tokens":\s*[0-9]+' | grep -oE '[0-9]+' | tail -1)
    context_tokens=$(echo "$output" | grep -oE '"cache_read":\s*[0-9]+' | grep -oE '[0-9]+' | tail -1)

    # Default to estimates if parsing fails
    input_tokens="${input_tokens:-500}"
    output_tokens="${output_tokens:-200}"
    context_tokens="${context_tokens:-10000}"

    # Show the HUD
    echo ""
    show_hud "$input_tokens" "$output_tokens" "$context_tokens"

    return $exit_code
}

# Parse wrapper-specific args
while [[ $# -gt 0 ]]; do
    case $1 in
        --cs-budget)
            BUDGET="$2"
            shift 2
            ;;
        --cs-model)
            MODEL="$2"
            shift 2
            ;;
        --cs-reset)
            "$COST_SENTINEL" reset
            exit 0
            ;;
        --cs-show)
            "$COST_SENTINEL" show
            exit 0
            ;;
        --cs-demo)
            "$COST_SENTINEL" --budget "$BUDGET" --model "$MODEL" --animate demo
            exit 0
            ;;
        --cs-help)
            echo "Claude Wrapper with Cost Sentinel"
            echo ""
            echo "Wrapper options (must come before claude args):"
            echo "  --cs-budget <dollars>  Set budget (default: \$10)"
            echo "  --cs-model <model>     Set model: opus, sonnet, haiku"
            echo "  --cs-reset             Reset session cost tracking"
            echo "  --cs-show              Show current session state"
            echo "  --cs-demo              Show demo HUD"
            echo "  --cs-help              Show this help"
            echo ""
            echo "Environment variables:"
            echo "  COST_SENTINEL          Path to cost_sentinel binary"
            echo "  COST_SENTINEL_BUDGET   Default budget"
            echo "  COST_SENTINEL_MODEL    Default model"
            echo ""
            echo "All other arguments are passed to claude."
            exit 0
            ;;
        *)
            break
            ;;
    esac
done

# If no args, show demo
if [ $# -eq 0 ]; then
    "$COST_SENTINEL" --budget "$BUDGET" --model "$MODEL" demo
    echo ""
    echo "Use --cs-help for wrapper options"
    exit 0
fi

# Run claude with remaining args
run_claude "$@"
