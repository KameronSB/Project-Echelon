//! These actions are editor intentions. Only publication crosses the simulation boundary.
use super::*;
use ech_sim::CompanyAllocation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Component)]
pub(crate) enum Action {
    Open,
    Close,
    Library,
    Discard,
    Keep,
    Drag,
    Collapse,
    New(FormationKind),
    Load(TemplateKey),
    Search,
    Clear,
    Copy(TemplateKey),
    Compare(TemplateKey),
    LibraryPage(bool),
    Save,
    Duplicate,
    Convert,
    Rebuild(FormationKind),
    Rename,
    Select(TemplateSlotId),
    Root,
    Expand(TemplateSlotId),
    Column(TemplateSlotId),
    Group(FormationKind),
    RepeatGroup,
    RemoveGroup,
    MoveGroup(bool),
    Battalions,
    Support,
    Slot(TemplateSlotId, bool, usize),
    CloseChoices,
    FormRegiment,
    Upgrade,
    Add(BattalionType),
    Company(CompanyKind),
    Establish(CompanyAllocation),
    Remove(usize),
    Move(usize, bool),
    Headquarters,
    Inspect,
    Report(Report),
}

impl Action {
    pub(super) fn mutates(self) -> bool {
        use Action::*;
        matches!(
            self,
            Convert
                | Rebuild(_)
                | Group(_)
                | RepeatGroup
                | RemoveGroup
                | MoveGroup(_)
                | FormRegiment
                | Upgrade
                | Add(_)
                | Company(_)
                | Establish(_)
                | Remove(_)
                | Move(_, _)
        )
    }

    pub(crate) fn help(self) -> crate::context_help::Help {
        use Action::*;
        let text = match self {
            Open => {
                "Open this country's Unit Template Library (F2). Time continues at your chosen speed."
            }
            Close => "Close this window. Unsaved changes require confirmation.",
            Library => "Return to the country library to compare or open another template.",
            Discard => "Discard the unsaved draft. Saved versions stay available.",
            Keep => "Return to this draft.",
            Collapse => "Roll up the designer for map orders, then restore the same draft.",
            Drag => {
                "Drag the title to move the designer. The map and clock remain available outside it."
            }
            New(_) => "Begin a draft with one headquarters. Use the + slots to choose units.",
            Search => {
                "Filter by name, echelon, Battalion or support. Enter finishes typing. Esc stops editing."
            }
            Clear => "Show every template owned by this country.",
            Copy(_) | Duplicate => "Save a separate design and pin the original for comparison.",
            Load(_) => {
                "Open a saved version. Editing a legacy template requires a conversion review."
            }
            Compare(_) => "Pin this version for comparison or click again to clear it.",
            LibraryPage(_) => "Browse another page of designs.",
            Save => {
                "Publish this version in the current game. Save Game also keeps it on disk. No personnel or equipment are issued."
            }
            Rebuild(_) => {
                "Begin a blank V2 draft linked to this legacy design. Keep its original version as the reference."
            }
            Convert => {
                "Review a V2 draft and compare it with this legacy version. Save separately to publish the new version."
            }
            Rename => {
                "Type a name. Enter accepts, Escape reverts and Ctrl+A selects the full name."
            }
            Select(_) | Root => "Inspect this command, its headquarters and organic roster.",
            Expand(_) => {
                "Open or close this Brigade to inspect direct Battalions or subordinate Regiments."
            }
            Column(_) => "Start a combat column under this command.",
            Group(_) => "Add an organic command. Its own headquarters is included.",
            RepeatGroup => "Repeat the command with a new HQ, organic units and support.",
            RemoveGroup => "Remove this whole command and its children from the draft.",
            MoveGroup(_) => "Move this command among its siblings. Subordinates stay attached.",
            Battalions => "Return to this command's combat slots.",
            Support => {
                "Show the selected command's support slots. Expanded staff occupies one slot."
            }
            Slot(_, true, _) => "Choose support, size, assignment and position.",
            Slot(_, false, _) => {
                "Choose a Battalion or inspect, replace, move or remove an occupied slot."
            }
            CloseChoices => "Close choices. Accepted changes stay in the draft.",
            FormRegiment => {
                "Create a new Regiment HQ for this Battalion before adding a second one."
            }
            Upgrade => {
                "Replace this draft Regiment HQ with a Brigade HQ. Nobody receives a promotion."
            }
            Add(kind) => kind.definition().purpose,
            Company(kind) => kind.definition().effect,
            Establish(CompanyAllocation::PerBattalion) => {
                "Pay for one complete platoon per direct Battalion. New recipients increase requirements."
            }
            Establish(mode) if mode.is_distributed() => {
                "Share one fixed pool across direct Battalions. See Shares for each recipient."
            }
            Establish(_) => "Keep this establishment with the owning headquarters.",
            Remove(_) => "Remove this slot from the draft.",
            Move(_, _) => "Move this slot without changing its establishment.",
            Headquarters => "Inspect the base HQ and its centrally retained support.",
            Inspect => "Show this slot's personnel, equipment and capabilities.",
            Report(_) => "Inspect projected requirements. No field unit is changed.",
        };
        crate::context_help::tip(
            text,
            match self {
                Move(_, false) | MoveGroup(false) => "Already first.",
                Move(_, true) | MoveGroup(true) => "Already last.",
                LibraryPage(false) => "Already on the first page.",
                LibraryPage(true) => "Already on the last page.",
                Clear => "The filter is empty.",
                Copy(_) | Duplicate => "Save a valid V2 template first.",
                Save => "Complete all groups, set a name and make a change first.",
                RepeatGroup => "No free command slot. Check the parent HQ's capacity.",
                _ => "Select an available command or slot.",
            },
        )
    }
}
