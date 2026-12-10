//! Replacement rules: which two-key sequences become which letter.
//!
//! The target letters are the ones of the reformed Uzbek Latin alphabet that the
//! original (v1) helper produced: `ş`, `ç`, `ö`, `ğ`.

use serde::{Deserialize, Serialize};

/// A single digraph → letter rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// `sh` → `ş`
    Sh,
    /// `ch` → `ç`
    Ch,
    /// `o'` → `ö`
    OApostrophe,
    /// `g'` → `ğ`
    GApostrophe,
}

impl Rule {
    /// Every rule, in display order.
    pub const ALL: [Rule; 4] = [Rule::Sh, Rule::Ch, Rule::OApostrophe, Rule::GApostrophe];

    /// The first key of the sequence, lowercase.
    pub const fn first(self) -> char {
        match self {
            Rule::Sh => 's',
            Rule::Ch => 'c',
            Rule::OApostrophe => 'o',
            Rule::GApostrophe => 'g',
        }
    }

    /// The second key of the sequence as shown to the user.
    pub const fn second(self) -> char {
        match self {
            Rule::Sh | Rule::Ch => 'h',
            Rule::OApostrophe | Rule::GApostrophe => '\'',
        }
    }

    /// The produced letter.
    pub const fn output(self, uppercase: bool) -> char {
        match (self, uppercase) {
            (Rule::Sh, false) => 'ş',
            (Rule::Sh, true) => 'Ş',
            (Rule::Ch, false) => 'ç',
            (Rule::Ch, true) => 'Ç',
            (Rule::OApostrophe, false) => 'ö',
            (Rule::OApostrophe, true) => 'Ö',
            (Rule::GApostrophe, false) => 'ğ',
            (Rule::GApostrophe, true) => 'Ğ',
        }
    }

    /// Whether `c` is an accepted second key for this rule.
    pub fn accepts_second(self, c: char) -> bool {
        match self {
            Rule::Sh | Rule::Ch => c == 'h' || c == 'H',
            Rule::OApostrophe | Rule::GApostrophe => is_apostrophe(c),
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// Characters treated as the "tutuq belgisi" (apostrophe) after `o` and `g`.
///
/// Besides the plain ASCII `'`, this covers the variants that Uzbek and
/// international keyboard layouts produce, including the acute accent that
/// US-International emits as a dead key.
pub fn is_apostrophe(c: char) -> bool {
    matches!(
        c,
        '\'' | '`' | '\u{2018}' | '\u{2019}' | '\u{02BB}' | '\u{02BC}' | '\u{00B4}'
    )
}

/// A set of enabled rules, stored as a bit mask so it can live in an atomic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleSet(u8);

impl RuleSet {
    pub const NONE: RuleSet = RuleSet(0);
    pub const ALL: RuleSet = RuleSet(0b1111);

    pub const fn from_bits(bits: u8) -> Self {
        RuleSet(bits & Self::ALL.0)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, rule: Rule) -> bool {
        self.0 & rule.bit() != 0
    }

    pub fn set(&mut self, rule: Rule, enabled: bool) {
        if enabled {
            self.0 |= rule.bit();
        } else {
            self.0 &= !rule.bit();
        }
    }

    pub fn iter(self) -> impl Iterator<Item = Rule> {
        Rule::ALL.into_iter().filter(move |r| self.contains(*r))
    }

    /// Returns the letter that `first` followed by `second` turns into, if any.
    ///
    /// The case of the result follows the case of the first key, so `Sh` and
    /// `SH` both give `Ş`, while `sh` and `sH` give `ş`.
    pub fn lookup(self, first: char, second: char) -> Option<char> {
        let lower = match first {
            'A'..='Z' => first.to_ascii_lowercase(),
            'a'..='z' => first,
            _ => return None,
        };
        self.iter()
            .find(|r| r.first() == lower && r.accepts_second(second))
            .map(|r| r.output(first.is_ascii_uppercase()))
    }
}

impl Default for RuleSet {
    fn default() -> Self {
        Self::ALL
    }
}

impl FromIterator<Rule> for RuleSet {
    fn from_iter<I: IntoIterator<Item = Rule>>(iter: I) -> Self {
        let mut set = RuleSet::NONE;
        for rule in iter {
            set.set(rule, true);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowercase_pairs() {
        let s = RuleSet::ALL;
        assert_eq!(s.lookup('s', 'h'), Some('ş'));
        assert_eq!(s.lookup('c', 'h'), Some('ç'));
        assert_eq!(s.lookup('o', '\''), Some('ö'));
        assert_eq!(s.lookup('g', '\''), Some('ğ'));
    }

    #[test]
    fn case_follows_first_letter() {
        let s = RuleSet::ALL;
        assert_eq!(s.lookup('S', 'h'), Some('Ş'));
        assert_eq!(s.lookup('S', 'H'), Some('Ş'));
        assert_eq!(s.lookup('s', 'H'), Some('ş'));
        assert_eq!(s.lookup('C', 'H'), Some('Ç'));
        assert_eq!(s.lookup('O', '\''), Some('Ö'));
        assert_eq!(s.lookup('G', '`'), Some('Ğ'));
    }

    #[test]
    fn apostrophe_variants() {
        for c in ['\'', '`', '‘', '’', 'ʻ', 'ʼ', '´'] {
            assert_eq!(RuleSet::ALL.lookup('o', c), Some('ö'), "{c:?}");
        }
        assert_eq!(RuleSet::ALL.lookup('o', '"'), None);
    }

    #[test]
    fn non_matching_pairs() {
        let s = RuleSet::ALL;
        assert_eq!(s.lookup('s', '\''), None);
        assert_eq!(s.lookup('o', 'h'), None);
        assert_eq!(s.lookup('k', 'h'), None);
        assert_eq!(s.lookup('ş', 'h'), None);
        assert_eq!(s.lookup('1', '\''), None);
        assert_eq!(s.lookup('с', 'h'), None, "Cyrillic es must not match");
    }

    #[test]
    fn disabled_rules_do_not_match() {
        let mut s = RuleSet::ALL;
        s.set(Rule::Ch, false);
        assert_eq!(s.lookup('c', 'h'), None);
        assert_eq!(s.lookup('s', 'h'), Some('ş'));
        assert_eq!(RuleSet::NONE.lookup('s', 'h'), None);
    }

    #[test]
    fn bits_round_trip() {
        let s: RuleSet = [Rule::Sh, Rule::GApostrophe].into_iter().collect();
        assert_eq!(RuleSet::from_bits(s.bits()), s);
        assert_eq!(RuleSet::from_bits(0xFF), RuleSet::ALL);
    }
}
