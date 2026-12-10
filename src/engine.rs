//! Platform-independent replacement engine.
//!
//! The engine sees a simplified stream of keyboard input and decides, for each
//! key, whether it should reach the application unchanged or be swallowed and
//! replaced by an [`Edit`]. It owns no OS resources, which keeps every edge
//! case unit-testable.
//!
//! The platform layer is responsible for turning raw key events into
//! [`Input`]s. In particular it must send [`Input::Reset`] whenever the text
//! caret may have moved without the engine seeing it: navigation keys, mouse
//! clicks, shortcuts, focus changes and so on.

use crate::rules::RuleSet;

/// A key event as the engine understands it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// A key that types this character.
    Char(char),
    /// A plain Backspace.
    Backspace,
    /// The caret may have moved or the text changed outside our view; forget
    /// everything.
    Reset,
}

/// A text edit to perform instead of the current key.
///
/// It is applied by swallowing the current key, sending `erase` Backspaces and
/// then typing [`Edit::text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub erase: usize,
    text: [char; 2],
    len: usize,
}

impl Edit {
    fn new(erase: usize, text: &[char]) -> Self {
        let mut buf = ['\0'; 2];
        buf[..text.len()].copy_from_slice(text);
        Edit {
            erase,
            text: buf,
            len: text.len(),
        }
    }

    /// The characters to type after erasing.
    pub fn text(&self) -> &[char] {
        &self.text[..self.len]
    }
}

/// What to do with the key that was just fed to the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Let the key through untouched.
    Pass,
    /// Swallow the key and apply the edit: a digraph became a letter.
    Convert(Edit),
    /// Swallow the key and apply the edit: the last conversion was undone.
    Undo(Edit),
}

/// The two keys behind the most recent conversion, kept for undo.
#[derive(Clone, Copy, Debug)]
struct Converted {
    first: char,
    second: char,
}

/// Tracks recently typed characters and produces replacements.
#[derive(Debug, Default)]
pub struct Engine {
    rules: RuleSet,
    undo_with_backspace: bool,
    /// The character typed just before the current key, if it is known to be
    /// directly left of the caret.
    previous: Option<char>,
    /// Set right after a conversion, cleared by any other input.
    last_conversion: Option<Converted>,
}

impl Engine {
    pub fn new(rules: RuleSet, undo_with_backspace: bool) -> Self {
        Engine {
            rules,
            undo_with_backspace,
            ..Default::default()
        }
    }

    /// Updates the configuration. Pending state is dropped so a half-typed
    /// sequence can never be completed under different rules.
    pub fn configure(&mut self, rules: RuleSet, undo_with_backspace: bool) {
        self.rules = rules;
        self.undo_with_backspace = undo_with_backspace;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.previous = None;
        self.last_conversion = None;
    }

    /// Feeds one key and returns what to do with it.
    pub fn feed(&mut self, input: Input) -> Action {
        match input {
            Input::Char(c) => self.on_char(c),
            Input::Backspace => self.on_backspace(),
            Input::Reset => {
                self.reset();
                Action::Pass
            }
        }
    }

    fn on_char(&mut self, c: char) -> Action {
        self.last_conversion = None;

        if let Some(first) = self.previous
            && let Some(letter) = self.rules.lookup(first, c)
        {
            // The produced letter never starts a new sequence: "shh" is "şh".
            self.previous = None;
            if self.undo_with_backspace {
                self.last_conversion = Some(Converted { first, second: c });
            }
            return Action::Convert(Edit::new(1, &[letter]));
        }

        self.previous = Some(c);
        Action::Pass
    }

    fn on_backspace(&mut self) -> Action {
        // Whatever was left of the caret is gone (or restored below as a pair
        // that must not be converted again), so no sequence can continue.
        self.previous = None;

        match self.last_conversion.take() {
            Some(Converted { first, second }) => Action::Undo(Edit::new(1, &[first, second])),
            None => Action::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rule;

    /// Simulates a text field: runs keys through the engine and applies the
    /// resulting edits, returning the final text.
    fn type_keys(engine: &mut Engine, keys: &[Input]) -> String {
        let mut text: Vec<char> = Vec::new();
        for &key in keys {
            match engine.feed(key) {
                Action::Pass => match key {
                    Input::Char(c) => text.push(c),
                    Input::Backspace => {
                        text.pop();
                    }
                    Input::Reset => {}
                },
                Action::Convert(edit) | Action::Undo(edit) => {
                    for _ in 0..edit.erase {
                        text.pop().expect("engine erased more than was typed");
                    }
                    text.extend_from_slice(edit.text());
                }
            }
        }
        text.into_iter().collect()
    }

    fn chars(s: &str) -> Vec<Input> {
        s.chars().map(Input::Char).collect()
    }

    fn typed(s: &str) -> String {
        type_keys(&mut Engine::new(RuleSet::ALL, true), &chars(s))
    }

    #[test]
    fn converts_words() {
        assert_eq!(typed("shahar"), "şahar");
        assert_eq!(typed("choy"), "çoy");
        assert_eq!(typed("o'zbek"), "özbek");
        assert_eq!(typed("tog'"), "toğ");
        assert_eq!(typed("bo'sh"), "böş");
        assert_eq!(typed("cho'g'"), "çöğ");
        assert_eq!(typed("qo`shiq"), "qöşiq");
    }

    #[test]
    fn respects_case() {
        assert_eq!(typed("Shahar"), "Şahar");
        assert_eq!(typed("SHAHAR"), "ŞAHAR");
        assert_eq!(typed("O'ZBEKISTON"), "ÖZBEKISTON");
        assert_eq!(typed("G'ALABA"), "ĞALABA");
        assert_eq!(typed("CHoy"), "Çoy");
    }

    #[test]
    fn produced_letter_does_not_chain() {
        assert_eq!(typed("shh"), "şh");
        assert_eq!(typed("o''"), "ö'");
        assert_eq!(typed("chh"), "çh");
    }

    #[test]
    fn repeated_first_letter() {
        assert_eq!(typed("ssh"), "sş");
        assert_eq!(typed("cch"), "cç");
        assert_eq!(typed("oo'"), "oö");
    }

    #[test]
    fn unrelated_sequences_untouched() {
        assert_eq!(typed("kh ph th zh"), "kh ph th zh");
        assert_eq!(typed("s'h"), "s'h", "old-style separator is left as typed");
        assert_eq!(typed("s h"), "s h");
        assert_eq!(typed("a'"), "a'");
        assert_eq!(typed("12'"), "12'");
    }

    #[test]
    fn backspace_right_after_conversion_undoes_it() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("sh");
        keys.push(Input::Backspace);
        keys.extend(chars("op"));
        assert_eq!(type_keys(&mut e, &keys), "shop");
    }

    #[test]
    fn undo_restores_the_exact_keys() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("O’");
        keys.push(Input::Backspace);
        assert_eq!(type_keys(&mut e, &keys), "O’");
    }

    #[test]
    fn undone_pair_is_not_converted_again() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("sh");
        keys.push(Input::Backspace);
        keys.extend(chars("h"));
        assert_eq!(type_keys(&mut e, &keys), "shh");
    }

    #[test]
    fn second_backspace_deletes_normally() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("ash");
        keys.extend([Input::Backspace, Input::Backspace, Input::Backspace]);
        assert_eq!(type_keys(&mut e, &keys), "a");
    }

    #[test]
    fn backspace_after_more_typing_is_normal() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("sha");
        keys.push(Input::Backspace);
        assert_eq!(type_keys(&mut e, &keys), "ş");
    }

    #[test]
    fn undo_can_be_disabled() {
        let mut e = Engine::new(RuleSet::ALL, false);
        let mut keys = chars("ash");
        keys.push(Input::Backspace);
        assert_eq!(type_keys(&mut e, &keys), "a");
    }

    #[test]
    fn backspace_breaks_a_pending_sequence() {
        // "sa", delete "a", type "h": the caret is after "s" but we no longer
        // know that for sure (the deleted char could have been a selection).
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("sa");
        keys.push(Input::Backspace);
        keys.extend(chars("h"));
        assert_eq!(type_keys(&mut e, &keys), "sh");
    }

    #[test]
    fn reset_breaks_a_pending_sequence() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let keys = [Input::Char('s'), Input::Reset, Input::Char('h')];
        assert_eq!(type_keys(&mut e, &keys), "sh");
    }

    #[test]
    fn reset_cancels_undo() {
        let mut e = Engine::new(RuleSet::ALL, true);
        let mut keys = chars("ash");
        keys.extend([Input::Reset, Input::Backspace]);
        assert_eq!(type_keys(&mut e, &keys), "a");
    }

    #[test]
    fn configure_respects_rules_and_resets() {
        let mut e = Engine::new(RuleSet::ALL, true);
        e.feed(Input::Char('s'));
        e.configure(RuleSet::ALL, true);
        assert_eq!(e.feed(Input::Char('h')), Action::Pass);

        let mut rules = RuleSet::ALL;
        rules.set(Rule::Sh, false);
        e.configure(rules, true);
        assert_eq!(type_keys(&mut e, &chars("shcho'")), "shçö");
    }

    #[test]
    fn convert_and_undo_edits() {
        let mut e = Engine::new(RuleSet::ALL, true);
        assert_eq!(e.feed(Input::Char('G')), Action::Pass);
        let Action::Convert(edit) = e.feed(Input::Char('\'')) else {
            panic!()
        };
        assert_eq!((edit.erase, edit.text()), (1, &['Ğ'][..]));
        let Action::Undo(edit) = e.feed(Input::Backspace) else {
            panic!()
        };
        assert_eq!((edit.erase, edit.text()), (1, &['G', '\''][..]));
    }
}
