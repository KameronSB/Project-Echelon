//! Search latest owned revisions only. The index holds keys, never copies of
//! designs. A publication or a query change invalidates it, not a map tick.
use super::*;
use crate::ui_theme::widgets::{Tone, column, label, panel, row};
use bevy::ui::FocusPolicy;
use ech_sim::{FormationTemplate, TemplateLibrary};
use model::LIBRARY;

#[derive(Default)]
pub(super) struct Filter {
    query: String,
    pub focus: bool,
    source: Option<(CountryId, usize)>,
    hits: Vec<TemplateKey>,
}

fn echelon(item: &FormationTemplate) -> &'static str {
    match item
        .draft
        .groups
        .iter()
        .find(|g| g.parent.is_none())
        .map(|g| g.kind)
    {
        Some(FormationKind::Division) => "Division",
        Some(FormationKind::Brigade) => "Brigade",
        Some(FormationKind::Regiment) => "Regiment",
        _ => "Formation",
    }
}

// The catalogue uses ASCII labels. Avoid allocating one temporary String per
// Battalion on every keystroke. Player names can contain arbitrary Unicode.
fn contains(text: &str, needle: &str) -> bool {
    if text.is_ascii() {
        text.as_bytes()
            .windows(needle.len())
            .any(|part| part.eq_ignore_ascii_case(needle.as_bytes()))
    } else {
        text.to_lowercase().contains(needle)
    }
}

fn matches(item: &FormationTemplate, needle: &str) -> bool {
    needle.is_empty()
        || contains(&item.draft.name, needle)
        || contains(echelon(item), needle)
        || item.draft.groups.iter().any(|group| {
            group
                .battalions
                .iter()
                .any(|b| contains(b.kind.definition().label, needle))
                || group.companies.iter().any(|c| {
                    contains(c.definition().label, needle)
                        || contains(c.kind.definition().label, needle)
                })
        })
}

impl Filter {
    pub fn edit(&mut self) -> &mut String {
        self.source = None;
        &mut self.query
    }
    pub fn clear(&mut self) {
        self.edit().clear();
    }
    pub fn count(&self) -> usize {
        self.hits.len()
    }
    pub fn refresh(&mut self, library: &TemplateLibrary, owner: CountryId) {
        let source = Some((owner, library.revision()));
        if self.source == source {
            return;
        }
        self.source = source;
        let needle = self.query.trim().to_lowercase();
        self.hits.clear();
        self.hits.extend(
            library
                .latest(owner)
                .filter(|item| matches(item, &needle))
                .map(|item| item.key),
        );
    }
}

fn text(p: &mut ChildSpawnerCommands, title: impl Into<String>, size: f32, color: Color) {
    p.spawn((
        Text::new(title),
        label(size, if size > 15. { 650 } else { 500 }),
        TextColor(color),
        Node {
            max_width: percent(100),
            ..default()
        },
        FocusPolicy::Pass,
    ));
}

fn control(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    action: Action,
    title: impl Into<String>,
    tone: Tone,
    enabled: bool,
) {
    let wide = matches!(action, Action::New(_) | Action::Search);
    p.spawn((
        Button,
        action,
        tone,
        UiButtonEnabled(enabled),
        Node {
            flex_grow: if wide { 1. } else { 0. },
            min_width: px(0),
            min_height: px(if matches!(action, Action::New(_)) {
                42.
            } else {
                30.
            }),
            justify_content: if action == Action::Search {
                JustifyContent::FlexStart
            } else {
                JustifyContent::Center
            },
            ..tone.button()
        },
        BackgroundColor(tone.color(t, Interaction::None, enabled)),
        BorderColor::all(t.accent),
    ))
    .with_children(|p| text(p, title, 14., tone.ink(t, enabled)));
}

// The key for an edit is also the future handoff point to recruitment.
// Opening a card cannot allocate national resources or deploy a formation.
fn card(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    item: &FormationTemplate,
    pinned: bool,
) {
    let key = item.key;
    let s = &item.summary;
    let legacy = item.rules == ech_sim::TemplateRules::LegacyV1;
    let mut kinds = Vec::<(&str, usize)>::new();
    for b in item.draft.groups.iter().flat_map(|g| &g.battalions) {
        let mark = b.kind.definition().short_label;
        if let Some((_, n)) = kinds.iter_mut().find(|(k, _)| *k == mark) {
            *n += 1;
        } else {
            kinds.push((mark, 1));
        }
    }
    let mut mix = kinds
        .iter()
        .take(4)
        .map(|(k, n)| format!("{n} {k}"))
        .collect::<Vec<_>>()
        .join("   ");
    if kinds.len() > 4 {
        mix.push_str("  …");
    }
    p.spawn((
        Node {
            padding: UiRect::all(px(8.)),
            border: UiRect::left(px(3.)),
            ..column(6.)
        },
        BackgroundColor(t.row_alternate),
        BorderColor::all(if pinned { t.accent } else { t.border }),
    ))
    .with_children(|p| {
        p.spawn(Node {
            min_width: px(0.),
            ..column(2.)
        })
        .with_children(|p| {
            text(
                p,
                format!(
                    "{}   ·   {}   v{}",
                    item.draft.name,
                    echelon(item),
                    key.version
                ),
                16.,
                t.text,
            );
            text(
                p,
                format!(
                    "{} Bn    {} abstract support    {} personnel",
                    s.battalions,
                    s.companies,
                    s.personnel.total()
                ),
                13.,
                t.secondary,
            );
            text(p, mix, 12., t.accent);
        });
        p.spawn(row(6.)).with_children(|p| {
            control(
                p,
                t,
                Action::Load(key),
                if legacy { "Review V1" } else { "Edit" },
                Tone::Primary,
                true,
            );
            if !legacy {
                control(p, t, Action::Copy(key), "Duplicate", Tone::Normal, true);
            }
            control(
                p,
                t,
                Action::Compare(key),
                if pinned { "Pinned" } else { "Compare" },
                if pinned { Tone::Active } else { Tone::Normal },
                true,
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ui: &Designer,
    library: &TemplateLibrary,
    owner: CountryId,
    side: &str,
    size: Vec2,
    _guided: bool,
) {
    let top = ui.strip_height + 6.;
    let bounds = Node {
        position_type: PositionType::Absolute,
        width: px((size.x * 0.32)
            .clamp(424., 565.)
            .min((size.x - 16.).max(1.))),
        left: px(8.),
        top: px(top),
        max_height: px((size.y - top - 8.).max(1.)),
        ..panel()
    };
    p.spawn((
        Name::new("Template library"),
        Panel,
        FocusPolicy::Block,
        bounds,
        BackgroundColor(t.panel_background),
        BorderColor::all(t.border),
        UiPointerSurface,
    ))
    .with_children(|p| {
        p.spawn(row(10.)).with_children(|p| {
            text(p, "Unit Template Library", 18., t.text);
            text(p, side, 13., t.accent);
            p.spawn(Node {
                flex_grow: 1.,
                ..default()
            });
            control(p, t, Action::Close, "Close", Tone::Normal, true);
        });
        p.spawn(row(6.)).with_children(|p| {
            for (kind, mark) in [
                (FormationKind::Regiment, "III"),
                (FormationKind::Brigade, "X"),
                (FormationKind::Division, "XX"),
            ] {
                control(
                    p,
                    t,
                    Action::New(kind),
                    format!("+ {mark}  {kind:?}"),
                    Tone::Primary,
                    true,
                );
            }
        });
        search(p, t, &ui.filter);
        results(p, t, ui, library, owner);
        text(
            p,
            "Designs stay in this campaign. Use Menu › Save Game to keep them on disk.",
            13.,
            t.secondary,
        );
    });
}

fn search(p: &mut ChildSpawnerCommands, t: &OperationalUiTheme, f: &Filter) {
    let q = if f.focus {
        format!("{}|", f.query)
    } else if f.query.is_empty() {
        "Search by name, echelon or unit type".to_owned()
    } else {
        f.query.clone()
    };
    p.spawn(row(6.)).with_children(|p| {
        control(
            p,
            t,
            Action::Search,
            q,
            if f.focus { Tone::Active } else { Tone::Normal },
            true,
        );
        control(
            p,
            t,
            Action::Clear,
            "Clear",
            Tone::Normal,
            !f.query.is_empty(),
        );
    });
}

fn results(
    p: &mut ChildSpawnerCommands,
    t: &OperationalUiTheme,
    ui: &Designer,
    library: &TemplateLibrary,
    owner: CountryId,
) {
    let f = &ui.filter;
    let count = f.count();
    let page = ui.editor.library_page;
    let area = Node {
        flex_shrink: 1.,
        min_height: px(0.),
        overflow: Overflow::scroll_y(),
        ..column(5.)
    };
    p.spawn((view::Scroller,area,ScrollPosition::default())).with_children(|p|{
        if count==0 {
            if f.query.is_empty(){
                text(p,"Create your first template",18.,t.text);
                let intro="Start a Division and click + to add its first column. Time keeps running while you edit.";
                text(p,intro,14.,t.secondary);
            } else {
                text(p,"No matches. Try another name or clear the search.",14.,t.secondary);
            }
        }
        for key in f.hits.iter().skip(page*LIBRARY).take(LIBRARY) {
            if let Some(item)=library.get(*key).filter(|v|v.owner==owner) {
                card(p,t,item,ui.editor.compare==Some(*key));
            }
        }
    });
    if count > 0 {
        p.spawn(row(6.)).with_children(|p| {
            let first = 1 + page * LIBRARY;
            let last = ((page + 1) * LIBRARY).min(count);
            text(
                p,
                format!("{first}–{last} of {count} designs"),
                13.,
                t.secondary,
            );
            if count > LIBRARY {
                control(
                    p,
                    t,
                    Action::LibraryPage(false),
                    "Previous",
                    Tone::Normal,
                    page > 0,
                );
                control(
                    p,
                    t,
                    Action::LibraryPage(true),
                    "Next",
                    Tone::Normal,
                    last < count,
                );
            }
        });
    }
}
