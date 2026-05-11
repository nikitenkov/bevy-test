use super::*;

#[test]
fn priority_summary_reports_balanced_defaults() {
    let mut world = World::new();
    let settlement = world.spawn(SettlementLaborPriorities::default()).id();
    let diagnostics = collect_settlement_diagnostics_snapshot(&mut world, Some(settlement));

    assert_eq!(
        build_priority_summary_text(&diagnostics),
        "Balanced: every work category is set to 1."
    );
}
