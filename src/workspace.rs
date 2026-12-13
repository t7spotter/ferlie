use ratatui::layout::{Position, Rect};
use std::ops::RangeInclusive;

pub type TabId = usize;

#[derive(Default)]
pub struct Group {
    pub tabs: Vec<TabId>,
    pub selected: TabId,
}

impl Group {
    pub fn remove(&mut self, tab: TabId) {
        let index = self.tabs.iter().position(|&id| id == tab).unwrap();
        self.tabs.remove(index);
        if self.selected == tab {
            if let Some(&next) = self.tabs.get(index.min(self.tabs.len().saturating_sub(1))) {
                self.selected = next;
            }
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Editor,
    Files,
    Shell,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Divider {
    #[default]
    Groups,
    Files,
    Terminal,
}

impl Divider {
    pub const ALL: [Self; 3] = [Self::Groups, Self::Files, Self::Terminal];

    pub fn axis(self, position: Position) -> u16 {
        match self {
            Self::Groups | Self::Files => position.x,
            Self::Terminal => position.y,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Files,
    Terminal,
}

#[derive(Default)]
pub struct Layout {
    pub size: (u16, u16),
    pub header: u16,
    pub editors: [Rect; 2],
    pub files: Rect,
    pub terminal: Rect,
    pub dividers: [Rect; 3],
}

impl Layout {
    pub fn panel(&self, panel: Panel) -> Rect {
        match panel {
            Panel::Files => self.files,
            Panel::Terminal => self.terminal,
        }
    }

    pub fn panel_content(&self, panel: Panel) -> Rect {
        let area = self.panel(panel);
        Rect::new(
            area.x,
            area.y + u16::from(area.height > 0),
            area.width - u16::from(area.width > 1),
            area.height.saturating_sub(1),
        )
    }

    pub fn scrollbar(&self, panel: Panel) -> Rect {
        let area = self.panel(panel);
        let content = self.panel_content(panel);
        Rect::new(
            content.right(),
            content.y,
            area.width - content.width,
            content.height,
        )
    }

    pub fn divider(&self, divider: Divider) -> Rect {
        self.dividers[divider as usize]
    }

    pub fn divider_at(&self, position: Position) -> Option<Divider> {
        Divider::ALL.into_iter().find(|&divider| {
            let line = self.divider(divider);
            !line.is_empty() && (line.contains(position) || self.grip(divider).contains(position))
        })
    }

    // The title is an additional grab surface for both docked panels.
    pub fn grip(&self, divider: Divider) -> Rect {
        if self.divider(divider).is_empty() {
            return Rect::default();
        }
        match divider {
            Divider::Files => self
                .files
                .intersection(Rect::new(self.files.x, self.files.y, 6, 1)),
            Divider::Terminal => {
                self.terminal
                    .intersection(Rect::new(self.terminal.x, self.terminal.y, 10, 1))
            }
            Divider::Groups => Rect::default(),
        }
    }
}

pub struct Workspace {
    pub groups: [Group; 2],
    pub active_group: usize,
    pub focus: Focus,
    pub layout: Layout,
    pub files_width: u16,
    pub split_percent: u16,
    pub terminal_rows: Option<u16>,
    pub terminal_visible: bool,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            groups: Default::default(),
            active_group: 0,
            focus: Focus::Editor,
            layout: Layout::default(),
            files_width: 24,
            split_percent: 50,
            terminal_rows: None,
            terminal_visible: false,
        }
    }
}

impl Workspace {
    pub fn split(&self) -> bool {
        !self.groups[1].tabs.is_empty()
    }

    fn files_limits(&self, width: u16) -> Option<RangeInclusive<u16>> {
        let editors = if self.split() { 49 } else { 24 };
        (width > editors + 16).then(|| 16..=width - editors - 1)
    }

    pub fn resize_divider(&mut self, divider: Divider, position: u16) {
        let layout = &self.layout;
        if layout.divider(divider).is_empty() {
            return;
        }
        match divider {
            Divider::Groups => {
                let start = layout.editors[0].x;
                let width = layout.editors[1].right() - start;
                let left = position.saturating_sub(start).clamp(24, width - 25);
                self.split_percent =
                    ((100 * u32::from(left) + u32::from(width) / 2) / u32::from(width)) as u16;
            }
            Divider::Files => {
                if let Some(limits) = self.files_limits(layout.size.0) {
                    self.files_width = position.clamp(*limits.start(), *limits.end());
                }
            }
            Divider::Terminal => {
                let bottom = layout.size.1.saturating_sub(1);
                let max_rows = bottom.saturating_sub(layout.header + 5);
                self.terminal_rows = Some(
                    bottom
                        .saturating_sub(position.saturating_add(1))
                        .clamp(4, max_rows),
                );
            }
        }
    }

    pub fn arrange(&mut self, width: u16, height: u16, mascot: bool, files_visible: bool) {
        let docked_terminal = self.terminal_visible && height >= 11;
        let header = if mascot && width >= 55 && height >= 24 {
            3
        } else {
            1
        };
        let mut work = Rect::new(0, header, width, height.saturating_sub(header + 1));
        let mut layout = Layout {
            size: (width, height),
            header,
            ..Layout::default()
        };
        if docked_terminal {
            let rows = self
                .terminal_rows
                .unwrap_or(work.height / 3)
                .clamp(4, work.height - 5);
            layout.terminal = Rect::new(0, work.bottom() - rows, width, rows);
            work.height -= rows + 1;
            layout.dividers[Divider::Terminal as usize] = Rect::new(0, work.bottom(), width, 1);
        } else if self.terminal_visible && self.focus == Focus::Shell {
            layout.terminal = work;
            self.layout = layout;
            return;
        }
        if let Some(limits) = self.files_limits(width).filter(|_| files_visible) {
            let columns = self.files_width.clamp(*limits.start(), *limits.end());
            layout.files = Rect::new(0, work.y, columns, work.height);
            layout.dividers[Divider::Files as usize] = Rect::new(columns, work.y, 1, work.height);
            work.x += columns + 1;
            work.width -= columns + 1;
        } else if files_visible && self.focus == Focus::Files {
            layout.files = work;
            self.layout = layout;
            return;
        }
        if self.split() && work.width >= 49 {
            let left = ((u32::from(work.width) * u32::from(self.split_percent) / 100) as u16)
                .clamp(24, work.width - 25);
            layout.editors[0] = Rect::new(work.x, work.y, left, work.height);
            layout.dividers[Divider::Groups as usize] =
                Rect::new(work.x + left, work.y, 1, work.height);
            layout.editors[1] = Rect::new(
                work.x + left + 1,
                work.y,
                work.width - left - 1,
                work.height,
            );
        } else {
            layout.editors[self.active_group] = work;
        }
        self.layout = layout;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_picker_and_shell_leave_split_intact() {
        let mut workspace = Workspace::default();
        workspace.groups[0].tabs.push(1);
        workspace.groups[1].tabs.push(2);
        workspace.terminal_visible = true;
        workspace.focus = Focus::Shell;
        workspace.arrange(35, 8, true, true);
        assert!(workspace.layout.editors.into_iter().all(Rect::is_empty));
        assert_eq!(workspace.layout.terminal.width, 35);

        workspace.focus = Focus::Files;
        workspace.arrange(60, 16, true, true);
        assert_eq!(workspace.layout.files.width, 60);
        assert!(workspace.layout.editors.into_iter().all(Rect::is_empty));

        workspace.focus = Focus::Editor;
        workspace.arrange(67, 16, true, true);
        let [left, right] = workspace.layout.editors;
        assert!(left.width >= 24 && right.width >= 24);
        assert!(!left.intersects(right));
        assert_eq!(right.right(), 67);

        workspace.active_group = 1;
        workspace.arrange(20, 6, true, false);
        assert!(workspace.layout.editors[0].is_empty());
        assert_eq!(workspace.layout.editors[1].width, 20);
        assert_eq!(workspace.groups[0].tabs, [1]);
        assert_eq!(workspace.groups[1].tabs, [2]);
    }
}
