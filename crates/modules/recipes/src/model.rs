//! Recipes as data: steps, type checking and the pure text steps.
//!
//! A recipe is a short chain of steps. The first one is a *source* (the
//! selected text, the clipboard, a picked color or a screenshot); every later
//! step takes what the previous one produced:
//!
//! | step                          | takes          | gives |
//! |-------------------------------|----------------|-------|
//! | transform, fix layout, replace, template | text or color | text |
//! | color format                  | color          | text  |
//! | save image, copy image        | image          | image |
//! | paste, type, copy             | text or color  | text  |
//! | notify                        | anything       | the same |
//!
//! A color reaching a text step becomes `#RRGGBB` first. Settings are read
//! leniently: a recipe whose steps do not fit together is kept (the settings
//! page shows the problem) but never registered or run.

use samtix_color_core::Rgb;
use samtix_color_core::format::format_builtin;
use samtix_text_core::arabic::LetterOptions;
use samtix_text_core::transform::{Outcome, Transform};
use serde_json::{Value, json};

pub const ACTION_PREFIX: &str = "recipe:";
/// Longest chain accepted.
pub const MAX_STEPS: usize = 16;

/// What travels between steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Data {
    Text,
    Color,
    Image,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    // Sources.
    Selection,
    Clipboard,
    PickColor,
    ScreenRegion,
    ScreenFull,
    ScreenWindow,
    // Text.
    Transform(Transform),
    FixLayout,
    Replace { find: String, with: String },
    Template(String),
    // Color.
    ColorFormat(String),
    // Image.
    SaveImage { folder: String, jpeg: bool },
    CopyImage,
    // Endings (they pass their input on, so more can follow).
    Paste,
    Type,
    Copy,
    Notify,
}

fn text_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}

impl Step {
    /// Read one step; `None` for an unknown kind or a bad parameter.
    pub fn parse(v: &Value) -> Option<Self> {
        let kind = v.get("kind").and_then(Value::as_str)?;
        Some(match kind {
            "selection" => Self::Selection,
            "clipboard" => Self::Clipboard,
            "pick_color" => Self::PickColor,
            "screen_region" => Self::ScreenRegion,
            "screen_full" => Self::ScreenFull,
            "screen_window" => Self::ScreenWindow,
            "transform" => {
                let t = Transform::from_id(v.get("transform").and_then(Value::as_str)?)?;
                // Counting has no text to hand on.
                if t == Transform::Counts {
                    return None;
                }
                Self::Transform(t)
            }
            "fix_layout" => Self::FixLayout,
            "replace" => Self::Replace {
                find: text_of(v, "find"),
                with: text_of(v, "with"),
            },
            "template" => Self::Template(text_of(v, "template")),
            "color_format" => {
                let name = text_of(v, "format");
                format_builtin(Rgb::from_u32(0), &name)?;
                Self::ColorFormat(name)
            }
            "save_image" => Self::SaveImage {
                folder: text_of(v, "folder").trim().to_owned(),
                jpeg: v.get("format").and_then(Value::as_str) == Some("jpeg"),
            },
            "copy_image" => Self::CopyImage,
            "paste" => Self::Paste,
            "type" => Self::Type,
            "copy" => Self::Copy,
            "notify" => Self::Notify,
            _ => return None,
        })
    }

    /// What a source step produces; `None` for every other step.
    pub fn source(&self) -> Option<Data> {
        match self {
            Self::Selection | Self::Clipboard => Some(Data::Text),
            Self::PickColor => Some(Data::Color),
            Self::ScreenRegion | Self::ScreenFull | Self::ScreenWindow => Some(Data::Image),
            _ => None,
        }
    }

    /// The output for `input`, or `None` when this step cannot take it.
    pub fn output(&self, input: Data) -> Option<Data> {
        let textual = matches!(input, Data::Text | Data::Color);
        match self {
            Self::Transform(_)
            | Self::FixLayout
            | Self::Replace { .. }
            | Self::Template(_)
            | Self::Paste
            | Self::Type
            | Self::Copy => textual.then_some(Data::Text),
            Self::ColorFormat(_) => (input == Data::Color).then_some(Data::Text),
            Self::SaveImage { .. } | Self::CopyImage => {
                (input == Data::Image).then_some(Data::Image)
            }
            Self::Notify => Some(input),
            _ => None,
        }
    }

    /// Steps that need the screen (overlay or capture) run on the UI thread.
    pub fn is_ui(&self) -> bool {
        matches!(
            self,
            Self::PickColor
                | Self::ScreenRegion
                | Self::ScreenFull
                | Self::ScreenWindow
                | Self::SaveImage { .. }
                | Self::CopyImage
        )
    }
}

/// Why a chain cannot run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Empty,
    TooLong,
    /// Step `n` is unknown or has a bad parameter.
    Unknown(usize),
    /// The first step is not a source.
    NoSource,
    /// Step `n` is a source after the first step.
    SecondSource(usize),
    /// Step `n` cannot take what the step before it gives.
    Mismatch(usize),
}

/// Check that `steps` form a chain; returns what the last step gives.
pub fn check(steps: &[Option<Step>]) -> Result<Data, Problem> {
    if steps.is_empty() {
        return Err(Problem::Empty);
    }
    if steps.len() > MAX_STEPS {
        return Err(Problem::TooLong);
    }
    if let Some(i) = steps.iter().position(Option::is_none) {
        return Err(Problem::Unknown(i));
    }
    let steps: Vec<&Step> = steps.iter().flatten().collect();
    let mut data = steps[0].source().ok_or(Problem::NoSource)?;
    for (i, s) in steps.iter().enumerate().skip(1) {
        if s.source().is_some() {
            return Err(Problem::SecondSource(i));
        }
        data = s.output(data).ok_or(Problem::Mismatch(i))?;
    }
    Ok(data)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub hotkey: Option<String>,
    pub steps: Vec<Step>,
    pub problem: Option<Problem>,
}

impl Recipe {
    pub fn parse(v: &Value) -> Option<Self> {
        let id = v.get("id").and_then(Value::as_str)?.trim().to_owned();
        if id.is_empty() {
            return None;
        }
        let raw: Vec<Option<Step>> = v
            .get("steps")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(Step::parse).collect())
            .unwrap_or_default();
        let problem = check(&raw).err();
        Some(Self {
            id,
            name: text_of(v, "name").trim().to_owned(),
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            hotkey: v
                .get("hotkey")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .map(str::to_owned),
            steps: raw.into_iter().flatten().collect(),
            problem,
        })
    }

    pub fn action(&self) -> String {
        format!("{ACTION_PREFIX}{}", self.id)
    }

    /// Enabled and a valid chain.
    pub fn is_usable(&self) -> bool {
        self.enabled && self.problem.is_none()
    }

    /// Shown in notifications.
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecipesConfig {
    pub recipes: Vec<Recipe>,
}

impl RecipesConfig {
    /// Two ready examples, without shortcuts: nothing runs until the user
    /// gives one a shortcut.
    pub fn default_settings() -> Value {
        json!({
            "recipes": [
                {
                    "id": "color-hsl",
                    "name": "",
                    "example": "color_hsl",
                    "enabled": true,
                    "hotkey": "",
                    "steps": [
                        {"kind": "pick_color"},
                        {"kind": "color_format", "format": "HSL"},
                        {"kind": "paste"}
                    ]
                },
                {
                    "id": "clean-upper",
                    "name": "",
                    "example": "clean_upper",
                    "enabled": true,
                    "hotkey": "",
                    "steps": [
                        {"kind": "selection"},
                        {"kind": "transform", "transform": "trim_spaces"},
                        {"kind": "transform", "transform": "upper"},
                        {"kind": "paste"}
                    ]
                }
            ]
        })
    }

    pub fn from_settings(v: &Value) -> Self {
        let mut recipes: Vec<Recipe> = Vec::new();
        for r in v
            .get("recipes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Recipe::parse)
        {
            // Ids are the hotkey actions: the first one wins.
            if !recipes.iter().any(|o| o.id == r.id) {
                recipes.push(r);
            }
        }
        Self { recipes }
    }

    pub fn usable(&self) -> impl Iterator<Item = &Recipe> {
        self.recipes.iter().filter(|r| r.is_usable())
    }

    pub fn find(&self, id: &str) -> Option<&Recipe> {
        self.usable().find(|r| r.id == id)
    }
}

/// A picked color as text, when a text step gets one.
pub fn color_text(c: Rgb) -> String {
    c.to_hex()
}

/// Run a text-only step (`FixLayout` needs the keyboard layouts and is done
/// by the caller). `Err` carries a short reason for the log.
pub fn apply_text(step: &Step, text: &str) -> Result<String, String> {
    match step {
        Step::Transform(t) => match t.run(text, LetterOptions::default()) {
            Outcome::Replace(s) => Ok(s),
            Outcome::Counts(_) => Err("counting gives no text".into()),
            Outcome::Error(e) => Err(format!("{e:?}")),
        },
        Step::Replace { find, with } => Ok(if find.is_empty() {
            text.to_owned()
        } else {
            text.replace(find.as_str(), with)
        }),
        Step::Template(t) => Ok(if t.contains("{text}") {
            t.replace("{text}", text)
        } else {
            format!("{t}{text}")
        }),
        _ => Ok(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(v: Value) -> Vec<Option<Step>> {
        v.as_array()
            .expect("array")
            .iter()
            .map(Step::parse)
            .collect()
    }

    #[test]
    fn chains_type_check() {
        let ok = steps(json!([
            {"kind": "pick_color"},
            {"kind": "color_format", "format": "HSL"},
            {"kind": "notify"},
            {"kind": "paste"}
        ]));
        assert_eq!(check(&ok), Ok(Data::Text));

        let img = steps(json!([
            {"kind": "screen_region"},
            {"kind": "save_image", "folder": "", "format": "jpeg"},
            {"kind": "copy_image"},
            {"kind": "notify"}
        ]));
        assert_eq!(check(&img), Ok(Data::Image));

        // A color goes into a text step as #RRGGBB.
        let auto =
            steps(json!([{"kind": "pick_color"}, {"kind": "transform", "transform": "lower"}]));
        assert_eq!(check(&auto), Ok(Data::Text));
    }

    #[test]
    fn bad_chains_are_reported() {
        assert_eq!(check(&[]), Err(Problem::Empty));
        let no_source = steps(json!([{"kind": "paste"}]));
        assert_eq!(check(&no_source), Err(Problem::NoSource));
        let second = steps(json!([{"kind": "selection"}, {"kind": "clipboard"}]));
        assert_eq!(check(&second), Err(Problem::SecondSource(1)));
        let mismatch = steps(json!([{"kind": "screen_full"}, {"kind": "paste"}]));
        assert_eq!(check(&mismatch), Err(Problem::Mismatch(1)));
        let text_to_image = steps(json!([{"kind": "selection"}, {"kind": "save_image"}]));
        assert_eq!(check(&text_to_image), Err(Problem::Mismatch(1)));
        let color_fmt_on_text =
            steps(json!([{"kind": "selection"}, {"kind": "color_format", "format": "HEX"}]));
        assert_eq!(check(&color_fmt_on_text), Err(Problem::Mismatch(1)));
        let unknown = steps(json!([
            {"kind": "selection"},
            {"kind": "transform", "transform": "nope"},
            {"kind": "transform", "transform": "counts"},
            {"kind": "color_format", "format": "Nope"}
        ]));
        assert_eq!(check(&unknown), Err(Problem::Unknown(1)));
        let long: Vec<Option<Step>> = std::iter::once(Some(Step::Selection))
            .chain(std::iter::repeat_n(Some(Step::Copy), MAX_STEPS))
            .collect();
        assert_eq!(check(&long), Err(Problem::TooLong));
    }

    #[test]
    fn defaults_are_valid_and_silent() {
        let c = RecipesConfig::from_settings(&RecipesConfig::default_settings());
        assert_eq!(c.recipes.len(), 2);
        assert!(c.recipes.iter().all(Recipe::is_usable));
        assert!(c.recipes.iter().all(|r| r.hotkey.is_none()));
    }

    #[test]
    fn lenient_settings() {
        let c = RecipesConfig::from_settings(&json!({
            "recipes": [
                {"id": "a", "name": " A ", "hotkey": " Ctrl+Alt+A ", "steps": [{"kind": "clipboard"}, {"kind": "copy"}]},
                {"id": "a", "steps": [{"kind": "clipboard"}]},
                {"id": "", "steps": [{"kind": "clipboard"}]},
                {"id": "off", "enabled": false, "steps": [{"kind": "clipboard"}]},
                {"id": "bad", "steps": [{"kind": "paste"}]},
                "junk"
            ]
        }));
        let ids: Vec<&str> = c.recipes.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a", "off", "bad"]);
        assert_eq!(c.recipes[0].name, "A");
        assert_eq!(c.recipes[0].hotkey.as_deref(), Some("Ctrl+Alt+A"));
        let usable: Vec<&str> = c.usable().map(|r| r.id.as_str()).collect();
        assert_eq!(usable, ["a"]);
        assert!(c.find("bad").is_none());
        assert_eq!(c.recipes[2].problem, Some(Problem::NoSource));
        assert_eq!(c.recipes[0].action(), "recipe:a");
        assert_eq!(c.recipes[1].label(), "off");
    }

    #[test]
    fn text_steps() {
        let up = Step::Transform(Transform::Upper);
        assert_eq!(apply_text(&up, "abc").as_deref(), Ok("ABC"));
        let rep = Step::Replace {
            find: "a".into(),
            with: "ب".into(),
        };
        assert_eq!(apply_text(&rep, "aXa").as_deref(), Ok("بXب"));
        let none = Step::Replace {
            find: String::new(),
            with: "x".into(),
        };
        assert_eq!(apply_text(&none, "abc").as_deref(), Ok("abc"));
        let wrap = Step::Template("«{text}»".into());
        assert_eq!(apply_text(&wrap, "نص").as_deref(), Ok("«نص»"));
        let prefix = Step::Template("> ".into());
        assert_eq!(apply_text(&prefix, "quote").as_deref(), Ok("> quote"));
        let bad = Step::Transform(Transform::Base64Decode);
        assert!(apply_text(&bad, "%%%").is_err());
        assert_eq!(color_text(Rgb::from_u32(0x8A1538)), "#8A1538");
    }
}
