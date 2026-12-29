#[derive(Clone, Copy, PartialEq)]
pub enum LeftPanel {
    Chat,
    Abilities,
}

/// Which panels are open beside the conversation. In a window too narrow for both, only the one opened
/// last is shown, and the other returns once there is room again.
pub struct LeftPanels {
    chat: bool,
    abilities: bool,
    latest: LeftPanel,
    pub fit_both: bool,
}

impl Default for LeftPanels {
    fn default() -> Self {
        Self {
            chat: true,
            abilities: true,
            latest: LeftPanel::Chat,
            fit_both: true,
        }
    }
}

impl LeftPanels {
    pub fn shows(&self, panel: LeftPanel) -> bool {
        let is_open = match panel {
            LeftPanel::Chat => self.chat,
            LeftPanel::Abilities => self.abilities,
        };
        let is_covered = !self.fit_both && self.chat && self.abilities && self.latest != panel;
        is_open && !is_covered
    }

    pub fn toggle(&mut self, panel: LeftPanel) {
        let open = !self.shows(panel);
        match panel {
            LeftPanel::Chat => self.chat = open,
            LeftPanel::Abilities => self.abilities = open,
        }
        if open {
            self.latest = panel;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(panels: &LeftPanels) -> [bool; 2] {
        [LeftPanel::Chat, LeftPanel::Abilities].map(|panel| panels.shows(panel))
    }

    #[test]
    fn both_are_shown_when_they_fit() {
        let mut panels = LeftPanels::default();
        assert_eq!(shown(&panels), [true, true]);
        panels.toggle(LeftPanel::Chat);
        assert_eq!(shown(&panels), [false, true]);
    }

    #[test]
    fn they_take_turns_in_a_narrow_window() {
        let mut panels = LeftPanels {
            fit_both: false,
            ..LeftPanels::default()
        };
        assert_eq!(shown(&panels), [true, false]);
        panels.toggle(LeftPanel::Abilities);
        assert_eq!(shown(&panels), [false, true]);

        panels.fit_both = true;
        assert_eq!(shown(&panels), [true, true]);
    }
}
