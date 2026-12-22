//! What `init` asks on a terminal for each flag that was left out (ADR 19).

use std::io::IsTerminal;

use anyhow::Context;
use inquire::{MultiSelect, Select, Text};

pub(super) trait Ask {
    /// The index of the chosen option; the cursor starts on `start`.
    fn one(&mut self, question: &str, options: Vec<String>, start: usize) -> anyhow::Result<usize>;
    /// The indexes of the options left ticked; all are ticked at first.
    fn many(&mut self, question: &str, options: Vec<String>) -> anyhow::Result<Vec<usize>>;
    fn text(&mut self, question: &str, default: &str) -> anyhow::Result<String>;
}

pub(super) struct Terminal;

/// The prompts, if there is a person to answer them.
pub(super) fn terminal() -> Option<Terminal> {
    std::io::stdin().is_terminal().then_some(Terminal)
}

const STOPPED: &str = "init stopped; nothing was written";

impl Ask for Terminal {
    fn one(&mut self, question: &str, options: Vec<String>, start: usize) -> anyhow::Result<usize> {
        let asked = Select::new(question, options).with_starting_cursor(start).raw_prompt();
        Ok(asked.context(STOPPED)?.index)
    }

    fn many(&mut self, question: &str, options: Vec<String>) -> anyhow::Result<Vec<usize>> {
        let asked = MultiSelect::new(question, options).with_all_selected_by_default().raw_prompt();
        Ok(asked.context(STOPPED)?.into_iter().map(|o| o.index).collect())
    }

    fn text(&mut self, question: &str, default: &str) -> anyhow::Result<String> {
        Text::new(question).with_default(default).prompt().context(STOPPED)
    }
}
