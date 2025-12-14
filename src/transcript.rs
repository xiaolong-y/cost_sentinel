//! Parse Claude Code transcript files to extract real usage data
//!
//! Transcripts are stored as JSONL files in ~/.claude/projects/

use serde::Deserialize;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use chrono::{DateTime, Utc, Datelike, Weekday, Duration, TimeZone};

/// Token usage from a single message
#[derive(Debug, Default, Clone)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_tokens: u64,
    pub cache_read_tokens: u64,
}

impl TokenUsage {
    pub fn total_input(&self) -> u64 {
        self.input_tokens + self.cache_creation_tokens + self.cache_read_tokens
    }

    pub fn add(&mut self, other: &TokenUsage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cache_creation_tokens += other.cache_creation_tokens;
        self.cache_read_tokens += other.cache_read_tokens;
    }
}

/// Aggregated usage for a time period
#[derive(Debug, Default, Clone)]
pub struct PeriodUsage {
    pub tokens: TokenUsage,
    pub message_count: u64,
    pub model_breakdown: ModelBreakdown,
}

/// Usage broken down by model
#[derive(Debug, Default, Clone)]
pub struct ModelBreakdown {
    pub opus_tokens: TokenUsage,
    pub sonnet_tokens: TokenUsage,
    pub haiku_tokens: TokenUsage,
}

/// Message structure from JSONL transcript
#[derive(Debug, Deserialize)]
struct TranscriptMessage {
    #[serde(rename = "type")]
    msg_type: Option<String>,
    message: Option<MessageContent>,
    timestamp: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MessageContent {
    model: Option<String>,
    usage: Option<UsageData>,
}

#[derive(Debug, Deserialize)]
struct UsageData {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
}

/// Get the Claude projects directory
fn claude_projects_dir() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let path = PathBuf::from(home).join(".claude").join("projects");
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

/// Parse a single JSONL transcript file
fn parse_transcript(path: &PathBuf, since: Option<DateTime<Utc>>) -> PeriodUsage {
    let mut usage = PeriodUsage::default();

    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return usage,
    };

    let reader = BufReader::new(file);

    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };

        let msg: TranscriptMessage = match serde_json::from_str(&line) {
            Ok(m) => m,
            Err(_) => continue,
        };

        // Only process assistant messages
        if msg.msg_type.as_deref() != Some("assistant") {
            continue;
        }

        // Check timestamp if filtering
        if let Some(since_time) = since {
            if let Some(ts) = &msg.timestamp {
                if let Ok(msg_time) = DateTime::parse_from_rfc3339(ts) {
                    if msg_time.with_timezone(&Utc) < since_time {
                        continue;
                    }
                }
            }
        }

        // Extract usage data
        if let Some(content) = msg.message {
            if let Some(u) = content.usage {
                let token_usage = TokenUsage {
                    input_tokens: u.input_tokens.unwrap_or(0),
                    output_tokens: u.output_tokens.unwrap_or(0),
                    cache_creation_tokens: u.cache_creation_input_tokens.unwrap_or(0),
                    cache_read_tokens: u.cache_read_input_tokens.unwrap_or(0),
                };

                usage.tokens.add(&token_usage);
                usage.message_count += 1;

                // Track by model
                if let Some(model) = content.model {
                    let model_lower = model.to_lowercase();
                    if model_lower.contains("opus") {
                        usage.model_breakdown.opus_tokens.add(&token_usage);
                    } else if model_lower.contains("sonnet") {
                        usage.model_breakdown.sonnet_tokens.add(&token_usage);
                    } else if model_lower.contains("haiku") {
                        usage.model_breakdown.haiku_tokens.add(&token_usage);
                    }
                }
            }
        }
    }

    usage
}

/// Get the start of the current week (Sunday at reset time)
/// Claude resets weekly on Sunday at 11am ET
pub fn week_start() -> DateTime<Utc> {
    let now = Utc::now();
    // Find last Sunday
    let days_since_sunday = now.weekday().num_days_from_sunday() as i64;
    let last_sunday = now - Duration::days(days_since_sunday);
    // Set to 11am ET (16:00 UTC in winter, 15:00 UTC in summer - we'll use 16:00)
    Utc.with_ymd_and_hms(
        last_sunday.year(),
        last_sunday.month(),
        last_sunday.day(),
        16, 0, 0
    ).unwrap()
}

/// Get the start of today's session reset (4pm ET = 21:00 UTC)
pub fn session_start() -> DateTime<Utc> {
    let now = Utc::now();
    // 4pm ET is 21:00 UTC (winter) or 20:00 UTC (summer)
    let today_reset = Utc.with_ymd_and_hms(
        now.year(), now.month(), now.day(),
        21, 0, 0
    ).unwrap();

    // If we're before today's reset, use yesterday's reset
    if now < today_reset {
        today_reset - Duration::days(1)
    } else {
        today_reset
    }
}

/// Get the start of the current month
pub fn month_start() -> DateTime<Utc> {
    let now = Utc::now();
    Utc.with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0).unwrap()
}

/// Scan all Claude transcripts and aggregate usage for a time period
pub fn get_usage_since(since: DateTime<Utc>) -> PeriodUsage {
    let mut total = PeriodUsage::default();

    let projects_dir = match claude_projects_dir() {
        Some(d) => d,
        None => return total,
    };

    // Iterate through all project directories
    let entries = match fs::read_dir(&projects_dir) {
        Ok(e) => e,
        Err(_) => return total,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        // Read all JSONL files in this project directory
        let files = match fs::read_dir(&path) {
            Ok(f) => f,
            Err(_) => continue,
        };

        for file in files.flatten() {
            let file_path = file.path();
            if file_path.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                let usage = parse_transcript(&file_path, Some(since));
                total.tokens.add(&usage.tokens);
                total.message_count += usage.message_count;
                total.model_breakdown.opus_tokens.add(&usage.model_breakdown.opus_tokens);
                total.model_breakdown.sonnet_tokens.add(&usage.model_breakdown.sonnet_tokens);
                total.model_breakdown.haiku_tokens.add(&usage.model_breakdown.haiku_tokens);
            }
        }
    }

    total
}

/// Get current session usage (since last daily reset at 4pm ET)
pub fn get_session_usage() -> PeriodUsage {
    get_usage_since(session_start())
}

/// Get current week usage (since last Sunday 11am ET)
pub fn get_weekly_usage() -> PeriodUsage {
    get_usage_since(week_start())
}

/// Get current month usage
pub fn get_monthly_usage() -> PeriodUsage {
    get_usage_since(month_start())
}

/// Estimate usage percentage based on typical Max plan limits
/// Max $100: ~5x Pro limits
/// Max $200: ~20x Pro limits
/// We estimate based on output tokens as they're the primary cost driver
pub fn estimate_usage_percent(usage: &PeriodUsage, plan_tier: PlanTier) -> UsagePercent {
    // Rough estimates based on Anthropic's statements:
    // Pro: ~40-80 hours Sonnet/week
    // Max $100: 140-280 hours Sonnet, 15-35 hours Opus
    // Max $200: 240-480 hours Sonnet, 24-40 hours Opus
    //
    // Converting to tokens (very rough):
    // 1 hour ≈ 100K-500K output tokens depending on workload
    // Weekly limits (output tokens, conservative estimates):
    let (weekly_sonnet_limit, weekly_opus_limit, weekly_all_limit) = match plan_tier {
        PlanTier::Pro => (5_000_000, 1_000_000, 6_000_000),
        PlanTier::Max100 => (20_000_000, 5_000_000, 25_000_000),
        PlanTier::Max200 => (50_000_000, 10_000_000, 60_000_000),
    };

    // Daily is roughly 1/7 of weekly
    let daily_all_limit = weekly_all_limit / 7;

    let session_tokens = usage.tokens.output_tokens;
    let sonnet_tokens = usage.model_breakdown.sonnet_tokens.output_tokens;

    UsagePercent {
        session: ((session_tokens * 100) / daily_all_limit.max(1)).min(100) as u8,
        week_all: ((usage.tokens.output_tokens * 100) / weekly_all_limit.max(1)).min(100) as u8,
        week_sonnet: ((sonnet_tokens * 100) / weekly_sonnet_limit.max(1)).min(100) as u8,
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PlanTier {
    Pro,
    Max100,
    Max200,
}

impl Default for PlanTier {
    fn default() -> Self {
        PlanTier::Max200
    }
}

#[derive(Debug, Default, Clone)]
pub struct UsagePercent {
    pub session: u8,
    pub week_all: u8,
    pub week_sonnet: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_usage_add() {
        let mut a = TokenUsage {
            input_tokens: 100,
            output_tokens: 50,
            cache_creation_tokens: 10,
            cache_read_tokens: 20,
        };
        let b = TokenUsage {
            input_tokens: 200,
            output_tokens: 100,
            cache_creation_tokens: 5,
            cache_read_tokens: 15,
        };
        a.add(&b);
        assert_eq!(a.input_tokens, 300);
        assert_eq!(a.output_tokens, 150);
    }

    #[test]
    fn test_week_start() {
        let ws = week_start();
        // Should be a Sunday
        assert_eq!(ws.weekday(), Weekday::Sun);
    }
}
