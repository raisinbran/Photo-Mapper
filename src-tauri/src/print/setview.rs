//! What a sheet set remembers besides its areas: the filters, the map, the title and what is added
//! to every page. The window sends it whole; every field is typed and bounded.

use super::{Corner, Places};
use serde::{Deserialize, Serialize};

/// Longest stored form, in bytes. Far above what the fields' own limits reach in real use.
pub const MAX_VIEW_BYTES: usize = 16 * 1024;
const MAX_TEXT: usize = 500;
const MAX_TAGS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetView {
    pub title: String,
    /// The id of the map shown, as the window names it.
    pub basemap: String,
    /// Whether that map prints under the pages.
    pub imagery: bool,
    pub filters: SavedFilters,
    pub items: SavedItems,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Undated {
    Hide,
    Include,
    Only,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// The photo filters. The project filter is the set's own project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedFilters {
    pub camera: String,
    pub from: String,
    pub to: String,
    pub undated: Undated,
    pub tags: Vec<i64>,
    pub search: String,
    pub area: Option<Bounds>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SavedLogo {
    Off,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedItems {
    pub count: bool,
    pub date_range: bool,
    pub print_date: bool,
    pub revised: String,
    pub caption: String,
    pub corner: Corner,
    pub logo: SavedLogo,
    pub places: Places,
    /// Sets saved before pictures existed show them, as a new set does.
    #[serde(default = "yes")]
    pub pictures: bool,
}

fn yes() -> bool {
    true
}

impl SetView {
    /// The stored form, or why it can't be kept.
    pub fn to_stored(&self) -> Option<String> {
        let texts = [
            &self.title,
            &self.basemap,
            &self.filters.camera,
            &self.filters.from,
            &self.filters.to,
            &self.filters.search,
            &self.items.revised,
            &self.items.caption,
        ];
        let area_ok = self.filters.area.is_none_or(|a| {
            [a.west, a.south, a.east, a.north]
                .iter()
                .all(|v| v.is_finite())
        });
        if texts.iter().any(|t| t.chars().count() > MAX_TEXT)
            || self.filters.tags.len() > MAX_TAGS
            || !area_ok
        {
            return None;
        }
        serde_json::to_string(self)
            .ok()
            .filter(|s| s.len() <= MAX_VIEW_BYTES)
    }

    pub fn from_stored(s: &str) -> Option<SetView> {
        let view: SetView = serde_json::from_str(s).ok()?;
        view.to_stored().map(|_| view)
    }
}
