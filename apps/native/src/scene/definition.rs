//! Scene files as data, ported from `apps/desktop/src/components/brand/scene-definition.ts`.
//!
//! The five built-in scenes are embedded from the desktop app's own JSON files so the native
//! renderer draws from the same source of truth. Scenes only describe drawings; they never run
//! code.

use std::sync::OnceLock;

const OCEAN_JSON: &str = include_str!("../../../desktop/src/components/brand/scenes/ocean.json");
const ORBIT_JSON: &str = include_str!("../../../desktop/src/components/brand/scenes/orbit.json");
const KOI_POND_JSON: &str =
    include_str!("../../../desktop/src/components/brand/scenes/koi-pond.json");
const MEADOW_JSON: &str = include_str!("../../../desktop/src/components/brand/scenes/meadow.json");
const MIGRATION_JSON: &str =
    include_str!("../../../desktop/src/components/brand/scenes/migration.json");

/// The app's five data-driven scenes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SceneId {
    Ocean,
    Orbit,
    KoiPond,
    Meadow,
    Migration,
}

impl SceneId {
    pub const ALL: [SceneId; 5] = [
        SceneId::Ocean,
        SceneId::Orbit,
        SceneId::KoiPond,
        SceneId::Meadow,
        SceneId::Migration,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            SceneId::Ocean => "Ocean",
            SceneId::Orbit => "Orbit",
            SceneId::KoiPond => "Koi pond",
            SceneId::Meadow => "Meadow",
            SceneId::Migration => "Migration",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Water,
    Stars,
    Ripples,
    Grass,
    Wind,
}

pub type Point = [f64; 2];

#[derive(Clone, Debug)]
pub enum PartShape {
    Polygon(Vec<Point>),
    Ellipse { center: Point, radius: Point },
    Line { points: Vec<Point>, width: f64 },
}

#[derive(Clone, Debug)]
pub struct Part {
    pub shape: PartShape,
    pub cut: bool,
    pub tone: Option<f64>,
}

#[derive(Clone, Debug)]
pub enum Course {
    Loop {
        center: Point,
        radius: Point,
        reverse: bool,
    },
    Pass {
        y: f64,
        drift: f64,
        direction: f64,
        slope: f64,
        spin: f64,
    },
    Hover {
        at: Point,
        drift: f64,
        heading: f64,
        sway: f64,
    },
}

#[derive(Clone, Debug)]
pub struct Figure {
    pub shape: usize,
    pub length: f64,
    pub ink: f64,
    pub wiggle: f64,
    pub flap: f64,
    pub beat: f64,
    pub soft: bool,
    pub period: f64,
    pub offset: f64,
    pub course: Course,
}

#[derive(Clone, Debug)]
pub struct SceneDefinition {
    pub name: Option<String>,
    pub field: Field,
    pub shapes: Vec<Vec<Part>>,
    pub cast: Vec<Figure>,
    pub moments: Vec<f64>,
}

/// Returns the parsed definition of a built-in scene, parsed once for the process.
pub fn scene_definition(id: SceneId) -> &'static SceneDefinition {
    static OCEAN: OnceLock<SceneDefinition> = OnceLock::new();
    static ORBIT: OnceLock<SceneDefinition> = OnceLock::new();
    static KOI_POND: OnceLock<SceneDefinition> = OnceLock::new();
    static MEADOW: OnceLock<SceneDefinition> = OnceLock::new();
    static MIGRATION: OnceLock<SceneDefinition> = OnceLock::new();
    let parse = |text: &str| parse_scene(text).expect("embedded scene file is valid");
    match id {
        SceneId::Ocean => OCEAN.get_or_init(|| parse(OCEAN_JSON)),
        SceneId::Orbit => ORBIT.get_or_init(|| parse(ORBIT_JSON)),
        SceneId::KoiPond => KOI_POND.get_or_init(|| parse(KOI_POND_JSON)),
        SceneId::Meadow => MEADOW.get_or_init(|| parse(MEADOW_JSON)),
        SceneId::Migration => MIGRATION.get_or_init(|| parse(MIGRATION_JSON)),
    }
}

const MOST_SHAPES: usize = 8;
const MOST_PARTS: usize = 40;
const MOST_POINTS: usize = 240;
const MOST_OUTLINE: usize = 6000;
const MOST_CAST: usize = 24;
const MOST_MOMENTS: usize = 8;
const SMOOTHNESS: usize = 8;

/// Reads a scene file's text, naming the first thing wrong when it cannot be read.
pub fn parse_scene(text: &str) -> Result<SceneDefinition, String> {
    let raw: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("is not valid JSON ({error})"))?;
    read_scene(&raw)
}

fn read_scene(raw: &serde_json::Value) -> Result<SceneDefinition, String> {
    let scene = values(raw, "scene")?;
    let shapes = values(field(scene, "shapes", "shapes")?, "shapes")?;
    let names: Vec<String> = shapes.keys().cloned().collect();
    if names.is_empty() || names.len() > MOST_SHAPES {
        return Err(format!(
            "shapes must have 1 to {MOST_SHAPES} entries, found {}",
            names.len()
        ));
    }
    if let Some(name) = scene.get("name") {
        match name.as_str() {
            Some(text) if !text.trim().is_empty() && text.encode_utf16().count() <= 40 => {}
            _ => return Err("name must be 1 to 40 characters".into()),
        }
    }
    let mut drawn = Vec::with_capacity(names.len());
    for name in &names {
        let at = format!("shapes.{name}");
        let parts = list(field(shapes, name, &at)?, &at, 1, MOST_PARTS)?;
        let mut expanded = Vec::new();
        for (index, raw_part) in parts.iter().enumerate() {
            let at_part = format!("{at}[{index}]");
            expanded.extend(read_part(raw_part, &at_part)?);
        }
        drawn.push(expanded);
    }
    let outline: usize = drawn
        .iter()
        .flatten()
        .map(|part| match &part.shape {
            PartShape::Ellipse { .. } => 1,
            PartShape::Polygon(points) | PartShape::Line { points, .. } => points.len(),
        })
        .sum();
    if outline > MOST_OUTLINE {
        return Err(format!(
            "shapes have {outline} outline points; the most is {MOST_OUTLINE}"
        ));
    }
    let field_kind = match field(scene, "field", "field")?.as_str() {
        Some("water") => Field::Water,
        Some("stars") => Field::Stars,
        Some("ripples") => Field::Ripples,
        Some("grass") => Field::Grass,
        Some("wind") => Field::Wind,
        _ => return Err("field must be one of water, stars, ripples, grass, wind".into()),
    };
    let raw_cast = list(field(scene, "cast", "cast")?, "cast", 1, MOST_CAST)?;
    let mut cast = Vec::with_capacity(raw_cast.len());
    for (index, entry) in raw_cast.iter().enumerate() {
        let at = format!("cast[{index}]");
        let figure = values(entry, &at)?;
        let course = values(
            field(figure, "course", &format!("{at}.course"))?,
            &format!("{at}.course"),
        )?;
        let shape_name = field(figure, "shape", &format!("{at}.shape"))?
            .as_str()
            .ok_or_else(|| format!("{at}.shape must be one of the scene's shapes"))?;
        let shape = names
            .iter()
            .position(|candidate| candidate == shape_name)
            .ok_or_else(|| format!("{at}.shape must be one of the scene's shapes"))?;
        cast.push(Figure {
            shape,
            length: number(
                field(figure, "length", &format!("{at}.length"))?,
                &format!("{at}.length"),
                0.02,
                1.5,
            )?,
            ink: optional_number(figure, "ink", &format!("{at}.ink"), 0.0, 1.0, 1.0)?,
            wiggle: optional_number(figure, "wiggle", &format!("{at}.wiggle"), 0.0, 0.3, 0.0)?,
            flap: optional_number(figure, "flap", &format!("{at}.flap"), 0.0, 0.8, 0.0)?,
            beat: optional_number(figure, "beat", &format!("{at}.beat"), 0.0, 3.0, 0.0)?,
            soft: figure.get("soft") == Some(&serde_json::Value::Bool(true)),
            period: number(
                field(course, "period", &format!("{at}.course.period"))?,
                &format!("{at}.course.period"),
                10.0,
                600.0,
            )?,
            offset: optional_number(
                course,
                "offset",
                &format!("{at}.course.offset"),
                0.0,
                1.0,
                0.0,
            )?,
            course: read_course(course, &format!("{at}.course"))?,
        });
    }
    let raw_moments = list(
        field(scene, "moments", "moments")?,
        "moments",
        1,
        MOST_MOMENTS,
    )?;
    let mut moments = Vec::with_capacity(raw_moments.len());
    for (index, time) in raw_moments.iter().enumerate() {
        moments.push(number(time, &format!("moments[{index}]"), 0.0, 10_000.0)?);
    }
    Ok(SceneDefinition {
        name: scene
            .get("name")
            .and_then(|value| value.as_str())
            .map(str::to_owned),
        field: field_kind,
        shapes: drawn,
        cast,
        moments,
    })
}

fn values<'a>(
    value: &'a serde_json::Value,
    at: &str,
) -> Result<&'a serde_json::Map<String, serde_json::Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{at} must be an object"))
}

fn field<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
    at: &str,
) -> Result<&'a serde_json::Value, String> {
    object.get(key).ok_or_else(|| format!("{at} is missing"))
}

fn list(
    value: &serde_json::Value,
    at: &str,
    least: usize,
    most: usize,
) -> Result<Vec<serde_json::Value>, String> {
    let array = value
        .as_array()
        .ok_or_else(|| format!("{at} must be a list of {least} to {most}"))?;
    if array.len() < least || array.len() > most {
        return Err(format!("{at} must be a list of {least} to {most}"));
    }
    Ok(array.clone())
}

fn number(value: &serde_json::Value, at: &str, least: f64, most: f64) -> Result<f64, String> {
    match value.as_f64() {
        Some(number) if number >= least && number <= most => Ok(number),
        _ => Err(format!("{at} must be a number from {least} to {most}")),
    }
}

fn optional_number(
    object: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    at: &str,
    least: f64,
    most: f64,
    fallback: f64,
) -> Result<f64, String> {
    match object.get(key) {
        None => Ok(fallback),
        Some(value) => number(value, at, least, most),
    }
}

fn flag(value: Option<&serde_json::Value>, at: &str) -> Result<bool, String> {
    match value {
        None => Ok(false),
        Some(serde_json::Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(format!("{at} must be true or false")),
    }
}

fn pair(value: &serde_json::Value, at: &str, least: f64, most: f64) -> Result<Point, String> {
    let items = list(value, at, 2, 2)?;
    Ok([
        number(&items[0], at, least, most)?,
        number(&items[1], at, least, most)?,
    ])
}

fn mirrored(points: &[Point]) -> Vec<Point> {
    points.iter().map(|[s, n]| [*s, -*n]).collect()
}

/// A Catmull-Rom curve through `points`, closed into a loop or open from the first to the last.
fn smooth(points: &[Point], closed: bool) -> Vec<Point> {
    let count = points.len();
    let at = |index: isize| -> Point {
        let index = if closed {
            index.rem_euclid(count as isize) as usize
        } else {
            index.clamp(0, count as isize - 1) as usize
        };
        points[index]
    };
    let segments = if closed {
        count
    } else {
        count.saturating_sub(1)
    };
    let mut out = Vec::with_capacity(segments * SMOOTHNESS + 1);
    for i in 0..segments {
        let p0 = at(i as isize - 1);
        let p1 = at(i as isize);
        let p2 = at(i as isize + 1);
        let p3 = at(i as isize + 2);
        for k in 0..SMOOTHNESS {
            let t = k as f64 / SMOOTHNESS as f64;
            let along = |axis: usize| {
                0.5 * (2.0 * p1[axis]
                    + (p2[axis] - p0[axis]) * t
                    + (2.0 * p0[axis] - 5.0 * p1[axis] + 4.0 * p2[axis] - p3[axis]) * t * t
                    + (3.0 * p1[axis] - p0[axis] - 3.0 * p2[axis] + p3[axis]) * t * t * t)
            };
            out.push([along(0), along(1)]);
        }
    }
    if !closed {
        out.push(points[count - 1]);
    }
    out
}

fn read_part(raw: &serde_json::Value, at: &str) -> Result<Vec<Part>, String> {
    let part = values(raw, at)?;
    let cut = flag(part.get("cut"), &format!("{at}.cut"))?;
    let mirror = flag(part.get("mirror"), &format!("{at}.mirror"))?;
    let tone = match part.get("tone") {
        None => None,
        Some(value) => Some(number(value, &format!("{at}.tone"), 0.0, 2.0)?),
    };
    let kind = ["polygon", "smooth", "half", "ellipse", "line"]
        .into_iter()
        .find(|kind| part.contains_key(*kind))
        .ok_or_else(|| format!("{at} must have one of polygon, smooth, half, ellipse, line"))?;
    let path = format!("{at}.{kind}");
    if kind == "ellipse" {
        let items = list(field(part, kind, &path)?, &path, 4, 4)?;
        let s = number(&items[0], &path, -0.1, 1.1)?;
        let middle = number(&items[1], &path, -0.6, 0.6)?;
        let along = number(&items[2], &path, 0.004, 0.6)?;
        let across = number(&items[3], &path, 0.004, 0.6)?;
        let one = |side: f64| Part {
            shape: PartShape::Ellipse {
                center: [s, side * middle],
                radius: [along, across],
            },
            cut,
            tone,
        };
        return Ok(if mirror {
            vec![one(1.0), one(-1.0)]
        } else {
            vec![one(1.0)]
        });
    }
    let raw_points = list(field(part, kind, &path)?, &path, 2, MOST_POINTS)?;
    let mut points = Vec::with_capacity(raw_points.len());
    for (index, point) in raw_points.iter().enumerate() {
        let at_point = format!("{path}[{index}]");
        let items = list(point, &at_point, 2, 2)?;
        points.push([
            number(&items[0], &at_point, -0.1, 1.1)?,
            number(&items[1], &at_point, -0.6, 0.6)?,
        ]);
    }
    let mut sides = vec![points.clone()];
    if mirror {
        sides.push(mirrored(&points));
    }
    if kind == "line" {
        let width = number(
            field(part, "width", &format!("{at}.width"))?,
            &format!("{at}.width"),
            0.004,
            0.6,
        )?;
        return Ok(sides
            .into_iter()
            .map(|points| Part {
                shape: PartShape::Line { points, width },
                cut,
                tone,
            })
            .collect());
    }
    let mut parts = Vec::with_capacity(sides.len());
    for outline in sides {
        let shape = if kind == "polygon" {
            PartShape::Polygon(outline)
        } else if kind == "smooth" {
            PartShape::Polygon(smooth(&outline, true))
        } else {
            let half = smooth(&outline, false);
            let mut closed = half.clone();
            let mut back = mirrored(&half);
            back.reverse();
            closed.extend(back);
            PartShape::Polygon(closed)
        };
        parts.push(Part { shape, cut, tone });
    }
    Ok(parts)
}

fn read_course(
    raw: &serde_json::Map<String, serde_json::Value>,
    at: &str,
) -> Result<Course, String> {
    let kind = field(raw, "kind", &format!("{at}.kind"))?
        .as_str()
        .ok_or_else(|| format!("{at}.kind must be one of loop, pass, hover"))?;
    let drift = optional_number(raw, "drift", &format!("{at}.drift"), 0.0, 0.2, 0.0)?;
    match kind {
        "loop" => Ok(Course::Loop {
            center: pair(
                field(raw, "center", &format!("{at}.center"))?,
                &format!("{at}.center"),
                -0.5,
                1.5,
            )?,
            radius: pair(
                field(raw, "radius", &format!("{at}.radius"))?,
                &format!("{at}.radius"),
                0.01,
                1.0,
            )?,
            reverse: flag(raw.get("reverse"), &format!("{at}.reverse"))?,
        }),
        "pass" => Ok(Course::Pass {
            y: number(
                field(raw, "y", &format!("{at}.y"))?,
                &format!("{at}.y"),
                -0.2,
                1.2,
            )?,
            drift,
            direction: if raw.get("direction").and_then(serde_json::Value::as_f64) == Some(-1.0) {
                -1.0
            } else {
                1.0
            },
            slope: optional_number(raw, "slope", &format!("{at}.slope"), -45.0, 45.0, 0.0)?,
            spin: optional_number(raw, "spin", &format!("{at}.spin"), -720.0, 720.0, 0.0)?,
        }),
        "hover" => Ok(Course::Hover {
            at: pair(
                field(raw, "at", &format!("{at}.at"))?,
                &format!("{at}.at"),
                -0.5,
                1.5,
            )?,
            drift,
            heading: optional_number(raw, "heading", &format!("{at}.heading"), -360.0, 360.0, 0.0)?,
            sway: optional_number(raw, "sway", &format!("{at}.sway"), 0.0, 90.0, 0.0)?,
        }),
        _ => Err(format!("{at}.kind must be one of loop, pass, hover")),
    }
}
