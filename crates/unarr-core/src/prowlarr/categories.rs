//! Newznab categories as Prowlarr builds them: the standard tree
//! (`NewznabStandardCategory`) and an indexer's mapping of its own
//! categories onto it (`IndexerCapabilitiesCategories`).

use ring::digest::{digest, SHA1_FOR_LEGACY_USE_ONLY};
use serde::{Deserialize, Serialize};

/// A category (`IndexerCategory`), as the API writes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexerCategory {
    pub id: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "null_as_empty")]
    pub sub_categories: Vec<IndexerCategory>,
}

fn null_as_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<IndexerCategory>, D::Error> {
    Ok(Option::<Vec<IndexerCategory>>::deserialize(d)?.unwrap_or_default())
}

impl IndexerCategory {
    pub fn new(id: i32, name: &str) -> IndexerCategory {
        IndexerCategory {
            id,
            name: Some(name.to_string()),
            description: None,
            sub_categories: Vec::new(),
        }
    }

    fn copy_without_sub_categories(&self) -> IndexerCategory {
        IndexerCategory {
            id: self.id,
            name: self.name.clone(),
            description: None,
            sub_categories: Vec::new(),
        }
    }

    /// `Contains`: this category or one of its subcategories, by id.
    fn contains(&self, id: i32) -> bool {
        self.id == id || self.sub_categories.iter().any(|c| c.id == id)
    }
}

/// The standard categories, in `NewznabStandardCategory.AllCats` order:
/// id, name, and the parent's id (none for a parent).
const STANDARD: &[(i32, &str, Option<i32>)] = &[
    (1000, "Console", None),
    (1010, "Console/NDS", Some(1000)),
    (1020, "Console/PSP", Some(1000)),
    (1030, "Console/Wii", Some(1000)),
    (1040, "Console/XBox", Some(1000)),
    (1050, "Console/XBox 360", Some(1000)),
    (1060, "Console/Wiiware", Some(1000)),
    (1070, "Console/XBox 360 DLC", Some(1000)),
    (1080, "Console/PS3", Some(1000)),
    (1090, "Console/Other", Some(1000)),
    (1110, "Console/3DS", Some(1000)),
    (1120, "Console/PS Vita", Some(1000)),
    (1130, "Console/WiiU", Some(1000)),
    (1140, "Console/XBox One", Some(1000)),
    (1180, "Console/PS4", Some(1000)),
    (2000, "Movies", None),
    (2010, "Movies/Foreign", Some(2000)),
    (2020, "Movies/Other", Some(2000)),
    (2030, "Movies/SD", Some(2000)),
    (2040, "Movies/HD", Some(2000)),
    (2045, "Movies/UHD", Some(2000)),
    (2050, "Movies/BluRay", Some(2000)),
    (2060, "Movies/3D", Some(2000)),
    (2070, "Movies/DVD", Some(2000)),
    (2080, "Movies/WEB-DL", Some(2000)),
    (2090, "Movies/x265", Some(2000)),
    (3000, "Audio", None),
    (3010, "Audio/MP3", Some(3000)),
    (3020, "Audio/Video", Some(3000)),
    (3030, "Audio/Audiobook", Some(3000)),
    (3040, "Audio/Lossless", Some(3000)),
    (3050, "Audio/Other", Some(3000)),
    (3060, "Audio/Foreign", Some(3000)),
    (4000, "PC", None),
    (4010, "PC/0day", Some(4000)),
    (4020, "PC/ISO", Some(4000)),
    (4030, "PC/Mac", Some(4000)),
    (4040, "PC/Mobile-Other", Some(4000)),
    (4050, "PC/Games", Some(4000)),
    (4060, "PC/Mobile-iOS", Some(4000)),
    (4070, "PC/Mobile-Android", Some(4000)),
    (5000, "TV", None),
    (5010, "TV/WEB-DL", Some(5000)),
    (5020, "TV/Foreign", Some(5000)),
    (5030, "TV/SD", Some(5000)),
    (5040, "TV/HD", Some(5000)),
    (5045, "TV/UHD", Some(5000)),
    (5050, "TV/Other", Some(5000)),
    (5060, "TV/Sport", Some(5000)),
    (5070, "TV/Anime", Some(5000)),
    (5080, "TV/Documentary", Some(5000)),
    (5090, "TV/x265", Some(5000)),
    (6000, "XXX", None),
    (6010, "XXX/DVD", Some(6000)),
    (6020, "XXX/WMV", Some(6000)),
    (6030, "XXX/XviD", Some(6000)),
    (6040, "XXX/x264", Some(6000)),
    (6045, "XXX/UHD", Some(6000)),
    (6050, "XXX/Pack", Some(6000)),
    (6060, "XXX/ImageSet", Some(6000)),
    (6070, "XXX/Other", Some(6000)),
    (6080, "XXX/SD", Some(6000)),
    (6090, "XXX/WEB-DL", Some(6000)),
    (7000, "Books", None),
    (7010, "Books/Mags", Some(7000)),
    (7020, "Books/EBook", Some(7000)),
    (7030, "Books/Comics", Some(7000)),
    (7040, "Books/Technical", Some(7000)),
    (7050, "Books/Other", Some(7000)),
    (7060, "Books/Foreign", Some(7000)),
    (8000, "Other", None),
    (8010, "Other/Misc", Some(8000)),
    (8020, "Other/Hashed", Some(8000)),
    (0, "Other", None),
    (20, "Other/Hashed", Some(0)),
    (10, "Other/Misc", Some(0)),
];

/// The parents, in `NewznabStandardCategory.ParentCats` order.
const PARENTS: &[i32] = &[1000, 2000, 3000, 4000, 5000, 6000, 7000, 8000, 0];

/// `NewznabStandardCategory.GetCatByName`: the first standard category of
/// that exact name.
pub fn by_name(name: &str) -> Option<IndexerCategory> {
    STANDARD
        .iter()
        .find(|(_, n, _)| *n == name)
        .map(|(id, n, _)| IndexerCategory::new(*id, n))
}

/// The standard category with that id.
pub fn by_id(id: i32) -> Option<IndexerCategory> {
    STANDARD
        .iter()
        .find(|(i, _, _)| *i == id)
        .map(|(id, n, _)| IndexerCategory::new(*id, n))
}

fn is_parent(id: i32) -> bool {
    PARENTS.contains(&id)
}

/// The standard parent whose subcategories hold `id`.
fn standard_parent_of(id: i32) -> Option<i32> {
    PARENTS.iter().copied().find(|p| {
        STANDARD
            .iter()
            .any(|(i, _, parent)| *i == id && *parent == Some(*p))
    })
}

fn standard_parent(id: i32) -> IndexerCategory {
    by_id(id).unwrap_or_else(|| IndexerCategory::new(id, ""))
}

/// An indexer's categories (`IndexerCapabilitiesCategories`): the mapping
/// of its own categories and the tree of Newznab categories it builds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CapabilitiesCategories {
    /// Tracker category, its description, Newznab id.
    mappings: Vec<(String, Option<String>, i32)>,
    tree: Vec<IndexerCategory>,
}

impl CapabilitiesCategories {
    pub fn new() -> CapabilitiesCategories {
        CapabilitiesCategories::default()
    }

    /// `AddCategoryMapping`: map a tracker category onto a Newznab one; with
    /// a description, also add the tracker's own category, 100000 above its
    /// number (or above a hash of its text).
    pub fn add_mapping(&mut self, tracker: &str, category: &IndexerCategory, desc: Option<&str>) {
        self.mappings
            .push((tracker.to_string(), desc.map(str::to_string), category.id));
        self.add_to_tree(category);
        let Some(desc) = desc else {
            return;
        };
        let number = dotnet_int_parse(tracker).unwrap_or_else(|| {
            let hash = digest(&SHA1_FOR_LEGACY_USE_ONLY, tracker.as_bytes());
            let bytes = hash.as_ref();
            i32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
        });
        let custom = IndexerCategory::new(number.wrapping_add(100_000), desc);
        self.mappings
            .push((tracker.to_string(), Some(desc.to_string()), custom.id));
        self.add_to_tree(&custom);
    }

    /// `GetTorznabCategoryTree()`, unsorted: in the order the categories
    /// came.
    pub fn tree(&self) -> &[IndexerCategory] {
        &self.tree
    }

    pub fn into_tree(self) -> Vec<IndexerCategory> {
        self.tree
    }

    /// `AddTorznabCategoryTree`.
    fn add_to_tree(&mut self, category: &IndexerCategory) {
        if is_parent(category.id) {
            if !self.tree.iter().any(|c| c.id == category.id) {
                self.tree.push(category.copy_without_sub_categories());
            }
            return;
        }
        let parent = standard_parent_of(category.id).or_else(|| {
            // A custom category numbered like a standard one goes under
            // the parent of its thousand.
            (category.id > 1000 && category.id < 10000)
                .then(|| PARENTS.iter().copied().find(|p| p / 1000 == category.id / 1000))
                .flatten()
        });
        match parent {
            Some(parent) => {
                if let Some(node) = self.tree.iter_mut().find(|c| c.id == parent) {
                    if !node.contains(category.id) {
                        node.sub_categories.push(category.clone());
                    }
                } else {
                    let mut node = standard_parent(parent).copy_without_sub_categories();
                    node.sub_categories.push(category.clone());
                    self.tree.push(node);
                }
            }
            None => self.tree.push(category.clone()),
        }
    }
}

/// `int.TryParse` with the default style: optional surrounding white space
/// and sign, decimal digits, within `i32`.
fn dotnet_int_parse(s: &str) -> Option<i32> {
    let t = s.trim();
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<i32>().ok()
}

/// `NewznabStandardCategory.ParentCats`, each with its subcategories, as
/// `GET /indexer/categories` answers.
pub fn standard_tree() -> Vec<IndexerCategory> {
    PARENTS
        .iter()
        .map(|&parent| {
            let mut cat = standard_parent(parent);
            cat.sub_categories = STANDARD
                .iter()
                .filter(|(_, _, p)| *p == Some(parent))
                .map(|(id, name, _)| IndexerCategory::new(*id, name))
                .collect();
            // The table lists `Other/Hashed` before `Other/Misc` under the
            // parent 0, for `GetCatByName`; the tree has them by id.
            cat.sub_categories.sort_by_key(|c| c.id);
            cat
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_categories_sit_100000_above_the_trackers() {
        let mut cats = CapabilitiesCategories::new();
        cats.add_mapping("100", &by_name("Audio").unwrap(), Some("Audio"));
        cats.add_mapping("102", &by_name("Audio/Audiobook").unwrap(), Some("Audio Books"));
        let ids: Vec<i32> = cats.tree().iter().map(|c| c.id).collect();
        assert_eq!(ids, [3000, 100100, 100102]);
        assert_eq!(cats.tree()[0].sub_categories[0].id, 3030);
    }

    #[test]
    fn a_text_tracker_category_is_numbered_by_its_hash() {
        let mut cats = CapabilitiesCategories::new();
        cats.add_mapping("movies", &by_name("Movies").unwrap(), Some("Movies"));
        let id = cats.tree()[1].id;
        assert!((100_000..165_536).contains(&id));
    }
}
