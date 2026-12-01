//! Portable tray menu model.

use crate::types::MenuId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    Action {
        id: MenuId,
        label: String,
        enabled: bool,
    },
    Check {
        id: MenuId,
        label: String,
        checked: bool,
        enabled: bool,
    },
    Submenu {
        label: String,
        items: Vec<MenuItem>,
    },
    Separator,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    pub items: Vec<MenuItem>,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn action(mut self, id: MenuId, label: impl Into<String>) -> Self {
        self.items.push(MenuItem::Action {
            id,
            label: label.into(),
            enabled: true,
        });
        self
    }

    pub fn check(
        mut self,
        id: MenuId,
        label: impl Into<String>,
        checked: bool,
        enabled: bool,
    ) -> Self {
        self.items.push(MenuItem::Check {
            id,
            label: label.into(),
            checked,
            enabled,
        });
        self
    }

    pub fn submenu(mut self, label: impl Into<String>, sub: Menu) -> Self {
        self.items.push(MenuItem::Submenu {
            label: label.into(),
            items: sub.items,
        });
        self
    }

    pub fn separator(mut self) -> Self {
        self.items.push(MenuItem::Separator);
        self
    }
}
