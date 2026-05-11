use super::super::support::probes::run_sandbox_second_wave_progression_probe;

#[test]
fn sandbox_second_wave_progression_probe_records_timing_and_side_effects() {
    let probe = run_sandbox_second_wave_progression_probe();
    let entry = probe
        .report
        .trace
        .iter()
        .find(|entry| {
            entry
                .progression
                .as_ref()
                .is_some_and(|progression| progression.newly_completed.contains(&"second_wave"))
        })
        .expect("sandbox progression probe should record the second-wave activation");
    let progression = entry
        .progression
        .as_ref()
        .expect("sandbox progression trace entry should include progression details");

    assert_eq!(
        probe.report.diagnostic_label,
        Some("sandbox-second-wave-progression")
    );
    assert_eq!(entry.second, 1);
    assert_eq!(progression.newly_completed, vec!["second_wave"]);
    assert_eq!(progression.newly_queued_sites.len(), 4);
    assert_eq!(progression.raised_targets.len(), 5);
}
