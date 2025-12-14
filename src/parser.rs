//! Parse Claude Code output for token counts
//!
//! Claude Code outputs usage information that we can parse to extract token counts.
//! This module handles parsing various output formats.

use crate::cost::Model;

/// Parsed token usage from Claude Code output
#[derive(Debug, Clone, Default)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub context_tokens: u64,
    pub model: Option<Model>,
}

/// Parse token usage from a line of Claude Code output
///
/// Expected formats (examples):
/// - "Tokens: 1234 input, 567 output"
/// - "Usage: input=1234 output=567 context=45000"
/// - JSON with token_usage field
pub fn parse_line(line: &str) -> Option<TokenUsage> {
    // Try different parsing strategies
    parse_json_usage(line)
        .or_else(|| parse_key_value(line))
        .or_else(|| parse_natural(line))
}

/// Parse JSON format: {"input_tokens": 123, "output_tokens": 456, ...}
fn parse_json_usage(line: &str) -> Option<TokenUsage> {
    // Find JSON object in line
    let start = line.find('{')?;
    let end = line.rfind('}')?;
    if start >= end {
        return None;
    }

    let json_str = &line[start..=end];

    // Simple manual parsing to avoid serde overhead in hot path
    let mut usage = TokenUsage::default();

    // Parse input_tokens
    if let Some(pos) = json_str.find("\"input_tokens\"") {
        if let Some(num) = extract_number(&json_str[pos..]) {
            usage.input_tokens = num;
        }
    }

    // Parse output_tokens
    if let Some(pos) = json_str.find("\"output_tokens\"") {
        if let Some(num) = extract_number(&json_str[pos..]) {
            usage.output_tokens = num;
        }
    }

    // Parse cache_read or context
    if let Some(pos) = json_str.find("\"cache_read\"") {
        if let Some(num) = extract_number(&json_str[pos..]) {
            usage.context_tokens = num;
        }
    }

    // Parse model
    if let Some(pos) = json_str.find("\"model\"") {
        if let Some(model_str) = extract_string(&json_str[pos..]) {
            usage.model = parse_model_name(model_str);
        }
    }

    if usage.input_tokens > 0 || usage.output_tokens > 0 {
        Some(usage)
    } else {
        None
    }
}

/// Parse key=value format: input=1234 output=567
fn parse_key_value(line: &str) -> Option<TokenUsage> {
    let mut usage = TokenUsage::default();
    let mut found = false;

    for part in line.split_whitespace() {
        if let Some((key, val)) = part.split_once('=') {
            if let Ok(num) = val.parse::<u64>() {
                match key.to_lowercase().as_str() {
                    "input" | "input_tokens" => {
                        usage.input_tokens = num;
                        found = true;
                    }
                    "output" | "output_tokens" => {
                        usage.output_tokens = num;
                        found = true;
                    }
                    "context" | "context_tokens" => {
                        usage.context_tokens = num;
                    }
                    _ => {}
                }
            }
        }
    }

    if found {
        Some(usage)
    } else {
        None
    }
}

/// Parse natural language format: "1234 input, 567 output"
fn parse_natural(line: &str) -> Option<TokenUsage> {
    let mut usage = TokenUsage::default();
    let lower = line.to_lowercase();

    // Look for patterns like "1234 input" or "input: 1234"
    let words: Vec<&str> = lower.split_whitespace().collect();

    for i in 0..words.len() {
        let word = words[i].trim_matches(|c: char| !c.is_alphanumeric());

        if word == "input" || word == "in" {
            // Check previous word for number first, then next word
            if i > 0 {
                if let Ok(num) = words[i - 1].trim_matches(|c: char| !c.is_numeric()).parse() {
                    usage.input_tokens = num;
                    continue;
                }
            }
            // Check next word for number (for "input: 1234" format)
            if i + 1 < words.len() {
                if let Ok(num) = words[i + 1].trim_matches(|c: char| !c.is_numeric()).parse() {
                    usage.input_tokens = num;
                }
            }
        }

        if word == "output" || word == "out" {
            if i > 0 {
                if let Ok(num) = words[i - 1].trim_matches(|c: char| !c.is_numeric()).parse() {
                    usage.output_tokens = num;
                    continue;
                }
            }
            if i + 1 < words.len() {
                if let Ok(num) = words[i + 1].trim_matches(|c: char| !c.is_numeric()).parse() {
                    usage.output_tokens = num;
                }
            }
        }

        if word == "context" || word == "ctx" {
            if i > 0 {
                if let Ok(num) = words[i - 1].trim_matches(|c: char| !c.is_numeric()).parse() {
                    usage.context_tokens = num;
                    continue;
                }
            }
            if i + 1 < words.len() {
                if let Ok(num) = words[i + 1].trim_matches(|c: char| !c.is_numeric()).parse() {
                    usage.context_tokens = num;
                }
            }
        }
    }

    if usage.input_tokens > 0 || usage.output_tokens > 0 {
        Some(usage)
    } else {
        None
    }
}

/// Extract a number following a colon or equals
fn extract_number(s: &str) -> Option<u64> {
    let mut in_number = false;
    let mut num_start = 0;

    for (i, c) in s.char_indices() {
        if c.is_ascii_digit() {
            if !in_number {
                in_number = true;
                num_start = i;
            }
        } else if in_number {
            return s[num_start..i].parse().ok();
        }
    }

    if in_number {
        return s[num_start..].parse().ok();
    }

    None
}

/// Extract a quoted string value
fn extract_string(s: &str) -> Option<&str> {
    let mut quote_count = 0;
    let mut start = 0;

    for (i, c) in s.char_indices() {
        if c == '"' {
            quote_count += 1;
            if quote_count == 3 {
                start = i + 1;
            } else if quote_count == 4 {
                return Some(&s[start..i]);
            }
        }
    }
    None
}

/// Parse model name string to Model enum
fn parse_model_name(name: &str) -> Option<Model> {
    let lower = name.to_lowercase();
    if lower.contains("opus") {
        Some(Model::Opus4)
    } else if lower.contains("sonnet") {
        Some(Model::Sonnet4)
    } else if lower.contains("haiku") {
        Some(Model::Haiku)
    } else {
        None
    }
}

/// Parse multiple lines and accumulate usage
pub fn parse_output(output: &str) -> Option<TokenUsage> {
    for line in output.lines() {
        if let Some(usage) = parse_line(line) {
            return Some(usage);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_json() {
        let line = r#"{"input_tokens": 1500, "output_tokens": 800}"#;
        let usage = parse_line(line).unwrap();
        assert_eq!(usage.input_tokens, 1500);
        assert_eq!(usage.output_tokens, 800);
    }

    #[test]
    fn test_parse_key_value() {
        let line = "Usage: input=1234 output=567 context=45000";
        let usage = parse_line(line).unwrap();
        assert_eq!(usage.input_tokens, 1234);
        assert_eq!(usage.output_tokens, 567);
        assert_eq!(usage.context_tokens, 45000);
    }

    #[test]
    fn test_parse_natural() {
        let line = "Tokens: 1234 input, 567 output";
        let usage = parse_line(line).unwrap();
        assert_eq!(usage.input_tokens, 1234);
        assert_eq!(usage.output_tokens, 567);
    }

    #[test]
    fn test_no_match() {
        let line = "Hello, this is just a normal line";
        assert!(parse_line(line).is_none());
    }
}
