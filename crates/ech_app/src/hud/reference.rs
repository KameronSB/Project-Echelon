//! A scrollable, non-modal reference uses the same dock and input exclusion as the inspector.
use super::*;

impl HudLayout {
    pub(super) fn reference_open(&self) -> bool {
        self.dock_open && !self.browser_pane && self.details == HudDetails::Reference
    }

    pub(super) fn toggle_reference(&mut self, review: bool) {
        if self.draft || review {
            self.feedback = "Finish or cancel the current review before opening Keys.".into();
            return;
        }
        if self.reference_open() {
            let (details, browser, open) =
                self.reference_return
                    .take()
                    .unwrap_or((HudDetails::Selection, false, true));
            self.details = details;
            self.browser_pane = browser;
            self.dock_open = open;
        } else {
            if self.details != HudDetails::Reference {
                self.reference_return = Some((self.details, self.browser_pane, self.dock_open));
            }
            self.open_details(HudDetails::Reference);
            self.menu_open = false;
        }
    }
}

const GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "Select a command",
        &[
            (
                "Left-click",
                "Replace the selection. Click empty ground to clear it. Ctrl-click toggles one unit.",
            ),
            (
                "Left-drag",
                "Start on open ground and enclose counters. Shift adds to the selection. Ctrl toggles.",
            ),
            (
                "Parent",
                "Step up the operational chain through Regiment, Division, Corps and Army. Shared commands count once.",
            ),
            ("HQ click", "Select the physical HQ alone."),
            (
                "HQ double-click",
                "Select its whole formation. Ctrl-double-click adds it to your selection.",
            ),
            (
                "Card or OOB",
                "Select a command. Ctrl-click adds or removes a command.",
            ),
            ("Stack", "Open the list to pick one counter."),
            (
                "Independent",
                "Open the HUD badge. Ctrl-click two Corps and choose Form Army, or select Armies and choose Army Gp. Review retained duties before confirming.",
            ),
        ],
    ),
    (
        "Give orders on the map",
        &[
            (
                "Right-click",
                "Move to friendly ground or advance and attack on hostile ground. Manual orders can leave coverage gaps. Units hold on arrival.",
            ),
            ("Shift + right", "Queue a leg. A plain order redirects."),
            (
                "Redeploy [B]",
                "Toggle fast transport. Right-click connected friendly ground. Cyan routes show the selected journey. Allow time to prepare, reassemble and recover Organisation. Press B again for ordinary orders.",
            ),
            (
                "Halt [H]",
                "Stop travel and clear waypoints. Resume plan releases the manual hold.",
            ),
            (
                "Move only",
                "Preview movement and right-click to move without initiating an attack. Click the tool again to restore contextual orders.",
            ),
            (
                "Attack only",
                "Right-click an adjacent enemy to attack with eligible selected units. Click the tool again for contextual orders.",
            ),
            (
                "Resume plan",
                "Release selected manual orders and holds. Existing duties can resume. Combat continues.",
            ),
            (
                "Relocate",
                "Review assembly and facing or choose an advanced tactical plan. Draw front creates a new frontline.",
            ),
            ("Space", "Pause or resume. Orders work while paused."),
            (
                "Draw front",
                "Ctrl-click an eligible border edge to propose connected frontage. Drag the border to draw a partial line; adjust endpoints before confirming.",
            ),
        ],
    ),
    (
        "Change duties",
        &[
            (
                "Empty commands",
                "Before transferring the last subordinate, use Organise → Retain command to keep an eligible HQ. Otherwise an empty command may disband after transfer. Review Disband empty command in Organise.",
            ),
            (
                "Ctrl + right",
                "On a friendly HQ or portrait, reassign selected commands or propose a temporary Battalion loan. On a friendly line, review joining that sector.",
            ),
            ("V", "Review leaving the front. Keep the parent command."),
            ("U", "Make independent. The organic parent stays on record."),
            (
                "Portrait right-click",
                "Right-click a destination portrait to review assignment. Right-click the selected command for hierarchy and duty options.",
            ),
            (
                "Inspect",
                "Operations shows the formation's local roles or a Battalion's sector, route and reason. Select the line for coverage.",
            ),
        ],
    ),
    (
        "Production and templates",
        &[
            (
                "Production [P]",
                "Assign factories to supply and equipment lines. Release a factory from another line to free capacity. Stockpiles shows national shortages.",
            ),
            (
                "Equipment",
                "Inspect the selected command or unit and set its replacement priority. With no eligible selection, review national stockpiles.",
            ),
            (
                "Templates [F2]",
                "Search your country's library or create a formation. Saving a template leaves deployed units unchanged. Use Save Game to keep it on disk.",
            ),
        ],
    ),
    (
        "Read the reports",
        &[
            (
                "Battalion types",
                "An X marks infantry, a diagonal marks reconnaissance and a track outline marks armour. Two wheel marks mean motorised. A diamond marks mixed stacks or a regional total. Inspect a Battalion for terrain costs, attack and supply.",
            ),
            (
                "Mixed commands",
                "Overview counts current Battalions, including borrowed units, once under their effective command. HQs are separate. The slowest member limits a mixed column. Check Operations for the admitted pace.",
            ),
            (
                "Force ratio",
                "Available local attack divided by the upper estimate of deployed enemy defence. 1.00× means parity. 2.00× means double. Unknown or stale estimates need more observation.",
            ),
            (
                "Reserve",
                "Held command strength is separate from local available attack. It may be committed only through an admitted order.",
            ),
            (
                "Frontage",
                "Assigned shows planned responsibility. Held counts physically present defenders. Incoming units are travelling. Empty sectors still need defenders.",
            ),
            (
                "Blocked",
                "Read the unit or formation's duty and pending reason in Inspect or Organise. Confirm a compatible change or resolve that specific duty. Combat and manual orders stay protected.",
            ),
        ],
    ),
];

pub(super) fn spawn(
    commands: &mut Commands,
    theme: &OperationalUiTheme,
    review: Option<crate::scenario_catalogue::reviews::Review>,
) {
    commands
        .spawn((
            Name::new("Command controls"),
            HudPanel::Reference,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(11)),
                row_gap: px(7),
                overflow: Overflow::scroll_y(),
                ..root_node()
            },
            ScrollPosition::default(),
            BackgroundColor(theme.panel_background),
            GlobalZIndex(30),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|panel| {
            if let Some(review) = review {
                crate::ui_theme::widgets::heading(panel, "Current test", theme);
                panel.spawn((
                    Text::new(review.briefing()),
                    crate::ui_theme::widgets::label(14., 450),
                    TextColor(theme.text),
                    Node {
                        width: percent(100),
                        flex_shrink: 0.,
                        ..default()
                    },
                ));
                if let Some(next) = review.next() {
                    panel
                        .spawn((
                            Button,
                            crate::session::Action::NextReview(next),
                            crate::ui_theme::UiButtonEnabled(true),
                            crate::ui_theme::UiPointerSurface,
                            Node {
                                width: percent(100),
                                min_height: px(32.),
                                flex_shrink: 0.,
                                padding: UiRect::all(px(6.)),
                                ..default()
                            },
                            BackgroundColor(theme.button_normal),
                        ))
                        .with_child((
                            Text::new(format!("Next test · {}", next.title)),
                            crate::ui_theme::widgets::label(14., 550),
                            TextColor(theme.text),
                        ));
                }
            }
            for &(heading, rows) in GROUPS {
                crate::ui_theme::widgets::heading(panel, heading, theme);
                for &(gesture, result) in rows {
                    panel
                        .spawn((
                            Text::new(format!("{gesture}   ")),
                            crate::ui_theme::widgets::label(14., 600),
                            TextColor(theme.accent),
                            Node {
                                width: percent(100),
                                flex_shrink: 0.,
                                ..default()
                            },
                        ))
                        .with_child((
                            TextSpan::new(result),
                            crate::ui_theme::widgets::label(14., 450),
                            TextColor(theme.text),
                        ));
                }
            }
            panel.spawn((
                Text::new("Scroll for more   ·   F1 or Esc to return"),
                crate::ui_theme::widgets::label(13., 500),
                TextColor(theme.accent),
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_returns_to_inspector_tree_or_closed_dock_without_changing_preferences() {
        for (page, browser, open) in [
            (HudDetails::Operations, false, true),
            (HudDetails::Selection, true, true),
            (HudDetails::Battle, false, false),
        ] {
            let mut hud = HudLayout {
                details: page,
                browser_pane: browser,
                dock_open: open,
                ..default()
            };
            let revision = hud.preference_revision;
            hud.toggle_reference(false);
            assert!(hud.reference_open());
            hud.toggle_reference(false);
            assert_eq!(
                (hud.details, hud.browser_pane, hud.dock_open),
                (page, browser, open)
            );
            assert_eq!(hud.preference_revision, revision);
        }
    }

    #[test]
    fn opening_reference_never_displaces_a_review() {
        let mut hud = HudLayout {
            draft: true,
            details: HudDetails::Relocation,
            ..default()
        };
        hud.toggle_reference(false);
        assert_eq!(hud.details, HudDetails::Relocation);
        assert!(hud.draft && !hud.feedback.is_empty());
        hud.draft = false;
        hud.details = HudDetails::Assignment;
        hud.toggle_reference(true);
        assert_eq!(hud.details, HudDetails::Assignment);
    }
}
