#[test]
fn frontline_authoring_reconnects_and_retraces_then_continues_the_retained_chain() {
    let state = state();
    let baseline = state.clone();
    let chain = central_frontline_chain(&state);
    let incident = boundary_incidence(&state, FactionId::SideA);
    let mut draft = chain.clone();
    for index in (2..5).rev() {
        draft = extend_front_line_stroke(&state, FactionId::SideA, &draft, chain[index], &incident)
            .unwrap();
        assert_eq!(draft, chain[..=index]);
    }
    let caught =
        extend_front_line_stroke(&state, FactionId::SideA, &chain, chain[2], &incident).unwrap();
    assert_eq!(caught, draft);
    let repeated =
        extend_front_line_stroke(&state, FactionId::SideA, &draft, chain[2], &incident).unwrap();
    assert_eq!(repeated, draft);
    let continued =
        extend_front_line_stroke(&state, FactionId::SideA, &draft, chain[4], &incident).unwrap();
    assert_eq!(continued, chain[..5]);
    assert!(validate_front_line_edges(&state, FactionId::SideA, &continued).is_ok());
    let vertices = authored_boundary_vertices(&continued).unwrap();
    assert_eq!(
        vertices.iter().collect::<BTreeSet<_>>().len(),
        vertices.len()
    );
    assert_eq!(state, baseline);
}

#[test]
fn frontline_authoring_vertex_closure_erases_the_loop_and_rejects_zero_length() {
    let mut state = state();
    let cells = state.control().map(|(cell, _)| cell).collect::<Vec<_>>();
    for cell in cells {
        state
            .set_control(cell, TerritorialControl::Controlled(FactionId::SideB))
            .unwrap();
    }
    let center = MicroHexCoord::new(-2, -2);
    state
        .set_control(center, TerritorialControl::Controlled(FactionId::SideA))
        .unwrap();
    let baseline = state.clone();
    let incident = boundary_incidence(&state, FactionId::SideA);
    let boundary = state
        .territorial_boundary(FactionId::SideA)
        .edges()
        .to_vec();
    assert_eq!(boundary.len(), 6);
    let mut ring = vec![boundary[0]];
    let mut head = ring[0].physical_edge().unwrap().endpoints()[1];
    while ring.len() < boundary.len() {
        let next = *incident[&head]
            .iter()
            .find(|edge| !ring.contains(edge))
            .unwrap();
        head = other_boundary_endpoint(next, head).unwrap();
        ring.push(next);
    }
    assert!(validate_front_line_edges(&state, FactionId::SideA, &ring).is_err());
    assert!(validate_front_line_edges(&state, FactionId::SideA, &ring[..5]).is_ok());
    let erased =
        extend_front_line_stroke(&state, FactionId::SideA, &ring[..5], ring[5], &incident).unwrap();
    assert!(
        erased.is_empty(),
        "a new edge reconnecting to the original exact vertex removes the whole loop"
    );
    let mut tool = FrontLineToolState::default();
    tool.activate_for_test(FormationId::new(110), FactionId::SideA);
    tool.begin_boundary_stroke();
    tool.preview = erased;
    tool.finish_boundary_stroke(&state, true);
    let mut queue = CommandQueue::default();
    assert!(tool.confirm_checked(&state, &mut queue).is_err());
    assert!(queue.is_empty());
    assert!(validate_front_line_edges(&state, FactionId::SideA, &[]).is_err());
    assert_eq!(state, baseline);
}

#[test]
fn frontline_authoring_confirm_queues_canonical_edit_and_cancel_restores_committed_line() {
    let mut state = state();
    let chain = central_frontline_chain(&state);
    let id = create_front_line(&mut state, chain);
    let committed = state
        .front_line_order(id)
        .unwrap()
        .reference_edges()
        .to_vec();
    let baseline = state.clone();
    let incident = boundary_incidence(&state, FactionId::SideA);
    let canonical = extend_front_line_stroke(
        &state,
        FactionId::SideA,
        &committed,
        committed[2],
        &incident,
    )
    .unwrap();
    let mut tool = FrontLineToolState::default();
    tool.select_order(Some(id));
    assert!(tool.begin_edit(&state));
    tool.begin_boundary_stroke();
    tool.preview = canonical.clone();
    tool.finish_boundary_stroke(&state, true);
    let mut queue = CommandQueue::default();
    tool.confirm_checked(&state, &mut queue).unwrap();
    assert_eq!(
        queue.drain(),
        vec![GameCommand::ReplaceFrontLineGeometry {
            issuing_faction: FactionId::SideA,
            order_id: id,
            edges: canonical,
        }]
    );
    assert_eq!(state, baseline);
    assert!(tool.begin_edit(&state));
    tool.begin_boundary_stroke();
    tool.preview = committed[..2].to_vec();
    tool.cancel();
    assert!(tool.preview.is_empty());
    assert_eq!(
        state.front_line_order(id).unwrap().reference_edges(),
        committed
    );
    assert_eq!(state, baseline);
    assert!(
        validate_front_line_edges(&state, FactionId::SideA, &[committed[0], committed[0]]).is_err()
    );
    assert!(
        validate_front_line_edges(&state, FactionId::SideA, &[committed[0], committed[3]]).is_err()
    );
}
