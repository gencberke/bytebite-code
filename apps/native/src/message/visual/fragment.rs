//! Build a closed vocabulary from a detached HTML tree. No raw attribute,
//! stylesheet, URL or HTML node is handed to the view.
use super::expression::Expression;
use html5ever::{QualName, local_name, namespace_url, ns, parse_fragment, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::collections::HashMap;

pub(super) struct Range {
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub initial: f64,
}

pub(super) enum Part {
    Text(String),
    Group {
        tag: String,
        children: Vec<Self>,
    },
    Details {
        index: usize,
        children: Vec<Self>,
    },
    Input(usize),
    Reading {
        value: Expression,
        meter: Option<(f64, f64)>,
        label: Option<String>,
    },
}

#[derive(Default)]
pub(super) struct Fragment {
    pub content: Vec<Part>,
    pub tabs: Vec<(String, Vec<Part>)>,
    pub sliders: Vec<Range>,
    pub disclosures: Vec<bool>,
}

fn inspect(
    nodes: &[Handle],
    count: &mut usize,
    depth: usize,
    names: &mut Vec<String>,
) -> Option<()> {
    if depth > 12 {
        return None;
    }
    for node in nodes {
        *count += 1;
        if *count > 384 {
            return None;
        }
        if let NodeData::Element { name, attrs, .. } = &node.data {
            if name.ns != ns!(html) {
                return None;
            }
            if name.local.as_ref() == "input" {
                let attrs = attrs.borrow();
                let name = attrs
                    .iter()
                    .find(|a| a.name.local.as_ref() == "name")?
                    .value
                    .as_ref();
                if names.len() >= 12
                    || name.is_empty()
                    || name.len() > 32
                    || name.as_bytes()[0].is_ascii_digit()
                    || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    || names.iter().any(|n| n == name)
                {
                    return None;
                }
                names.push(name.to_owned());
            }
            inspect(&node.children.borrow(), count, depth + 1, names)?;
        }
    }
    Some(())
}

type Attributes<'a> = HashMap<&'a str, &'a str>;

fn number(raw: Option<&&str>, default: f64) -> Option<f64> {
    let Some(&raw) = raw else {
        return Some(default);
    };
    let value = match raw.as_bytes() {
        [b'0', radix @ (b'x' | b'X' | b'b' | b'B' | b'o' | b'O'), ..] => {
            let base = match radix.to_ascii_lowercase() {
                b'x' => 16,
                b'o' => 8,
                _ => 2,
            };
            u64::from_str_radix(&raw[2..], base).ok()? as f64
        }
        _ => raw.parse().ok()?,
    };
    (value.abs() <= 1e12).then_some(value)
}

impl Fragment {
    pub fn parse(source: &str) -> Option<Self> {
        if source.encode_utf16().count() > 16_384
            || source.trim().is_empty()
            || source.matches('<').count() >= 512
        {
            return None;
        }
        let dom = parse_fragment(
            RcDom::default(),
            Default::default(),
            QualName::new(None, ns!(html), local_name!("div")),
            vec![],
        )
        .one(source);
        if !dom.errors.is_empty() {
            return None;
        }
        let document = dom.document.children.borrow();
        let nodes = document.first()?.children.borrow();
        let mut names = Vec::new();
        inspect(&nodes, &mut 0, 0, &mut names)?;
        let mut model = Self::default();
        model.content = model.parts(&nodes, &names, true)?;
        (!model.content.is_empty() || !model.tabs.is_empty()).then_some(model)
    }

    fn slider(&mut self, attrs: &Attributes<'_>, title: &str) -> Option<Part> {
        if attrs.get("type") != Some(&"range")
            || attrs.keys().any(|key| {
                !matches!(
                    *key,
                    "type" | "name" | "min" | "max" | "step" | "value" | "aria-label"
                )
            })
        {
            return None;
        }
        let min = number(attrs.get("min"), 0.)?;
        let max = number(attrs.get("max"), 100.)?;
        let step = number(attrs.get("step"), 1.)?;
        let initial = number(attrs.get("value"), min)?;
        if min >= max || step < 1e-6 || (max - min) / step > 1e6 || !(min..=max).contains(&initial)
        {
            return None;
        }
        let label = if title.is_empty() {
            attrs
                .get("aria-label")
                .filter(|s| !s.is_empty())
                .copied()
                .unwrap_or(attrs["name"])
        } else {
            title
        };
        let index = self.sliders.len();
        self.sliders.push(Range {
            label: label.to_owned(),
            min,
            max,
            step,
            initial,
        });
        Some(Part::Input(index))
    }

    fn parts(&mut self, nodes: &[Handle], names: &[String], top: bool) -> Option<Vec<Part>> {
        let mut result = Vec::new();
        for node in nodes {
            let (name, attrs) = match &node.data {
                NodeData::Text { contents } => {
                    let text = contents.borrow();
                    if !text.trim().is_empty() || text.as_ref() == " " {
                        result.push(Part::Text(text.to_string()));
                    }
                    continue;
                }
                NodeData::Comment { .. } => continue,
                NodeData::Element { name, attrs, .. } => (name.local.as_ref(), attrs.borrow()),
                _ => return None,
            };
            let attrs: Attributes = attrs
                .iter()
                .map(|a| (a.name.local.as_ref(), a.value.trim()))
                .collect();
            let children = node.children.borrow();
            let part = match name {
                "input" => self.slider(&attrs, "")?,
                "label" if attrs.is_empty() => {
                    let mut title = String::new();
                    let mut input = None;
                    for child in children.iter() {
                        match &child.data {
                            NodeData::Text { contents } => title.push_str(&contents.borrow()),
                            NodeData::Comment { .. } => (),
                            NodeData::Element { name, attrs, .. }
                                if input.is_none() && name.local.as_ref() == "input" =>
                            {
                                input = Some(attrs.borrow())
                            }
                            _ => return None,
                        }
                    }
                    let attrs = input?;
                    let attrs = attrs
                        .iter()
                        .map(|a| (a.name.local.as_ref(), a.value.trim()))
                        .collect();
                    self.slider(&attrs, title.trim())?
                }
                "meter" | "output" => {
                    if children
                        .iter()
                        .any(|child| matches!(child.data, NodeData::Element { .. }))
                        || attrs.keys().any(|key| {
                            !matches!(*key, "value" | "data-expr" | "min" | "max" | "aria-label")
                        })
                    {
                        return None;
                    }
                    let min = number(attrs.get("min"), 0.)?;
                    let max = number(attrs.get("max"), 1.)?;
                    if name == "meter" && min >= max {
                        return None;
                    }
                    let value = Expression::parse(
                        attrs.get("data-expr").or_else(|| attrs.get("value"))?,
                        names,
                    )?;
                    Part::Reading {
                        value,
                        meter: (name == "meter").then_some((min, max)),
                        label: attrs.get("aria-label").map(|s| s.to_string()),
                    }
                }
                "section" if attrs.len() == 1 && top => {
                    let &tab = attrs.get("data-tab")?;
                    if tab.is_empty()
                        || tab.encode_utf16().count() > 64
                        || self.tabs.len() >= 8
                        || self.tabs.iter().any(|(name, _)| name == tab)
                    {
                        return None;
                    }
                    let children = self.parts(&children, names, false)?;
                    self.tabs.push((tab.to_owned(), children));
                    continue;
                }
                "details" if attrs.keys().all(|&key| key == "open") => {
                    let index = self.disclosures.len();
                    self.disclosures.push(attrs.contains_key("open"));
                    Part::Details {
                        index,
                        children: self.parts(&children, names, false)?,
                    }
                }
                "p" | "div" | "span" | "strong" | "b" | "em" | "small" | "br" | "code" | "ul"
                | "ol" | "li" | "section" | "summary" | "h3" | "h4"
                    if attrs.is_empty() =>
                {
                    Part::Group {
                        tag: name.to_owned(),
                        children: self.parts(&children, names, false)?,
                    }
                }
                _ => return None,
            };
            result.push(part);
        }
        Some(result)
    }
}
