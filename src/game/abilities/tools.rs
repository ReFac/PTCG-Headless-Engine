//! The first tool remains in the original observation field for compatibility.
//! Additional tools have stable public indices; moving a unit moves every tool.
use crate::game::*;

impl Unit {
    pub fn tools(&self) -> impl DoubleEndedIterator<Item = Id> + '_ {
        self.tool
            .into_iter()
            .chain(self.extra_tools.iter().copied())
    }
    pub(in crate::game) fn attach_tool(&mut self, id: Id) {
        if self.tool.is_none() {
            self.tool = Some(id)
        } else {
            self.extra_tools.push(id)
        }
    }
    pub(in crate::game) fn remove_tool(&mut self, i: usize) -> Id {
        if i > 0 {
            return self.extra_tools.remove(i - 1);
        }
        let id = self.tool.take().unwrap();
        if !self.extra_tools.is_empty() {
            self.tool = Some(self.extra_tools.remove(0))
        }
        id
    }
    pub(in crate::game) fn take_tools(&mut self) -> Vec<Id> {
        let mut ids = Vec::from_iter(self.tool.take());
        ids.append(&mut self.extra_tools);
        ids
    }
}

impl Game<'_> {
    pub(in crate::game) fn active_tools(
        &self,
        a: usize,
        i: usize,
    ) -> impl DoubleEndedIterator<Item = Tool> + '_ {
        let enabled = self.venue() != Some(Stadium::Tower);
        self.seats[a].field[i]
            .tools()
            .filter_map(move |id| match self.catalog.cards[id].kind {
                Kind::Tool(t) if enabled => Some(t),
                _ => None,
            })
    }
    pub(in crate::game) fn tool_count(&self, a: usize, i: usize, t: Tool) -> usize {
        self.active_tools(a, i).filter(|&item| item == t).count()
    }
    pub(in crate::game) fn has_tool(&self, a: usize, i: usize, t: Tool) -> bool {
        self.active_tools(a, i).any(|item| item == t)
    }
    fn tool_limit(&self, a: usize, i: usize) -> usize {
        let name = &self.catalog.cards[self.seats[a].field[i].top()].name;
        if self.link(a, i) == Some(Link::ToolRack) {
            4
        } else if (name.contains("Rotom") || name.contains("洛托姆"))
            && self.has_link(a, Link::MultiAdapter)
        {
            2
        } else {
            1
        }
    }
    pub(in crate::game) fn can_equip(&self, a: usize, i: usize) -> bool {
        let u = &self.seats[a].field[i];
        u.tool.is_none() || u.tools().count() < self.tool_limit(a, i)
    }
    /// When the ability is lost the holder chooses which one to keep.
    pub(in crate::game) fn trim_tools(&mut self) -> bool {
        for a in [self.current(), 1 - self.current()] {
            for (i, u) in self.seats[a].field.iter().enumerate() {
                if !u.extra_tools.is_empty() && u.tools().count() > self.tool_limit(a, i) {
                    self.actor = a;
                    self.defer(Pending::Ability(Link::ToolRack, i + 1));
                    return true;
                }
            }
        }
        false
    }
    pub(in crate::game) fn rack_choices(&self, n: usize) -> Vec<Action> {
        let a = self.actor;
        if n == 0 {
            return self
                .machine_options()
                .iter()
                .enumerate()
                .map(|(index, _)| Action::Resolve { slot: 0, index })
                .collect();
        }
        let slot = n - 1;
        let mut seen = std::collections::BTreeSet::new();
        self.seats[a].field[slot]
            .tools()
            .enumerate()
            .filter(|(_, id)| seen.insert(*id))
            .map(|(index, _)| Action::Resolve { slot, index })
            .collect()
    }
    pub(in crate::game) fn resolve_rack(&mut self, n: usize, slot: usize, index: usize) {
        if n == 0 {
            let t = self.machine_options()[index];
            return self.execute_machine(t);
        }
        let p = &mut self.seats[self.actor];
        let u = &mut p.field[slot];
        let keep = u.remove_tool(index);
        p.discard.extend(u.take_tools());
        u.tool = Some(keep);
        self.actor = self.current();
        self.after_replacement();
    }
}
