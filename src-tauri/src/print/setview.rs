//! What a sheet set remembers besides its areas: the filters, the map, the title and what is added
//! to every page. The window sends it whole; every field is typed and bounded.

use super::highlights::{HighlightStyle, MapSide, MAX_HIGHLIGHTS};
use super::logo::MAX_LOGOS;
use super::{Corner, HighlightSpot, LogoSize, Places};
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
    /// The line under the map.
    pub caption: String,
    /// The box of notes on the map and its corner. A set saved before there were notes has none
    /// here, and its `caption` was that box.
    #[serde(default)]
    pub notes: Option<String>,
    pub corner: Corner,
    /// The single logo of a set saved before there could be several.
    #[serde(default, skip_serializing)]
    pub logo: Option<SavedLogo>,
    /// Where each kept logo goes, in their order.
    #[serde(default)]
    pub logos: Vec<SavedLogo>,
    #[serde(default)]
    pub logo_size: LogoSize,
    pub places: Places,
    /// Sets saved before pictures existed show them, as a new set does.
    #[serde(default = "yes")]
    pub pictures: bool,
    /// Sets saved before photo pages existed have none.
    #[serde(default)]
    pub photo_pages: bool,
    /// How highlighted photos show.
    #[serde(default)]
    pub highlight_style: HighlightStyle,
    #[serde(default)]
    pub highlight_side: MapSide,
    /// Sets saved before highlights keep clear of drawings, as a new one does.
    #[serde(default = "yes")]
    pub keep_clear: bool,
    /// The starred photos, and the style and place the person gave to single ones.
    #[serde(default)]
    pub highlights: Vec<i64>,
    #[serde(default)]
    pub highlight_spots: Vec<HighlightSpot>,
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
        let notes_ok = self
            .items
            .notes
            .as_ref()
            .is_none_or(|n| n.chars().count() <= MAX_TEXT);
        let area_ok = self.filters.area.is_none_or(|a| {
            [a.west, a.south, a.east, a.north]
                .iter()
                .all(|v| v.is_finite())
        });
        if texts.iter().any(|t| t.chars().count() > MAX_TEXT)
            || self.filters.tags.len() > MAX_TAGS
            || !area_ok
            || !notes_ok
            || self.items.logos.len() > MAX_LOGOS
            || self.items.highlights.len() > MAX_HIGHLIGHTS
            || self.items.highlight_spots.len() > MAX_HIGHLIGHTS
            || self
                .items
                .highlight_spots
                .iter()
                .any(|s| s.at.is_some_and(|a| a.iter().any(|v| !v.is_finite())))
        {
            return None;
        }
        serde_json::to_string(self)
            .ok()
            .filter(|s| s.len() <= MAX_VIEW_BYTES)
    }

    pub fn from_stored(s: &str) -> Option<SetView> {
        let mut view: SetView = serde_json::from_str(s).ok()?;
        let items = &mut view.items;
        if items.notes.is_none() {
            items.notes = Some(std::mem::take(&mut items.caption));
        }
        if let Some(logo) = items.logo.take() {
            if items.logos.is_empty() {
                items.logos.push(logo);
            }
        }
        view.to_stored().map(|_| view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_saved_before_notes_and_several_logos_keeps_them() {
        let old = r#"{"title":"North","basemap":"usgs","imagery":true,
            "filters":{"camera":"","from":"","to":"","undated":"hide","tags":[],"search":"","area":null},
            "items":{"count":true,"dateRange":false,"printDate":false,"revised":"","caption":"Old box",
                     "corner":"topRight","logo":"left",
                     "places":{"count":"left","dateRange":"left","printed":"left","revised":"left"}}}"#;
        let items = SetView::from_stored(old).unwrap().items;
        assert_eq!(
            (items.notes.as_deref(), items.caption.as_str()),
            (Some("Old box"), "")
        );
        assert_eq!((items.logos, items.logo), (vec![SavedLogo::Left], None));
    }
}
