//! Pure dictation-round state machine (no Tauri, no disk I/O).
//!
//! Deck design: the selected words are shuffled into a deck of cards and drawn
//! one at a time. Consequences:
//! - an old "set count vs word count" termination bug is structurally impossible;
//! - duplicate words inside a library still produce independent questions;
//! - every round terminates after exactly `deck.len()` cards.
//!
//! Scoring rules enforced here (the UI cannot bypass them):
//! - only the **first** submission for a question is scored;
//! - later re-submissions are practice-only and never affect statistics;
//! - advancing while the current question is unanswered counts it as wrong.
use crate::answer::check_answer;
use crate::models::Word;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RoundError {
    #[error("本轮听写已结束，无法继续作答")]
    Finished,
}

/// Deterministic, dependency-free PRNG (SplitMix64) so rounds are testable.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform-enough index in `0..bound` (bound must be > 0).
    fn next_index(&mut self, bound: usize) -> usize {
        (self.next_u64() % bound as u64) as usize
    }
}

fn seed_from_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9)
}

fn shuffle(deck: &mut [Word], seed: u64) {
    let mut rng = SplitMix64(seed);
    // Fisher-Yates from the end.
    for i in (1..deck.len()).rev() {
        let j = rng.next_index(i + 1);
        deck.swap(i, j);
    }
}

#[derive(Debug, Clone)]
pub struct Question {
    pub index: usize,
    pub total: usize,
    pub word: Word,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmitOutcome {
    pub word: Word,
    pub user_answer: String,
    pub expected: String,
    pub correct: bool,
    pub scored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub word: Word,
    pub correct: bool,
}

/// Full record of a (possibly early-ended) round.
#[derive(Debug, Clone)]
pub struct RoundResult {
    attempts: Vec<Attempt>,
    round_words: Vec<Word>,
}

impl RoundResult {
    /// Number of scored questions.
    pub fn answered(&self) -> usize {
        self.attempts.len()
    }

    pub fn score(&self) -> usize {
        self.attempts.iter().filter(|attempt| attempt.correct).count()
    }

    pub fn accuracy(&self) -> f64 {
        if self.attempts.is_empty() {
            0.0
        } else {
            self.score() as f64 / self.attempts.len() as f64
        }
    }

    /// Wrong words in first-occurrence order, de-duplicated by lowercase key.
    pub fn wrong_words(&self) -> Vec<Word> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for attempt in &self.attempts {
            if !attempt.correct && seen.insert(attempt.word.key()) {
                out.push(attempt.word.clone());
            }
        }
        out
    }

    pub fn round_words(&self) -> &[Word] {
        &self.round_words
    }
}

pub struct DictationRound {
    deck: Vec<Word>,
    position: usize,
    current: Option<Word>,
    /// Whether the current question already produced its scored attempt.
    answered: bool,
    attempts: Vec<Attempt>,
}

impl DictationRound {
    /// Start a round with a clock-seeded shuffle.
    pub fn new(words: Vec<Word>) -> Self {
        Self::with_seed(words, seed_from_clock())
    }

    /// Start a round with an explicit shuffle seed (used by tests).
    pub fn with_seed(words: Vec<Word>, seed: u64) -> Self {
        let mut deck = words;
        shuffle(&mut deck, seed);
        let current = deck.first().cloned();
        Self {
            deck,
            position: 0,
            current,
            answered: false,
            attempts: Vec::new(),
        }
    }

    pub fn total(&self) -> usize {
        self.deck.len()
    }

    pub fn is_finished(&self) -> bool {
        self.current.is_none()
    }

    /// Current question, or `None` when the round is finished.
    pub fn question(&self) -> Option<Question> {
        self.current.as_ref().map(|word| Question {
            index: self.position + 1,
            total: self.deck.len(),
            word: word.clone(),
        })
    }

    pub fn current_word(&self) -> Option<&Word> {
        self.current.as_ref()
    }

    /// Number of questions already scored.
    pub fn answered(&self) -> usize {
        self.attempts.len()
    }

    pub fn result(&self) -> RoundResult {
        RoundResult {
            attempts: self.attempts.clone(),
            round_words: self.deck.clone(),
        }
    }

    /// Submit an answer for the current question.
    ///
    /// The first submission is scored; subsequent submissions only return
    /// correctness feedback (`scored == false`).
    pub fn submit(&mut self, text: &str) -> Result<SubmitOutcome, RoundError> {
        let Some(current) = self.current.clone() else {
            return Err(RoundError::Finished);
        };
        let correct = check_answer(text, &current.word);
        if !self.answered {
            self.answered = true;
            self.attempts.push(Attempt {
                word: current.clone(),
                correct,
            });
            return Ok(SubmitOutcome {
                word: current.clone(),
                user_answer: text.to_string(),
                expected: current.word.clone(),
                correct,
                scored: true,
            });
        }
        Ok(SubmitOutcome {
            word: current.clone(),
            user_answer: text.to_string(),
            expected: current.word,
            correct,
            scored: false,
        })
    }

    /// Move to the next question. An unanswered current question counts as a skip
    /// (i.e. one wrong attempt). Returns `None` when the deck is exhausted.
    pub fn advance(&mut self) -> Option<Question> {
        let current = self.current.as_ref()?;
        if !self.answered {
            self.answered = true;
            self.attempts.push(Attempt {
                word: current.clone(),
                correct: false,
            });
        }
        self.position += 1;
        if self.position >= self.deck.len() {
            self.current = None;
            return None;
        }
        self.current = self.deck.get(self.position).cloned();
        self.answered = false;
        self.question()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(pairs: &[(&str, &str)]) -> Vec<Word> {
        pairs
            .iter()
            .map(|(word, meaning)| Word::new(*word, *meaning).expect("valid word"))
            .collect()
    }

    #[test]
    fn basic_flow_scores_only_first_submit() {
        let deck = words(&[("apple", "苹果"), ("banana", "香蕉"), ("cherry", "樱桃")]);
        let total = deck.len();
        let mut round = DictationRound::with_seed(deck, 42);

        let question = round.question().expect("first question");
        assert_eq!(question.total, total);
        assert_eq!(question.index, 1);
        let outcome = round.submit(&question.word.word).expect("submit");
        assert!(outcome.correct && outcome.scored);

        let second = round.advance().expect("second question");
        assert_eq!(second.index, 2);
        let first_try = round.submit("wrong!").expect("submit");
        assert!(!first_try.correct && first_try.scored);
        let practice = round.submit(&second.word.word).expect("submit");
        assert!(practice.correct && !practice.scored);

        let third = round.advance().expect("third question");
        assert_eq!(third.index, 3);
        round.submit("nope").expect("submit");
        assert!(round.advance().is_none());
        assert!(round.is_finished());

        let result = round.result();
        assert_eq!(result.answered(), 3);
        assert_eq!(result.score(), 1);
        assert_eq!(
            result.wrong_words().iter().map(|word| word.word.as_str()).collect::<Vec<_>>(),
            vec![second.word.word.as_str(), third.word.word.as_str()]
        );
    }

    #[test]
    fn duplicate_words_never_crash() {
        let deck = words(&[("apple", "苹果"), ("apple", "苹果"), ("apple", "苹果")]);
        let mut round = DictationRound::with_seed(deck, 1);
        let mut count = 0;
        while !round.is_finished() {
            let word = round.question().expect("question").word.word;
            round.submit(&word).expect("submit");
            round.advance();
            count += 1;
        }
        assert_eq!(count, 3);
        assert_eq!(round.result().score(), 3);
    }

    #[test]
    fn skip_counts_as_one_wrong() {
        let mut round = DictationRound::with_seed(words(&[("apple", "苹果"), ("banana", "香蕉")]), 0);
        round.advance();
        round.submit("banana").expect("submit");
        let result = round.result();
        assert_eq!(result.answered(), 2);
        assert_eq!(result.score(), 1);
        assert_eq!(result.wrong_words().len(), 1);
    }

    #[test]
    fn double_submit_scores_once() {
        let mut round = DictationRound::with_seed(words(&[("apple", "苹果")]), 0);
        round.submit("apple").expect("submit");
        let second = round.submit("apple").expect("submit");
        assert!(!second.scored);
        assert_eq!(round.result().answered(), 1);
        assert_eq!(round.result().score(), 1);
    }

    #[test]
    fn empty_deck_is_finished_immediately() {
        let mut round = DictationRound::new(Vec::new());
        assert!(round.question().is_none());
        assert!(round.is_finished());
        assert!(round.advance().is_none());
        assert_eq!(round.submit("x"), Err(RoundError::Finished));
        assert_eq!(round.result().answered(), 0);
    }

    #[test]
    fn wrong_words_are_deduped_in_first_seen_order() {
        let mut round =
            DictationRound::with_seed(words(&[("apple", "苹果"), ("apple", "苹果")]), 0);
        while !round.is_finished() {
            round.submit("wrong").expect("submit");
            round.advance();
        }
        assert_eq!(round.result().wrong_words().len(), 1);
        assert_eq!(round.result().wrong_words()[0].word, "apple");
    }

    #[test]
    fn shuffle_is_deterministic_for_a_seed() {
        let deck = words(&[("a", ""), ("b", ""), ("c", ""), ("d", ""), ("e", "")]);
        let first = DictationRound::with_seed(deck.clone(), 7);
        let second = DictationRound::with_seed(deck.clone(), 7);
        assert_eq!(first.question().expect("q").word, second.question().expect("q").word);
        assert_eq!(first.result().round_words().len(), deck.len());
    }

    #[test]
    fn advance_does_not_double_count_answered_question() {
        let mut round = DictationRound::with_seed(words(&[("apple", "苹果"), ("banana", "香蕉")]), 0);
        round.submit("apple").expect("submit");
        round.advance();
        round.submit("banana").expect("submit");
        round.advance();
        assert_eq!(round.result().answered(), 2);
        assert_eq!(round.result().score(), 2);
        assert!(round.advance().is_none());
    }

    #[test]
    fn accuracy_is_zero_for_empty_and_ratio_otherwise() {
        let empty = DictationRound::new(Vec::new()).result();
        assert_eq!(empty.accuracy(), 0.0);
        let mut round = DictationRound::with_seed(words(&[("apple", "苹果"), ("banana", "香蕉")]), 0);
        round.submit("apple").expect("submit");
        round.advance();
        round.submit("wrong").expect("submit");
        round.advance();
        assert!((round.result().accuracy() - 0.5).abs() < f64::EPSILON);
    }
}
