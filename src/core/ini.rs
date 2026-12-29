use serde::{Deserialize, Serialize};

use crate::core::{model::Project, registry};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IniDocument {
    pub sections: Vec<IniSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IniSection {
    pub name: String,
    pub entries: Vec<IniEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IniEntry {
    pub key: String,
    pub value: String,
}

impl IniDocument {
    pub fn parse(text: &str) -> Self {
        let mut document = Self::default();
        let mut current_section: Option<usize> = None;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                document.sections.push(IniSection {
                    name: name.trim().to_owned(),
                    entries: Vec::new(),
                });
                current_section = Some(document.sections.len() - 1);
                continue;
            }
            let Some(section) = current_section.and_then(|index| document.sections.get_mut(index))
            else {
                continue;
            };
            if let Some((key, value)) = line.split_once(':') {
                section.entries.push(IniEntry {
                    key: key.trim().to_owned(),
                    value: strip_inline_comment(value).trim().to_owned(),
                });
            }
        }
        document
    }

    pub fn section(&self, name: &str) -> Option<&IniSection> {
        self.sections
            .iter()
            .find(|section| section.name.eq_ignore_ascii_case(name))
    }

    pub fn section_mut(&mut self, name: &str) -> &mut IniSection {
        if let Some(index) = self
            .sections
            .iter()
            .position(|section| section.name.eq_ignore_ascii_case(name))
        {
            return &mut self.sections[index];
        }
        self.sections.push(IniSection {
            name: name.to_owned(),
            entries: Vec::new(),
        });
        let index = self.sections.len() - 1;
        &mut self.sections[index]
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section)?
            .entries
            .iter()
            .find(|entry| entry.key.eq_ignore_ascii_case(key))
            .map(|entry| entry.value.as_str())
    }

    pub fn set(&mut self, section: &str, key: &str, value: impl Into<String>) {
        let value = value.into();
        let section = self.section_mut(section);
        if let Some(entry) = section
            .entries
            .iter_mut()
            .find(|entry| entry.key.eq_ignore_ascii_case(key))
        {
            entry.value = value;
        } else {
            section.entries.push(IniEntry {
                key: key.to_owned(),
                value,
            });
        }
    }

    pub fn remove_where(&mut self, section_name: &str, mut predicate: impl FnMut(&str) -> bool) {
        if let Some(section) = self
            .sections
            .iter_mut()
            .find(|section| section.name.eq_ignore_ascii_case(section_name))
        {
            section.entries.retain(|entry| !predicate(&entry.key));
        }
    }

    pub fn to_ini_string(&self) -> String {
        let mut output = String::new();
        for (index, section) in self.sections.iter().enumerate() {
            if index > 0 {
                output.push('\n');
            }
            output.push('[');
            output.push_str(&section.name);
            output.push_str("]\n");
            for entry in &section.entries {
                output.push_str(&entry.key);
                output.push_str(": ");
                output.push_str(&entry.value);
                output.push('\n');
            }
        }
        output
    }
}

fn strip_inline_comment(value: &str) -> &str {
    for (index, character) in value.char_indices() {
        if character == '/' && value[index..].starts_with("//") {
            let preceding = value[..index].chars().next_back();
            if preceding.is_some_and(char::is_whitespace) {
                return &value[..index];
            }
        }
    }
    value
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkinIni {
    pub name: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub cursor_expand: Option<bool>,
    pub cursor_rotate: Option<bool>,
    pub cursor_trail_rotate: Option<bool>,
    pub slider_ball_flip: Option<bool>,
    pub slider_ball_frames: Option<u32>,
    pub hit_circle_prefix: Option<String>,
    pub hit_circle_overlap: Option<i32>,
    pub combo_colours: Vec<[u8; 3]>,
    pub document: IniDocument,
}

impl SkinIni {
    pub fn parse(text: &str) -> Self {
        let document = IniDocument::parse(text);
        let get = |key: &str| document.get("General", key).map(str::to_owned);
        let font = |key: &str| {
            document
                .get("Fonts", key)
                .or_else(|| document.get("General", key))
                .map(str::to_owned)
        };
        let combo_colours = document
            .section("Colours")
            .map(|section| {
                let mut colours: Vec<(u32, [u8; 3])> = section
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        let index = entry.key.strip_prefix("Combo")?.parse::<u32>().ok()?;
                        parse_colour(&entry.value).map(|colour| (index, colour))
                    })
                    .collect();
                colours.sort_by_key(|(index, _)| *index);
                colours.into_iter().map(|(_, colour)| colour).collect()
            })
            .unwrap_or_default();

        Self {
            name: non_empty(get("Name")),
            author: non_empty(get("Author")),
            version: non_empty(get("Version")),
            cursor_expand: get("CursorExpand").and_then(|value| parse_bool(&value)),
            cursor_rotate: get("CursorRotate").and_then(|value| parse_bool(&value)),
            cursor_trail_rotate: get("CursorTrailRotate").and_then(|value| parse_bool(&value)),
            slider_ball_flip: get("SliderBallFlip").and_then(|value| parse_bool(&value)),
            slider_ball_frames: get("SliderBallFrames").and_then(|value| value.parse().ok()),
            hit_circle_prefix: non_empty(font("HitCirclePrefix")),
            hit_circle_overlap: font("HitCircleOverlap").and_then(|value| value.parse().ok()),
            combo_colours,
            document,
        }
    }

    pub fn slider_border(&self) -> Option<[u8; 3]> {
        self.document
            .get("Colours", "SliderBorder")
            .and_then(parse_colour)
    }

    pub fn slider_track_override(&self) -> Option<[u8; 3]> {
        self.document
            .get("Colours", "SliderTrackOverride")
            .and_then(parse_colour)
    }

    pub fn hit_circle_overlay_above_number(&self) -> bool {
        self.document
            .get("General", "HitCircleOverlayAboveNumber")
            .and_then(parse_bool)
            .unwrap_or(true)
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

fn parse_colour(value: &str) -> Option<[u8; 3]> {
    let components: Vec<u8> = value
        .split(',')
        .map(str::trim)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    (components.len() >= 3).then(|| [components[0], components[1], components[2]])
}

pub fn build_merged_ini(project: &Project) -> Option<String> {
    let general = project
        .selections
        .get(registry::INI_GENERAL)
        .and_then(|id| project.source(*id))
        .and_then(|source| source.ini.as_ref());
    let colours = project
        .selections
        .get(registry::INI_COLOURS)
        .and_then(|id| project.source(*id))
        .and_then(|source| source.ini.as_ref());
    let hit_circle = project
        .selections
        .get(registry::INI_HIT_CIRCLE)
        .and_then(|id| project.source(*id))
        .and_then(|source| source.ini.as_ref());

    if general.is_none() && colours.is_none() && hit_circle.is_none() {
        return None;
    }

    let mut document = general.map(|ini| ini.document.clone()).unwrap_or_default();

    if let Some(colours) = colours {
        document.remove_where("Colours", |key| {
            key.get(..5)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Combo"))
        });
        if let Some(section) = colours.document.section("Colours") {
            for entry in &section.entries {
                if entry
                    .key
                    .get(..5)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Combo"))
                {
                    document.set("Colours", &entry.key, &entry.value);
                }
            }
        }
    }

    if let Some(hit_circle) = hit_circle {
        for key in ["HitCirclePrefix", "HitCircleOverlap"] {
            if let Some(value) = hit_circle
                .document
                .get("Fonts", key)
                .or_else(|| hit_circle.document.get("General", key))
            {
                document.set("Fonts", key, value);
                document.remove_where("General", |entry| entry.eq_ignore_ascii_case(key));
            }
        }
    }

    document.set("General", "Name", &project.result_name);
    if document.get("General", "Version").is_none() {
        document.set("General", "Version", "latest");
    }
    Some(document.to_ini_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_general_colours_and_comments() {
        let ini = SkinIni::parse(
            "[General]\nName: Test skin\nAuthor: Example // comment\nCursorExpand: 1\nHitCirclePrefix: score\nHitCircleOverlap: -2\n\n[Colours]\nCombo2: 20, 30, 40\nCombo1: 255,128,0\n",
        );
        assert_eq!(ini.name.as_deref(), Some("Test skin"));
        assert_eq!(ini.author.as_deref(), Some("Example"));
        assert_eq!(ini.cursor_expand, Some(true));
        assert_eq!(ini.hit_circle_prefix.as_deref(), Some("score"));
        assert_eq!(ini.hit_circle_overlap, Some(-2));
        assert_eq!(ini.combo_colours, vec![[255, 128, 0], [20, 30, 40]]);
    }

    #[test]
    fn parses_hitcircle_fonts_from_fonts_section() {
        let ini = SkinIni::parse(
            "[General]\nName: Fonts skin\n\n[Fonts]\nHitCirclePrefix: default\nHitCircleOverlap: 14\n",
        );
        assert_eq!(ini.hit_circle_prefix.as_deref(), Some("default"));
        assert_eq!(ini.hit_circle_overlap, Some(14));
    }

    #[test]
    fn preserves_urls_in_values() {
        let ini = SkinIni::parse("[General]\nAuthor: https://example.com\n");
        assert_eq!(ini.author.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn merges_ini_sections_from_different_sources() {
        let mut project = Project {
            result_name: "Merged".into(),
            ..Default::default()
        };
        for (id, name, prefix, colour) in
            [(1, "One", "default", "1,2,3"), (2, "Two", "score", "4,5,6")]
        {
            let ini = SkinIni::parse(&format!(
                "[General]\nName: {name}\nAuthor: Author {id}\nHitCirclePrefix: {prefix}\n[Colours]\nCombo1: {colour}\n"
            ));
            project.sources.push(crate::core::model::ImportedSkin {
                id,
                generation: id,
                name: name.to_owned(),
                author: None,
                origin: Default::default(),
                root: Default::default(),
                files: vec![],
                ini: Some(ini),
                warnings: vec![],
            });
        }
        project.select(registry::INI_GENERAL, Some(1));
        project.select(registry::INI_COLOURS, Some(2));
        project.select(registry::INI_HIT_CIRCLE, Some(2));
        let merged = build_merged_ini(&project).expect("merged ini");
        let parsed = SkinIni::parse(&merged);
        assert_eq!(parsed.name.as_deref(), Some("Merged"));
        assert_eq!(parsed.author.as_deref(), Some("Author 1"));
        assert_eq!(parsed.hit_circle_prefix.as_deref(), Some("score"));
        assert_eq!(parsed.combo_colours, vec![[4, 5, 6]]);
    }
}
