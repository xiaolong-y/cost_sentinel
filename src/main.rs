//! Cost Sentinel - Real-time Claude Code Cost HUD
//!
//! A persistent, beautiful cost tracker for Claude Code usage.

mod cost;
mod parser;
mod persistence;
mod render;
mod transcript;

use cost::{CostState, Model};
use transcript::PlanTier;
use std::env;

const DEFAULT_BUDGET: f64 = 10.0; // $10 default budget
const DEFAULT_CONTEXT_LIMIT: u64 = 200_000; // 200K context window

fn print_usage() {
    eprintln!(
        r#"Cost Sentinel - Real-time Claude Code Cost HUD

USAGE:
    cost_sentinel [OPTIONS] [COMMAND]

COMMANDS:
    demo        Show demo HUD with sample data
    record      Record token usage: record <input> <output> <context>
    show        Show current session state
    usage       Show real Claude Code usage from transcripts
    monthly     Show monthly cumulative usage
    reset       Reset session to zero

OPTIONS:
    --budget <DOLLARS>    Set budget limit (default: $10.00)
    --model <MODEL>       Set model: opus, sonnet, haiku (default: opus)
    --plan <PLAN>         Set plan tier: pro, max100, max200 (default: max200)
    --animate             Enable tank drain animation

EXAMPLES:
    cost_sentinel demo
    cost_sentinel --budget 50 --model sonnet demo
    cost_sentinel record 1500 800 45000
    cost_sentinel usage
    cost_sentinel monthly
    cost_sentinel show
"#
    );
}

fn parse_model(s: &str) -> Option<Model> {
    match s.to_lowercase().as_str() {
        "opus" | "opus4" | "opus-4" => Some(Model::Opus4),
        "sonnet" | "sonnet4" | "sonnet-4" | "snnt" => Some(Model::Sonnet4),
        "haiku" | "hiku" => Some(Model::Haiku),
        _ => None,
    }
}

fn parse_plan(s: &str) -> Option<PlanTier> {
    match s.to_lowercase().as_str() {
        "pro" => Some(PlanTier::Pro),
        "max100" | "max-100" | "100" => Some(PlanTier::Max100),
        "max200" | "max-200" | "200" => Some(PlanTier::Max200),
        _ => None,
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // Parse options
    let mut budget = DEFAULT_BUDGET;
    let mut model = Model::Opus4;
    let mut plan = PlanTier::Max200;
    let mut animate = false;
    let mut command: Option<&str> = None;
    let mut cmd_args: Vec<&str> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--budget" => {
                i += 1;
                if i < args.len() {
                    budget = args[i].parse().unwrap_or(DEFAULT_BUDGET);
                }
            }
            "--model" => {
                i += 1;
                if i < args.len() {
                    model = parse_model(&args[i]).unwrap_or(Model::Opus4);
                }
            }
            "--plan" => {
                i += 1;
                if i < args.len() {
                    plan = parse_plan(&args[i]).unwrap_or(PlanTier::Max200);
                }
            }
            "--animate" => {
                animate = true;
            }
            "--help" | "-h" => {
                print_usage();
                return;
            }
            arg if !arg.starts_with('-') => {
                if command.is_none() {
                    command = Some(arg);
                } else {
                    cmd_args.push(arg);
                }
            }
            _ => {
                eprintln!("Unknown option: {}", args[i]);
                print_usage();
                std::process::exit(1);
            }
        }
        i += 1;
    }

    match command {
        Some("demo") => run_demo(model, budget, animate),
        Some("record") => run_record(model, budget, &cmd_args, animate),
        Some("show") => run_show(),
        Some("usage") => run_usage(plan),
        Some("monthly") => run_monthly(plan),
        Some("reset") => run_reset(),
        Some(cmd) => {
            eprintln!("Unknown command: {}", cmd);
            print_usage();
            std::process::exit(1);
        }
        None => {
            // Default: show real usage if transcripts exist, else demo
            run_usage(plan);
        }
    }
}

fn run_demo(model: Model, budget: f64, animate: bool) {
    // Demo data simulating a conversation
    let mut state = CostState::new(model, budget, DEFAULT_CONTEXT_LIMIT);

    // Simulate some usage: ~1500 input, ~800 output tokens
    state.record_turn(1500, 800, 45000);

    // For demo, add some previous session cost
    state.session_cost = state.session_cost.add(cost::MicroCents::from_dollars(2.26));

    if animate {
        // Animate from 100% to current
        render::render_hud_animated(&state, 100);
    } else {
        render::render_hud(&state);
    }
}

fn run_record(model: Model, budget: f64, args: &[&str], animate: bool) {
    if args.len() < 3 {
        eprintln!("Usage: cost_sentinel record <input_tokens> <output_tokens> <context_tokens>");
        std::process::exit(1);
    }

    let input: u64 = args[0].parse().unwrap_or(0);
    let output: u64 = args[1].parse().unwrap_or(0);
    let context: u64 = args[2].parse().unwrap_or(0);

    // Load or create session
    let mut state = persistence::load_session().unwrap_or_else(|| {
        CostState::new(model, budget, DEFAULT_CONTEXT_LIMIT)
    });

    // Update model if specified
    state.model = model;

    let old_pct = state.budget_percent();

    // Record the turn
    state.record_turn(input, output, context);

    // Save session
    if let Err(e) = persistence::save_session(&state) {
        eprintln!("Warning: Failed to save session: {}", e);
    }

    if animate {
        render::render_hud_animated(&state, old_pct);
    } else {
        render::render_hud(&state);
    }
}

fn run_show() {
    match persistence::load_session() {
        Some(state) => render::render_hud(&state),
        None => {
            eprintln!("No session found. Use 'demo' or 'record' to start.");
        }
    }
}

fn run_reset() {
    if let Err(e) = persistence::clear_session() {
        eprintln!("Failed to clear session: {}", e);
        std::process::exit(1);
    }
    println!("Session reset.");
}

fn run_usage(plan: PlanTier) {
    // Get real usage data from Claude Code transcripts
    let session_usage = transcript::get_session_usage();
    let weekly_usage = transcript::get_weekly_usage();
    let monthly_usage = transcript::get_monthly_usage();

    // Estimate percentages based on plan tier
    let weekly_pct = transcript::estimate_usage_percent(&weekly_usage, plan);

    render::render_usage_hud(&session_usage, &weekly_usage, &monthly_usage, &weekly_pct, plan);
}

fn run_monthly(plan: PlanTier) {
    let monthly_usage = transcript::get_monthly_usage();
    let weekly_usage = transcript::get_weekly_usage();
    let weekly_pct = transcript::estimate_usage_percent(&weekly_usage, plan);

    render::render_monthly_hud(&monthly_usage, &weekly_usage, &weekly_pct, plan);
}
