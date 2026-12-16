use std::collections::BTreeMap;
use gpui::{px, relative, Styled, TextAlign};
use serde::{Deserialize, Serialize};
use super::tree::UiNode;

/// Spacing gap size between layout items.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    None,
    Small,
    Medium,
    Large,
}

impl Gap {
    pub fn to_px(&self) -> f32 {
        match self {
            Gap::None => 0.0,
            Gap::Small => 4.0,
            Gap::Medium => 8.0,
            Gap::Large => 16.0,
        }
    }
}

impl Default for Gap {
    fn default() -> Self {
        Gap::Medium
    }
}

/// Text styling options for UiNode::Text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    Normal,
    Muted,
    Heading,
    Code,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle::Normal
    }
}

/// Button visual style variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonVariant {
    Default,
    Primary,
    Danger,
    #[serde(other)]
    Secondary,
}

impl Default for ButtonVariant {
    fn default() -> Self {
        ButtonVariant::Default
    }
}

/// Single item within a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Option entry for UiNode::Select.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

// ──────────────────────────────────────────────────────── plugin inline styles
//
// A plugin writes `el.style.width = "300px"` — CSS the host does not execute. Only the subset the
// host can apply to a native node is declared here; the rest is dropped already in JS
// (`__style_to_uinode`). So "field is filled" = "will be applied", not "maybe we get lucky".

/// Length: pixels or percentages of the parent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Len {
    Px(f32),
    Pct(f32),
}

impl Len {
    fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("auto") {
            return None;
        }
        if let Some(v) = s.strip_suffix('%') {
            return v.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(Len::Pct);
        }
        s.strip_suffix("px")
            .unwrap_or(s)
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .map(Len::Px)
    }
}

/// Four sides: padding/margin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Sides {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Sides {
    fn uniform(v: f32) -> Self {
        Self { top: v, right: v, bottom: v, left: v }
    }
}

/// Offsets of an absolutely positioned node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Inset {
    pub top: Option<Len>,
    pub right: Option<Len>,
    pub bottom: Option<Len>,
    pub left: Option<Len>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StylePosition {
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleFlexDirection {
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleJustifyContent {
    FlexStart,
    Center,
    FlexEnd,
    SpaceBetween,
    SpaceAround,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleAlignItems {
    FlexStart,
    Center,
    FlexEnd,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InsetLeftBar {
    pub width: f32,
    /// `None` uses the host theme's live `accent` color (`var(--interactive-accent)`).
    pub color: Option<u32>,
}

/// The subset of CSS properties applied to a native node.
///
/// Built from a flat string map (`{"width": "300px"}`) via `TryFrom`, so parsing
/// happens once while the tree is parsed, not on every frame.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "BTreeMap<String, String>")]
pub struct NodeStyle {
    pub width: Option<Len>,
    pub height: Option<Len>,
    pub min_width: Option<Len>,
    pub max_width: Option<Len>,
    pub min_height: Option<Len>,
    pub max_height: Option<Len>,
    pub padding: Option<Sides>,
    pub margin: Option<Sides>,
    /// 0xRRGGBBAA: `Rgba` does not serialize, while a u32 crosses the worker boundary fine.
    pub background: Option<u32>,
    pub color: Option<u32>,
    pub opacity: Option<f32>,
    pub border_radius: Option<f32>,
    pub border_widths: Option<Sides>,
    pub border_color: Option<u32>,
    pub inset_left_bar: Option<InsetLeftBar>,
    pub font_size: Option<f32>,
    pub font_weight: Option<u16>,
    pub text_align: Option<TextAlign>,
    pub flex_direction: Option<StyleFlexDirection>,
    pub justify_content: Option<StyleJustifyContent>,
    pub align_items: Option<StyleAlignItems>,
    pub gap: Option<f32>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    pub position: Option<StylePosition>,
    pub inset: Inset,
    pub overflow_hidden: bool,
    pub overflow_scroll: bool,
    /// `display: none` — the node is not rendered but stays in the tree: a plugin can bring it back.
    pub hidden: bool,
}

impl NodeStyle {
    /// Whether the style touches geometry. Only such styles need a separate box around the node:
    /// color and font size are enough on a wrapper container, while a fixed column inside a row
    /// of several `span`s would break the layout.
    pub fn affects_layout(&self) -> bool {
        self.width.is_some()
            || self.height.is_some()
            || self.min_width.is_some()
            || self.max_width.is_some()
            || self.min_height.is_some()
            || self.max_height.is_some()
            || self.padding.is_some()
            || self.margin.is_some()
            || self.border_widths.is_some()
            || self.flex_direction.is_some()
            || self.justify_content.is_some()
            || self.align_items.is_some()
            || self.gap.is_some()
            || self.flex_grow.is_some()
            || self.flex_shrink.is_some()
            || self.position.is_some()
            || self.overflow_hidden
            || self.overflow_scroll
            || self.inset != Inset::default()
    }
}

/// Serialization into the same flat string map JS sends: otherwise the tree cannot
/// be round-tripped through `serde_json::to_string`/`from_str` — write and read shapes would diverge.
impl Serialize for NodeStyle {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        let len = |v: Len| match v {
            Len::Px(p) => format!("{p}px"),
            Len::Pct(p) => format!("{p}%"),
        };
        let mut map = serializer.serialize_map(None)?;

        if let Some(v) = self.width {
            map.serialize_entry("width", &len(v))?;
        }
        if let Some(v) = self.height {
            map.serialize_entry("height", &len(v))?;
        }
        if let Some(v) = self.min_width {
            map.serialize_entry("minWidth", &len(v))?;
        }
        if let Some(v) = self.max_width {
            map.serialize_entry("maxWidth", &len(v))?;
        }
        if let Some(v) = self.min_height {
            map.serialize_entry("minHeight", &len(v))?;
        }
        if let Some(v) = self.max_height {
            map.serialize_entry("maxHeight", &len(v))?;
        }
        for (prefix, sides) in [("padding", self.padding), ("margin", self.margin)] {
            if let Some(s) = sides {
                map.serialize_entry(&format!("{prefix}Top"), &format!("{}px", s.top))?;
                map.serialize_entry(&format!("{prefix}Right"), &format!("{}px", s.right))?;
                map.serialize_entry(&format!("{prefix}Bottom"), &format!("{}px", s.bottom))?;
                map.serialize_entry(&format!("{prefix}Left"), &format!("{}px", s.left))?;
            }
        }
        if let Some(c) = self.background {
            map.serialize_entry("backgroundColor", &format!("#{c:08x}"))?;
        }
        if let Some(c) = self.color {
            map.serialize_entry("color", &format!("#{c:08x}"))?;
        }
        if let Some(v) = self.opacity {
            map.serialize_entry("opacity", &v.to_string())?;
        }
        if let Some(v) = self.border_radius {
            map.serialize_entry("borderRadius", &format!("{v}px"))?;
        }
        if let Some(b) = self.border_widths {
            map.serialize_entry("borderTopWidth", &format!("{}px", b.top))?;
            map.serialize_entry("borderRightWidth", &format!("{}px", b.right))?;
            map.serialize_entry("borderBottomWidth", &format!("{}px", b.bottom))?;
            map.serialize_entry("borderLeftWidth", &format!("{}px", b.left))?;
        }
        if let Some(c) = self.border_color {
            map.serialize_entry("borderColor", &format!("#{c:08x}"))?;
        }
        if let Some(bar) = self.inset_left_bar {
            match bar.color {
                Some(c) => map.serialize_entry("boxShadow", &format!("inset {}px 0 0 #{c:08x}", bar.width))?,
                None => map.serialize_entry("boxShadow", &format!("inset {}px 0 0 theme-accent", bar.width))?,
            }
        }
        if let Some(v) = self.font_size {
            map.serialize_entry("fontSize", &format!("{v}px"))?;
        }
        if let Some(v) = self.font_weight {
            map.serialize_entry("fontWeight", &v.to_string())?;
        }
        if let Some(v) = self.text_align {
            map.serialize_entry(
                "textAlign",
                match v {
                    TextAlign::Left => "left",
                    TextAlign::Center => "center",
                    TextAlign::Right => "right",
                },
            )?;
        }
        if let Some(v) = self.flex_direction {
            map.serialize_entry(
                "flexDirection",
                match v {
                    StyleFlexDirection::Row => "row",
                    StyleFlexDirection::Column => "column",
                },
            )?;
        }
        if let Some(v) = self.justify_content {
            map.serialize_entry(
                "justifyContent",
                match v {
                    StyleJustifyContent::FlexStart => "flex-start",
                    StyleJustifyContent::Center => "center",
                    StyleJustifyContent::FlexEnd => "flex-end",
                    StyleJustifyContent::SpaceBetween => "space-between",
                    StyleJustifyContent::SpaceAround => "space-around",
                },
            )?;
        }
        if let Some(v) = self.align_items {
            map.serialize_entry(
                "alignItems",
                match v {
                    StyleAlignItems::FlexStart => "flex-start",
                    StyleAlignItems::Center => "center",
                    StyleAlignItems::FlexEnd => "flex-end",
                    StyleAlignItems::Stretch => "stretch",
                },
            )?;
        }
        if let Some(v) = self.gap {
            map.serialize_entry("gap", &format!("{v}px"))?;
        }
        if let Some(v) = self.flex_grow {
            map.serialize_entry("flexGrow", &v.to_string())?;
        }
        if let Some(v) = self.flex_shrink {
            map.serialize_entry("flexShrink", &v.to_string())?;
        }
        if let Some(v) = self.position {
            map.serialize_entry(
                "position",
                match v {
                    StylePosition::Relative => "relative",
                    StylePosition::Absolute => "absolute",
                },
            )?;
        }
        for (key, value) in [
            ("top", self.inset.top),
            ("right", self.inset.right),
            ("bottom", self.inset.bottom),
            ("left", self.inset.left),
        ] {
            if let Some(v) = value {
                map.serialize_entry(key, &len(v))?;
            }
        }
        if self.overflow_hidden {
            map.serialize_entry("overflow", "hidden")?;
        }
        if self.overflow_scroll {
            map.serialize_entry("overflowY", "auto")?;
        }
        if self.hidden {
            map.serialize_entry("display", "none")?;
        }

        map.end()
    }
}

impl TryFrom<BTreeMap<String, String>> for NodeStyle {
    type Error = std::convert::Infallible;

    fn try_from(raw: BTreeMap<String, String>) -> Result<Self, Self::Error> {
        Ok(Self::from_map(&raw))
    }
}

/// Canonical CSS key: no case and no separators (`background-color` → `backgroundcolor`).
pub(crate) fn norm_key(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

impl NodeStyle {
    pub(crate) fn from_map(raw: &BTreeMap<String, String>) -> Self {
        let map: BTreeMap<String, &str> = raw.iter().map(|(k, v)| (norm_key(k), v.as_str())).collect();
        let get = |name: &str| map.get(name).copied();
        let (border_widths, border_color) = parse_borders(&map);
        let (flex_grow, flex_shrink) = parse_flex(&map);

        Self {
            width: get("width").and_then(Len::parse),
            height: get("height").and_then(Len::parse),
            min_width: get("minwidth").and_then(Len::parse),
            max_width: get("maxwidth").and_then(Len::parse),
            min_height: get("minheight").and_then(Len::parse),
            max_height: get("maxheight").and_then(Len::parse),
            padding: sides(&map, "padding"),
            margin: sides(&map, "margin"),
            background: get("backgroundcolor").or_else(|| get("background")).and_then(parse_color),
            color: get("color").and_then(parse_color),
            // `visibility: hidden` keeps its place in the layout — in GPUI the closest
            // equivalent is zero opacity rather than removing the node.
            opacity: match (get("opacity").and_then(parse_f32), get("visibility")) {
                (Some(v), _) => Some(v.clamp(0.0, 1.0)),
                (None, Some(v)) if v.trim() == "hidden" => Some(0.0),
                _ => None,
            },
            border_radius: get("borderradius").and_then(parse_px),
            border_widths,
            border_color,
            inset_left_bar: get("boxshadow").and_then(parse_inset_left_bar),
            font_size: get("fontsize").and_then(parse_px),
            font_weight: get("fontweight").and_then(parse_f32).map(|v| v.round().clamp(100.0, 900.0) as u16),
            text_align: match get("textalign").map(|v| v.trim().to_ascii_lowercase()) {
                Some(v) if v == "center" => Some(TextAlign::Center),
                Some(v) if v == "right" || v == "end" => Some(TextAlign::Right),
                Some(v) if v == "left" || v == "start" => Some(TextAlign::Left),
                _ => None,
            },
            flex_direction: match (
                get("display").map(|v| v.trim().to_ascii_lowercase()),
                get("flexdirection").map(|v| v.trim().to_ascii_lowercase()),
            ) {
                (_, Some(v)) if v == "column" || v == "column-reverse" => Some(StyleFlexDirection::Column),
                (_, Some(v)) if v == "row" || v == "row-reverse" => Some(StyleFlexDirection::Row),
                (Some(d), None) if d == "flex" || d == "inline-flex" => Some(StyleFlexDirection::Row),
                _ => None,
            },
            justify_content: match get("justifycontent").map(|v| v.trim().to_ascii_lowercase()) {
                Some(v) if v == "flex-start" || v == "start" || v == "left" => Some(StyleJustifyContent::FlexStart),
                Some(v) if v == "center" => Some(StyleJustifyContent::Center),
                Some(v) if v == "flex-end" || v == "end" || v == "right" => Some(StyleJustifyContent::FlexEnd),
                Some(v) if v == "space-between" => Some(StyleJustifyContent::SpaceBetween),
                Some(v) if v == "space-around" || v == "space-evenly" => Some(StyleJustifyContent::SpaceAround),
                _ => None,
            },
            align_items: match get("alignitems").map(|v| v.trim().to_ascii_lowercase()) {
                Some(v) if v == "flex-start" || v == "start" => Some(StyleAlignItems::FlexStart),
                Some(v) if v == "center" => Some(StyleAlignItems::Center),
                Some(v) if v == "flex-end" || v == "end" => Some(StyleAlignItems::FlexEnd),
                Some(v) if v == "stretch" => Some(StyleAlignItems::Stretch),
                _ => None,
            },
            gap: get("gap").and_then(|v| v.split_whitespace().next()).and_then(parse_px),
            flex_grow,
            flex_shrink,
            position: match get("position").map(|v| v.trim().to_ascii_lowercase()) {
                Some(v) if v == "absolute" || v == "fixed" => Some(StylePosition::Absolute),
                Some(v) if v == "relative" || v == "sticky" => Some(StylePosition::Relative),
                _ => None,
            },
            inset: Inset {
                top: get("top").and_then(Len::parse),
                right: get("right").and_then(Len::parse),
                bottom: get("bottom").and_then(Len::parse),
                left: get("left").and_then(Len::parse),
            },
            overflow_hidden: matches!(get("overflow").map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("hidden") | Some("clip")),
            overflow_scroll: matches!(
                get("overflowy")
                    .or_else(|| get("overflow"))
                    .map(|v| v.trim().to_ascii_lowercase())
                    .as_deref(),
                Some("auto") | Some("scroll")
            ),
            hidden: matches!(get("display").map(|v| v.trim()), Some("none")),
        }
    }

    /// Whether there is anything to apply: an empty style must not become a redundant wrapper.
    pub fn is_empty(&self) -> bool {
        self == &NodeStyle::default()
    }
}

/// `padding`/`margin` per CSS rules: 1–4 values plus individual sides on top.
pub(crate) fn sides(map: &BTreeMap<String, &str>, base: &str) -> Option<Sides> {
    let mut any = false;
    let mut s = Sides::default();

    if let Some(raw) = map.get(base) {
        let parts: Vec<f32> = raw.split_whitespace().filter_map(parse_px).collect();
        let parsed = match parts.len() {
            1 => Some(Sides::uniform(parts[0])),
            2 => Some(Sides { top: parts[0], right: parts[1], bottom: parts[0], left: parts[1] }),
            3 => Some(Sides { top: parts[0], right: parts[1], bottom: parts[2], left: parts[1] }),
            4 => Some(Sides { top: parts[0], right: parts[1], bottom: parts[2], left: parts[3] }),
            _ => None,
        };
        if let Some(p) = parsed {
            s = p;
            any = true;
        }
    }

    for (suffix, slot) in [("top", 0), ("right", 1), ("bottom", 2), ("left", 3)] {
        if let Some(v) = map.get(&format!("{base}{suffix}")).and_then(|v| parse_px(v)) {
            match slot {
                0 => s.top = v,
                1 => s.right = v,
                2 => s.bottom = v,
                _ => s.left = v,
            }
            any = true;
        }
    }

    if any { Some(s) } else { None }
}

fn split_css_tokens(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start: Option<usize> = None;
    for (idx, ch) in raw.char_indices() {
        if ch == '(' {
            depth += 1;
            if start.is_none() {
                start = Some(idx);
            }
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
        } else if ch.is_whitespace() && depth == 0 {
            if let Some(s) = start.take() {
                out.push(&raw[s..idx]);
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        out.push(&raw[s..]);
    }
    out
}

fn parse_border_shorthand(raw: &str) -> (Option<f32>, Option<u32>) {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed == "0" {
        return (Some(0.0), None);
    }
    let mut width: Option<f32> = None;
    let mut color: Option<u32> = None;
    for tok in split_css_tokens(trimmed) {
        if width.is_none() {
            if let Some(px) = parse_px(tok) {
                width = Some(px.max(0.0));
                continue;
            }
        }
        if color.is_none() {
            if let Some(c) = parse_color(tok) {
                color = Some(c);
            }
        }
    }
    if width.is_none() && color.is_some() {
        width = Some(1.0);
    }
    (width, color)
}

fn parse_borders(map: &BTreeMap<String, &str>) -> (Option<Sides>, Option<u32>) {
    let mut any_w = false;
    let mut w = Sides::default();
    let mut color: Option<u32> = None;

    if let Some(raw) = map.get("border") {
        let (bw, bc) = parse_border_shorthand(raw);
        if let Some(v) = bw {
            w = Sides::uniform(v);
            any_w = true;
        }
        if let Some(c) = bc {
            color = Some(c);
        }
    }

    if let Some(bw) = sides(map, "borderwidth") {
        w = bw;
        any_w = true;
    }

    for (key, slot) in [
        ("bordertop", 0),
        ("borderright", 1),
        ("borderbottom", 2),
        ("borderleft", 3),
    ] {
        if let Some(raw) = map.get(key) {
            let (bw, bc) = parse_border_shorthand(raw);
            if let Some(v) = bw {
                match slot {
                    0 => w.top = v,
                    1 => w.right = v,
                    2 => w.bottom = v,
                    _ => w.left = v,
                }
                any_w = true;
            }
            if let Some(c) = bc {
                color = Some(c);
            }
        }
    }

    for (key, slot) in [
        ("bordertopwidth", 0),
        ("borderrightwidth", 1),
        ("borderbottomwidth", 2),
        ("borderleftwidth", 3),
    ] {
        if let Some(v) = map.get(key).and_then(|v| parse_px(v)) {
            match slot {
                0 => w.top = v.max(0.0),
                1 => w.right = v.max(0.0),
                2 => w.bottom = v.max(0.0),
                _ => w.left = v.max(0.0),
            }
            any_w = true;
        }
    }

    if let Some(c) = map.get("bordercolor").and_then(|v| parse_color(v)) {
        color = Some(c);
    }

    (if any_w { Some(w) } else { None }, color)
}

fn parse_inset_left_bar(raw: &str) -> Option<InsetLeftBar> {
    let tokens = split_css_tokens(raw.trim());
    if !tokens.iter().any(|t| t.eq_ignore_ascii_case("inset")) {
        return None;
    }
    let mut nums = Vec::new();
    let mut color: Option<u32> = None;
    let mut use_theme_accent = false;
    for tok in tokens {
        if tok.eq_ignore_ascii_case("inset") {
            continue;
        }
        if let Some(v) = parse_px(tok) {
            nums.push(v);
        } else if tok.eq_ignore_ascii_case("theme-accent") {
            use_theme_accent = true;
        } else if color.is_none() && !use_theme_accent {
            color = parse_color(tok);
        }
    }
    let x = *nums.first()?;
    if !use_theme_accent && color.is_none() {
        return None;
    }
    if x > 0.0 && nums.get(1).copied().unwrap_or(0.0).abs() < 0.01 {
        Some(InsetLeftBar {
            width: x,
            color: if use_theme_accent { None } else { color },
        })
    } else {
        None
    }
}

fn parse_flex(map: &BTreeMap<String, &str>) -> (Option<f32>, Option<f32>) {
    let mut grow: Option<f32> = None;
    let mut shrink: Option<f32> = None;

    if let Some(raw) = map.get("flex") {
        let s = raw.trim().to_ascii_lowercase();
        if s == "none" {
            grow = Some(0.0);
            shrink = Some(0.0);
        } else if s == "auto" {
            grow = Some(1.0);
            shrink = Some(1.0);
        } else {
            let nums: Vec<f32> = s.split_whitespace().filter_map(parse_f32).collect();
            if let Some(&g) = nums.first() {
                grow = Some(g.max(0.0));
                shrink = Some(nums.get(1).copied().unwrap_or(1.0).max(0.0));
            }
        }
    }

    if let Some(g) = map.get("flexgrow").and_then(|v| parse_f32(v)) {
        grow = Some(g.max(0.0));
    }
    if let Some(s) = map.get("flexshrink").and_then(|v| parse_f32(v)) {
        shrink = Some(s.max(0.0));
    }

    (grow, shrink)
}

pub(crate) fn parse_f32(raw: &str) -> Option<f32> {
    raw.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

/// Unitless pixels are accepted too: plugins write both `"12"` and `"12px"`.
pub(crate) fn parse_px(raw: &str) -> Option<f32> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("auto") {
        return None;
    }
    parse_f32(s.strip_suffix("px").unwrap_or(s))
}

/// CSS color → 0xRRGGBBAA. Understands #rgb/#rrggbb/#rrggbbaa, rgb()/rgba() and basic names.
pub(crate) fn parse_color(raw: &str) -> Option<u32> {
    let s = raw.trim().to_ascii_lowercase();
    let named = match s.as_str() {
        "transparent" => Some(0x0000_0000),
        "white" => Some(0xffff_ffff),
        "black" => Some(0x0000_00ff),
        "red" => Some(0xff00_00ff),
        "green" => Some(0x0080_00ff),
        "blue" => Some(0x0000_ffff),
        "gray" | "grey" => Some(0x8080_80ff),
        _ => None,
    };
    if named.is_some() {
        return named;
    }

    if let Some(hex) = s.strip_prefix('#') {
        let v = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            3 => {
                let r = (v >> 8) & 0xf;
                let g = (v >> 4) & 0xf;
                let b = v & 0xf;
                Some(((r * 17) << 24) | ((g * 17) << 16) | ((b * 17) << 8) | 0xff)
            }
            6 => Some((v << 8) | 0xff),
            8 => Some(v),
            _ => None,
        };
    }

    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<f32> = inner
        .split(',')
        .map(|p| p.trim().trim_end_matches('%').parse::<f32>())
        .collect::<Result<_, _>>()
        .ok()?;
    let (r, g, b) = (*parts.first()?, *parts.get(1)?, *parts.get(2)?);
    let a = parts.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
    Some(
        ((r.clamp(0.0, 255.0) as u32) << 24)
            | ((g.clamp(0.0, 255.0) as u32) << 16)
            | ((b.clamp(0.0, 255.0) as u32) << 8)
            | (a * 255.0) as u32,
    )
}

pub(crate) fn units(len: Len) -> gpui::Length {
    match len {
        Len::Px(v) => px(v).into(),
        Len::Pct(v) => relative(v / 100.0).into(),
    }
}

/// Word match inside a class name: `setting-item-name` contains `name`, while `username`,
/// `rename` and `subtitle` do not. Hyphen, underscore and space count as word boundaries.
pub(crate) fn has_word(cls: &str, word: &str) -> bool {
    cls.split(|c: char| !c.is_alphanumeric()).any(|part| part == word)
}

/// Applies the style on top of what the node's class and semantics already decided: an explicit
/// plugin style outranks the class heuristic.
pub(crate) fn apply_style<T: Styled>(mut el: T, style: &NodeStyle) -> T {
    if let Some(v) = style.width {
        el = el.w(units(v));
    }
    if let Some(v) = style.height {
        el = el.h(units(v));
    }
    if let Some(v) = style.min_width {
        el = el.min_w(units(v));
    }
    if let Some(v) = style.max_width {
        el = el.max_w(units(v));
    }
    if let Some(v) = style.min_height {
        el = el.min_h(units(v));
    }
    if let Some(v) = style.max_height {
        el = el.max_h(units(v));
    }
    if let Some(p) = style.padding {
        el = el.pt(px(p.top)).pr(px(p.right)).pb(px(p.bottom)).pl(px(p.left));
    }
    if let Some(m) = style.margin {
        el = el.mt(px(m.top)).mr(px(m.right)).mb(px(m.bottom)).ml(px(m.left));
    }
    if let Some(c) = style.background {
        el = el.bg(gpui::rgba(c));
    }
    if let Some(c) = style.color {
        el = el.text_color(gpui::rgba(c));
    }
    if let Some(o) = style.opacity {
        el = el.opacity(o);
    }
    if let Some(r) = style.border_radius {
        el = el.rounded(px(r));
    }
    if let Some(b) = style.border_widths {
        if b.top == b.right && b.top == b.bottom && b.top == b.left {
            if b.top > 0.0 {
                el = el.border(px(b.top));
            } else {
                el = el.border_0();
            }
        } else {
            el = el
                .border_t(px(b.top))
                .border_r(px(b.right))
                .border_b(px(b.bottom))
                .border_l(px(b.left));
        }
    }
    if let Some(c) = style.border_color {
        el = el.border_color(gpui::rgba(c));
    }
    if let Some(d) = style.flex_direction {
        el = match d {
            StyleFlexDirection::Row => el.flex().flex_row(),
            StyleFlexDirection::Column => el.flex().flex_col(),
        };
    }
    if let Some(j) = style.justify_content {
        el = match j {
            StyleJustifyContent::FlexStart => el.justify_start(),
            StyleJustifyContent::Center => el.justify_center(),
            StyleJustifyContent::FlexEnd => el.justify_end(),
            StyleJustifyContent::SpaceBetween => el.justify_between(),
            StyleJustifyContent::SpaceAround => el.justify_around(),
        };
    }
    if let Some(a) = style.align_items {
        el = match a {
            StyleAlignItems::FlexStart => el.items_start(),
            StyleAlignItems::Center => el.items_center(),
            StyleAlignItems::FlexEnd => el.items_end(),
            StyleAlignItems::Stretch => el,
        };
    }
    if let Some(g) = style.gap {
        el = el.gap(px(g));
    }
    if style.flex_grow.is_some_and(|g| g > 0.0) {
        el = el.flex_1();
        if style.overflow_hidden || style.overflow_scroll || style.flex_direction.is_some() {
            el = el.min_h_0();
        }
        if style.width.is_none() {
            el = el.w_auto();
        }
    }
    if style.flex_shrink == Some(0.0) {
        el = el.flex_shrink_0();
    }
    if let Some(f) = style.font_size {
        el = el.text_size(px(f));
    }
    if let Some(w) = style.font_weight {
        el = el.font_weight(match w {
            0..=499 => gpui::FontWeight::NORMAL,
            500..=599 => gpui::FontWeight::MEDIUM,
            600..=699 => gpui::FontWeight::SEMIBOLD,
            _ => gpui::FontWeight::BOLD,
        });
    }
    if let Some(a) = style.text_align {
        el = el.text_align(a);
    }
    if style.overflow_hidden {
        el = el.overflow_hidden();
    } else if style.overflow_scroll {
        el = el.min_h_0();
    }
    if style.position == Some(StylePosition::Absolute) {
        el = el.absolute();
    }
    if let Some(v) = style.inset.top {
        el = el.top(units(v));
    }
    if let Some(v) = style.inset.right {
        el = el.right(units(v));
    }
    if let Some(v) = style.inset.bottom {
        el = el.bottom(units(v));
    }
    if let Some(v) = style.inset.left {
        el = el.left(units(v));
    }
    el
}

/// The plugin style lands on the same box as the class heuristic: the last word stays with the
/// style sheet — exactly like a CSS cascade. A separate wrapper does not work here: a box with
/// auto height makes the parent "indeterminate", and a `flex_1` child (basis 0) collapses to
/// zero — that is how the file list disappeared in Empty Files Cleaner.
///
/// Generic over `Styled`, because a node with an `id` is already `Stateful<Div>`, not `Div`.
pub(crate) fn apply_sheet<T: Styled>(el: T, sheet: Option<&NodeStyle>) -> T {
    match sheet {
        Some(style) => apply_style(el, style),
        None => el,
    }
}

/// A node whose render branch itself ends with `apply_sheet`: a wrapper is unnecessary and harmful.
///
/// Only these three kinds carry a class heuristic that competes with the style sheet for the same
/// box. Everything else (text, input field, checkbox) gets a wrapper — harmless there, because
/// nobody shares the geometry.
pub(crate) fn takes_style_directly(node: &UiNode) -> bool {
    matches!(
        node,
        UiNode::Column { .. } | UiNode::Row { .. } | UiNode::Button { .. }
    )
}

/// Empty control for a setting row: substituted when a plugin sent `control: null`
/// (for example, a row with a single icon instead of an input field).
pub(crate) fn empty_text_control() -> Box<UiNode> {
    Box::new(UiNode::Text { value: String::new(), class: None, style: TextStyle::Normal })
}

/// `control: null` in the wire format means "no control", not a parse error.
pub(crate) fn control_or_empty<'de, D>(deserializer: D) -> Result<Box<UiNode>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v: Option<UiNode> = Option::deserialize(deserializer)?;
    Ok(v.map(Box::new).unwrap_or_else(empty_text_control))
}
