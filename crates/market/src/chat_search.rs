//! Searching a chat's whole history: the group chat (room.rs) and private
//! groups (groups.rs). Words match in any order and any case, in what was
//! said or in who said it; `@name` asks for someone's messages, or those
//! that name them. A message's kept translation (translate.rs) into the
//! reader's language counts as what was said; nothing is translated for it.
//!
//! The words are compared here and not in SQL, whose lower() only knows
//! English letters. An answer reads at most [`SCAN`] messages: when there
//! are more, it says where to go on (`next`), even if it found none.

use crate::store::Store;
use anyhow::Result;
use rusqlite::Params;
use serde::Deserialize;

/// Messages one answer reads at most, and gives at most.
const SCAN: usize = 20_000;
pub(crate) const FOUND: usize = 30;
/// What's searched for: letters, and words.
const MAX_ASKED: usize = 100;
const MAX_WORDS: usize = 8;

#[derive(Deserialize, Default)]
pub struct SearchAsk {
    #[serde(default)]
    pub q: String,
    /// Only messages before this one: an earlier answer's `next`.
    pub before: Option<i64>,
    /// The language the reader sees the chat translated into, if they do.
    #[serde(default)]
    pub lang: String,
}

/// The words searched for, in small letters.
pub(crate) struct Words(Vec<String>);

impl Words {
    /// None when there is nothing to look for.
    pub(crate) fn new(asked: &str) -> Option<Words> {
        let asked: String = asked.chars().take(MAX_ASKED).collect::<String>().to_lowercase();
        let words: Vec<String> = asked.split_whitespace().filter(|w| *w != "@").take(MAX_WORDS).map(str::to_string).collect();
        (!words.is_empty()).then_some(Words(words))
    }

    /// Whether every word is in `text`, or in the name of who said it.
    pub(crate) fn fit(&self, name: &str, text: &str) -> bool {
        let (name, text) = (name.to_lowercase(), text.to_lowercase());
        self.0.iter().all(|word| {
            text.contains(word.as_str())
                || match word.strip_prefix('@') {
                    Some(start) => name.starts_with(start),
                    None => name.contains(word.as_str()),
                }
        })
    }
}

impl Store {
    /// The messages `words` fit, newest first, and where to go on from if
    /// there may be more. `sql` gives a message's id, its author's name and
    /// its words, newest first, already without what the asker can't see.
    pub(crate) fn search_scan(&self, words: &Words, sql: &str, asked: impl Params) -> Result<(Vec<i64>, Option<i64>)> {
        self.search_scan_up_to(words, sql, asked, SCAN)
    }

    fn search_scan_up_to(&self, words: &Words, sql: &str, asked: impl Params, most: usize) -> Result<(Vec<i64>, Option<i64>)> {
        let mut statement = self.db.prepare(&format!("{sql} LIMIT {most}"))?;
        let mut rows = statement.query(asked)?;
        let (mut found, mut read, mut last) = (Vec::new(), 0, 0);
        while let Some(row) = rows.next()? {
            read += 1;
            last = row.get(0)?;
            if words.fit(row.get_ref(1)?.as_str_or_null()?.unwrap_or_default(), row.get_ref(2)?.as_str_or_null()?.unwrap_or_default()) {
                found.push(last);
                if found.len() == FOUND {
                    return Ok((found, Some(last)));
                }
            }
        }
        Ok((found, (read == most).then_some(last)))
    }
}

#[cfg(test)]
mod tests {
    use super::Words;
    use crate::store::Store;

    #[test]
    fn words_fit_in_any_order_and_any_case() {
        let fit = |asked: &str, name: &str, text: &str| Words::new(asked).unwrap().fit(name, text);
        assert!(fit("REWARDS checkpoint", "Maya", "Each checkpoint pays its rewards"));
        assert!(!fit("rewards epoch", "Maya", "Each checkpoint pays its rewards"));
        assert!(fit("maya rewards", "Maya", "Each checkpoint pays its rewards"));
        assert!(fit("@may rewards", "Maya", "Each checkpoint pays its rewards"));
        assert!(!fit("@aya", "Maya", "rewards"), "a name from its start");
        assert!(fit("@maya", "Sam", "ask @Maya"));
        assert!(fit("НАГРАДА", "Sam", "Где моя награда?"));
        assert!(fit("奖励", "Sam", "今天的奖励"));
        assert!(fit("100%", "Sam", "it is 100% done") && !fit("100%", "Sam", "it is 1000 done"));
        assert!(Words::new("  @  ").is_none() && Words::new("").is_none());
    }

    #[test]
    fn a_long_search_stops_and_says_where_to_go_on() {
        let store = Store::in_memory().unwrap();
        let words = Words::new("needle").unwrap();
        let sql = "WITH RECURSIVE n(id) AS (SELECT 10 UNION ALL SELECT id - 1 FROM n WHERE id > 1)
                   SELECT id, 'Sam', CASE id WHEN 3 THEN 'a needle' ELSE 'hay' END FROM n WHERE id < ?1";
        assert_eq!(store.search_scan_up_to(&words, sql, [100], 5).unwrap(), (vec![], Some(6)));
        assert_eq!(store.search_scan_up_to(&words, sql, [6], 5).unwrap(), (vec![3], Some(1)));
        assert_eq!(store.search_scan_up_to(&words, sql, [1], 5).unwrap(), (vec![], None));
    }
}
