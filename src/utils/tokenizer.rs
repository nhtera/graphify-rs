//! Token estimation utility.
//!
//! Simple word-count heuristic for estimating LLM token usage.
//! Approximation: ~1.33 tokens per word (GPT-3/4 tokenizer average).

/// Estimate the number of LLM tokens in a text string.
/// Uses a simple word-count heuristic: ~4/3 tokens per whitespace-delimited word.
pub fn estimate_tokens(text: &str) -> usize {
    let words = text.split_whitespace().count();
    (words * 4).div_ceil(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_string() {
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn test_single_word() {
        // 1 word * 4/3 = 1.33, ceiling = 2
        assert_eq!(estimate_tokens("hello"), 2);
    }

    #[test]
    fn test_multiple_words() {
        // 3 words -> 4 tokens (ceil(3 * 4/3))
        assert_eq!(estimate_tokens("hello world foo"), 4);
    }

    #[test]
    fn test_whitespace_only() {
        assert_eq!(estimate_tokens("   \t\n  "), 0);
    }
}
