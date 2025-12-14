//! Cost tracking with integer arithmetic (no floats in hot path)

use serde::{Deserialize, Serialize};

/// Model types supported
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    Opus4,
    Sonnet4,
    Haiku,
}

impl Model {
    /// Display abbreviation for HUD
    pub const fn abbrev(&self) -> &'static str {
        match self {
            Model::Opus4 => "opus",
            Model::Sonnet4 => "snnt",
            Model::Haiku => "hiku",
        }
    }

    /// Input price in micro-cents per token (cents * 1000 / 1000 tokens)
    /// This allows integer math: cost_microcents = tokens * price_per_token
    /// Then convert: cents = microcents / 1000
    pub const fn input_price_microcents(&self) -> u64 {
        match self {
            // 1.5 cents per 1K = 1500 microcents per 1K = 1.5 microcents per token
            // Use 15 and divide by 10 later for precision
            Model::Opus4 => 15,    // 1.5 * 10
            Model::Sonnet4 => 3,   // 0.3 * 10
            Model::Haiku => 1,     // 0.025 * 10 ≈ 0.25, we'll use special handling
        }
    }

    /// Output price in micro-cents per token (scaled by 10)
    pub const fn output_price_microcents(&self) -> u64 {
        match self {
            Model::Opus4 => 75,    // 7.5 * 10
            Model::Sonnet4 => 15,  // 1.5 * 10
            Model::Haiku => 1,     // 0.125 * 10 ≈ 1.25
        }
    }
}

/// Cost stored in micro-cents (1 cent = 1000 micro-cents)
/// This gives us 3 decimal places of precision without floats
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MicroCents(pub u64);

impl MicroCents {
    pub const ZERO: MicroCents = MicroCents(0);

    /// Create from cents (e.g., 234 cents = $2.34)
    pub const fn from_cents(cents: u64) -> Self {
        MicroCents(cents * 1000)
    }

    /// Create from dollars (e.g., 2.34 dollars)
    pub fn from_dollars(dollars: f64) -> Self {
        MicroCents((dollars * 100_000.0) as u64)
    }

    /// Get cents (truncated)
    pub const fn as_cents(&self) -> u64 {
        self.0 / 1000
    }

    /// Get dollars as f64 for display only
    pub fn as_dollars(&self) -> f64 {
        self.0 as f64 / 100_000.0
    }

    /// Add another MicroCents value
    pub const fn add(&self, other: MicroCents) -> MicroCents {
        MicroCents(self.0 + other.0)
    }

    /// Saturating subtraction
    pub const fn saturating_sub(&self, other: MicroCents) -> MicroCents {
        MicroCents(self.0.saturating_sub(other.0))
    }

    /// Calculate percentage remaining (0-100)
    pub fn percent_of(&self, total: MicroCents) -> u8 {
        if total.0 == 0 {
            return 100;
        }
        ((self.0 * 100) / total.0).min(100) as u8
    }
}

/// Calculate cost for tokens
pub fn calculate_cost(model: Model, input_tokens: u64, output_tokens: u64) -> MicroCents {
    // Special handling for Haiku's fractional pricing
    let (input_mult, output_mult, divisor) = match model {
        Model::Haiku => {
            // 0.025 cents/1K input = 25 microcents / 1K tokens
            // 0.125 cents/1K output = 125 microcents / 1K tokens
            (25u64, 125u64, 1000u64)
        }
        _ => {
            // Price is in tenths of microcents per token
            // e.g., Opus: 15 means 1.5 microcents/token
            (
                model.input_price_microcents(),
                model.output_price_microcents(),
                10u64,
            )
        }
    };

    let input_cost = (input_tokens * input_mult) / divisor;
    let output_cost = (output_tokens * output_mult) / divisor;

    MicroCents(input_cost + output_cost)
}

/// Main cost tracking state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostState {
    pub model: Model,
    pub turn_cost: MicroCents,
    pub session_cost: MicroCents,
    pub budget: MicroCents,
    pub context_tokens: u64,
    pub context_limit: u64,
}

impl CostState {
    pub fn new(model: Model, budget_dollars: f64, context_limit: u64) -> Self {
        CostState {
            model,
            turn_cost: MicroCents::ZERO,
            session_cost: MicroCents::ZERO,
            budget: MicroCents::from_dollars(budget_dollars),
            context_tokens: 0,
            context_limit,
        }
    }

    /// Record a new turn's token usage
    pub fn record_turn(&mut self, input_tokens: u64, output_tokens: u64, context_tokens: u64) {
        self.turn_cost = calculate_cost(self.model, input_tokens, output_tokens);
        self.session_cost = self.session_cost.add(self.turn_cost);
        self.context_tokens = context_tokens;
    }

    /// Budget remaining
    pub fn budget_remaining(&self) -> MicroCents {
        self.budget.saturating_sub(self.session_cost)
    }

    /// Budget percentage remaining (0-100)
    pub fn budget_percent(&self) -> u8 {
        self.budget_remaining().percent_of(self.budget)
    }

    /// Context percentage used (0-100)
    pub fn context_percent(&self) -> u8 {
        if self.context_limit == 0 {
            return 0;
        }
        ((self.context_tokens * 100) / self.context_limit).min(100) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_opus_pricing() {
        // 1000 input tokens at 1.5 cents/1K = 1.5 cents = 1500 microcents
        let cost = calculate_cost(Model::Opus4, 1000, 0);
        assert_eq!(cost.0, 1500);

        // 1000 output tokens at 7.5 cents/1K = 7.5 cents = 7500 microcents
        let cost = calculate_cost(Model::Opus4, 0, 1000);
        assert_eq!(cost.0, 7500);
    }

    #[test]
    fn test_microcents_display() {
        let mc = MicroCents::from_dollars(2.34);
        assert!((mc.as_dollars() - 2.34).abs() < 0.001);
    }

    #[test]
    fn test_budget_percent() {
        let mut state = CostState::new(Model::Opus4, 10.0, 200_000);
        // Spend $2.50
        state.session_cost = MicroCents::from_dollars(2.50);
        assert_eq!(state.budget_percent(), 75); // 75% remaining
    }
}
