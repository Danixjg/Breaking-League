//! Champions & items library: every champion and every Summoner's Rift shop item,
//! grouped and ordered for display. Search/filters are applied in the UI.

use crate::vm::Role;
use champions::{Champions, Item};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Display groups, in the order the library shows them.
#[derive(
    Serialize, Deserialize, specta::Type, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum ItemGroup {
    Finished,
    Boots,
    Component,
    Starter,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct LibraryChampion {
    pub id: String,
    pub name: String,
    /// Data Dragon classes ("Fighter", "Mage", …).
    pub tags: Vec<String>,
    /// Roles seen in pro play (from the draft model); empty until it is loaded.
    pub roles: Vec<Role>,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct LibraryItem {
    pub id: String,
    pub name: String,
    pub gold: u32,
    pub group: ItemGroup,
}

#[derive(Serialize, Deserialize, specta::Type, Clone, Debug, PartialEq)]
pub struct Library {
    pub version: String,
    pub champions: Vec<LibraryChampion>,
    pub items: Vec<LibraryItem>,
    /// Every champion class, sorted, for the filter.
    pub tags: Vec<String>,
    /// True when `roles` are filled (the role filter is shown only then).
    pub has_roles: bool,
}

pub fn item_group(item: &Item) -> ItemGroup {
    if item.tags.iter().any(|t| t == "Boots") {
        ItemGroup::Boots
    } else if item.is_completed {
        ItemGroup::Finished
    } else if !item.into.is_empty() {
        ItemGroup::Component
    } else {
        ItemGroup::Starter
    }
}

/// `roles` maps champion id → roles it is played in (pass an empty map if unknown).
pub fn library(base: &Champions, roles: &BTreeMap<String, Vec<Role>>) -> Library {
    let champions: Vec<LibraryChampion> = base
        .all()
        .map(|c| LibraryChampion {
            id: c.id.0.clone(),
            name: c.name.clone(),
            tags: c.tags.clone(),
            roles: roles.get(&c.id.0).cloned().unwrap_or_default(),
        })
        .collect();
    let mut tags: Vec<String> = champions.iter().flat_map(|c| c.tags.clone()).collect();
    tags.sort();
    tags.dedup();

    let mut items: Vec<LibraryItem> = base
        .rift_items()
        .map(|i| LibraryItem {
            id: i.id.0.to_string(),
            name: i.name.clone(),
            gold: i.gold_total,
            group: item_group(i),
        })
        .collect();
    // Group order, then most expensive first (how the shop lists them), then name.
    items.sort_by(|a, b| {
        (a.group, std::cmp::Reverse(a.gold), &a.name).cmp(&(
            b.group,
            std::cmp::Reverse(b.gold),
            &b.name,
        ))
    });

    Library {
        version: base.version().to_string(),
        has_roles: champions.iter().any(|c| !c.roles.is_empty()),
        champions,
        items,
        tags,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn lib() -> Library {
        library(&Champions::load_bundled().unwrap(), &BTreeMap::new())
    }

    fn item<'a>(l: &'a Library, name: &str) -> &'a LibraryItem {
        l.items.iter().find(|i| i.name == name).unwrap()
    }

    #[test]
    fn lists_every_champion_by_name_and_every_rift_item_once() {
        let l = lib();
        assert_eq!(l.champions.len(), 173);
        assert_eq!(l.items.len(), 221);
        let names: Vec<&str> = l.champions.iter().map(|c| c.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        let mut ids: Vec<&str> = l.items.iter().map(|i| i.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 221);
    }

    #[test]
    fn groups_items_finished_boots_components_starters() {
        let l = lib();
        assert_eq!(item(&l, "Thornmail").group, ItemGroup::Finished);
        assert_eq!(item(&l, "Plated Steelcaps").group, ItemGroup::Boots);
        assert_eq!(item(&l, "Boots").group, ItemGroup::Boots);
        assert_eq!(item(&l, "Bramble Vest").group, ItemGroup::Component);
        assert_eq!(item(&l, "Long Sword").group, ItemGroup::Component);
        assert_eq!(item(&l, "Doran's Blade").group, ItemGroup::Starter);
        assert_eq!(item(&l, "Health Potion").group, ItemGroup::Starter);
    }

    #[test]
    fn finished_items_come_first_and_groups_are_contiguous() {
        let l = lib();
        assert_eq!(l.items[0].group, ItemGroup::Finished);
        let groups: Vec<ItemGroup> = l.items.iter().map(|i| i.group).collect();
        let mut sorted = groups.clone();
        sorted.sort();
        assert_eq!(groups, sorted);
        // Within a group, most expensive first.
        let finished: Vec<u32> = l
            .items
            .iter()
            .filter(|i| i.group == ItemGroup::Finished)
            .map(|i| i.gold)
            .collect();
        assert!(finished.windows(2).all(|w| w[0] >= w[1]));
        assert!(item(&l, "Thornmail").gold > 0);
    }

    #[test]
    fn class_tags_are_listed_and_roles_come_from_the_model() {
        let l = lib();
        assert!(l.tags.contains(&"Mage".to_string()));
        assert!(!l.has_roles);
        let roles = BTreeMap::from([("Ahri".to_string(), vec![Role::Mid])]);
        let l = library(&Champions::load_bundled().unwrap(), &roles);
        assert!(l.has_roles);
        let ahri = l.champions.iter().find(|c| c.id == "Ahri").unwrap();
        assert_eq!(ahri.roles, vec![Role::Mid]);
    }
}
