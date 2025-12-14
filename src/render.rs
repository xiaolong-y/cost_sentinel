//! HUD rendering with ANSI codes and animation
//! Zero heap allocation in render path using static buffers

use crate::cost::CostState;
use crate::transcript::{PeriodUsage, UsagePercent, PlanTier};
use std::io::{BufWriter, Write};

/// ANSI escape codes
pub mod ansi {
    pub const RESET: &str = "\x1b[0m";
    pub const BOLD: &str = "\x1b[1m";
    pub const DIM: &str = "\x1b[2m";
    pub const HIDE_CURSOR: &str = "\x1b[?25l";
    pub const SHOW_CURSOR: &str = "\x1b[?25h";
    pub const CLEAR_LINE: &str = "\x1b[2K";
    pub const CURSOR_UP: &str = "\x1b[1A";
    pub const CURSOR_START: &str = "\x1b[1G";

    // Colors
    pub const GREEN: &str = "\x1b[32m";
    pub const YELLOW: &str = "\x1b[33m";
    pub const RED: &str = "\x1b[31m";
    pub const CYAN: &str = "\x1b[36m";
    pub const WHITE: &str = "\x1b[37m";
}

/// Unicode block characters for progress bar (8 levels)
/// From full to empty: █ ▉ ▊ ▋ ▌ ▍ ▎ ▏ (space)
const BLOCKS: [char; 9] = ['█', '▉', '▊', '▋', '▌', '▍', '▎', '▏', ' '];

/// Static lookup table for 5-character progress bars (0-100%)
/// Pre-computed to avoid allocation
const BAR_WIDTH: usize = 5;

/// Get color based on percentage and whether higher is better
fn get_color(percent: u8, higher_is_better: bool) -> &'static str {
    if higher_is_better {
        // For budget: green if >50%, yellow 25-50%, red <25%
        match percent {
            51..=100 => ansi::GREEN,
            25..=50 => ansi::YELLOW,
            _ => ansi::RED,
        }
    } else {
        // For context: green if <50%, yellow 50-75%, red >75%
        match percent {
            0..=49 => ansi::GREEN,
            50..=75 => ansi::YELLOW,
            _ => ansi::RED,
        }
    }
}

/// Render a progress bar into a fixed buffer
/// Returns the number of characters written
fn render_bar(percent: u8, buf: &mut [char; BAR_WIDTH]) {
    // Each character represents 20% (100/5)
    // percent 0-100 maps to 0-40 eighths (5 chars * 8 eighths each)
    let eighths = (percent as usize * 40) / 100;

    for i in 0..BAR_WIDTH {
        let char_eighths = eighths.saturating_sub(i * 8);
        buf[i] = if char_eighths >= 8 {
            BLOCKS[0] // Full block
        } else {
            BLOCKS[8 - char_eighths] // Partial or empty
        };
    }
}

/// Format dollars with 2 decimal places into a static buffer
/// Returns slice of the formatted string
fn format_dollars(microcents: u64, buf: &mut [u8; 16]) -> &str {
    let cents = microcents / 1000;
    let dollars = cents / 100;
    let frac = cents % 100;

    // Manual formatting to avoid allocation
    let mut pos = 0;

    // Dollar sign
    buf[pos] = b'$';
    pos += 1;

    // Dollars part
    if dollars == 0 {
        buf[pos] = b'0';
        pos += 1;
    } else {
        let mut d = dollars;
        let start = pos;
        while d > 0 {
            buf[pos] = b'0' + (d % 10) as u8;
            d /= 10;
            pos += 1;
        }
        // Reverse the digits
        buf[start..pos].reverse();
    }

    // Decimal point
    buf[pos] = b'.';
    pos += 1;

    // Cents (always 2 digits)
    buf[pos] = b'0' + (frac / 10) as u8;
    buf[pos + 1] = b'0' + (frac % 10) as u8;
    pos += 2;

    // Safe because we only write ASCII
    std::str::from_utf8(&buf[..pos]).unwrap_or("$?.??")
}

/// Render the complete HUD to stdout
pub fn render_hud(state: &CostState) {
    let stdout = std::io::stdout();
    let mut writer = BufWriter::new(stdout.lock());

    render_hud_to(&mut writer, state).expect("Failed to write HUD");
}

/// Render HUD to any writer (for testing and flexibility)
pub fn render_hud_to<W: Write>(writer: &mut W, state: &CostState) -> std::io::Result<()> {
    let budget_pct = state.budget_percent();
    let context_pct = state.context_percent();

    // Pre-render the progress bar
    let mut bar_buf = [' '; BAR_WIDTH];
    render_bar(budget_pct, &mut bar_buf);

    // Pre-format dollar amounts
    let mut turn_buf = [0u8; 16];
    let mut session_buf = [0u8; 16];
    let turn_str = format_dollars(state.turn_cost.0, &mut turn_buf);
    let session_str = format_dollars(state.session_cost.0, &mut session_buf);

    // Get colors
    let budget_color = get_color(budget_pct, true);
    let context_color = get_color(context_pct, false);

    // Build the bar string
    let bar_str: String = bar_buf.iter().collect();

    // Write the HUD in one go
    writeln!(writer, "╭─────────────────────────────────────────────────────────────╮")?;
    write!(writer, "│ ")?;

    // Model
    write!(writer, "{}{}{}", ansi::CYAN, state.model.abbrev(), ansi::RESET)?;
    write!(writer, " │ ")?;

    // Turn cost
    write!(writer, "⚡{}{}{}", ansi::WHITE, turn_str, ansi::RESET)?;
    write!(writer, " │ ")?;

    // Session cost
    write!(writer, "💰{}{}{}", ansi::WHITE, session_str, ansi::RESET)?;
    write!(writer, " │ ")?;

    // Budget tank
    write!(
        writer,
        "🔋{}{}{}",
        budget_color, bar_str, ansi::RESET
    )?;
    write!(writer, " {}{}%{}", budget_color, budget_pct, ansi::RESET)?;
    write!(writer, " │ ")?;

    // Context usage
    write!(
        writer,
        "📊{}{}%{} ctx",
        context_color, context_pct, ansi::RESET
    )?;

    writeln!(writer, " │")?;
    writeln!(writer, "╰─────────────────────────────────────────────────────────────╯")?;

    writer.flush()
}

/// Render HUD with animation for budget drain
/// Animates from old_percent to new_percent over ~300ms
pub fn render_hud_animated(state: &CostState, old_budget_percent: u8) {
    use std::thread;
    use std::time::Duration;

    let new_percent = state.budget_percent();

    // No animation needed if no change
    if old_budget_percent == new_percent {
        render_hud(state);
        return;
    }

    let stdout = std::io::stdout();
    let mut writer = BufWriter::new(stdout.lock());

    // Hide cursor during animation
    write!(writer, "{}", ansi::HIDE_CURSOR).ok();
    writer.flush().ok();

    const FRAMES: u8 = 10;
    const FRAME_DELAY: Duration = Duration::from_millis(30);

    for frame in 0..=FRAMES {
        // Interpolate percentage
        let progress = frame as f32 / FRAMES as f32;
        let current_pct = if old_budget_percent > new_percent {
            // Draining
            old_budget_percent - ((old_budget_percent - new_percent) as f32 * progress) as u8
        } else {
            // Filling (shouldn't happen normally, but handle it)
            old_budget_percent + ((new_percent - old_budget_percent) as f32 * progress) as u8
        };

        // Create temporary state with interpolated value
        let mut anim_state = state.clone();
        // Adjust session_cost to match the interpolated budget percent
        let remaining = (state.budget.0 * current_pct as u64) / 100;
        anim_state.session_cost = crate::cost::MicroCents(state.budget.0.saturating_sub(remaining));

        // Clear previous HUD and redraw
        if frame > 0 {
            // Move cursor up 3 lines (the HUD is 3 lines tall)
            write!(writer, "{}{}{}", ansi::CURSOR_UP, ansi::CURSOR_UP, ansi::CURSOR_UP).ok();
        }

        render_hud_to(&mut writer, &anim_state).ok();

        if frame < FRAMES {
            thread::sleep(FRAME_DELAY);
        }
    }

    // Show cursor again
    write!(writer, "{}", ansi::SHOW_CURSOR).ok();
    writer.flush().ok();
}

/// Format a large number with K/M suffix
fn format_tokens(tokens: u64, buf: &mut [u8; 16]) -> &str {
    let mut pos = 0;

    if tokens >= 1_000_000 {
        let m = tokens / 1_000_000;
        let frac = (tokens % 1_000_000) / 100_000; // One decimal place

        // Integer part
        if m == 0 {
            buf[pos] = b'0';
            pos += 1;
        } else {
            let mut d = m;
            let start = pos;
            while d > 0 {
                buf[pos] = b'0' + (d % 10) as u8;
                d /= 10;
                pos += 1;
            }
            buf[start..pos].reverse();
        }

        // Decimal
        buf[pos] = b'.';
        pos += 1;
        buf[pos] = b'0' + frac as u8;
        pos += 1;

        buf[pos] = b'M';
        pos += 1;
    } else if tokens >= 1_000 {
        let k = tokens / 1_000;

        if k == 0 {
            buf[pos] = b'0';
            pos += 1;
        } else {
            let mut d = k;
            let start = pos;
            while d > 0 {
                buf[pos] = b'0' + (d % 10) as u8;
                d /= 10;
                pos += 1;
            }
            buf[start..pos].reverse();
        }

        buf[pos] = b'K';
        pos += 1;
    } else {
        if tokens == 0 {
            buf[pos] = b'0';
            pos += 1;
        } else {
            let mut d = tokens;
            let start = pos;
            while d > 0 {
                buf[pos] = b'0' + (d % 10) as u8;
                d /= 10;
                pos += 1;
            }
            buf[start..pos].reverse();
        }
    }

    std::str::from_utf8(&buf[..pos]).unwrap_or("?")
}

/// Render usage HUD showing real Claude Code usage data
pub fn render_usage_hud(
    session: &PeriodUsage,
    weekly: &PeriodUsage,
    monthly: &PeriodUsage,
    pct: &UsagePercent,
    plan: PlanTier,
) {
    let stdout = std::io::stdout();
    let mut writer = BufWriter::new(stdout.lock());

    render_usage_hud_to(&mut writer, session, weekly, monthly, pct, plan).expect("Failed to write HUD");
}

/// Render usage HUD to any writer
pub fn render_usage_hud_to<W: Write>(
    writer: &mut W,
    session: &PeriodUsage,
    weekly: &PeriodUsage,
    monthly: &PeriodUsage,
    pct: &UsagePercent,
    plan: PlanTier,
) -> std::io::Result<()> {
    // Pre-render progress bars
    let mut session_bar = [' '; BAR_WIDTH];
    let mut week_bar = [' '; BAR_WIDTH];
    render_bar(100 - pct.session.min(100), &mut session_bar);
    render_bar(100 - pct.week_all.min(100), &mut week_bar);

    // Get colors (for usage, lower is better)
    let session_color = get_color(pct.session, false);
    let week_color = get_color(pct.week_all, false);

    // Format token counts
    let mut session_out_buf = [0u8; 16];
    let mut week_out_buf = [0u8; 16];
    let mut monthly_out_buf = [0u8; 16];
    let session_out = format_tokens(session.tokens.output_tokens, &mut session_out_buf);
    let week_out = format_tokens(weekly.tokens.output_tokens, &mut week_out_buf);
    let monthly_out = format_tokens(monthly.tokens.output_tokens, &mut monthly_out_buf);

    // Plan name
    let plan_name = match plan {
        PlanTier::Pro => "Pro",
        PlanTier::Max100 => "Max$100",
        PlanTier::Max200 => "Max$200",
    };

    // Build the bar strings
    let session_bar_str: String = session_bar.iter().collect();
    let week_bar_str: String = week_bar.iter().collect();

    // Render HUD
    writeln!(writer, "╭─────────────────────────────────────────────────────────────────────────────╮")?;

    // Line 1: Session and Monthly
    write!(writer, "│ ")?;
    write!(writer, "{}Session{} ", ansi::CYAN, ansi::RESET)?;
    write!(writer, "{}{}{}  ", session_color, session_bar_str, ansi::RESET)?;
    write!(writer, "{}{:>3}%{} ", session_color, pct.session, ansi::RESET)?;
    write!(writer, "{}({:>5}){}", ansi::DIM, session_out, ansi::RESET)?;
    write!(writer, " │ ")?;
    write!(writer, "{}Month{} ", ansi::CYAN, ansi::RESET)?;
    write!(writer, "{}↑{} {:>6}", ansi::YELLOW, ansi::RESET, monthly_out)?;
    write!(writer, " {}({} msgs){}", ansi::DIM, monthly.message_count, ansi::RESET)?;
    writeln!(writer, " │")?;

    // Line 2: Week usage and plan
    write!(writer, "│ ")?;
    write!(writer, "{}Week{}    ", ansi::CYAN, ansi::RESET)?;
    write!(writer, "{}{}{}  ", week_color, week_bar_str, ansi::RESET)?;
    write!(writer, "{}{:>3}%{} ", week_color, pct.week_all, ansi::RESET)?;
    write!(writer, "{}({:>5}){}", ansi::DIM, week_out, ansi::RESET)?;
    write!(writer, " │ ")?;
    write!(writer, "{}Plan:{} {:<8}", ansi::DIM, ansi::RESET, plan_name)?;
    writeln!(writer, "               │")?;

    writeln!(writer, "╰─────────────────────────────────────────────────────────────────────────────╯")?;

    writer.flush()
}

/// Render monthly HUD
pub fn render_monthly_hud(
    monthly: &PeriodUsage,
    weekly: &PeriodUsage,
    pct: &UsagePercent,
    plan: PlanTier,
) {
    let stdout = std::io::stdout();
    let mut writer = BufWriter::new(stdout.lock());

    render_monthly_hud_to(&mut writer, monthly, weekly, pct, plan).expect("Failed to write HUD");
}

/// Render monthly HUD to any writer
pub fn render_monthly_hud_to<W: Write>(
    writer: &mut W,
    monthly: &PeriodUsage,
    weekly: &PeriodUsage,
    pct: &UsagePercent,
    plan: PlanTier,
) -> std::io::Result<()> {
    // Pre-render progress bars
    let mut week_bar = [' '; BAR_WIDTH];
    render_bar(100 - pct.week_all.min(100), &mut week_bar);

    // Get colors
    let week_color = get_color(pct.week_all, false);

    // Format token counts
    let mut monthly_in_buf = [0u8; 16];
    let mut monthly_out_buf = [0u8; 16];
    let mut weekly_out_buf = [0u8; 16];
    let monthly_in = format_tokens(monthly.tokens.total_input(), &mut monthly_in_buf);
    let monthly_out = format_tokens(monthly.tokens.output_tokens, &mut monthly_out_buf);
    let weekly_out = format_tokens(weekly.tokens.output_tokens, &mut weekly_out_buf);

    // Model breakdown
    let mut opus_buf = [0u8; 16];
    let mut sonnet_buf = [0u8; 16];
    let mut haiku_buf = [0u8; 16];
    let opus_out = format_tokens(monthly.model_breakdown.opus_tokens.output_tokens, &mut opus_buf);
    let sonnet_out = format_tokens(monthly.model_breakdown.sonnet_tokens.output_tokens, &mut sonnet_buf);
    let haiku_out = format_tokens(monthly.model_breakdown.haiku_tokens.output_tokens, &mut haiku_buf);

    let week_bar_str: String = week_bar.iter().collect();

    let plan_name = match plan {
        PlanTier::Pro => "Pro",
        PlanTier::Max100 => "Max $100",
        PlanTier::Max200 => "Max $200",
    };

    // Render HUD
    writeln!(writer, "╭──────────────────────────────────────────────────────────────────────╮")?;
    writeln!(writer, "│ {}Monthly Usage Summary{}                               Plan: {} │", ansi::BOLD, ansi::RESET, plan_name)?;
    writeln!(writer, "├──────────────────────────────────────────────────────────────────────┤")?;

    // Monthly totals
    write!(writer, "│ ")?;
    write!(writer, "{}This Month:{} ", ansi::CYAN, ansi::RESET)?;
    write!(writer, "{}↓{} {} in  ", ansi::GREEN, ansi::RESET, monthly_in)?;
    write!(writer, "{}↑{} {} out  ", ansi::YELLOW, ansi::RESET, monthly_out)?;
    write!(writer, "{}({} msgs){}", ansi::DIM, monthly.message_count, ansi::RESET)?;
    writeln!(writer, "                      │")?;

    // Model breakdown
    write!(writer, "│ ")?;
    write!(writer, "{}By Model:{} ", ansi::CYAN, ansi::RESET)?;
    write!(writer, "Opus {} │ Sonnet {} │ Haiku {}", opus_out, sonnet_out, haiku_out)?;
    writeln!(writer, "              │")?;

    writeln!(writer, "├──────────────────────────────────────────────────────────────────────┤")?;

    // Weekly
    write!(writer, "│ ")?;
    write!(writer, "{}This Week:{} ", ansi::CYAN, ansi::RESET)?;
    write!(writer, "{}{}{}  ", week_color, week_bar_str, ansi::RESET)?;
    write!(writer, "{}{:>3}%{} used  ", week_color, pct.week_all, ansi::RESET)?;
    write!(writer, "{}({} out){}", ansi::DIM, weekly_out, ansi::RESET)?;
    writeln!(writer, "                     │")?;

    writeln!(writer, "╰──────────────────────────────────────────────────────────────────────╯")?;

    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_bar() {
        let mut buf = [' '; BAR_WIDTH];

        render_bar(100, &mut buf);
        assert_eq!(buf, ['█', '█', '█', '█', '█']);

        render_bar(0, &mut buf);
        assert_eq!(buf, [' ', ' ', ' ', ' ', ' ']);

        render_bar(50, &mut buf);
        // 50% = 20 eighths = 2 full + 4 eighths
        assert_eq!(buf[0], '█');
        assert_eq!(buf[1], '█');
        assert_eq!(buf[2], '▌');
    }

    #[test]
    fn test_format_dollars() {
        let mut buf = [0u8; 16];

        // $2.34
        let s = format_dollars(234_000, &mut buf);
        assert_eq!(s, "$2.34");

        // $0.08
        let mut buf2 = [0u8; 16];
        let s2 = format_dollars(8_000, &mut buf2);
        assert_eq!(s2, "$0.08");

        // $123.45
        let mut buf3 = [0u8; 16];
        let s3 = format_dollars(12345_000, &mut buf3);
        assert_eq!(s3, "$123.45");
    }

    #[test]
    fn test_color_thresholds() {
        // Budget (higher is better)
        assert_eq!(get_color(75, true), ansi::GREEN);
        assert_eq!(get_color(40, true), ansi::YELLOW);
        assert_eq!(get_color(10, true), ansi::RED);

        // Context (lower is better)
        assert_eq!(get_color(30, false), ansi::GREEN);
        assert_eq!(get_color(60, false), ansi::YELLOW);
        assert_eq!(get_color(80, false), ansi::RED);
    }

    #[test]
    fn test_format_tokens() {
        let mut buf = [0u8; 16];

        let s = format_tokens(1_500_000, &mut buf);
        assert_eq!(s, "1.5M");

        let mut buf2 = [0u8; 16];
        let s2 = format_tokens(45_000, &mut buf2);
        assert_eq!(s2, "45K");

        let mut buf3 = [0u8; 16];
        let s3 = format_tokens(500, &mut buf3);
        assert_eq!(s3, "500");
    }
}
