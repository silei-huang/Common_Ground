use super::*;
#[test]
fn policy_precedes_edge_distance_and_id_breaks_ties() {
    let mut values = vec![
        Candidate {
            id: StateId(1),
            kind: UnitKind::Player,
            height: Height::Ground,
            edge_distance: 1.,
        },
        Candidate {
            id: StateId(4),
            kind: UnitKind::Companion,
            height: Height::Air,
            edge_distance: 40.,
        },
        Candidate {
            id: StateId(2),
            kind: UnitKind::Companion,
            height: Height::Ground,
            edge_distance: 40.,
        },
        Candidate {
            id: StateId(3),
            kind: UnitKind::Animal,
            height: Height::Ground,
            edge_distance: 2.,
        },
    ];
    sort_candidates(&mut values, |kind| match kind {
        UnitKind::Companion => 0,
        UnitKind::Animal => 1,
        UnitKind::Clone => 2,
        UnitKind::Structure => 1,
        UnitKind::Player => 3,
    });
    assert_eq!(
        values.iter().map(|x| x.id.0).collect::<Vec<_>>(),
        vec![2, 4, 3, 1]
    );
}
