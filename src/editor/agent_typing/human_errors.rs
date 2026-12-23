use crate::constants::agent::{
    TYPING_PROB_CODE_ADJACENT_SLIP, TYPING_PROB_CODE_DOUBLE_CHAR, TYPING_PROB_CODE_TRANSPOSITION,
    TYPING_PROB_TEXT_ADJACENT_SLIP, TYPING_PROB_TEXT_KEEP_TYPO, TYPING_PROB_VAR_HESITATION,
    TYPING_PROB_WORD_BACKSPACE, TYPING_REACTION_MAX_MS, TYPING_REACTION_MIN_MS,
};
use crate::editor::agent_typing::rng::TypingRng;
use crate::editor::agent_typing::segments::{TextZone, is_word_char};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorPlan {
    AdjacentFixed {
        wrong: char,
        pause_ms: u64,
    },
    AdjacentKept {
        wrong: char,
    },
    Transposition {
        first: char,
        second: char,
        pause_ms: u64,
    },
    DoubleChar {
        ch: char,
        pause_ms: u64,
    },
    VarHesitation {
        stub: String,
        pause_ms: u64,
        word_delete: bool,
    },
}

pub fn qwerty_neighbors(ch: char) -> &'static str {
    match ch.to_ascii_lowercase() {
        'a' => "qwsz",
        'b' => "vghn",
        'c' => "xdfv",
        'd' => "serfcx",
        'e' => "wsdr",
        'f' => "drtgvc",
        'g' => "ftyhbv",
        'h' => "gyujnb",
        'i' => "ujko",
        'j' => "huikmn",
        'k' => "jiolm",
        'l' => "kop",
        'm' => "njk",
        'n' => "bhjm",
        'o' => "iklp",
        'p' => "ol",
        'q' => "wa",
        'r' => "edft",
        's' => "awedxz",
        't' => "rfgy",
        'u' => "yhji",
        'v' => "cfgb",
        'w' => "qase",
        'x' => "zsdc",
        'y' => "tghu",
        'z' => "asx",
        _ => "",
    }
}

pub fn pick_adjacent_char(target: char, rng: &mut TypingRng) -> Option<char> {
    if !target.is_ascii_alphabetic() {
        return None;
    }
    let neighbors = qwerty_neighbors(target);
    if neighbors.is_empty() {
        return None;
    }
    let count = neighbors.len();
    let idx = rng.range_usize(0, count - 1);
    let chosen = neighbors.as_bytes().get(idx).copied()? as char;
    if target.is_ascii_uppercase() {
        Some(chosen.to_ascii_uppercase())
    } else {
        Some(chosen)
    }
}

pub fn maybe_plan_var_hesitation(
    word: &str,
    zone: TextZone,
    prev_word: &str,
    rng: &mut TypingRng,
) -> Option<ErrorPlan> {
    if zone != TextZone::Code || word.len() < 4 || !word.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let declares_name = matches!(
        prev_word,
        "let" | "const" | "var" | "function" | "fn" | "class" | "struct"
    );
    if !declares_name || !rng.chance(TYPING_PROB_VAR_HESITATION) {
        return None;
    }
    let first = word.chars().next()?;
    let second = pick_adjacent_char(word.chars().nth(1)?, rng)?;
    let mut stub = String::with_capacity(2);
    stub.push(first);
    stub.push(second);
    Some(ErrorPlan::VarHesitation {
        stub,
        pause_ms: rng.range_u64(TYPING_REACTION_MIN_MS, TYPING_REACTION_MAX_MS),
        word_delete: rng.chance(TYPING_PROB_WORD_BACKSPACE),
    })
}

pub fn maybe_plan_char_error(
    chars: &[char],
    idx: usize,
    zone: TextZone,
    rng: &mut TypingRng,
) -> Option<ErrorPlan> {
    let ch = *chars.get(idx)?;
    if !ch.is_ascii_alphabetic() {
        return None;
    }
    let prev_is_word = idx > 0 && is_word_char(chars[idx - 1]);
    if !prev_is_word {
        return None;
    }

    match zone {
        TextZone::Whitespace | TextZone::StringLiteral => None,
        TextZone::Comment => {
            if !rng.chance(TYPING_PROB_TEXT_ADJACENT_SLIP) {
                return None;
            }
            let wrong = pick_adjacent_char(ch, rng)?;
            if rng.chance(TYPING_PROB_TEXT_KEEP_TYPO) {
                Some(ErrorPlan::AdjacentKept { wrong })
            } else {
                Some(ErrorPlan::AdjacentFixed {
                    wrong,
                    pause_ms: rng.range_u64(TYPING_REACTION_MIN_MS, TYPING_REACTION_MAX_MS),
                })
            }
        }
        TextZone::Code => {
            let next_alpha = chars.get(idx + 1).copied().filter(|c| c.is_ascii_alphabetic());
            if let Some(next_ch) = next_alpha
                && next_ch != ch
                && rng.chance(TYPING_PROB_CODE_TRANSPOSITION)
            {
                return Some(ErrorPlan::Transposition {
                    first: next_ch,
                    second: ch,
                    pause_ms: rng.range_u64(TYPING_REACTION_MIN_MS, TYPING_REACTION_MAX_MS),
                });
            }
            if rng.chance(TYPING_PROB_CODE_ADJACENT_SLIP) {
                let wrong = pick_adjacent_char(ch, rng)?;
                return Some(ErrorPlan::AdjacentFixed {
                    wrong,
                    pause_ms: rng.range_u64(TYPING_REACTION_MIN_MS, TYPING_REACTION_MAX_MS),
                });
            }
            if rng.chance(TYPING_PROB_CODE_DOUBLE_CHAR) {
                return Some(ErrorPlan::DoubleChar {
                    ch,
                    pause_ms: rng.range_u64(TYPING_REACTION_MIN_MS, TYPING_REACTION_MAX_MS),
                });
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_key_preserves_case_and_never_matches_target() {
        let mut rng = TypingRng::from_seed(42);
        for _ in 0..64 {
            let lower = pick_adjacent_char('l', &mut rng);
            assert!(lower.is_some());
            if let Some(ch) = lower {
                assert!(ch.is_ascii_lowercase());
                assert_ne!(ch, 'l');
            }
            let upper = pick_adjacent_char('F', &mut rng);
            assert!(upper.is_some());
            if let Some(ch) = upper {
                assert!(ch.is_ascii_uppercase());
                assert_ne!(ch, 'F');
            }
        }
    }

    #[test]
    fn string_literals_never_produce_typos() {
        let chars: Vec<char> = "Hello Codify in Java!".chars().collect();
        for seed in 0..256 {
            let mut rng = TypingRng::from_seed(seed);
            for idx in 0..chars.len() {
                assert_eq!(
                    maybe_plan_char_error(&chars, idx, TextZone::StringLiteral, &mut rng),
                    None
                );
            }
        }
    }
}
