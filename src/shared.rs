//! State shared between the UI thread and the keyboard hook thread.
//!
//! The hook reads configuration on every key press, so the hot values are
//! atomics. Rarely changing data sits behind locks and is tracked with a
//! generation counter so the hook only re-reads it after a change.

use std::sync::{
    Mutex, OnceLock, RwLock,
    atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering},
};

use crate::{rules::RuleSet, settings::Settings};

/// Requests sent from the tray icon to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    ShowWindow,
    ToggleEnabled,
    Quit,
}

type Waker = Box<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct Shared {
    enabled: AtomicBool,
    rules: AtomicU8,
    undo_with_backspace: AtomicBool,
    excluded_apps: RwLock<Vec<String>>,
    /// Bumped on every configuration change.
    generation: AtomicU32,

    conversions: AtomicU64,
    /// The last foreground application other than ourselves, for the
    /// "exclude the last app" button.
    last_foreign_app: Mutex<String>,

    commands: Mutex<Vec<Command>>,
    waker: OnceLock<Waker>,
}

impl Shared {
    pub fn new(settings: &Settings) -> Self {
        let shared = Shared::default();
        shared.apply(settings);
        shared
    }

    /// Publishes new settings to the hook.
    pub fn apply(&self, settings: &Settings) {
        self.enabled.store(settings.enabled, Ordering::Relaxed);
        self.rules
            .store(settings.rule_set().bits(), Ordering::Relaxed);
        self.undo_with_backspace
            .store(settings.undo_with_backspace, Ordering::Relaxed);
        *self
            .excluded_apps
            .write()
            .unwrap_or_else(|e| e.into_inner()) = settings.excluded_apps.clone();
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn rules(&self) -> RuleSet {
        RuleSet::from_bits(self.rules.load(Ordering::Relaxed))
    }

    pub fn undo_with_backspace(&self) -> bool {
        self.undo_with_backspace.load(Ordering::Relaxed)
    }

    pub fn generation(&self) -> u32 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn is_excluded(&self, app: &str) -> bool {
        self.excluded_apps
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|a| a == app)
    }

    pub fn record_conversion(&self) {
        self.conversions.fetch_add(1, Ordering::Relaxed);
        self.wake();
    }

    pub fn record_undo(&self) {
        // Saturating decrement: the count never underflows.
        let mut current = self.conversions.load(Ordering::Relaxed);
        while current > 0 {
            match self.conversions.compare_exchange_weak(
                current,
                current - 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
        self.wake();
    }

    pub fn conversions(&self) -> u64 {
        self.conversions.load(Ordering::Relaxed)
    }

    pub fn set_last_foreign_app(&self, app: &str) {
        let mut last = self
            .last_foreign_app
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *last != app {
            app.clone_into(&mut last);
            drop(last);
            self.wake();
        }
    }

    pub fn last_foreign_app(&self) -> String {
        self.last_foreign_app
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn send(&self, command: Command) {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(command);
        self.wake();
    }

    pub fn take_commands(&self) -> Vec<Command> {
        std::mem::take(&mut *self.commands.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Installs the callback that wakes the UI thread. Only the first call
    /// has an effect.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        let _ = self.waker.set(Box::new(waker));
    }

    fn wake(&self) {
        if let Some(waker) = self.waker.get() {
            waker();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rule;
    use std::sync::{Arc, atomic::AtomicUsize};

    #[test]
    fn apply_publishes_settings_and_bumps_generation() {
        let mut settings = Settings::default();
        let shared = Shared::new(&settings);
        let generation = shared.generation();

        settings.enabled = false;
        settings.set_rule(Rule::Sh, false);
        settings.add_excluded_app("code.exe");
        shared.apply(&settings);

        assert!(!shared.enabled());
        assert!(!shared.rules().contains(Rule::Sh));
        assert!(shared.is_excluded("code.exe"));
        assert!(!shared.is_excluded("notepad.exe"));
        assert_ne!(shared.generation(), generation);
    }

    #[test]
    fn counter_and_commands_wake_the_ui() {
        let shared = Shared::new(&Settings::default());
        let wakes = Arc::new(AtomicUsize::new(0));
        let w = wakes.clone();
        shared.set_waker(move || {
            w.fetch_add(1, Ordering::Relaxed);
        });

        shared.record_undo();
        assert_eq!(shared.conversions(), 0, "undo never underflows");
        shared.record_conversion();
        shared.record_conversion();
        shared.record_undo();
        assert_eq!(shared.conversions(), 1);

        shared.send(Command::ShowWindow);
        shared.send(Command::Quit);
        assert_eq!(
            shared.take_commands(),
            vec![Command::ShowWindow, Command::Quit]
        );
        assert!(shared.take_commands().is_empty());

        shared.set_last_foreign_app("word.exe");
        shared.set_last_foreign_app("word.exe");
        assert_eq!(shared.last_foreign_app(), "word.exe");
        assert_eq!(wakes.load(Ordering::Relaxed), 7);
    }
}
