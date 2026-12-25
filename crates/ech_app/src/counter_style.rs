//! Original, font-independent military symbols and shared screen-counter metrics.
//! Face artwork, labels and hit rectangles share these logical-pixel dimensions.
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::FocusPolicy,
};
use ech_sim::FactionId;
pub(crate) mod batch;
use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
};

pub(crate) const TACTICAL_SIZE: Vec2 = Vec2::new(64.0, 34.0);
pub(crate) const OPERATIONAL_SIZE: Vec2 = Vec2::new(88.0, 38.0);
/// Geographical force totals use the same faction face, without a formation echelon.
pub(crate) const FORCE_TOTAL_SIZE: Vec2 = Vec2::new(112.0, 36.0);
pub(crate) const HQ_SIZE: Vec2 = Vec2::new(80.0, 32.0);
pub(crate) const COMPACT_ROW_SIZE: Vec2 = Vec2::new(80.0, 20.0);
pub(crate) const STACK_GAP: f32 = 2.0;
pub(crate) const MAX_COMBAT_ROWS: usize = 2;
const INK: Color = Color::srgb(1.0, 248.0 / 255.0, 231.0 / 255.0);
const INK_BYTES: [u8; 4] = [255, 248, 231, 255];
const TRACK: [u8; 4] = [20, 34, 45, 255];
const STRENGTH: [u8; 4] = [188, 222, 154, 255];
const ORGANISATION: [u8; 4] = [183, 221, 248, 255];
const SYMBOL_LEFT: f32 = 13.0;
const SYMBOL_TOP: f32 = 9.0;
const COUNT_LEFT: f32 = 41.0;
const COUNT_FONT_SIZE: f32 = 14.0;
const HQ_FONT_SIZE: f32 = 13.0;
const SMALL_FONT_SIZE: f32 = 10.5;
const OPERATIONAL_BODY_OFFSET: f32 = 4.0;
const METER_TOPS: [f32; 2] = [26.0, 30.0];
const METER_HEIGHT: f32 = 2.0;
pub(crate) const LEADER_DISTANCE: f32 = 16.0;

/// A shared occupied hex uses short rows; ordinary singleton artwork is retained.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct CounterLayout(pub(crate) bool);

/// Root, native text, artwork and picking derive their dimensions together.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CounterMetrics {
    pub(crate) size: Vec2,
    pub(crate) text_left: f32,
    pub(crate) text_top: f32,
    pub(crate) text_width: f32,
    pub(crate) font_size: f32,
    meter_tops: [f32; 2],
    meter_height: f32,
}

pub(crate) fn counter_metrics(
    content: &CounterContent,
    nominal: Vec2,
    layout: CounterLayout,
) -> CounterMetrics {
    let hq = content.symbol == CounterSymbol::Headquarters;
    let browser = content.activity == "Browse";
    let overflow = content.activity == "+";
    let mut size = if layout.0 {
        COMPACT_ROW_SIZE
    } else if hq {
        HQ_SIZE
    } else if content.symbol.force_total() {
        FORCE_TOTAL_SIZE
    } else {
        nominal
    };
    if hq {
        // Keep 13px labels, including CORPS/ARMY and the longer ARMY GP label.
        let required = content.count.chars().count() as f32 * HQ_FONT_SIZE * 0.62 + 15.;
        size.x = size.x.max((required / 2.).ceil() * 2.);
    }
    let operational = nominal == OPERATIONAL_SIZE && !hq && !layout.0;
    let body_offset = if operational && !browser && !overflow {
        OPERATIONAL_BODY_OFFSET
    } else {
        0.
    };
    let text_left = if browser {
        3.
    } else if hq {
        11.
    } else if overflow {
        10.
    } else if layout.0 {
        32.
    } else {
        COUNT_LEFT
    };
    let text_width = size.x - text_left - if hq { 4. } else { 2. };
    let preferred = if hq || layout.0 {
        HQ_FONT_SIZE
    } else if overflow || browser {
        SMALL_FONT_SIZE
    } else {
        COUNT_FONT_SIZE
    };
    CounterMetrics {
        size,
        text_left,
        text_top: if layout.0 {
            0.
        } else if hq {
            6.
        } else if content.symbol.force_total() && !content.supplement.is_empty() {
            3.
        } else {
            8. + body_offset
        },
        text_width,
        font_size: preferred.min(text_width / (content.count.chars().count().max(1) as f32 * 0.62)),
        meter_tops: if layout.0 {
            [15., 17.]
        } else {
            METER_TOPS.map(|y| y + body_offset)
        },
        meter_height: if layout.0 { 1. } else { METER_HEIGHT },
    }
}

pub(crate) fn background() -> Color {
    // The cached face image owns its opaque faction fill, including the HQ
    // silhouette. A root fill would turn the command tab back into a rectangle.
    Color::NONE
}

pub(crate) fn faction_color(faction: FactionId) -> Color {
    match faction {
        FactionId::SideA => crate::ui_theme::BLUE,
        FactionId::SideB => crate::ui_theme::RED,
    }
}

pub(crate) fn outline(selected: bool, hovered: bool) -> Color {
    if selected {
        Color::srgb_u8(255, 223, 136)
    } else if hovered {
        Color::WHITE
    } else {
        Color::srgb(0.08, 0.13, 0.17)
    }
}

/// Explicit physical or local selection keeps its gold edge. Counters shown
/// through a command use that command's stripe, with the same selection ticks.
pub(crate) fn selection_outline(selection: Option<&Option<Color>>, hovered: bool) -> Color {
    match selection {
        Some(Some(_)) if hovered => Color::WHITE,
        Some(Some(accent)) => *accent,
        _ => outline(selection.is_some(), hovered),
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum CounterSymbol {
    // Infantry remains first so the ordered micro-stack range starts here.
    Infantry,
    MotorisedInfantry,
    CavalryRecon,
    MotorisedRecon,
    ArmouredCarRecon,
    LightArmour,
    Support(SupportMark),
    RegionalSupport(SupportMark),
    Headquarters,
    ForceTotal,
    #[default]
    Mixed,
}

/// The dot identifies indirect fire, the chevron anti-tank, the arc air
/// defence and the bridge engineers. A plus marks mixed local presence.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum SupportMark {
    Light,
    Medium,
    Heavy,
    SuperHeavy,
    LightAntiTank,
    HeavyAntiTank,
    LightAntiAir,
    HeavyAntiAir,
    Engineers,
    Mixed,
    MixedSpecialists,
}

/// Read cached physical profiles only. A mixed roster can change its support
/// classes while keeping exactly the same numerator and denominator.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct SupportCaption {
    classes: [bool; 4],
    specialists: [bool; 5],
    pub(crate) mark: Option<SupportMark>,
}

impl SupportCaption {
    pub(crate) fn read(profiles: &BTreeMap<ech_sim::CombatProfileId, usize>) -> Self {
        let mut result = Self::default();
        for profile in profiles.keys() {
            if let Some(CounterSymbol::Support(mark)) =
                profile.battalion_type().map(CounterSymbol::from)
            {
                match mark {
                    SupportMark::Light => result.classes[0] = true,
                    SupportMark::Medium => result.classes[1] = true,
                    SupportMark::Heavy => result.classes[2] = true,
                    SupportMark::SuperHeavy => result.classes[3] = true,
                    SupportMark::LightAntiTank => result.specialists[0] = true,
                    SupportMark::HeavyAntiTank => result.specialists[1] = true,
                    SupportMark::LightAntiAir => result.specialists[2] = true,
                    SupportMark::HeavyAntiAir => result.specialists[3] = true,
                    SupportMark::Engineers => result.specialists[4] = true,
                    SupportMark::Mixed | SupportMark::MixedSpecialists => continue,
                }
                result.mark = Some(if profiles.len() == 1 {
                    mark
                } else if result.classes.contains(&true) {
                    SupportMark::Mixed
                } else {
                    SupportMark::MixedSpecialists
                });
            }
        }
        result
    }

    pub(crate) fn label(self) -> Option<String> {
        let mark = self.mark?;
        if self.specialists.contains(&true) {
            if !matches!(mark, SupportMark::Mixed | SupportMark::MixedSpecialists) {
                return Some(CounterSymbol::Support(mark).label().to_owned());
            }
            // Fit all nine classes into the 31-character hover line.
            let mut labels = Vec::new();
            let [lt_at, hv_at, lt_aa, hv_aa, engineers] = self.specialists;
            for (label, present, letters) in [
                ("Art", &self.classes[..], "LMHS"),
                ("AT", &[lt_at, hv_at][..], "LH"),
                ("AA", &[lt_aa, hv_aa][..], "LH"),
            ] {
                let classes: String = letters
                    .chars()
                    .zip(present)
                    .filter_map(|(c, &p)| p.then_some(c))
                    .collect();
                if !classes.is_empty() {
                    labels.push(format!("{label} {classes}"));
                }
            }
            if engineers {
                labels.push("Eng".into());
            }
            return Some(labels.join(" · "));
        }
        let names = self
            .classes
            .into_iter()
            .zip(["light", "medium", "heavy", "super-heavy"])
            .filter_map(|(present, name)| present.then_some(name))
            .collect::<Vec<_>>();
        if names.len() == 1 {
            return Some(format!("{} artillery", names.first()?));
        }
        let initials = names
            .into_iter()
            .filter_map(|name| name.get(..1))
            .collect::<Vec<_>>()
            .join("/");
        Some(format!("Artillery · {}", initials.to_ascii_uppercase()))
    }
}

impl SupportMark {
    fn strokes(self) -> Vec<Stroke> {
        let mut strokes = match self {
            Self::Engineers => {
                return vec![
                    (3., 9., 3., 3.),
                    (3., 5., 15., 5.),
                    (9., 5., 9., 9.),
                    (15., 3., 15., 9.),
                ];
            }
            Self::MixedSpecialists => {
                vec![(2.5, 9., 5.5, 3.), (5.5, 3., 8.5, 9.), (2.5, 9., 8.5, 9.)]
            }
            Self::LightAntiTank | Self::HeavyAntiTank => {
                vec![(2.5, 9., 5.5, 3.), (5.5, 3., 8.5, 9.)]
            }
            Self::LightAntiAir | Self::HeavyAntiAir => vec![
                (2.5, 3., 3., 7.),
                (3., 7., 5.5, 9.),
                (5.5, 9., 8., 7.),
                (8., 7., 8.5, 3.),
            ],
            _ => vec![
                (4.5, 4., 6., 4.),
                (3.5, 5., 7., 5.),
                (3., 6., 7.5, 6.),
                (3.5, 7., 7., 7.),
                (4.5, 8., 6., 8.),
            ],
        };
        strokes.extend(match self {
            Self::Light | Self::LightAntiTank | Self::LightAntiAir => {
                vec![(11., 3., 11., 9.), (11., 9., 15., 9.)]
            }
            Self::Medium => vec![
                (9.5, 9., 9.5, 3.),
                (9.5, 3., 12.5, 6.),
                (12.5, 6., 15.5, 3.),
                (15.5, 3., 15.5, 9.),
            ],
            Self::Heavy | Self::HeavyAntiTank | Self::HeavyAntiAir => {
                vec![(11., 3., 11., 9.), (11., 6., 15., 6.), (15., 3., 15., 9.)]
            }
            Self::SuperHeavy => vec![
                (15., 3., 10., 3.),
                (10., 3., 10., 6.),
                (10., 6., 15., 6.),
                (15., 6., 15., 9.),
                (15., 9., 10., 9.),
            ],
            Self::Mixed | Self::MixedSpecialists => {
                vec![(10., 6., 15., 6.), (12.5, 3.5, 12.5, 8.5)]
            }
            Self::Engineers => Vec::new(),
        });
        strokes
    }
}

impl From<ech_sim::BattalionType> for CounterSymbol {
    fn from(kind: ech_sim::BattalionType) -> Self {
        use ech_sim::BattalionType;
        match kind {
            BattalionType::Infantry => Self::Infantry,
            BattalionType::MotorisedInfantry => Self::MotorisedInfantry,
            BattalionType::CavalryRecon => Self::CavalryRecon,
            BattalionType::MotorisedRecon => Self::MotorisedRecon,
            BattalionType::ArmouredCarRecon => Self::ArmouredCarRecon,
            BattalionType::LightArmour => Self::LightArmour,
            BattalionType::LightArtillery => Self::Support(SupportMark::Light),
            BattalionType::MediumArtillery => Self::Support(SupportMark::Medium),
            BattalionType::HeavyArtillery => Self::Support(SupportMark::Heavy),
            BattalionType::SuperHeavyArtillery => Self::Support(SupportMark::SuperHeavy),
            BattalionType::LightAntiTank => Self::Support(SupportMark::LightAntiTank),
            BattalionType::HeavyAntiTank => Self::Support(SupportMark::HeavyAntiTank),
            BattalionType::LightAntiAir => Self::Support(SupportMark::LightAntiAir),
            BattalionType::HeavyAntiAir => Self::Support(SupportMark::HeavyAntiAir),
            BattalionType::CombatEngineer => Self::Support(SupportMark::Engineers),
        }
    }
}

impl CounterSymbol {
    pub(crate) fn force_total(self) -> bool {
        matches!(self, Self::ForceTotal | Self::RegionalSupport(_))
    }

    pub(crate) fn for_unit(unit: &ech_sim::Unit) -> Self {
        unit.battalion_type().map_or(Self::Headquarters, Self::from)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Infantry => "infantry",
            Self::MotorisedInfantry => "motorised infantry",
            Self::CavalryRecon => "cavalry recon",
            Self::MotorisedRecon => "motorised recon",
            Self::ArmouredCarRecon => "armoured car recon",
            Self::LightArmour => "light armour",
            Self::Support(mark) | Self::RegionalSupport(mark) => match mark {
                SupportMark::Light => "light artillery",
                SupportMark::Medium => "medium artillery",
                SupportMark::Heavy => "heavy artillery",
                SupportMark::SuperHeavy => "super-heavy artillery",
                SupportMark::Mixed => "mixed with artillery",
                SupportMark::LightAntiTank => "light anti-tank",
                SupportMark::HeavyAntiTank => "heavy anti-tank",
                SupportMark::LightAntiAir => "light anti-air",
                SupportMark::HeavyAntiAir => "heavy anti-air",
                SupportMark::Engineers => "combat engineers",
                SupportMark::MixedSpecialists => "mixed with specialists",
            },
            Self::Headquarters => "HQ",
            Self::Mixed | Self::ForceTotal => "mixed/unknown type",
        }
    }
}

/// Cached presentation content. Values are never command rosters or authority.
#[derive(Clone, Debug, Component, PartialEq)]
pub(crate) struct CounterContent {
    pub(crate) faction: FactionId,
    pub(crate) symbol: CounterSymbol,
    pub(crate) echelon: Option<&'static str>,
    pub(crate) count: String,
    pub(crate) activity: &'static str,
    /// Optional second line for a geographical total, e.g. separately counted HQs.
    pub(crate) supplement: String,
    pub(crate) bars: Option<(f32, f32)>,
    pub(crate) selected: bool,
}

/// Map anchor relative to this retained widget. The decorative leader never
/// changes the counter's input rectangle or participates in layout.
#[derive(Component, Default, PartialEq)]
pub(crate) struct CounterAnchor(pub(crate) Option<Vec2>);

impl Default for CounterContent {
    fn default() -> Self {
        Self {
            faction: FactionId::SideA,
            symbol: CounterSymbol::Mixed,
            echelon: None,
            count: String::new(),
            activity: "",
            supplement: String::new(),
            bars: None,
            selected: false,
        }
    }
}

impl CounterContent {
    /// Compare cached data without allocating a new label during projection.
    pub(crate) fn same_summary(&self, other: &Self) -> bool {
        self.faction == other.faction
            && self.symbol == other.symbol
            && self.echelon == other.echelon
            && self.count == other.count
            && self.activity == other.activity
            && self.supplement == other.supplement
            && self.bars == other.bars
    }
}

/// The same size is used by projection, culling, picking and retained artwork.
pub(crate) fn counter_size(content: &CounterContent, nominal: Vec2) -> Vec2 {
    counter_metrics(content, nominal, CounterLayout::default()).size
}

fn presence_label(echelon: Option<&str>) -> &'static str {
    match echelon {
        Some("II") => "BN",
        Some("III") => "REG",
        Some("X") => "BDE",
        Some("XX") => "DIV",
        Some("XXX") => "CORPS",
        Some("XXXX") => "ARMY",
        Some("XXXXX") => "ARMY GP",
        Some("Grp") => "GROUP",
        Some("F") => "FORCE",
        _ => "LOCAL",
    }
}

/// Reserve a separate strip for the mark, above the physical icon or
/// beside the formation caption. Other groups retain their text identity.
fn grade_width(mark: Option<&str>) -> f32 {
    mark.filter(|s| s.bytes().all(|b| matches!(b, b'I' | b'X')))
        .map_or(0., |s| s.len() as f32 * 5.)
}

pub(crate) type Stroke = (f32, f32, f32, f32);

pub(crate) fn symbol_strokes(symbol: CounterSymbol) -> Vec<Stroke> {
    let mut lines = vec![
        (0.7, 0.7, 17.3, 0.7),
        (17.3, 0.7, 17.3, 11.3),
        (17.3, 11.3, 0.7, 11.3),
        (0.7, 11.3, 0.7, 0.7),
    ];
    lines.extend(match symbol {
        CounterSymbol::Infantry => vec![(1., 1., 17., 11.), (1., 11., 17., 1.)],
        // Motor transport adds a pair of wheels. The single diagonal is
        // reconnaissance, the track outline denotes armour.
        CounterSymbol::MotorisedInfantry => vec![
            (1., 1., 17., 8.),
            (1., 8., 17., 1.),
            (4., 8.5, 5., 8.5),
            (13., 8.5, 14., 8.5),
        ],
        CounterSymbol::CavalryRecon => vec![(1., 11., 17., 1.)],
        CounterSymbol::MotorisedRecon => {
            vec![(1., 8., 17., 1.), (4., 8.5, 5., 8.5), (13., 8.5, 14., 8.5)]
        }
        CounterSymbol::ArmouredCarRecon | CounterSymbol::LightArmour => {
            let mut track = vec![
                (5., 3., 13., 3.),
                (13., 3., 15.5, 5.),
                (15.5, 5., 15.5, 7.),
                (15.5, 7., 13., 9.),
                (13., 9., 5., 9.),
                (5., 9., 2.5, 7.),
                (2.5, 7., 2.5, 5.),
                (2.5, 5., 5., 3.),
            ];
            if symbol == CounterSymbol::ArmouredCarRecon {
                track.push((1., 11., 17., 1.));
            }
            track
        }
        CounterSymbol::Support(mark) | CounterSymbol::RegionalSupport(mark) => mark.strokes(),
        CounterSymbol::Headquarters => vec![
            (3., 3., 3., 9.),
            (7., 3., 7., 9.),
            (3., 6., 7., 6.),
            (10., 3., 15., 3.),
            (15., 3., 15., 9.),
            (15., 9., 10., 9.),
            (10., 9., 10., 3.),
            (13., 7., 17., 11.),
        ],
        CounterSymbol::Mixed | CounterSymbol::ForceTotal => vec![
            (9., 2., 14., 6.),
            (14., 6., 9., 10.),
            (9., 10., 4., 6.),
            (4., 6., 9., 2.),
        ],
    });
    lines
}

/// Rasterise a small original line icon at four times its logical size.
pub(crate) fn glyph_image(size: UVec2, lines: &[Stroke]) -> Image {
    let resolution = size * 4;
    let mut pixels = Vec::with_capacity((resolution.x * resolution.y * 4) as usize);
    for y in 0..resolution.y {
        for x in 0..resolution.x {
            let point = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / 4.0;
            let distance = lines
                .iter()
                .map(|&(ax, ay, bx, by)| {
                    let a = Vec2::new(ax, ay);
                    let delta = Vec2::new(bx, by) - a;
                    let t =
                        ((point - a).dot(delta) / delta.length_squared().max(0.001)).clamp(0., 1.);
                    point.distance(a + delta * t)
                })
                .fold(f32::INFINITY, f32::min);
            let alpha = ((0.95 - distance) * 4.0).clamp(0., 1.);
            pixels.extend_from_slice(&[255, 248, 231, (alpha * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: resolution.x,
            height: resolution.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct TemplateKey {
    faction: FactionId,
    symbol: CounterSymbol,
    echelon: Option<&'static str>,
    browser: bool,
    overflow: bool,
    width: u32,
    height: u32,
    operational: bool,
    compact: bool,
}

#[derive(Resource, Default)]
struct CounterTemplates(
    BTreeMap<TemplateKey, Image>,
    // Weak references let session teardown and pooled widget retirement free
    // the GPU assets. Remove dead keys opportunistically on cache misses.
    BTreeMap<FaceKey, Weak<Handle<Image>>>,
);

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct FaceKey {
    template: TemplateKey,
    // Exact readiness rectangle endpoints in 4x raster pixels.
    bars: Option<(u32, u32)>,
    selected: bool,
}

/// One image holds all symbol, faction, echelon and readiness artwork. Text and
/// hit geometry stay native UI. Images are updated only on content changes;
/// camera movement never uploads pixels or creates UI entities.
#[derive(Component)]
struct CounterFace {
    count: Entity,
    activity: Entity,
    artwork: Entity,
    image: Option<Handle<Image>>,
    lease: Option<Arc<Handle<Image>>>,
    last: Option<FaceKey>,
    size: Vec2,
    nominal_size: Vec2,
    leader: Entity,
}

/// CPU-side image writes requested by the counter layer in the current frame.
/// Counts pixel payload, excluding allocator metadata and GPU staging overhead.
#[derive(Resource, Default)]
pub(crate) struct CounterUploadDiagnostics {
    pub(crate) uploads: u64,
    pub(crate) bytes: u64,
    pub(crate) cloned_bytes: u64,
}

pub(crate) struct CounterStylePlugin;
impl Plugin for CounterStylePlugin {
    fn build(&self, app: &mut App) {
        batch::register(app);
        app.init_resource::<CounterTemplates>()
            .init_resource::<CounterUploadDiagnostics>()
            .add_systems(
                PostUpdate,
                (update_faces, update_leaders)
                    .chain()
                    .after(crate::selection::PointerUiGeometryResolved)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

fn absolute(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        width: px(width),
        height: px(height),
        ..default()
    }
}

fn label(parent: &mut ChildSpawnerCommands, node: Node, size: f32) -> Entity {
    parent
        .spawn((
            node,
            Text::default(),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(INK),
            TextLayout::no_wrap(),
            FocusPolicy::Pass,
        ))
        .id()
}

/// All dimensions include the separated echelon header and decorative marks.
pub(crate) fn spawn_counter(commands: &mut Commands, size: Vec2) -> Entity {
    let mut face = None;
    let mut node = absolute(0., 0., size.x, size.y);
    node.border = UiRect::all(px(1));
    node.display = Display::None;
    let entity = commands
        .spawn((
            Name::new("Compact military counter"),
            node,
            BackgroundColor(background()),
            BorderColor::all(outline(false, false)),
            CounterContent::default(),
            CounterLayout::default(),
            CounterAnchor::default(),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            let leader = parent
                .spawn((
                    absolute(0., 0., 0., 1.),
                    BackgroundColor(Color::srgba(0.84, 0.87, 0.83, 0.65)),
                    UiTransform::default(),
                    FocusPolicy::Pass,
                    Visibility::Hidden,
                    ZIndex(-1),
                ))
                .id();
            let artwork = parent
                .spawn((
                    absolute(0., 0., size.x - 2., size.y - 2.),
                    ImageNode::default(),
                    FocusPolicy::Pass,
                ))
                .id();
            let count = label(
                parent,
                absolute(COUNT_LEFT, 8., size.x - COUNT_LEFT - 2., 17.),
                14.,
            );
            let activity = label(parent, absolute(size.x - 13., 0., 11., 11.), 10.);
            face = Some(CounterFace {
                count,
                activity,
                artwork,
                image: None,
                lease: None,
                last: None,
                size,
                nominal_size: size,
                leader,
            });
        })
        .id();
    if let Some(face) = face {
        commands.entity(entity).insert(face);
    }
    entity
}

#[allow(clippy::type_complexity)]
fn update_leaders(
    faces: Query<
        (&CounterAnchor, &CounterContent, &CounterFace),
        Or<(Changed<CounterAnchor>, Changed<CounterContent>)>,
    >,
    mut leaders: Query<(&mut Node, &mut UiTransform, &mut Visibility)>,
) {
    for (anchor, content, face) in &faces {
        let Ok((mut node, mut transform, mut visibility)) = leaders.get_mut(face.leader) else {
            continue;
        };
        let Some(anchor) = anchor.0.filter(|point| point.is_finite()) else {
            *visibility = Visibility::Hidden;
            continue;
        };
        let edge = anchor.clamp(Vec2::ZERO, face.size);
        let delta = anchor - edge;
        if !content.selected && delta.length() <= LEADER_DISTANCE {
            *visibility = Visibility::Hidden;
            continue;
        }
        let center = (anchor + edge) * 0.5;
        *node = absolute(
            center.x - delta.length() * 0.5,
            center.y - 0.5,
            delta.length(),
            1.,
        );
        *transform = UiTransform::from_rotation(Rot2::radians(delta.y.atan2(delta.x)));
        *visibility = Visibility::Inherited;
    }
}

fn rectangle(image: &mut Image, min: Vec2, max: Vec2, color: [u8; 4]) {
    let width = image.texture_descriptor.size.width as usize;
    let height = image.texture_descriptor.size.height as usize;
    let Some(data) = image.data.as_mut() else {
        return;
    };
    let x0 = ((min.x * 4.).max(0.) as usize).min(width);
    let x1 = ((max.x * 4.).max(0.) as usize).min(width);
    let y0 = ((min.y * 4.).max(0.) as usize).min(height);
    let y1 = ((max.y * 4.).max(0.) as usize).min(height);
    for y in y0..y1 {
        if let Some(row) = data.get_mut((y * width + x0) * 4..(y * width + x1) * 4) {
            for pixel in row.as_chunks_mut::<4>().0 {
                pixel.copy_from_slice(&color);
            }
        }
    }
}

fn template(key: &TemplateKey) -> Image {
    let headquarters = key.symbol == CounterSymbol::Headquarters;
    let mut lines = Vec::new();
    if !key.browser {
        lines.extend(match key.faction {
            FactionId::SideA => vec![(3., 20., 6., 12.), (6., 12., 9., 20.), (4., 17., 8., 17.)],
            FactionId::SideB => vec![
                (3., 12., 3., 20.),
                (3., 12., 8., 12.),
                (8., 12., 8., 16.),
                (8., 16., 3., 16.),
                (8., 16., 8., 20.),
                (8., 20., 3., 20.),
            ],
        });
    }
    if !key.overflow && !key.browser && !headquarters {
        lines.extend(symbol_strokes(key.symbol).into_iter().map(|(a, b, c, d)| {
            (
                a * 1.4 + SYMBOL_LEFT - 1.,
                b * 1.25 + SYMBOL_TOP - 1.,
                c * 1.4 + SYMBOL_LEFT - 1.,
                d * 1.25 + SYMBOL_TOP - 1.,
            )
        }));
    }
    if key.operational && !key.browser && !key.overflow {
        for (_, top, _, bottom) in &mut lines {
            *top += OPERATIONAL_BODY_OFFSET;
            *bottom += OPERATIONAL_BODY_OFFSET;
        }
    }
    if key.compact {
        for (left, top, right, bottom) in &mut lines {
            *left *= 0.75;
            *right *= 0.75;
            *top = *top * 0.68 - 1.;
            *bottom = *bottom * 0.68 - 1.;
        }
    }
    // Compact HQ rows need their full height for the grade-specific HQ
    // label. A geographical total or stack can never acquire an echelon.
    let mark = key.echelon.filter(|mark| {
        !key.browser
            && !key.overflow
            && !key.symbol.force_total()
            && (!key.compact || !headquarters && *mark == "II")
    });
    if let Some(mark) = mark {
        let (left, top, bottom) = if key.compact {
            (9., 0.7, 2.5)
        } else if headquarters {
            (12., 1.5, 5.5)
        } else if key.operational {
            (12., 2.5, 7.5)
        } else {
            (12., 0.7, 5.7)
        };
        for (i, letter) in mark.chars().enumerate() {
            let x = left + i as f32 * 5.;
            if letter == 'I' {
                lines.push((x + 2., top, x + 2., bottom));
            } else if letter == 'X' {
                lines.extend([
                    (x + 0.5, top, x + 4.5, bottom),
                    (x + 0.5, bottom, x + 4.5, top),
                ]);
            }
        }
    }
    let size = UVec2::new(key.width - 2, key.height - 2);
    let mut image = glyph_image(size, &[]);
    let color = faction_color(key.faction).to_srgba().to_u8_array();
    if headquarters {
        // A command tab and short staff are part of the bounded widget, not
        // separate map entities. The primary native label names the actual HQ.
        let trim = if key.compact { 2. } else { 4. };
        let bottom = size.y as f32 - trim;
        let tab_right = (15. + grade_width(mark)).max(23.);
        rectangle(
            &mut image,
            Vec2::new(0., trim),
            Vec2::new(size.x as f32, bottom),
            TRACK,
        );
        rectangle(
            &mut image,
            Vec2::new(1., trim + 1.),
            Vec2::new(size.x as f32 - 1., bottom - 1.),
            color,
        );
        rectangle(
            &mut image,
            Vec2::new(9., 0.),
            Vec2::new(tab_right, trim + 2.),
            TRACK,
        );
        rectangle(
            &mut image,
            Vec2::new(10., 1.),
            Vec2::new(tab_right - 1., trim + 3.),
            color,
        );
        rectangle(
            &mut image,
            Vec2::new(5., bottom - 1.),
            Vec2::new(6., size.y as f32),
            INK_BYTES,
        );
    } else {
        rectangle(&mut image, Vec2::ZERO, size.as_vec2(), color);
    }
    let strokes = glyph_image(size, &lines);
    if let (Some(background), Some(foreground)) = (image.data.as_mut(), strokes.data.as_ref()) {
        for (dst, src) in background
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(foreground.as_chunks::<4>().0)
        {
            let alpha = u16::from(src[3]);
            if alpha > 0 {
                for channel in 0..3 {
                    dst[channel] = ((u16::from(src[channel]) * alpha
                        + u16::from(dst[channel]) * (255 - alpha))
                        / 255) as u8;
                }
                dst[3] = dst[3].max(src[3]);
            }
        }
    }
    image
}

/// The old painter quantized readiness to basis points and then truncated the
/// rectangle endpoint to a 4x raster coordinate. Preserve that exact pixel.
fn readiness_raster_endpoint(value: f32, width: f32) -> u32 {
    let fraction = (value.clamp(0., 1.) * 10_000.) as u16;
    ((3. + (width - 8.) * f32::from(fraction) / 10_000.) * 4.).max(0.) as u32
}

fn paint_face_overlays(image: &mut Image, key: &FaceKey, metrics: CounterMetrics) {
    if let Some((strength, organisation)) = key.bars {
        for (endpoint, y, color) in [
            (strength, metrics.meter_tops[0], STRENGTH),
            (organisation, metrics.meter_tops[1], ORGANISATION),
        ] {
            rectangle(
                image,
                Vec2::new(3., y),
                Vec2::new(metrics.size.x - 5., y + metrics.meter_height),
                TRACK,
            );
            rectangle(
                image,
                Vec2::new(3., y),
                Vec2::new(endpoint as f32 / 4., y + metrics.meter_height),
                color,
            );
        }
    }
    // Selection marks have the same final paint precedence over the bars.
    if key.selected {
        let width = metrics.size.x - 2.;
        let height = metrics.size.y - 2.;
        for (min, max) in [
            (Vec2::ZERO, Vec2::new(7., 2.)),
            (Vec2::ZERO, Vec2::new(2., 7.)),
            (Vec2::new(width - 7., height - 2.), Vec2::new(width, height)),
            (Vec2::new(width - 2., height - 7.), Vec2::new(width, height)),
        ] {
            rectangle(image, min, max, [255, 241, 192, 255]);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_faces(
    mut faces: Query<
        (Entity, &CounterContent, &CounterLayout, &mut CounterFace),
        Or<(Changed<CounterContent>, Changed<CounterLayout>)>,
    >,
    mut templates: ResMut<CounterTemplates>,
    mut assets: ResMut<Assets<Image>>,
    mut texts: Query<&mut Text>,
    mut nodes: Query<&mut Node>,
    mut fonts: Query<&mut TextFont>,
    mut images: Query<&mut ImageNode>,
    mut diagnostics: Option<ResMut<CounterUploadDiagnostics>>,
    mut batch: Option<ResMut<batch::CounterBatch>>,
) {
    if let Some(value) = diagnostics.as_deref_mut() {
        *value = CounterUploadDiagnostics::default();
        if let Some(b) = batch.as_mut().filter(|b| b.uploaded) {
            value.uploads = 1;
            value.bytes = b.uploaded_bytes();
            b.uploaded = false;
        }
    }
    for (entity, content, layout, mut face) in &mut faces {
        if content.count.is_empty() {
            continue;
        }
        let browser = content.activity == "Browse";
        let overflow = content.activity == "+";
        let headquarters = content.symbol == CounterSymbol::Headquarters;
        let force_total = content.symbol.force_total();
        let operational = !headquarters && face.nominal_size == OPERATIONAL_SIZE;
        let metrics = counter_metrics(content, face.nominal_size, *layout);
        if face.size != metrics.size {
            face.size = metrics.size;
        }
        let activity = if force_total {
            content.supplement.clone()
        } else if browser || (headquarters && content.activity != "»") {
            String::new()
        } else if operational && !overflow {
            format!("{}  {}", presence_label(content.echelon), content.activity)
        } else {
            content.activity.to_owned()
        };
        let primary = if headquarters && !content.count.ends_with("HQ") {
            "HQ"
        } else {
            content.count.as_str()
        };
        for (entity, value) in [(face.count, primary), (face.activity, activity.as_str())] {
            if let Ok(mut text) = texts.get_mut(entity)
                && text.as_str() != value
            {
                text.0 = value.to_owned();
            }
        }
        if let Ok(mut node) = nodes.get_mut(entity)
            && (node.width, node.height) != (px(face.size.x), px(face.size.y))
        {
            node.width = px(face.size.x);
            node.height = px(face.size.y);
        }
        if let Ok(mut node) = nodes.get_mut(face.artwork)
            && (node.width, node.height) != (px(face.size.x - 2.), px(face.size.y - 2.))
        {
            node.width = px(face.size.x - 2.);
            node.height = px(face.size.y - 2.);
        }
        if let Ok(mut node) = nodes.get_mut(face.count)
            && (node.left, node.top, node.height, node.width)
                != (
                    px(metrics.text_left),
                    px(metrics.text_top),
                    px(18.),
                    px(metrics.text_width),
                )
        {
            node.left = px(metrics.text_left);
            node.top = px(metrics.text_top);
            node.height = px(18.);
            node.width = px(metrics.text_width);
        }
        if let Ok(mut font) = fonts.get_mut(face.count)
            && font.font_size != FontSize::Px(metrics.font_size)
        {
            font.font_size = FontSize::Px(metrics.font_size);
        }
        if let Ok(mut node) = nodes.get_mut(face.activity) {
            let header_left = 15. + grade_width(content.echelon);
            let left = px(if force_total {
                COUNT_LEFT
            } else if operational && !overflow {
                header_left
            } else {
                face.size.x - 13.
            });
            let top = px(if layout.0 || content.activity == "»" {
                0.
            } else if force_total {
                21.
            } else if headquarters {
                5.
            } else {
                0.
            });
            let width = px(if force_total {
                face.size.x - COUNT_LEFT - 2.
            } else if operational && !overflow {
                face.size.x - header_left - 3.
            } else {
                11.
            });
            if (node.left, node.top, node.width) != (left, top, width) {
                node.left = left;
                node.top = top;
                node.width = width;
            }
        }
        let key = FaceKey {
            template: TemplateKey {
                faction: content.faction,
                symbol: content.symbol,
                echelon: content.echelon,
                browser,
                overflow,
                width: face.size.x as u32,
                height: face.size.y as u32,
                operational,
                compact: layout.0,
            },
            bars: content.bars.filter(|_| !headquarters).map(|(s, o)| {
                (
                    readiness_raster_endpoint(s, face.size.x),
                    readiness_raster_endpoint(o, face.size.x),
                )
            }),
            selected: content.selected,
        };
        if face.last.as_ref() == Some(&key) {
            continue;
        }
        // Count and activity are separate native labels. Equal painted faces
        // share one immutable GPU texture until a widget changes its artwork.
        if let Some(lease) = templates.1.get(&key).and_then(Weak::upgrade) {
            face.image = Some(lease.as_ref().clone());
            face.lease = Some(lease);
        } else {
            if templates.1.len() > 256 && templates.1.len().is_multiple_of(64) {
                templates.1.retain(|_, handle| handle.strong_count() > 0);
            }
            let exclusive = face
                .lease
                .take()
                .is_some_and(|lease| Arc::strong_count(&lease) == 1);
            if !exclusive {
                face.image = None;
            }
            // The base and selection artwork are unchanged for readiness-only
            // updates. Overwrite both existing meter tracks and selection corners
            // in place and retain the same asset and allocation.
            let reused = face.last.as_ref().is_some_and(|last| {
                last.template == key.template
                    && last.selected == key.selected
                    && last.bars.is_some()
                    && key.bars.is_some()
            });
            if reused
                && let Some(handle) = &face.image
                && let Some(mut image) = assets.get_mut(handle)
            {
                paint_face_overlays(&mut image, &key, metrics);
                if let Some(value) = diagnostics.as_deref_mut() {
                    value.uploads += 1;
                    value.bytes += image.data.as_ref().map_or(0, |data| data.len() as u64);
                }
            } else {
                let mut image = templates
                    .0
                    .entry(key.template.clone())
                    .or_insert_with(|| template(&key.template))
                    .clone();
                paint_face_overlays(&mut image, &key, metrics);
                if let Some(value) = diagnostics.as_deref_mut() {
                    let bytes = image.data.as_ref().map_or(0, |data| data.len() as u64);
                    value.uploads += 1;
                    value.bytes += bytes;
                    value.cloned_bytes += bytes;
                }
                if let Some(handle) = &face.image
                    && let Some(mut existing) = assets.get_mut(handle)
                {
                    *existing = image;
                } else {
                    face.image = Some(assets.add(image));
                }
            }
            if let Some(handle) = &face.image {
                let lease = Arc::new(handle.clone());
                templates.1.insert(key.clone(), Arc::downgrade(&lease));
                face.lease = Some(lease);
            }
        }
        if let Some(handle) = &face.image
            && let Ok(mut node) = images.get_mut(face.artwork)
            && node.image != *handle
        {
            node.image = handle.clone();
        }
        face.last = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(content: CounterContent) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<CounterTemplates>()
            .add_systems(Startup, |mut commands: Commands| {
                spawn_counter(&mut commands, TACTICAL_SIZE);
            })
            .add_systems(Update, update_faces);
        app.update();
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<CounterContent>>()
            .single(app.world())
            .unwrap();
        *app.world_mut().get_mut::<CounterContent>(root).unwrap() = content;
        app.update();
        (app, root)
    }

    fn face_image(app: &App, root: Entity) -> &Image {
        let handle = app
            .world()
            .get::<CounterFace>(root)
            .unwrap()
            .image
            .as_ref()
            .unwrap();
        app.world().resource::<Assets<Image>>().get(handle).unwrap()
    }

    fn pixel(image: &Image, x: usize, y: usize) -> &[u8] {
        let start = ((y * 4 + 2) * image.width() as usize + x * 4 + 2) * 4;
        &image.data.as_ref().unwrap()[start..start + 4]
    }

    #[test]
    fn specialised_battalion_symbols_have_unique_rasters_for_both_sides() {
        for faction in [FactionId::SideA, FactionId::SideB] {
            let mut artwork = std::collections::BTreeSet::new();
            for kind in ech_sim::BattalionType::ALL {
                let unit = ech_sim::Unit::new_battalion(
                    ech_sim::UnitId::new(1),
                    faction,
                    "Test",
                    ech_core::MicroHexCoord::new(-1, 0),
                    kind,
                );
                let symbol = CounterSymbol::for_unit(&unit);
                assert_eq!(symbol, CounterSymbol::from(kind));
                let (app, root) = fixture(CounterContent {
                    faction,
                    symbol,
                    echelon: Some("II"),
                    count: "1".to_owned(),
                    ..default()
                });
                assert!(
                    artwork.insert(face_image(&app, root).data.clone()),
                    "{kind:?}"
                );
            }
        }
    }

    #[test]
    fn counter_grade_is_above_hq_text_and_beside_the_formation_caption() {
        let grade = Some(crate::military::symbol(ech_sim::FormationKind::ArmyGroup));
        let (mut app, root) = fixture(CounterContent {
            symbol: CounterSymbol::Headquarters,
            echelon: grade,
            count: "ARMY GP HQ".into(),
            ..default()
        });
        for index in 0..5 {
            assert_eq!(pixel(face_image(&app, root), 14 + index * 5, 3), INK_BYTES);
        }
        let face = app.world().get::<CounterFace>(root).unwrap();
        assert_eq!(app.world().get::<Node>(face.count).unwrap().top, px(6.));
        app.world_mut()
            .get_mut::<CounterFace>(root)
            .unwrap()
            .nominal_size = OPERATIONAL_SIZE;
        *app.world_mut().get_mut::<CounterContent>(root).unwrap() = CounterContent {
            symbol: CounterSymbol::Infantry,
            echelon: grade,
            count: "1/9".into(),
            ..default()
        };
        app.update();
        let face = app.world().get::<CounterFace>(root).unwrap();
        assert_eq!(
            app.world().get::<Node>(face.activity).unwrap().left,
            px(40.)
        );
        assert_eq!(app.world().get::<Text>(face.count).unwrap().as_str(), "1/9");
        assert_eq!(pixel(face_image(&app, root), 34, 4), INK_BYTES);
    }

    #[test]
    fn compact_hq_metrics_keep_every_echelon_readable_and_share_draw_bounds() {
        for faction in [FactionId::SideA, FactionId::SideB] {
            for label in [
                "HQ",
                "REG HQ",
                "BDE HQ",
                "DIV HQ",
                "CORPS HQ",
                "ARMY HQ",
                "ARMY GP HQ",
                "FORCE HQ",
            ] {
                let content = CounterContent {
                    faction,
                    symbol: CounterSymbol::Headquarters,
                    count: label.into(),
                    ..default()
                };
                let (mut app, root) = fixture(content.clone());
                for compact in [false, true] {
                    *app.world_mut().get_mut::<CounterLayout>(root).unwrap() =
                        CounterLayout(compact);
                    app.update();
                    let metrics = counter_metrics(&content, TACTICAL_SIZE, CounterLayout(compact));
                    let face = app.world().get::<CounterFace>(root).unwrap();
                    assert_eq!(face.size, metrics.size);
                    assert_eq!(
                        app.world().get::<Node>(root).unwrap().width,
                        px(metrics.size.x)
                    );
                    assert_eq!(app.world().get::<Text>(face.count).unwrap().as_str(), label);
                    assert_eq!(
                        app.world().get::<TextFont>(face.count).unwrap().font_size,
                        FontSize::Px(13.)
                    );
                    assert!(metrics.text_left + metrics.text_width <= metrics.size.x - 2.);
                    assert!(metrics.size.x < 104.);
                    if label != "ARMY GP HQ" {
                        assert!((76. ..=84.).contains(&metrics.size.x));
                    }
                }
            }
        }
    }

    #[test]
    fn compact_combat_rows_preserve_separate_readiness_tracks_and_retained_image() {
        let (mut app, root) = fixture(CounterContent {
            symbol: CounterSymbol::Infantry,
            count: "2".into(),
            bars: Some((0.25, 0.5)),
            ..default()
        });
        let original = app.world().get::<CounterFace>(root).unwrap().image.clone();
        *app.world_mut().get_mut::<CounterLayout>(root).unwrap() = CounterLayout(true);
        app.update();
        let face = app.world().get::<CounterFace>(root).unwrap();
        assert_eq!(face.size, COMPACT_ROW_SIZE);
        assert_eq!(face.image, original);
        assert_eq!(pixel(face_image(&app, root), 5, 15), STRENGTH);
        assert_eq!(pixel(face_image(&app, root), 5, 17), ORGANISATION);
        assert_eq!(pixel(face_image(&app, root), 50, 15), TRACK);
        assert_eq!(
            pixel(face_image(&app, root), 20, 16),
            faction_color(FactionId::SideA).to_srgba().to_u8_array()
        );
    }

    #[test]
    fn macro_force_total_has_separate_hq_text_without_echelon_or_hq_silhouette() {
        let (mut app, root) = fixture(CounterContent {
            symbol: CounterSymbol::ForceTotal,
            count: "12 BN".into(),
            supplement: "HQ 2".into(),
            ..default()
        });
        let face = app.world().get::<CounterFace>(root).unwrap();
        assert_eq!(face.size, FORCE_TOTAL_SIZE);
        let count = face.count;
        let secondary = face.activity;
        let handle = face.image.clone();
        let face_key = face.last.clone();
        assert_eq!(app.world().get::<Text>(count).unwrap().as_str(), "12 BN");
        assert_eq!(app.world().get::<Text>(secondary).unwrap().as_str(), "HQ 2");
        assert_eq!(pixel(face_image(&app, root), 2, 0)[3], 255);
        assert!(!face.last.as_ref().unwrap().template.operational);
        {
            let mut content = app.world_mut().get_mut::<CounterContent>(root).unwrap();
            content.count = "HQ only".into();
            content.supplement = "HQ 1".into();
        }
        app.update();
        let face = app.world().get::<CounterFace>(root).unwrap();
        assert_eq!(face.image, handle);
        assert_eq!(face.last, face_key, "count changes need no image upload");
        assert_eq!(app.world().get::<Text>(count).unwrap().as_str(), "HQ only");
        assert_eq!(app.world().get::<Text>(secondary).unwrap().as_str(), "HQ 1");
    }

    #[test]
    fn counter_readability_both_factions_remain_majority_coloured_when_selected_or_depleted() {
        for faction in [FactionId::SideA, FactionId::SideB] {
            for symbol in [CounterSymbol::Infantry, CounterSymbol::Headquarters] {
                for selected in [false, true] {
                    let (app, root) = fixture(CounterContent {
                        faction,
                        symbol,
                        selected,
                        count: if symbol == CounterSymbol::Headquarters {
                            "CORPS HQ".into()
                        } else {
                            "4".into()
                        },
                        bars: Some((0.25, 0.50)),
                        ..default()
                    });
                    let image = face_image(&app, root);
                    let pixels = image.data.as_ref().unwrap();
                    let face_color = faction_color(faction).to_srgba().to_u8_array();
                    let filled = pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|pixel| **pixel == face_color)
                        .count();
                    assert!(
                        filled * 100 > pixels.len() / 4 * 55,
                        "{faction:?}/{symbol:?}/selected={selected} must retain a majority faction face"
                    );
                }
            }
        }
    }

    #[test]
    fn counter_readability_readiness_has_two_separated_tracks_and_hq_has_no_bars() {
        let (mut app, root) = fixture(CounterContent {
            symbol: CounterSymbol::Infantry,
            count: "1".into(),
            bars: Some((0.25, 0.50)),
            ..default()
        });
        let image = face_image(&app, root);
        assert_eq!(pixel(image, 5, 26), STRENGTH);
        assert_eq!(pixel(image, 50, 26), TRACK);
        assert_eq!(pixel(image, 5, 30), ORGANISATION);
        assert_eq!(pixel(image, 50, 30), TRACK);
        assert_eq!(
            pixel(image, 20, 28),
            faction_color(FactionId::SideA).to_srgba().to_u8_array()
        );
        let handle = app.world().get::<CounterFace>(root).unwrap().image.clone();
        {
            let mut content = app.world_mut().get_mut::<CounterContent>(root).unwrap();
            content.symbol = CounterSymbol::Headquarters;
            content.count = "DIV HQ".into();
        }
        app.update();
        let face = app.world().get::<CounterFace>(root).unwrap();
        assert_eq!(face.size, HQ_SIZE);
        assert_eq!(
            face.image, handle,
            "HQ resizing retains the existing image handle"
        );
        assert!(face.last.as_ref().unwrap().bars.is_none());
        assert_eq!(app.world().get::<Node>(root).unwrap().width, px(HQ_SIZE.x));
        // The tab/staff occupy a different silhouette from a combat rectangle.
        assert_eq!(pixel(face_image(&app, root), 2, 0)[3], 0);
        assert_eq!(pixel(face_image(&app, root), 18, 2)[3], 255);
        assert_eq!(
            app.world().get::<Text>(face.count).unwrap().as_str(),
            "DIV HQ"
        );
        app.world_mut()
            .get_mut::<CounterContent>(root)
            .unwrap()
            .symbol = CounterSymbol::Infantry;
        app.update();
        assert_eq!(
            app.world().get::<Node>(root).unwrap().width,
            px(TACTICAL_SIZE.x)
        );
        assert_eq!(
            app.world_mut().query::<&Node>().iter(app.world()).count(),
            5
        );
    }

    #[test]
    fn selected_counter_preserves_opposite_l_corner_artwork() {
        let (app, root) = fixture(CounterContent {
            symbol: CounterSymbol::Infantry,
            count: "1".into(),
            selected: true,
            bars: Some((0.5, 0.5)),
            ..default()
        });
        let image = face_image(&app, root);
        let width = (image.width() / 4) as usize;
        let height = (image.height() / 4) as usize;
        let mark = [255, 241, 192, 255];
        assert_eq!(pixel(image, 1, 5), mark);
        assert_eq!(pixel(image, 5, 1), mark);
        assert_eq!(pixel(image, width - 1, height - 5), mark);
        assert_eq!(pixel(image, width - 5, height - 1), mark);
        assert_ne!(pixel(image, width - 5, 1), mark);
        assert_ne!(pixel(image, 5, height - 1), mark);
    }

    #[test]
    fn readiness_raster_reuses_exact_pixels_and_existing_image_allocation() {
        for selected in [false, true] {
            for compact in [false, true] {
                let mut content = CounterContent {
                    symbol: CounterSymbol::Infantry,
                    count: "1".into(),
                    bars: Some((0.25, 0.50)),
                    selected,
                    ..default()
                };
                let (mut app, root) = fixture(content.clone());
                app.world_mut().init_resource::<CounterUploadDiagnostics>();
                app.world_mut().get_mut::<CounterLayout>(root).unwrap().0 = compact;
                app.update();
                let original = face_image(&app, root).data.clone();
                let handle = app.world().get::<CounterFace>(root).unwrap().image.clone();
                content.bars = Some((0.25001, 0.50001));
                *app.world_mut().get_mut::<CounterContent>(root).unwrap() = content.clone();
                app.update();
                assert_eq!(
                    app.world().resource::<CounterUploadDiagnostics>().uploads,
                    0
                );
                assert_eq!(face_image(&app, root).data, original);
                // Widen strength and shrink organisation. The latter must erase
                // old meter pixels while preserving any selected corner marks.
                content.bars = Some((0.88, 0.11));
                *app.world_mut().get_mut::<CounterContent>(root).unwrap() = content.clone();
                app.update();
                let diagnostics = app.world().resource::<CounterUploadDiagnostics>();
                assert_eq!(diagnostics.uploads, 1);
                assert_eq!(diagnostics.cloned_bytes, 0);
                assert_eq!(app.world().get::<CounterFace>(root).unwrap().image, handle);
                let (mut fresh, fresh_root) = fixture(content);
                fresh
                    .world_mut()
                    .get_mut::<CounterLayout>(fresh_root)
                    .unwrap()
                    .0 = compact;
                fresh.update();
                assert_eq!(
                    face_image(&app, root).data,
                    face_image(&fresh, fresh_root).data
                );
            }
        }
    }

    #[test]
    fn counter_style_shares_painted_art_and_isolates_widget_edits() {
        let content = CounterContent {
            symbol: CounterSymbol::Infantry,
            count: "2".into(),
            bars: Some((1., 1.)),
            ..default()
        };
        let (mut app, first) = fixture(content.clone());
        app.init_resource::<CounterUploadDiagnostics>();
        let mut commands = app.world_mut().commands();
        let second = spawn_counter(&mut commands, TACTICAL_SIZE);
        commands.entity(second).insert(CounterContent {
            count: "3".into(),
            ..content
        });
        app.world_mut().flush();
        app.update();
        let handle = |app: &App, root| app.world().get::<CounterFace>(root).unwrap().image.clone();
        let original = handle(&app, first);
        assert_eq!(original, handle(&app, second));
        assert_eq!(
            app.world().resource::<CounterUploadDiagnostics>().uploads,
            0
        );
        app.world_mut()
            .get_mut::<CounterContent>(second)
            .unwrap()
            .bars = Some((0.25, 0.5));
        app.update();
        assert_ne!(original, handle(&app, second));
        assert_eq!(pixel(face_image(&app, first), 50, 26), STRENGTH);
        assert_eq!(pixel(face_image(&app, second), 50, 26), TRACK);
        app.world_mut()
            .get_mut::<CounterContent>(second)
            .unwrap()
            .bars = Some((1., 1.));
        app.update();
        assert_eq!(original, handle(&app, second));
        assert_eq!(
            app.world().resource::<CounterUploadDiagnostics>().uploads,
            0
        );
    }

    #[test]
    fn counter_style_retains_five_nodes_and_image_handle_across_updates() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<CounterTemplates>();
        app.add_systems(Startup, |mut commands: Commands| {
            spawn_counter(&mut commands, TACTICAL_SIZE);
        });
        app.add_systems(Update, update_faces);
        app.update();
        assert_eq!(
            app.world_mut().query::<&Node>().iter(app.world()).count(),
            5
        );
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<CounterContent>>()
            .single(app.world())
            .unwrap();
        {
            let mut content = app.world_mut().get_mut::<CounterContent>(root).unwrap();
            content.count = "1".into();
            content.echelon = Some("II");
        }
        app.update();
        let handle = app
            .world()
            .get::<CounterFace>(root)
            .unwrap()
            .image
            .clone()
            .unwrap();
        app.world_mut()
            .get_mut::<CounterContent>(root)
            .unwrap()
            .selected = true;
        app.update();
        assert_eq!(
            app.world_mut().query::<&Node>().iter(app.world()).count(),
            5
        );
        assert_eq!(
            app.world().get::<CounterFace>(root).unwrap().image,
            Some(handle)
        );
        assert_eq!(app.world().resource::<CounterTemplates>().0.len(), 1);
        assert_eq!(
            app.world().get::<Node>(root).unwrap().display,
            Display::None
        );
        assert_eq!(
            app.world_mut()
                .query::<&crate::ui_theme::UiPointerSurface>()
                .iter(app.world())
                .count(),
            0
        );
    }
}
