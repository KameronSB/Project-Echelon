fn objective_loop_cells() -> [MicroHexCoord; 6] {
    [(4, -2), (4, -1), (4, 0), (5, 0), (5, 1), (4, 1)].map(|(q, r)| MicroHexCoord::new(q, r))
}

#[test]
fn objective_authoring_erases_loops_and_confirms_only_the_canonical_create() {
    let (state, source) = fixture();
    let baseline = state.clone();
    let mut tool = OffensiveTool::default();
    let mut queue = CommandQueue::default();
    assert!(tool.open(&state, source));
    let cells = objective_loop_cells();
    for (index, cell) in cells.iter().copied().enumerate() {
        tool.sample(&state, Some(cell), index == 0);
    }
    assert_eq!(tool.draft, cells);
    tool.sample(&state, Some(cells[2]), false);
    assert_eq!(tool.draft, cells[..3]);
    tool.sample(&state, Some(cells[2]), false);
    let continuation = [MicroHexCoord::new(3, 1), MicroHexCoord::new(3, 2)];
    for cell in continuation {
        tool.sample(&state, Some(cell), false);
    }
    let expected = cells[..3]
        .iter()
        .copied()
        .chain(continuation)
        .collect::<Vec<_>>();
    assert_eq!(tool.draft, expected);
    assert!(validate_offensive_objective(state.map(), &expected).is_ok());
    assert_eq!(state, baseline);
    assert!(queue.is_empty());
    tool.stroke = false;
    tool.confirm(&state, &mut queue);
    assert_eq!(
        queue.drain(),
        vec![GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: expected,
        }]
    );
    assert_eq!(
        state, baseline,
        "confirmation queues intent without changing authority"
    );
}

#[test]
fn objective_authoring_retraces_progressively_and_cancel_restores_committed_edit() {
    let (mut state, source) = fixture();
    let id = install_plan(&mut state, source);
    let baseline = state.clone();
    let committed = state.offensive_plan(id).unwrap().objective_cells.clone();
    let mut tool = OffensiveTool::default();
    assert!(tool.open(&state, source));
    tool.begin_edit(&state);
    let cells = objective_loop_cells();
    for (index, cell) in cells.iter().copied().enumerate() {
        tool.sample(&state, Some(cell), index == 0);
    }
    for index in (2..5).rev() {
        tool.sample(&state, Some(cells[index]), false);
        assert_eq!(tool.draft, cells[..=index]);
    }
    tool.cancel_drawing();
    assert!(!tool.drawing);
    assert!(tool.draft.is_empty());
    assert_eq!(tool.selected, Some(id));
    assert_eq!(state.offensive_plan(id).unwrap().objective_cells, committed);
    assert_eq!(state, baseline);
    tool.begin_edit(&state);
    for (index, cell) in cells.iter().copied().enumerate() {
        tool.sample(&state, Some(cell), index == 0);
    }
    tool.sample(&state, Some(cells[2]), false);
    tool.stroke = false;
    let mut queue = CommandQueue::default();
    tool.confirm(&state, &mut queue);
    assert_eq!(
        queue.drain(),
        vec![GameCommand::EditOffensivePlan {
            issuing_faction: FactionId::SideA,
            plan_id: id,
            objective_cells: cells[..3].to_vec(),
        }]
    );
    assert_eq!(state.offensive_plan(id).unwrap().objective_cells, committed);
    assert_eq!(state, baseline);
}

#[test]
fn objective_authoring_interpolated_overlap_is_erased_and_invalid_geometry_stays_invalid() {
    let (state, source) = fixture();
    let mut tool = OffensiveTool::default();
    assert!(tool.open(&state, source));
    // A new final sample interpolates through earlier retained vertices.
    for (index, (q, r)) in [(-3, -1), (-2, -1), (-2, 0), (-1, 0), (-1, -1)]
        .into_iter()
        .enumerate()
    {
        tool.sample(&state, Some(MicroHexCoord::new(q, r)), index == 0);
    }
    tool.sample(&state, Some(MicroHexCoord::new(-4, -1)), false);
    assert_eq!(
        tool.draft,
        [MicroHexCoord::new(-3, -1), MicroHexCoord::new(-4, -1)]
    );
    tool.sample(&state, None, false);
    tool.stroke = false;
    assert!(!tool.can_confirm());
    tool.sample(&state, Some(MicroHexCoord::new(-4, -1)), false);
    assert!(
        tool.can_confirm(),
        "returning to the same legal head clears an out-of-map warning"
    );
    tool.sample(&state, Some(MicroHexCoord::new(-3, -1)), false);
    assert_eq!(tool.draft.len(), 1);
    assert!(!tool.can_confirm());
    let a = MicroHexCoord::new(-3, -1);
    let b = MicroHexCoord::new(-2, -1);
    for invalid in [
        vec![a],
        vec![a, b, a],
        vec![a, MicroHexCoord::new(4, 0)],
        vec![a, MicroHexCoord::new(1000, 1000)],
    ] {
        assert!(validate_offensive_objective(state.map(), &invalid).is_err());
    }
}
