//! Tab groups: a named, coloured run of neighbouring tabs that can be collapsed, ungrouped (the
//! tabs stay) or deleted (its tabs close). They work as on Windows.

use std::rc::Rc;

use serde_json::{json, Value};

use crate::menus::{item, item_x, sep};
use crate::window::{Tab, Window};

pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: &'static str,
    pub folded: bool,
}

/// Name in menus, and the colour itself.
const COLORS: [(&str, &str); 8] = [
    ("Blue", "#3b82f6"),
    ("Purple", "#8b5cf6"),
    ("Pink", "#ec4899"),
    ("Red", "#ef4444"),
    ("Orange", "#ea7a0c"),
    ("Green", "#16a34a"),
    ("Teal", "#0e9aa7"),
    ("Grey", "#64748b"),
];

fn colour_name(value: &str) -> &'static str {
    COLORS.iter().find(|c| c.1 == value).unwrap_or(&COLORS[0]).0
}

fn label(group: &Group) -> String {
    if group.name.is_empty() {
        format!("{} group", colour_name(group.color))
    } else {
        group.name.clone()
    }
}

/// The order that puts each group's tabs side by side, where its first one is. `of` is the group of
/// every tab, 0 for none.
fn gathered(of: &[u32]) -> Vec<usize> {
    let mut order = Vec::with_capacity(of.len());
    for (i, &g) in of.iter().enumerate() {
        if g == 0 {
            order.push(i);
        } else if !of[..i].contains(&g) {
            order.extend((i..of.len()).filter(|&j| of[j] == g));
        }
    }
    order
}

impl Window {
    /// Keeps the strip in order: pinned tabs are in no group, a group's tabs sit together, and a
    /// group with no tabs is gone.
    pub fn tidy_groups(&self) {
        let mut groups = self.groups.borrow_mut();
        let mut tabs = self.tabs.borrow_mut();
        for tab in tabs.iter() {
            if tab.pinned.get() || !groups.iter().any(|g| g.id == tab.group.get()) {
                tab.group.set(0);
            }
        }
        let order = gathered(&tabs.iter().map(|t| t.group.get()).collect::<Vec<_>>());
        let sorted: Vec<Rc<Tab>> = order.into_iter().map(|i| tabs[i].clone()).collect();
        *tabs = sorted;
        groups.retain(|g| tabs.iter().any(|t| t.group.get() == g.id));
    }

    fn members(&self, group: u32) -> Vec<u32> {
        self.tabs.borrow().iter().filter(|t| group != 0 && t.group.get() == group).map(|t| t.id).collect()
    }

    pub fn new_group(self: &Rc<Self>, tab: u32) {
        let Some(tab) = self.tab(tab).filter(|t| !t.pinned.get()) else { return };
        let id = self.browser.next_tab.get();
        self.browser.next_tab.set(id + 1);
        {
            let mut groups = self.groups.borrow_mut();
            // The first colour no other group has.
            let free = COLORS.iter().find(|c| !groups.iter().any(|g| g.color == c.1));
            let color = free.unwrap_or(&COLORS[id as usize % COLORS.len()]).1;
            groups.push(Group { id, name: String::new(), color, folded: false });
        }
        tab.group.set(id);
        self.tidy_groups();
        self.push_state();
        // A new group asks for its name; Esc leaves it unnamed.
        self.name_group(id);
    }

    /// Puts a tab at the end of a group, or with 0 takes it out, just after the group it leaves.
    pub fn set_group(&self, tab: u32, group: u32) {
        {
            let mut tabs = self.tabs.borrow_mut();
            let Some(i) = tabs.iter().position(|t| t.id == tab) else { return };
            let moved = tabs.remove(i);
            let beside = if group != 0 { group } else { moved.group.get() };
            let at = tabs.iter().rposition(|t| beside != 0 && t.group.get() == beside).map_or(i, |p| p + 1);
            moved.group.set(group);
            let at = at.min(tabs.len());
            tabs.insert(at, moved);
        }
        if let Some(g) = self.groups.borrow_mut().iter_mut().find(|g| g.id == group) {
            g.folded = false;
        }
        self.tidy_groups();
        self.push_state();
    }

    /// A tab dragged along the strip: before which tab it now is (0 for the end) and in which group.
    pub fn drop_tab(&self, tab: u32, before: u32, group: u32) {
        {
            let mut tabs = self.tabs.borrow_mut();
            let Some(i) = tabs.iter().position(|t| t.id == tab) else { return };
            let moved = tabs.remove(i);
            moved.group.set(if moved.pinned.get() { 0 } else { group });
            let pinned = tabs.iter().filter(|t| t.pinned.get()).count();
            let at = tabs.iter().position(|t| t.id == before).unwrap_or(tabs.len());
            let at = if moved.pinned.get() { at.min(pinned) } else { at.max(pinned) };
            tabs.insert(at, moved);
        }
        self.tidy_groups();
        self.push_state();
    }

    /// Collapses or opens a group.
    pub fn fold_group(self: &Rc<Self>, group: u32) {
        let folded = {
            let mut groups = self.groups.borrow_mut();
            let Some(g) = groups.iter_mut().find(|g| g.id == group) else { return };
            g.folded = !g.folded;
            g.folded
        };
        // The page in front cannot be hidden inside a collapsed group: go to a neighbour.
        if folded && self.current().is_some_and(|t| t.group.get() == group) {
            let next = {
                let tabs = self.tabs.borrow();
                let groups = self.groups.borrow();
                let shown = |t: &Rc<Tab>| t.group.get() != group && !groups.iter().any(|g| g.id == t.group.get() && g.folded);
                let end = tabs.iter().rposition(|t| t.group.get() == group).unwrap_or(0);
                tabs[end..].iter().find(|t| shown(t)).or_else(|| tabs[..end].iter().rev().find(|t| shown(t))).map(|t| t.id)
            };
            match next {
                Some(id) => self.select(id),
                None => {
                    self.new_tab(None);
                }
            }
        }
        self.push_state();
    }

    pub fn name_group(self: &Rc<Self>, group: u32) {
        let name = self.groups.borrow().iter().find(|g| g.id == group).map(|g| g.name.clone());
        let Some(name) = name else { return };
        self.show_prompt(json!({"group": group, "title": name}), 180);
    }

    pub fn rename_group(&self, group: u32, name: &str) {
        if let Some(g) = self.groups.borrow_mut().iter_mut().find(|g| g.id == group) {
            g.name = name.trim().chars().take(40).collect();
        }
        self.push_state();
    }

    /// What the tab strip draws.
    pub fn groups_json(&self) -> Value {
        self.groups
            .borrow()
            .iter()
            .map(|g| json!({"id": g.id, "name": g.name, "color": g.color, "folded": g.folded, "count": self.members(g.id).len()}))
            .filter(|g| g["count"] != 0)
            .collect()
    }

    /// The group lines of a tab's right-click menu.
    pub fn group_items(&self, tab: &Tab) -> Vec<Value> {
        let mut items = vec![item_x("grp-new", &tab.id.to_string(), "Add tab to new group", "", false, tab.pinned.get())];
        let others: Vec<Value> = self
            .groups
            .borrow()
            .iter()
            .filter(|g| g.id != tab.group.get() && !self.members(g.id).is_empty())
            .map(|g| item("grp-add", &format!("{}:{}", tab.id, g.id), &label(g), ""))
            .collect();
        if !others.is_empty() && !tab.pinned.get() {
            items.push(json!({"label": "Add tab to group", "sub": others}));
        }
        if tab.group.get() != 0 {
            items.push(item("grp-leave", &tab.id.to_string(), "Remove from group", ""));
        }
        items
    }

    /// Right-click on a group's label.
    pub fn group_menu(self: &Rc<Self>, group: u32, x: f64, y: f64) {
        let count = self.members(group).len();
        let items = {
            let groups = self.groups.borrow();
            let Some(g) = groups.iter().find(|g| g.id == group) else { return };
            let id = group.to_string();
            let colours: Vec<Value> = COLORS.iter().map(|c| json!({"act": "grp-color", "arg": format!("{id}:{}", c.0), "label": c.0, "check": g.color == c.1})).collect();
            let delete = if count == 1 { "Delete group (closes 1 tab)".to_string() } else { format!("Delete group (closes {count} tabs)") };
            vec![
                json!({"head": label(g)}),
                item("grp-tab", &id, "New tab in group", ""),
                item("grp-rename", &id, "Rename group...", ""),
                json!({"label": "Colour", "sub": colours}),
                item("grp-fold", &id, if g.folded { "Expand group" } else { "Collapse group" }, ""),
                sep(),
                item("grp-ungroup", &id, "Ungroup tabs", ""),
                item_x("grp-delete", &id, &delete, "", true, false),
            ]
        };
        self.show_menu(items, x, y);
    }

    pub fn group_action(self: &Rc<Self>, act: &str, arg: &str) {
        let (first, rest) = arg.split_once(':').unwrap_or((arg, ""));
        let id = first.parse::<u32>().unwrap_or(0);
        match act {
            "grp-new" => self.new_group(id),
            "grp-add" => self.set_group(id, rest.parse().unwrap_or(0)),
            "grp-leave" => self.set_group(id, 0),
            "grp-tab" => {
                if let Some(tab) = self.new_tab(None) {
                    self.set_group(tab.id, id);
                }
            }
            "grp-rename" => self.name_group(id),
            "grp-color" => {
                if let (Some(g), Some(colour)) = (self.groups.borrow_mut().iter_mut().find(|g| g.id == id), COLORS.iter().find(|c| c.0 == rest)) {
                    g.color = colour.1;
                }
                self.push_state();
            }
            "grp-fold" => self.fold_group(id),
            "grp-ungroup" => {
                self.groups.borrow_mut().retain(|g| g.id != id);
                self.tidy_groups();
                self.push_state();
            }
            "grp-delete" => {
                let ids = self.members(id);
                // Deleting the last group must not close the window.
                if ids.len() == self.tabs.borrow().len() {
                    self.new_tab(None);
                }
                for tab in ids {
                    self.close_tab(tab);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_groups_tabs_are_kept_side_by_side() {
        assert_eq!(gathered(&[0, 1, 1, 0, 2]), vec![0, 1, 2, 3, 4]);
        assert_eq!(gathered(&[1, 0, 1, 2, 1]), vec![0, 2, 4, 1, 3]);
        assert_eq!(gathered(&[]), Vec::<usize>::new());
    }
}
