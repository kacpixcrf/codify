use crate::constants::agent::{
    TYPING_ARROW_HOLD_MAX_MS, TYPING_ARROW_HOLD_MIN_MS, TYPING_ARROW_HOLD_START_MAX_MS,
    TYPING_ARROW_HOLD_START_MIN_MS, TYPING_ARROW_OVERSHOOT_PAUSE_MAX_MS,
    TYPING_ARROW_OVERSHOOT_PAUSE_MIN_MS, TYPING_ARROW_SETTLE_MAX_MS, TYPING_ARROW_SETTLE_MIN_MS,
    TYPING_ARROW_TAP_MAX_MS, TYPING_ARROW_TAP_MIN_MS, TYPING_BACKSPACE_BURST_MAX_MS,
    TYPING_BACKSPACE_BURST_MIN_MS, TYPING_BLINK_PAUSE_THRESHOLD_MS,
    TYPING_BLOCK_THINK_PAUSE_MAX_MS, TYPING_BLOCK_THINK_PAUSE_MIN_MS, TYPING_COMMA_PAUSE_MAX_MS,
    TYPING_COMMA_PAUSE_MIN_MS, TYPING_CPM_DEFAULT, TYPING_CPM_MAX, TYPING_CPM_MIN,
    TYPING_FACTOR_BURST_MAX, TYPING_FACTOR_BURST_MIN,
    TYPING_FACTOR_DIGRAPH_FAST, TYPING_FACTOR_FATIGUE_MAX, TYPING_FACTOR_JITTER_BASE,
    TYPING_FACTOR_JITTER_SPAN, TYPING_FACTOR_KEYWORD_FAST, TYPING_FACTOR_MIN_CHAR,
    TYPING_FACTOR_REPEAT_FAST,
    TYPING_FACTOR_SHIFT_SLOW, TYPING_FACTOR_SLOW_SPIKE_MAX, TYPING_FACTOR_SLOW_SPIKE_MIN,
    TYPING_FACTOR_SYMBOL_SLOW, TYPING_FACTOR_WARMUP_MAX, TYPING_FATIGUE_CHAR_SPAN,
    TYPING_LINE_THINK_PAUSE_MAX_MS, TYPING_LINE_THINK_PAUSE_MIN_MS,
    TYPING_MICRO_BREAK_INTERVAL_MAX, TYPING_MICRO_BREAK_INTERVAL_MIN, TYPING_MICRO_BREAK_MAX_MS,
    TYPING_MICRO_BREAK_MIN_MS, TYPING_MS_PER_MINUTE, TYPING_NEWLINE_PAUSE_MAX_MS,
    TYPING_NEWLINE_PAUSE_MIN_MS, TYPING_PROB_SEMICOLON_PAUSE, TYPING_PROB_SLOW_KEY_SPIKE,
    TYPING_PROB_SPACE_HESITATION, TYPING_PROB_THINK_BEFORE_COND, TYPING_PROB_THINK_BEFORE_IDENT,
    TYPING_PROB_WORD_BURST_CHANGE, TYPING_RETYPE_PAUSE_MAX_MS, TYPING_RETYPE_PAUSE_MIN_MS,
    TYPING_SEMICOLON_PAUSE_MAX_MS, TYPING_SEMICOLON_PAUSE_MIN_MS, TYPING_SENTENCE_PAUSE_MAX_MS,
    TYPING_SENTENCE_PAUSE_MIN_MS, TYPING_STEP_DELAY_MAX_MS, TYPING_STEP_DELAY_MIN_MS,
    TYPING_THINK_PAUSE_MAX_MS, TYPING_THINK_PAUSE_MIN_MS, TYPING_WARMUP_CHARS,
};
use crate::editor::agent_typing::rng::TypingRng;
use crate::editor::agent_typing::segments::TextZone;

#[derive(Debug, Clone)]
pub struct CadenceModel {
    base_char_ms: f64,
    pause_scale: f64,
    chars_typed: usize,
    chars_until_break: usize,
    burst_factor: f64,
    in_common_keyword: bool,
    prev_char: Option<char>,
}

impl CadenceModel {
    pub fn new(speed_cpm: u32, rng: &mut TypingRng) -> Self {
        let (base_char_ms, pause_scale) = compute_speed_params(speed_cpm);
        Self {
            base_char_ms,
            pause_scale,
            chars_typed: 0,
            chars_until_break: rng.range_usize(
                TYPING_MICRO_BREAK_INTERVAL_MIN,
                TYPING_MICRO_BREAK_INTERVAL_MAX,
            ),
            burst_factor: rng.range_f64(TYPING_FACTOR_BURST_MIN, TYPING_FACTOR_BURST_MAX),
            in_common_keyword: false,
            prev_char: None,
        }
    }

    pub fn set_speed_cpm(&mut self, speed_cpm: u32) {
        let (base_char_ms, pause_scale) = compute_speed_params(speed_cpm);
        self.base_char_ms = base_char_ms;
        self.pause_scale = pause_scale;
    }

    pub fn scale_pause_ms(&self, base_ms: u64) -> u64 {
        clamp_delay(base_ms as f64 * self.pause_scale)
    }

    pub fn blink_pause_threshold_ms(&self) -> u64 {
        self.scale_pause_ms(TYPING_BLINK_PAUSE_THRESHOLD_MS)
    }

    fn scaled_pause_range(&self, min_ms: u64, max_ms: u64, rng: &mut TypingRng) -> u64 {
        self.scale_pause_ms(rng.range_u64(min_ms, max_ms))
    }

    pub fn enter_word(&mut self, word: &str, zone: TextZone, rng: &mut TypingRng) {
        self.in_common_keyword = zone == TextZone::Code && is_common_keyword(word);
        if self.in_common_keyword {
            self.burst_factor = rng.range_f64(TYPING_FACTOR_BURST_MIN, 0.88);
        } else if rng.chance(TYPING_PROB_WORD_BURST_CHANGE) {
            self.burst_factor = rng.range_f64(TYPING_FACTOR_BURST_MIN, TYPING_FACTOR_BURST_MAX);
        }
    }

    pub fn leave_word(&mut self) {
        self.in_common_keyword = false;
    }

    pub fn next_char_delay_ms(
        &mut self,
        ch: char,
        zone: TextZone,
        next_char: Option<char>,
        prev_word: &str,
        rng: &mut TypingRng,
    ) -> u64 {
        let mut delay = self.base_char_ms;
        delay *= rng.skewed_f64(
            TYPING_FACTOR_JITTER_BASE,
            TYPING_FACTOR_JITTER_BASE + TYPING_FACTOR_JITTER_SPAN,
        );
        delay *= self.burst_factor;
        delay *= self.warmup_fatigue_factor();

        if self.in_common_keyword {
            delay *= TYPING_FACTOR_KEYWORD_FAST;
        }

        if rng.chance(TYPING_PROB_SLOW_KEY_SPIKE) {
            delay *= rng.range_f64(TYPING_FACTOR_SLOW_SPIKE_MIN, TYPING_FACTOR_SLOW_SPIKE_MAX);
        }

        if let Some(prev) = self.prev_char {
            if prev == ch {
                delay *= TYPING_FACTOR_REPEAT_FAST;
            } else if is_fast_digraph(prev, ch) {
                delay *= TYPING_FACTOR_DIGRAPH_FAST;
            }
        }

        if is_shift_symbol(ch) {
            delay *= TYPING_FACTOR_SYMBOL_SLOW;
        } else if ch.is_ascii_uppercase() {
            delay *= TYPING_FACTOR_SHIFT_SLOW;
        }

        if ch.is_whitespace() && rng.chance(TYPING_PROB_WORD_BURST_CHANGE) {
            self.burst_factor = rng.range_f64(TYPING_FACTOR_BURST_MIN, TYPING_FACTOR_BURST_MAX);
        }

        if matches!(zone, TextZone::Comment | TextZone::StringLiteral)
            && matches!(ch, '.' | '!' | '?')
            && next_char.is_none_or(char::is_whitespace)
        {
            delay +=
                self.scaled_pause_range(TYPING_SENTENCE_PAUSE_MIN_MS, TYPING_SENTENCE_PAUSE_MAX_MS, rng)
                    as f64;
        }

        if ch == ','
            && (matches!(zone, TextZone::Code) || next_char.is_none_or(char::is_whitespace))
        {
            delay +=
                self.scaled_pause_range(TYPING_COMMA_PAUSE_MIN_MS, TYPING_COMMA_PAUSE_MAX_MS, rng)
                    as f64;
        }

        if matches!(zone, TextZone::Code)
            && ch == ';'
            && rng.chance(TYPING_PROB_SEMICOLON_PAUSE)
        {
            delay += self.scaled_pause_range(
                TYPING_SEMICOLON_PAUSE_MIN_MS,
                TYPING_SEMICOLON_PAUSE_MAX_MS,
                rng,
            ) as f64;
        }

        let think_after_decl = matches!(zone, TextZone::Code)
            && matches!(prev_word, "let" | "const" | "var" | "fn" | "function" | "class");
        if ch == ' '
            && ((think_after_decl && rng.chance(TYPING_PROB_THINK_BEFORE_IDENT))
                || rng.chance(TYPING_PROB_SPACE_HESITATION))
        {
            delay +=
                self.scaled_pause_range(TYPING_THINK_PAUSE_MIN_MS, TYPING_THINK_PAUSE_MAX_MS, rng)
                    as f64;
        }

        if matches!(zone, TextZone::Code)
            && ch == '('
            && matches!(prev_word, "if" | "for" | "while" | "switch")
            && rng.chance(TYPING_PROB_THINK_BEFORE_COND)
        {
            delay +=
                self.scaled_pause_range(TYPING_THINK_PAUSE_MIN_MS, TYPING_THINK_PAUSE_MAX_MS, rng)
                    as f64;
        }

        self.chars_typed += 1;
        if self.chars_until_break == 0 {
            delay +=
                self.scaled_pause_range(TYPING_MICRO_BREAK_MIN_MS, TYPING_MICRO_BREAK_MAX_MS, rng)
                    as f64;
            self.chars_until_break = rng.range_usize(
                TYPING_MICRO_BREAK_INTERVAL_MIN,
                TYPING_MICRO_BREAK_INTERVAL_MAX,
            );
        } else {
            self.chars_until_break -= 1;
        }

        self.prev_char = Some(ch);
        delay = delay.max(self.base_char_ms * TYPING_FACTOR_MIN_CHAR);
        clamp_delay(delay)
    }

    pub fn newline_delay_ms(&mut self, rng: &mut TypingRng) -> u64 {
        self.prev_char = Some('\n');
        self.chars_typed += 1;
        let pause = self.scaled_pause_range(TYPING_NEWLINE_PAUSE_MIN_MS, TYPING_NEWLINE_PAUSE_MAX_MS, rng);
        clamp_delay(self.base_char_ms + pause as f64)
    }

    pub fn line_think_pause_ms(&self, is_block_boundary: bool, rng: &mut TypingRng) -> u64 {
        if is_block_boundary {
            self.scaled_pause_range(
                TYPING_BLOCK_THINK_PAUSE_MIN_MS,
                TYPING_BLOCK_THINK_PAUSE_MAX_MS,
                rng,
            )
        } else {
            self.scaled_pause_range(
                TYPING_LINE_THINK_PAUSE_MIN_MS,
                TYPING_LINE_THINK_PAUSE_MAX_MS,
                rng,
            )
        }
    }

    pub fn backspace_delay_ms(&self, rng: &mut TypingRng, burst: bool) -> u64 {
        if burst {
            self.scaled_pause_range(
                TYPING_BACKSPACE_BURST_MIN_MS,
                TYPING_BACKSPACE_BURST_MAX_MS,
                rng,
            )
        } else {
            clamp_delay(self.base_char_ms * rng.range_f64(0.55, 0.95))
        }
    }

    pub fn arrow_tap_delay_ms(&self, rng: &mut TypingRng) -> u64 {
        self.scaled_pause_range(TYPING_ARROW_TAP_MIN_MS, TYPING_ARROW_TAP_MAX_MS, rng)
    }

    pub fn arrow_hold_delay_ms(&self, rng: &mut TypingRng) -> u64 {
        self.scaled_pause_range(TYPING_ARROW_HOLD_MIN_MS, TYPING_ARROW_HOLD_MAX_MS, rng)
    }

    pub fn arrow_hold_start_delay_ms(&self, rng: &mut TypingRng) -> u64 {
        self.scaled_pause_range(
            TYPING_ARROW_HOLD_START_MIN_MS,
            TYPING_ARROW_HOLD_START_MAX_MS,
            rng,
        )
    }

    pub fn arrow_step_delay_ms(
        &self,
        is_holding: bool,
        step_index_in_run: usize,
        rng: &mut TypingRng,
    ) -> u64 {
        if is_holding {
            if step_index_in_run == 0 {
                self.arrow_hold_start_delay_ms(rng)
            } else {
                self.arrow_hold_delay_ms(rng)
            }
        } else {
            self.arrow_tap_delay_ms(rng)
        }
    }

    pub fn arrow_overshoot_pause_ms(&self, rng: &mut TypingRng) -> u64 {
        self.scaled_pause_range(
            TYPING_ARROW_OVERSHOOT_PAUSE_MIN_MS,
            TYPING_ARROW_OVERSHOOT_PAUSE_MAX_MS,
            rng,
        )
    }

    pub fn arrow_settle_delay_ms(&self, rng: &mut TypingRng) -> u64 {
        self.scaled_pause_range(TYPING_ARROW_SETTLE_MIN_MS, TYPING_ARROW_SETTLE_MAX_MS, rng)
    }

    pub fn retype_delay_ms(&self, rng: &mut TypingRng) -> u64 {
        self.scaled_pause_range(TYPING_RETYPE_PAUSE_MIN_MS, TYPING_RETYPE_PAUSE_MAX_MS, rng)
    }

    fn warmup_fatigue_factor(&self) -> f64 {
        if self.chars_typed < TYPING_WARMUP_CHARS {
            let t = self.chars_typed as f64 / TYPING_WARMUP_CHARS as f64;
            TYPING_FACTOR_WARMUP_MAX - (TYPING_FACTOR_WARMUP_MAX - 1.0) * t
        } else {
            let fatigue_t = ((self.chars_typed - TYPING_WARMUP_CHARS) as f64
                / TYPING_FATIGUE_CHAR_SPAN as f64)
                .clamp(0.0, 1.0);
            1.0 + (TYPING_FACTOR_FATIGUE_MAX - 1.0) * fatigue_t
        }
    }
}

fn compute_speed_params(speed_cpm: u32) -> (f64, f64) {
    let clamped = speed_cpm.clamp(TYPING_CPM_MIN, TYPING_CPM_MAX) as f64;
    (
        TYPING_MS_PER_MINUTE / clamped,
        TYPING_CPM_DEFAULT as f64 / clamped,
    )
}

fn clamp_delay(ms: f64) -> u64 {
    (ms.round() as u64).clamp(TYPING_STEP_DELAY_MIN_MS, TYPING_STEP_DELAY_MAX_MS)
}

fn is_common_keyword(word: &str) -> bool {
    matches!(
        word,
        "const"
            | "let"
            | "var"
            | "function"
            | "return"
            | "console"
            | "log"
            | "if"
            | "else"
            | "for"
            | "while"
            | "true"
            | "false"
            | "null"
            | "this"
            | "def"
            | "print"
            | "fn"
            | "pub"
            | "mut"
            | "match"
            | "async"
            | "await"
            | "import"
            | "export"
            | "from"
            | "class"
            | "new"
    )
}

fn is_fast_digraph(a: char, b: char) -> bool {
    matches!(
        (a.to_ascii_lowercase(), b.to_ascii_lowercase()),
        ('t', 'h')
            | ('e', 'r')
            | ('i', 'n')
            | ('o', 'n')
            | ('a', 'n')
            | ('r', 'e')
            | ('h', 'e')
            | ('s', 't')
            | ('e', 'n')
            | ('l', 'e')
            | ('c', 'o')
            | ('a', 'r')
            | ('=', '>')
            | ('(', ')')
            | ('=', '=')
            | ('!', '=')
            | ('&', '&')
            | ('|', '|')
            | ('/', '/')
    )
}

fn is_shift_symbol(ch: char) -> bool {
    matches!(
        ch,
        '{' | '}'
            | '['
            | ']'
            | '('
            | ')'
            | '<'
            | '>'
            | '@'
            | '#'
            | '$'
            | '%'
            | '^'
            | '&'
            | '*'
            | '+'
            | '='
            | '|'
            | '?'
            | '!'
            | '~'
            | ':'
            | ';'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentence_pause_applies_to_comments_not_code_dots() {
        let mut code_cadence = CadenceModel::new(512, &mut TypingRng::from_seed(7));
        let mut comment_cadence = CadenceModel::new(512, &mut TypingRng::from_seed(7));
        let mut code_rng = TypingRng::from_seed(99);
        let mut comment_rng = TypingRng::from_seed(99);

        let code_dot =
            code_cadence.next_char_delay_ms('.', TextZone::Code, Some(' '), "", &mut code_rng);
        let comment_dot = comment_cadence.next_char_delay_ms(
            '.',
            TextZone::Comment,
            Some(' '),
            "",
            &mut comment_rng,
        );
        assert!(comment_dot >= code_dot + code_cadence.scale_pause_ms(TYPING_SENTENCE_PAUSE_MIN_MS));
    }

    #[test]
    fn comma_pause_slows_down_array_item_separator() {
        let mut digit_cadence = CadenceModel::new(512, &mut TypingRng::from_seed(11));
        let mut comma_cadence = CadenceModel::new(512, &mut TypingRng::from_seed(11));
        let mut digit_rng = TypingRng::from_seed(42);
        let mut comma_rng = TypingRng::from_seed(42);

        let digit_delay =
            digit_cadence.next_char_delay_ms('2', TextZone::Code, Some(','), "", &mut digit_rng);
        let comma_delay =
            comma_cadence.next_char_delay_ms(',', TextZone::Code, Some(' '), "", &mut comma_rng);
        assert!(comma_delay >= digit_delay + digit_cadence.scale_pause_ms(TYPING_COMMA_PAUSE_MIN_MS));
    }

    #[test]
    fn common_keyword_at_default_cpm_never_types_as_instant_burst() {
        let word = "function";
        let chars: Vec<char> = word.chars().collect();
        for seed in 1..=20 {
            let mut rng = TypingRng::from_seed(seed);
            let mut cadence = CadenceModel::new(TYPING_CPM_DEFAULT, &mut rng);
            cadence.enter_word(word, TextZone::Code, &mut rng);
            let total_ms: u64 = chars
                .iter()
                .enumerate()
                .map(|(idx, &ch)| {
                    cadence.next_char_delay_ms(
                        ch,
                        TextZone::Code,
                        chars.get(idx + 1).copied(),
                        "",
                        &mut rng,
                    )
                })
                .sum();
            assert!(
                total_ms >= 700,
                "seed={seed}: expected '{word}' to take at least 700ms at {TYPING_CPM_DEFAULT} CPM, got {total_ms}ms"
            );
        }
    }

    #[test]
    fn doubling_cpm_shortens_long_and_short_pauses() {
        let slow = CadenceModel::new(256, &mut TypingRng::from_seed(5));
        let fast = CadenceModel::new(512, &mut TypingRng::from_seed(5));
        let faster = CadenceModel::new(1024, &mut TypingRng::from_seed(5));

        let slow_block = slow.line_think_pause_ms(true, &mut TypingRng::from_seed(13));
        let fast_block = fast.line_think_pause_ms(true, &mut TypingRng::from_seed(13));
        let faster_block = faster.line_think_pause_ms(true, &mut TypingRng::from_seed(13));
        assert!(fast_block < slow_block);
        assert!(faster_block < fast_block);
        assert!(fast_block >= fast.base_char_ms as u64 * 4);

        let slow_line = slow.line_think_pause_ms(false, &mut TypingRng::from_seed(17));
        let fast_line = fast.line_think_pause_ms(false, &mut TypingRng::from_seed(17));
        assert!(fast_line < slow_line);
        assert!(fast.blink_pause_threshold_ms() < slow.blink_pause_threshold_ms());
        assert!(fast.retype_delay_ms(&mut TypingRng::from_seed(21)) < slow.retype_delay_ms(&mut TypingRng::from_seed(21)));
    }
}
