use super::*;

#[test]
fn transferring_the_last_corps_retires_the_empty_army_and_headquarters() {
    let mut s = fixture();
    let (home, corps) = army(&mut s, &[110, 112]);
    let (receiver, _) = army(&mut s, &[130, 140]);
    let hq = s.oob.formation(home).unwrap().hq_unit().unwrap();
    let members = s.effective_operational_manoeuvre_battalion_ids(corps);
    let transfer = s
        .preview_handoff(actor(&s), &[corps], Action::ReportTo(receiver))
        .unwrap();
    assert!(matches!(
        issue(&mut s, transfer.command()),
        CommandResult::Handoff(Outcome::Completed(_))
    ));
    assert_eq!(parent(&s, corps), Some(receiver));
    assert_eq!(
        s.effective_operational_manoeuvre_battalion_ids(corps),
        members
    );
    assert!(s.oob.effective_children(home, s.clock.elapsed()).is_empty());
    assert!(
        !s.unit(hq).unwrap().is_on_map(),
        "Empty Army HQ still occupies a hex"
    );
    assert!(!s.oob.formation(home).unwrap().is_active());
    reload(&s);
}
