
// src/lib.rs
use std::fmt;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// Errors that can occur during CHOP calculation
#[derive(Debug, Clone, PartialEq)]
pub enum ChopError {
    InsufficientData { required: usize, got: usize },
    InvalidPeriod,
    MismatchedLengths,
    InvalidPrice,
    ZeroRange,
}

impl fmt::Display for ChopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientData { required, got } => {
                write!(f, "Insufficient data: need {} points, got {}", required, got)
            }
            Self::InvalidPeriod => write!(f, "Period must be greater than 0"),
            Self::MismatchedLengths => write!(f, "High, low, and close arrays must have same length"),
            Self::InvalidPrice => write!(f, "Prices must be positive and finite"),
            Self::ZeroRange => write!(f, "Price range is zero, cannot calculate CHOP"),
        }
    }
}

impl std::error::Error for ChopError {}

/// Result type for CHOP calculations
pub type ChopResult<T> = Result<T, ChopError>;

/// Market condition based on CHOP value
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum MarketCondition {
    /// Strong trending market (CHOP < 38.2)
    StrongTrend,
    /// Trending market (38.2 <= CHOP < 45)
    Trend,
    /// Transitional market (45 <= CHOP < 55)
    Transitional,
    /// Choppy market (55 <= CHOP < 61.8)
    Choppy,
    /// Very choppy/sideways market (CHOP >= 61.8)
    VeryChoppy,
}

impl MarketCondition {
    /// Determine market condition from CHOP value
    pub fn from_chop(chop: f64) -> Self {
        if chop < 38.2 {
            Self::StrongTrend
        } else if chop < 45.0 {
            Self::Trend
        } else if chop < 55.0 {
            Self::Transitional
        } else if chop < 61.8 {
            Self::Choppy
        } else {
            Self::VeryChoppy
        }
    }

    /// Get recommended trading strategy for options
    pub fn options_strategy(&self) -> &str {
        match self {
            Self::StrongTrend => "Directional strategies: Calls/Puts, Spreads in trend direction",
            Self::Trend => "Moderate directional: Vertical spreads, Covered calls/puts",
            Self::Transitional => "Caution: Reduce position size, consider iron condors",
            Self::Choppy => "Range-bound: Iron condors, Iron butterflies, Short strangles",
            Self::VeryChoppy => "Premium selling: Credit spreads, Short strangles, Calendar spreads",
        }
    }
}

/// CHOP analysis result
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ChopAnalysis {
    pub value: f64,
    pub condition: MarketCondition,
    pub is_trending: bool,
    pub is_choppy: bool,
    pub strategy_recommendation: String,
}

/// Calculate True Range
#[inline]
fn true_range(high: f64, low: f64, prev_close: f64) -> ChopResult<f64> {
    if !high.is_finite() || !low.is_finite() || !prev_close.is_finite() {
        return Err(ChopError::InvalidPrice);
    }
    if high < low {
        return Err(ChopError::InvalidPrice);
    }

    let hl = high - low;
    let hc = (high - prev_close).abs();
    let lc = (low - prev_close).abs();
    
    Ok(hl.max(hc).max(lc))
}

/// Calculate Choppiness Index (CHOP)
/// 
/// # Arguments
/// * `high` - High prices
/// * `low` - Low prices
/// * `close` - Close prices
/// * `period` - Lookback period (default: 14)
/// 
/// # Returns
/// Vector of CHOP values
pub fn choppiness_index(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
) -> ChopResult<Vec<f64>> {
    // Validation
    if period == 0 {
        return Err(ChopError::InvalidPeriod);
    }

    let len = high.len();
    if len != low.len() || len != close.len() {
        return Err(ChopError::MismatchedLengths);
    }

    if len < period + 1 {
        return Err(ChopError::InsufficientData {
            required: period + 1,
            got: len,
        });
    }

    let mut results = Vec::with_capacity(len - period);
    let log_period = (period as f64).log10();

    for i in period..len {
        // Calculate sum of True Range
        let mut atr_sum = 0.0;
        for j in (i - period + 1)..=i {
            let tr = true_range(high[j], low[j], close[j - 1])?;
            atr_sum += tr;
        }

        // Find max high and min low in period
        let window_high = &high[i - period + 1..=i];
        let window_low = &low[i - period + 1..=i];

        let max_high = window_high.iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let min_low = window_low.iter()
            .copied()
            .fold(f64::INFINITY, f64::min);

        let range = max_high - min_low;
        if range <= 0.0 {
            return Err(ChopError::ZeroRange);
        }

        // Calculate CHOP
        let chop = 100.0 * (atr_sum / range).log10() / log_period;
        results.push(chop);
    }

    Ok(results)
}

/// Calculate single CHOP value from recent data
pub fn choppiness_index_last(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
) -> ChopResult<f64> {
    let results = choppiness_index(high, low, close, period)?;
    results.last().copied()
        .ok_or(ChopError::InsufficientData { required: period + 1, got: 0 })
}

/// Analyze market condition using CHOP
pub fn analyze_chop(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
) -> ChopResult<ChopAnalysis> {
    let chop_value = choppiness_index_last(high, low, close, period)?;
    let condition = MarketCondition::from_chop(chop_value);
    
    Ok(ChopAnalysis {
        value: chop_value,
        condition,
        is_trending: chop_value < 45.0,
        is_choppy: chop_value >= 55.0,
        strategy_recommendation: condition.options_strategy().to_string(),
    })
}

/// CHOP Signal for 1-minute options trading
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum OptionsSignal {
    /// Avoid trading - very choppy
    NoTrade,
    /// Sell premium strategies
    SellPremium,
    /// Neutral strategies
    Neutral,
    /// Directional strategies
    Directional,
    /// Strong directional strategies
    StrongDirectional,
}

/// Get options trading signal for 1-minute timeframe
pub fn get_options_signal(chop: f64) -> OptionsSignal {
    if chop >= 65.0 {
        OptionsSignal::NoTrade
    } else if chop >= 55.0 {
        OptionsSignal::SellPremium
    } else if chop >= 45.0 {
        OptionsSignal::Neutral
    } else if chop >= 35.0 {
        OptionsSignal::Directional
    } else {
        OptionsSignal::StrongDirectional
    }
}

/// Quick analysis for rapid 1-minute decision making
pub fn quick_1min_analysis(
    high: &[f64],
    low: &[f64],
    close: &[f64],
) -> ChopResult<(f64, OptionsSignal, MarketCondition)> {
    // For 1-minute trading, use shorter period (10-14)
    let period = 14;
    let chop = choppiness_index_last(high, low, close, period)?;
    let signal = get_options_signal(chop);
    let condition = MarketCondition::from_chop(chop);
    
    Ok((chop, signal, condition))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chop_calculation() {
        let high = vec![100.0, 102.0, 104.0, 103.0, 105.0, 107.0, 106.0, 108.0, 110.0, 109.0,
                       111.0, 113.0, 112.0, 114.0, 116.0, 115.0];
        let low = vec![98.0, 100.0, 102.0, 101.0, 103.0, 105.0, 104.0, 106.0, 108.0, 107.0,
                      109.0, 111.0, 110.0, 112.0, 114.0, 113.0];
        let close = vec![99.0, 101.0, 103.0, 102.0, 104.0, 106.0, 105.0, 107.0, 109.0, 108.0,
                        110.0, 112.0, 111.0, 113.0, 115.0, 114.0];

        let result = choppiness_index(&high, &low, &close, 14);
        assert!(result.is_ok());
        let chop_values = result.unwrap();
        assert!(!chop_values.is_empty());
        
        // CHOP should be between 0 and 100
        for &chop in &chop_values {
            assert!(chop >= 0.0 && chop <= 100.0);
        }
    }

    #[test]
    fn test_trending_market() {
        // Strong uptrend - should have low CHOP
        let high: Vec<f64> = (0..20).map(|i| 100.0 + i as f64 * 2.0).collect();
        let low: Vec<f64> = (0..20).map(|i| 98.0 + i as f64 * 2.0).collect();
        let close: Vec<f64> = (0..20).map(|i| 99.0 + i as f64 * 2.0).collect();

        let chop = choppiness_index_last(&high, &low, &close, 14).unwrap();
        assert!(chop < 50.0, "Trending market should have CHOP < 50, got {}", chop);
    }

    #[test]
    fn test_market_condition() {
        assert_eq!(MarketCondition::from_chop(30.0), MarketCondition::StrongTrend);
        assert_eq!(MarketCondition::from_chop(40.0), MarketCondition::Trend);
        assert_eq!(MarketCondition::from_chop(50.0), MarketCondition::Transitional);
        assert_eq!(MarketCondition::from_chop(60.0), MarketCondition::Choppy);
        assert_eq!(MarketCondition::from_chop(70.0), MarketCondition::VeryChoppy);
    }

    #[test]
    fn test_options_signal() {
        assert_eq!(get_options_signal(30.0), OptionsSignal::StrongDirectional);
        assert_eq!(get_options_signal(40.0), OptionsSignal::Directional);
        assert_eq!(get_options_signal(50.0), OptionsSignal::Neutral);
        assert_eq!(get_options_signal(60.0), OptionsSignal::SellPremium);
        assert_eq!(get_options_signal(70.0), OptionsSignal::NoTrade);
    }

    #[test]
    fn test_insufficient_data() {
        let high = vec![100.0, 102.0];
        let low = vec![98.0, 100.0];
        let close = vec![99.0, 101.0];

        let result = choppiness_index(&high, &low, &close, 14);
        assert!(matches!(result, Err(ChopError::InsufficientData { .. })));
    }

    #[test]
    fn test_analysis() {
        let high: Vec<f64> = (0..20).map(|i| 100.0 + i as f64 * 2.0).collect();
        let low: Vec<f64> = (0..20).map(|i| 98.0 + i as f64 * 2.0).collect();
        let close: Vec<f64> = (0..20).map(|i| 99.0 + i as f64 * 2.0).collect();

        let analysis = analyze_chop(&high, &low, &close, 14).unwrap();
        assert!(analysis.is_trending);
        assert!(!analysis.is_choppy);
        assert!(analysis.value < 50.0);
    }
}


// src/examples.rs (for documentation)
/// # Examples
/// 
/// ## Basic Usage
/// ```rust
/// use chop_indicator::{choppiness_index, analyze_chop};
/// 
/// let high = vec![100.0, 102.0, 104.0, 103.0, 105.0, 107.0, 106.0, 108.0, 
///                 110.0, 109.0, 111.0, 113.0, 112.0, 114.0, 116.0];
/// let low = vec![98.0, 100.0, 102.0, 101.0, 103.0, 105.0, 104.0, 106.0, 
///                108.0, 107.0, 109.0, 111.0, 110.0, 112.0, 114.0];
/// let close = vec![99.0, 101.0, 103.0, 102.0, 104.0, 106.0, 105.0, 107.0, 
///                  109.0, 108.0, 110.0, 112.0, 111.0, 113.0, 115.0];
/// 
/// // Calculate CHOP for all periods
/// let chop_values = choppiness_index(&high, &low, &close, 14).unwrap();
/// 
/// // Analyze current market condition
/// let analysis = analyze_chop(&high, &low, &close, 14).unwrap();
/// println!("CHOP: {:.2}", analysis.value);
/// println!("Condition: {:?}", analysis.condition);
/// println!("Strategy: {}", analysis.strategy_recommendation);
/// ```
/// 
/// ## 1-Minute Options Trading
/// ```rust
/// use chop_indicator::quick_1min_analysis;
/// 
/// let (chop, signal, condition) = quick_1min_analysis(&high, &low, &close).unwrap();
/// 
/// match signal {
///     OptionsSignal::StrongDirectional => println!("Go aggressive directional!"),
///     OptionsSignal::Directional => println!("Take directional position"),
///     OptionsSignal::Neutral => println!("Use neutral strategies"),
///     OptionsSignal::SellPremium => println!("Sell premium strategies"),
///     OptionsSignal::NoTrade => println!("Stay out - too choppy"),
/// }
/// ```
