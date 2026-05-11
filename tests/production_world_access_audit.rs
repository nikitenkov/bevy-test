use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum WorldAccessPattern {
    WorldQuery,
    SystemStateNewWorld,
    QueuedWorldClosure,
}
use gatherers2::prelude::*;

impl WorldAccessPattern {
    const ALL: [Self; 3] = [
        Self::WorldQuery,
        Self::SystemStateNewWorld,
        Self::QueuedWorldClosure,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::WorldQuery => "world.query*",
            Self::SystemStateNewWorld => "SystemState::new(world)",
            Self::QueuedWorldClosure => "commands.queue(|world: &mut World| ...)",
        }
    }

    fn line_numbers(self, source: &str) -> Vec<usize> {
        match self {
            Self::WorldQuery => find_substring_lines(source, "world.query"),
            Self::SystemStateNewWorld => find_system_state_new_world_lines(source),
            Self::QueuedWorldClosure => find_queued_world_closure_lines(source),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct AllowedEscapeCount {
    path: &'static str,
    pattern: WorldAccessPattern,
    count: usize,
    reason: &'static str,
}

const SKIPPED_PATH_PREFIXES: &[(&str, &str)] = &[
    (
        "src/gameplay/ui/",
        "UI-local world-access cleanup is owned by tasks/2026-04-12-1609-ui-foundational-expansion-readiness/.",
    ),
    (
        "src/gameplay/construction/",
        "Construction-local world-access boundaries are documented in src/gameplay/construction/README.md and docs/design/construction-shared-surfaces.md.",
    ),
];

const ALLOWED_ESCAPES: &[AllowedEscapeCount] = &[
    AllowedEscapeCount {
        path: "src/remote.rs",
        pattern: WorldAccessPattern::SystemStateNewWorld,
        count: 1,
        reason: "Approved BRP integration seam from task 01; task 18 narrowed remote settlement discovery and left only the runtime building placement SystemState bridge here.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/settlement/resources.rs",
        pattern: WorldAccessPattern::SystemStateNewWorld,
        count: 2,
        reason: "Task 18 centralizes BRP player-settlement lookup behind a typed PlayerControlledSettlement query so remote handlers stop scanning all entities; and inventory synchronization still bridges through SystemState.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/settlement/resources.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Settlement resource management utilizes a queued world closure for authoritative inventory adjustments.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/settlement/growth/status.rs",
        pattern: WorldAccessPattern::SystemStateNewWorld,
        count: 1,
        reason: "Task 18 centralizes BRP settlement population counts behind SettlementGrowthQueries so remote handlers reuse the canonical growth surface instead of rebuilding it ad hoc.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/settlement/growth/runtime_requests.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Task 03 introduced the settlement-growth runtime request processor as the approved central world-mutation seam for this module.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/ai/reservations/validation.rs",
        pattern: WorldAccessPattern::SystemStateNewWorld,
        count: 1,
        reason: "Tasks 09-12 move reservation cleanup onto typed processors and away from world-rebuilt validation state.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/ai/reservations/query.rs",
        pattern: WorldAccessPattern::SystemStateNewWorld,
        count: 1,
        reason: "Tasks 09-12 move reservation cleanup onto typed processors and away from world-rebuilt validation state.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/ai/reservations/query.rs",
        pattern: WorldAccessPattern::WorldQuery,
        count: 2,
        reason: "This reservation-availability helper still bridges through raw world queries; keep the debt explicit so new escapes in the file require a deliberate decision.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/economy/activity_runtime/forestry.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Forestry activity runtime utilizes a queued world closure for authoritative tree state updates during the transition to typed observers.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/economy/node_lifecycle/cleanup.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Resource node cleanup utilizes a queued world closure for authoritative removal of expired nodes.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/economy/node_lifecycle/regrowth.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 2,
        reason: "Resource node regrowth utilizes queued world closures for authoritative spawning of new nodes and state transitions.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/economy/runtime_requests.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "The queued carry-state applier remains the last economy runtime-request world seam; keep it explicit so new callbacks cannot accumulate unnoticed.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/economy/storage/runtime.rs",
        pattern: WorldAccessPattern::SystemStateNewWorld,
        count: 1,
        reason: "This probe/test helper still lives beside the runtime storage summary machinery; keep the world-backed bridge explicit until it moves behind a dedicated testing surface.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/world/bootstrap/runtime/resource_nodes.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Resource node bootstrap utilizes a queued world closure for authoritative initial placement.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/world/wildlife/herd.rs",
        pattern: WorldAccessPattern::WorldQuery,
        count: 2,
        reason: "Wildlife herd management utilizes direct world queries for diagnostic counts and member discovery.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/world/wildlife/lifecycle.rs",
        pattern: WorldAccessPattern::WorldQuery,
        count: 1,
        reason: "The observer-based runtime path is already typed; these legacy helper scans remain explicit here so they cannot spread unnoticed.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/world/wildlife/lifecycle.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Wildlife lifecycle management utilizes a queued world closure for authoritative death and carcass state transitions.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/world/wildlife/reproduction.rs",
        pattern: WorldAccessPattern::WorldQuery,
        count: 4,
        reason: "Wildlife reproduction utilizes direct world queries for diagnostic status collection and population-level scanning.",
    },
    AllowedEscapeCount {
        path: "src/gameplay/world/wildlife/reproduction.rs",
        pattern: WorldAccessPattern::QueuedWorldClosure,
        count: 1,
        reason: "Wildlife reproduction utilizes a queued world closure for authoritative birth and population expansion.",
    },
];

#[test]
fn production_world_access_escapes_stay_documented() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut rust_files = Vec::new();
    collect_rust_files(&repo_root.join("src"), &mut rust_files);
    rust_files.sort();

    let mut actual: BTreeMap<(String, WorldAccessPattern), Vec<usize>> = BTreeMap::new();

    for path in rust_files {
        let relative = relative_path(repo_root, &path);
        if should_skip_path(&relative) {
            continue;
        }

        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {relative}: {error}"));
        let filtered = mask_cfg_test_blocks(&source);

        for pattern in WorldAccessPattern::ALL {
            let lines = pattern.line_numbers(&filtered);
            if !lines.is_empty() {
                actual.insert((relative.clone(), pattern), lines);
            }
        }
    }

    let expected: BTreeMap<_, _> = ALLOWED_ESCAPES
        .iter()
        .map(|entry| ((entry.path.to_string(), entry.pattern), entry))
        .collect();

    let mut failures = Vec::new();

    for ((path, pattern), lines) in &actual {
        match expected.get(&(path.clone(), *pattern)) {
            Some(allowed) if lines.len() == allowed.count => {}
            Some(allowed) => failures.push(format!(
                "{path}: {} expected {} documented escape(s) but found {} at lines {:?}\n  reason: {}",
                pattern.label(),
                allowed.count,
                lines.len(),
                lines,
                allowed.reason
            )),
            None => failures.push(format!(
                "{path}: unexpected {} at lines {:?}\n  add a deliberate allowlist entry with a reason or narrow the code instead",
                pattern.label(),
                lines
            )),
        }
    }

    for entry in ALLOWED_ESCAPES {
        if !actual.contains_key(&(entry.path.to_string(), entry.pattern)) {
            failures.push(format!(
                "{}: stale allowlist for {}\n  expected {} documented escape(s)\n  reason: {}",
                entry.path,
                entry.pattern.label(),
                entry.count,
                entry.reason
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "production world-access audit drifted:\n\n{}",
        failures.join("\n\n")
    );
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|error| panic!("failed to read {dir:?}: {error}"));
    for entry in entries {
        let entry =
            entry.unwrap_or_else(|error| panic!("failed to read entry in {dir:?}: {error}"));
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

fn relative_path(repo_root: &Path, path: &Path) -> String {
    path.strip_prefix(repo_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn should_skip_path(path: &str) -> bool {
    SKIPPED_PATH_PREFIXES
        .iter()
        .any(|(prefix, _reason)| path.starts_with(prefix))
        || path.contains("/tests/")
        || path.contains("/testing/")
        || path.contains("/test_support/")
        || path.ends_with("/tests.rs")
        || path.ends_with("/testing.rs")
        || path.ends_with("/test_support.rs")
}

fn mask_cfg_test_blocks(source: &str) -> String {
    let mut masked = String::with_capacity(source.len());
    let mut brace_depth = 0i32;
    let mut brace_scan = BraceScanState::default();
    let mut pending_cfg_test_attr = false;
    let mut pending_cfg_test_item = false;
    let mut skip_until_depth = None::<i32>;

    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let line_has_cfg_test = trimmed.starts_with("#[cfg(test)]");
        let is_attribute_line = trimmed.starts_with("#[");
        let mask_line_now = skip_until_depth.is_some()
            || pending_cfg_test_attr
            || pending_cfg_test_item
            || line_has_cfg_test;

        if line_has_cfg_test {
            pending_cfg_test_attr = true;
        }

        if mask_line_now {
            masked.push_str(&mask_non_newline_chars(line));
        } else {
            masked.push_str(line);
        }

        let depth_before = brace_depth;
        brace_depth += brace_delta(line, &mut brace_scan);

        if line_has_cfg_test {
            let suffix = line
                .split_once(']')
                .map(|(_, suffix)| suffix)
                .unwrap_or_default();
            if suffix.contains('{') {
                skip_until_depth = Some(depth_before);
                pending_cfg_test_attr = false;
            } else if suffix.contains(';') {
                pending_cfg_test_attr = false;
            }
        } else if pending_cfg_test_attr && !trimmed.is_empty() && !is_attribute_line {
            pending_cfg_test_attr = false;
            pending_cfg_test_item = true;
            if line.contains('{') {
                skip_until_depth = Some(depth_before);
                pending_cfg_test_item = false;
            } else if line.contains(';') {
                pending_cfg_test_item = false;
            }
        } else if pending_cfg_test_item {
            if line.contains('{') {
                skip_until_depth = Some(depth_before);
                pending_cfg_test_item = false;
            } else if line.contains(';') {
                pending_cfg_test_item = false;
            }
        }

        if skip_until_depth.is_some_and(|target| brace_depth == target) {
            skip_until_depth = None;
        }
    }

    masked
}

fn mask_non_newline_chars(line: &str) -> String {
    line.chars()
        .map(|ch| if ch == '\n' { '\n' } else { ' ' })
        .collect()
}

fn find_substring_lines(source: &str, needle: &str) -> Vec<usize> {
    source
        .match_indices(needle)
        .map(|(index, _)| line_number(source, index))
        .collect()
}

fn find_system_state_new_world_lines(source: &str) -> Vec<usize> {
    find_statement_lines(source, "SystemState", "new(world)", "new(world)")
}

fn find_queued_world_closure_lines(source: &str) -> Vec<usize> {
    find_statement_lines(source, "commands.queue", "|world", "commands.queue")
}

fn find_statement_lines(
    source: &str,
    first_needle: &str,
    second_needle: &str,
    line_anchor: &str,
) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut statement_start = 0usize;

    for (index, ch) in source.char_indices() {
        if ch != ';' {
            continue;
        }

        let statement_end = index + ch.len_utf8();
        let statement = &source[statement_start..statement_end];
        if statement.contains(first_needle) && statement.contains(second_needle) {
            let anchor_offset = statement.find(line_anchor).unwrap_or(0);
            lines.push(line_number(source, statement_start + anchor_offset));
        }
        statement_start = statement_end;
    }

    lines
}

fn line_number(source: &str, index: usize) -> usize {
    source[..index]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}

#[derive(Default)]
struct BraceScanState {
    in_block_comment: bool,
}

fn brace_delta(line: &str, state: &mut BraceScanState) -> i32 {
    let bytes = line.as_bytes();
    let mut index = 0usize;
    let mut delta = 0i32;
    let mut in_string = false;
    let mut in_char = false;
    let mut escaped = false;

    while index < bytes.len() {
        let ch = bytes[index] as char;
        let next = bytes.get(index + 1).copied().map(char::from);

        if state.in_block_comment {
            if ch == '*' && next == Some('/') {
                state.in_block_comment = false;
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }

        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            index += 1;
            continue;
        }

        if in_char {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '\'' {
                in_char = false;
            }
            index += 1;
            continue;
        }

        if ch == '/' && next == Some('/') {
            break;
        }
        if ch == '/' && next == Some('*') {
            state.in_block_comment = true;
            index += 2;
            continue;
        }
        if ch == '"' {
            in_string = true;
            index += 1;
            continue;
        }
        if ch == '\'' {
            in_char = true;
            index += 1;
            continue;
        }
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
        index += 1;
    }

    delta
}
