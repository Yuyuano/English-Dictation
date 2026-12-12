//! Statistics commands: aggregate + per-word rows (weakest first).
use std::collections::HashMap;

use tauri::State;

use crate::error::AppResult;
use crate::models::{DailyStat, StatsOverview, WordStat};
use crate::state::AppState;

#[tauri::command]
pub fn get_stats(state: State<'_, AppState>, lib_name: String) -> AppResult<StatsOverview> {
    let (library_words, meanings): (usize, HashMap<String, String>) =
        match state.libraries.load(&lib_name) {
            Ok(library) => {
                let length = library.words.len();
                (
                    length,
                    library
                        .words
                        .into_iter()
                        .map(|word| (word.word, word.meaning))
                        .collect(),
                )
            }
            Err(_) => (0, HashMap::new()),
        };

    let (aggregate, daily, rows) = {
        let stats = state.stats_guard();
        (
            stats.aggregate(&lib_name)?,
            stats.daily(&lib_name, 7)?,
            stats.word_rows(&lib_name)?,
        )
    };

    let last7: Vec<DailyStat> = daily
        .into_iter()
        .map(|count| DailyStat {
            date: count.date,
            total: count.total,
            correct: count.correct,
        })
        .collect();
    let today_total = last7.last().map(|day| day.total).unwrap_or(0);
    let today_correct = last7.last().map(|day| day.correct).unwrap_or(0);

    let mut words: Vec<WordStat> = rows
        .into_iter()
        .map(|row| {
            let rate = if row.total > 0 {
                row.correct as f64 / row.total as f64
            } else {
                0.0
            };
            WordStat {
                word: row.word.clone(),
                meaning: meanings.get(&row.word).cloned().unwrap_or_default(),
                correct: row.correct,
                total: row.total,
                rate,
                last_practiced_at: row.last_at,
            }
        })
        .collect();
    // Weakest first; ties broken by most-practiced first.
    words.sort_by(|a, b| a.rate.total_cmp(&b.rate).then_with(|| b.total.cmp(&a.total)));

    let total = aggregate.total;
    let correct = aggregate.correct;
    let accuracy = if total > 0 {
        correct as f64 / total as f64
    } else {
        0.0
    };

    Ok(StatsOverview {
        lib_name,
        total_attempts: total,
        correct_attempts: correct,
        accuracy,
        practiced_words: aggregate.words_with_records,
        library_words,
        today_total,
        today_correct,
        last7,
        words,
    })
}

/// Clear all statistics for a library. Returns the number of cleared word rows.
#[tauri::command]
pub fn reset_stats(state: State<'_, AppState>, lib_name: String) -> AppResult<u64> {
    let mut stats = state.stats_guard();
    stats.reset_lib(&lib_name)
}
