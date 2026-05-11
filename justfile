set shell := ["bash", "-cu"]

default:
    @just --list

build:
    cargo build

run:
    GATHERERS_ENABLE_REMOTE=1 cargo run --bin gatherers2

run-release:
    cargo run --release --bin gatherers2

start-variants:
    cargo run -q --bin startup_contract_probe -- --list-start-variants

run-start-variant start_variant="" seed="" start_policy="":
    #!/usr/bin/env bash
    set -euo pipefail

    runtime_env=()
    if [ -n "{{start_variant}}" ]; then
        runtime_env+=(GATHERERS_START_VARIANT="{{start_variant}}")
    fi
    if [ -n "{{seed}}" ]; then
        runtime_env+=(GATHERERS_SEED="{{seed}}")
    fi
    if [ -n "{{start_policy}}" ]; then
        runtime_env+=(GATHERERS_START_POLICY="{{start_policy}}")
    fi

    exec env "${runtime_env[@]}" cargo run --bin gatherers2

run-guided:
    just run-start-variant guided_opening

run-sandbox:
    just run-start-variant sandbox

run-bounded seed="0":
    just run-start-variant bounded_v1 "{{seed}}"

run-remote:
    GATHERERS_ENABLE_REMOTE=1 cargo run --bin gatherers2

startup-probe start_variant="" seed="" start_policy="" steps="0" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    command=(cargo run -q --bin startup_contract_probe --)
    if [ -n "{{start_variant}}" ]; then
        command+=(--start-variant "{{start_variant}}")
    fi
    if [ -n "{{seed}}" ]; then
        command+=(--seed "{{seed}}")
    fi
    if [ -n "{{start_policy}}" ]; then
        command+=(--start-policy "{{start_policy}}")
    fi
    if [ "{{steps}}" != "0" ]; then
        command+=(--steps "{{steps}}")
    fi

    if [ -n "{{output}}" ]; then
        mkdir -p "$(dirname "{{output}}")"
        "${command[@]}" > "{{output}}"
        echo "{{output}}"
    else
        "${command[@]}"
    fi

check:
    cargo check

# Fast library suite, including the always-on medium-duration guided and sandbox probes.
test:
    cargo test -q --lib

# Replays only the always-on medium-duration scenario probes from the regular suite.
medium-probes:
    cargo test -q --lib gameplay::world::tests::guided::guided_opening_medium_duration_regression_probe_stays_stable -- --exact
    cargo test -q --lib gameplay::world::tests::sandbox::sandbox_medium_duration_regression_probe_stays_stable_through_first_winter -- --exact
    cargo test -q --lib gameplay::world::tests::sandbox::sandbox_second_wave_progression_probe_records_timing_and_side_effects -- --exact

# Optional: runs the deterministic headless visual lane (requires xvfb).
# Not included in `just validate` — run explicitly when visual correctness matters.
validate-headless:
    cargo test --test visual_harness_smoke
    cargo run -q --bin visual_harness_validate

# Captures the HUD inspection panel as a cropped + zoomed PNG so agents and
# reviewers can audit resource-chip rendering, alignment, and overflow. Drives
# the running game via the startup screenshot lane, then crops the inspection
# region (top-right of the HUD) and upscales it 3x.
#
# Usage:
#   just inspection-review                                     # settlement overview (idle chrome)
#   just inspection-review start_variant seed output delay
#
# start_variant: startup variant id understood by the app (optional)
# seed:          procedural seed for generated start variants (optional)
# output:        path for the raw + cropped PNG pair under /tmp by default
# delay:         frames to wait before the capture fires
inspection-review start_variant="" seed="" output="/tmp/gatherers-inspection" delay="120":
    #!/usr/bin/env bash
    set -euo pipefail

    raw="{{output}}.png"
    crop="{{output}}-crop.png"

    runtime_env=(GATHERERS_STARTUP_SCREENSHOT="$raw" GATHERERS_STARTUP_SCREENSHOT_DELAY_FRAMES="{{delay}}")
    if [ -n "{{start_variant}}" ]; then
        runtime_env+=(GATHERERS_START_VARIANT="{{start_variant}}")
    fi
    if [ -n "{{seed}}" ]; then
        runtime_env+=(GATHERERS_SEED="{{seed}}")
    fi

    xvfb-run -a bash -lc "xdotool mousemove 400 400; env ${runtime_env[*]} cargo run -q --bin gatherers2"

    python3 -c "
    import sys
    from PIL import Image
    raw, crop = sys.argv[1], sys.argv[2]
    image = Image.open(raw)
    width, height = image.size
    # Top-right HUD column; generous window to catch overflow and neighbours.
    left = max(0, width - 320)
    right = width
    top = 96
    bottom = min(height, top + 320)
    cropped = image.crop((left, top, right, bottom))
    cropped = cropped.resize((cropped.size[0] * 3, cropped.size[1] * 3))
    cropped.save(crop)
    print('inspection panel raw:    ' + raw)
    print('inspection panel zoomed: ' + crop)
    " "$raw" "$crop"

# Writes a deterministic structural snapshot for a generated preset/seed/start-policy selection.
# Usage: just procgen-review-snapshot [preset] [seed] [start-policy] [output]
procgen-review-snapshot preset="bounded_v1" seed="0" start_policy="" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    output_path="{{output}}"
    if [ -z "$output_path" ]; then
        mkdir -p target/procgen-review
        output_path="target/procgen-review/{{preset}}-seed-{{seed}}-snapshot.json"
    else
        mkdir -p "$(dirname "$output_path")"
    fi

    command=(cargo run -q --bin procedural_review -- snapshot --preset "{{preset}}" --seed "{{seed}}")
    if [ -n "{{start_policy}}" ]; then
        command+=(--start-policy "{{start_policy}}")
    fi
    command+=(--output "$output_path")
    "${command[@]}" >/dev/null
    echo "snapshot: $output_path"

# Writes a deterministic structural diff for two generated preset/seed/start-policy selections.
# Usage: just procgen-review-diff [left-preset] [left-seed] [left-start-policy] [right-preset] [right-seed] [right-start-policy] [output]
procgen-review-diff left_preset="bounded_v1" left_seed="0" left_start_policy="" right_preset="forager_shore_v1" right_seed="7" right_start_policy="" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    output_path="{{output}}"
    if [ -z "$output_path" ]; then
        mkdir -p target/procgen-review
        output_path="target/procgen-review/{{left_preset}}-seed-{{left_seed}}-vs-{{right_preset}}-seed-{{right_seed}}-diff.json"
    else
        mkdir -p "$(dirname "$output_path")"
    fi

    command=(
        cargo run -q --bin procedural_review -- diff
        --left-preset "{{left_preset}}" --left-seed "{{left_seed}}"
        --right-preset "{{right_preset}}" --right-seed "{{right_seed}}"
    )
    if [ -n "{{left_start_policy}}" ]; then
        command+=(--left-start-policy "{{left_start_policy}}")
    fi
    if [ -n "{{right_start_policy}}" ]; then
        command+=(--right-start-policy "{{right_start_policy}}")
    fi
    command+=(--output "$output_path")
    "${command[@]}" >/dev/null
    echo "diff: $output_path"

# Writes a deterministic novelty matrix for one generated preset across multiple seeds/start-policies.
# Usage: just procgen-review-matrix [preset] [seeds] [start-policies] [output]
procgen-review-matrix preset="bounded_v1" seeds="0 1 7 19 42 256" start_policies="" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    output_path="{{output}}"
    if [ -z "$output_path" ]; then
        mkdir -p target/procgen-review
        output_path="target/procgen-review/{{preset}}-seed-matrix.json"
    else
        mkdir -p "$(dirname "$output_path")"
    fi

    read -r -a seed_values <<< "{{seeds}}"
    if [ "${#seed_values[@]}" -lt 2 ]; then
        echo "expected at least two seeds for procgen-review-matrix" >&2
        exit 1
    fi

    seed_args=()
    for seed in "${seed_values[@]}"; do
        seed_args+=(--seed "$seed")
    done

    start_policy_args=()
    if [ -n "{{start_policies}}" ]; then
        read -r -a start_policy_values <<< "{{start_policies}}"
        for start_policy in "${start_policy_values[@]}"; do
            start_policy_args+=(--start-policy "$start_policy")
        done
    fi

    cargo run -q --bin procedural_review -- matrix --preset "{{preset}}" "${seed_args[@]}" "${start_policy_args[@]}" --output "$output_path" >/dev/null
    echo "matrix: $output_path"

# Captures a review bundle for a generated preset/seed/start-policy selection: structural snapshot,
# startup probe provenance, and a deterministic startup screenshot.
# Usage: just procgen-review-capture [preset] [seed] [start-policy] [output-dir] [delay]
procgen-review-capture preset="bounded_v1" seed="0" start_policy="" output_dir="target/procgen-review" delay="120":
    #!/usr/bin/env bash
    set -euo pipefail

    mkdir -p "{{output_dir}}"
    stem="{{output_dir}}/{{preset}}-seed-{{seed}}"
    snapshot_json="${stem}-snapshot.json"
    startup_json="${stem}-startup.json"
    screenshot_png="${stem}.png"

    review_command=(cargo run -q --bin procedural_review -- snapshot --preset "{{preset}}" --seed "{{seed}}")
    startup_command=(cargo run -q --bin startup_contract_probe -- --start-variant "{{preset}}" --seed "{{seed}}")
    if [ -n "{{start_policy}}" ]; then
        review_command+=(--start-policy "{{start_policy}}")
        startup_command+=(--start-policy "{{start_policy}}")
    fi
    review_command+=(--output "$snapshot_json")
    "${review_command[@]}" >/dev/null
    "${startup_command[@]}" > "$startup_json"

    runtime_env=(
        GATHERERS_START_VARIANT="{{preset}}"
        GATHERERS_SEED="{{seed}}"
        GATHERERS_STARTUP_SCREENSHOT="$screenshot_png"
        GATHERERS_STARTUP_SCREENSHOT_DELAY_FRAMES="{{delay}}"
    )
    if [ -n "{{start_policy}}" ]; then
        runtime_env+=(GATHERERS_START_POLICY="{{start_policy}}")
    fi
    xvfb-run -a bash -lc "xdotool mousemove 400 400; env ${runtime_env[*]} cargo run -q --bin gatherers2"

    echo "snapshot:   $snapshot_json"
    echo "provenance: $startup_json"
    echo "screenshot: $screenshot_png"

# Reuses the shared probe targets and scenario-specific trace artifact naming for opt-in stress work.
soak target="sandbox":
    case "{{target}}" in \
        guided|guided-soak) cargo test --lib gameplay::world::tests::guided::guided_opening_five_minute_soak_emits_autonomy_trace_artifact -- --ignored --exact --nocapture ;; \
        sandbox|sandbox-soak) cargo test --lib gameplay::world::tests::sandbox::sandbox_five_minute_soak_emits_autonomy_trace_artifact -- --ignored --exact --nocapture ;; \
        *) echo "expected target 'guided', 'sandbox', 'guided-soak', or 'sandbox-soak', got '{{target}}'" >&2; exit 1 ;; \
    esac

# Lists the deterministic headless performance workloads exposed by perf_probe.
perf-list:
    cargo run --release -q --bin perf_probe -- --list

# Builds a tracing-enabled profiling binary using the repo-owned backend names.
# Usage: just profiling-build [backend] [bin]
profiling-build backend="tracy" bin="perf_probe":
    #!/usr/bin/env bash
    set -euo pipefail

    backend="{{backend}}"
    case "$backend" in
        tracy) feature="profiling-tracy" ;;
        trace-chrome) feature="profiling-trace-chrome" ;;
        *) echo "expected backend 'tracy' or 'trace-chrome', got '$backend'" >&2; exit 1 ;;
    esac

    cargo build --profile profiling --features "$feature" --bin "{{bin}}"

# Builds and launches the normal desktop app with Tracy tracing enabled.
# The first argument is any start variant id accepted by src/app.rs; pass an
# empty string to use the app's default start variant. If screenshot is non-empty,
# the app saves a startup screenshot and exits after delay frames.
# Usage: just profile-desktop-tracy [start-variant] [screenshot] [delay-frames] [remote] [seed]
profile-desktop-tracy start_variant="" screenshot="" delay="12" remote="0" seed="":
    #!/usr/bin/env bash
    set -euo pipefail

    case "{{remote}}" in
        0|1) ;;
        *) echo "expected remote flag '0' or '1', got '{{remote}}'" >&2; exit 1 ;;
    esac

    just profiling-build tracy gatherers2 >/dev/null

    mkdir -p target/profiling
    ln -snf "$PWD/assets" target/profiling/assets
    export LD_LIBRARY_PATH="$PWD/target/profiling:$PWD/target/profiling/deps:$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

    runtime_env=()
    if [ -n "{{start_variant}}" ]; then
        runtime_env+=(GATHERERS_START_VARIANT="{{start_variant}}")
    fi
    if [ -n "{{screenshot}}" ]; then
        mkdir -p "$(dirname "{{screenshot}}")"
        runtime_env+=(GATHERERS_STARTUP_SCREENSHOT="{{screenshot}}")
        runtime_env+=(GATHERERS_STARTUP_SCREENSHOT_DELAY_FRAMES="{{delay}}")
    fi
    if [ -n "{{seed}}" ]; then
        runtime_env+=(GATHERERS_SEED="{{seed}}")
    fi
    if [ "{{remote}}" = "1" ]; then
        runtime_env+=(GATHERERS_ENABLE_REMOTE=1)
    fi

    echo "launching Tracy-enabled gatherers2; connect with Tracy Profiler or tracy-capture"
    exec env \
        -u GATHERERS_START_VARIANT \
        -u GATHERERS_STARTUP_SCREENSHOT \
        -u GATHERERS_STARTUP_SCREENSHOT_DELAY_FRAMES \
        -u GATHERERS_ENABLE_REMOTE \
        -u GATHERERS_SEED \
        "${runtime_env[@]}" \
        ./target/profiling/gatherers2

# Runs a deterministic headless performance workload and writes a JSON artifact under target/perf-probes/ by default.
# Usage: just perf-run [workload] [runs] [output]
perf-run workload="sandbox-live-loop-120s" runs="5" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    command=(cargo run --release -q --bin perf_probe -- "{{workload}}" --runs "{{runs}}")
    if [ -n "{{output}}" ]; then
        command+=(--output "{{output}}")
    fi
    "${command[@]}"

# Warms the repo-owned profiling build path so deep profiling lanes do not spend
# their whole first invocation on a cold compile before they can start a capture.
# Usage: just perf-warm-profiling [backend] [bin]
perf-warm-profiling backend="callgrind" bin="perf_probe":
    #!/usr/bin/env bash
    set -euo pipefail

    case "{{backend}}" in
        callgrind)
            cargo build --profile profiling --bin "{{bin}}"
            ;;
        tracy|trace-chrome)
            just profiling-build "{{backend}}" "{{bin}}"
            ;;
        *)
            echo "expected backend 'callgrind', 'tracy', or 'trace-chrome', got '{{backend}}'" >&2
            exit 1
            ;;
    esac

    mkdir -p target/profiling
    ln -snf "$PWD/assets" target/profiling/assets
    echo "warmed profiling build for backend '{{backend}}' bin '{{bin}}'"

# Compares a candidate artifact to a locally captured baseline artifact.
# Usage: just perf-compare <baseline-artifact> <candidate-artifact>
perf-compare baseline candidate:
    cargo run --release -q --bin perf_probe -- --compare "{{baseline}}" "{{candidate}}"

# Checks a candidate artifact against a structural-metric budget manifest.
# Usage: just perf-budget <budget-manifest> <candidate-artifact>
perf-budget manifest candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget "{{manifest}}" "{{candidate}}"

# Checks a candidate artifact against the committed simulation-only hotspot guardrails.
# Usage: just perf-budget-sim-hotspots <candidate-artifact>
perf-budget-sim-hotspots candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/runtime-hotspots-sim-only.json "{{candidate}}"

# Checks a candidate artifact against the committed full-runtime presentation hotspot guardrails.
# Usage: just perf-budget-runtime-hotspots <candidate-artifact>
perf-budget-runtime-hotspots candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/runtime-hotspots-full-runtime.json "{{candidate}}"

# Checks a candidate artifact against the focused AI materialization structural guardrails.
# Usage: just perf-budget-ai-materialization <candidate-artifact>
perf-budget-ai-materialization candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/focused-ai-materialization.json "{{candidate}}"

# Checks a candidate artifact against the focused jobs input-churn structural guardrails.
# Usage: just perf-budget-jobs-input-churn <candidate-artifact>
perf-budget-jobs-input-churn candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/focused-jobs-input-churn.json "{{candidate}}"

# Checks a candidate artifact against the focused jobs construction/workstation structural guardrails.
# Usage: just perf-budget-jobs-construction-workstation <candidate-artifact>
perf-budget-jobs-construction-workstation candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/focused-jobs-construction-workstation.json "{{candidate}}"

# Checks a candidate artifact against the committed procedural startup structural guardrails.
# Usage: just perf-budget-procgen-startup <candidate-artifact>
perf-budget-procgen-startup candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/procgen-startup.json "{{candidate}}"

# Checks a candidate artifact against the committed procedural runtime activation guardrails.
# Usage: just perf-budget-procgen-runtime-activation <candidate-artifact>
perf-budget-procgen-runtime-activation candidate:
    cargo run --release -q --bin perf_probe -- --compare-budget docs/design/perf-budgets/procgen-runtime-activation.json "{{candidate}}"

# Runs a deterministic performance workload under Valgrind Callgrind and writes
# sibling JSON, raw Callgrind, and annotation outputs using the same workload id.
# The recipe profiles runtime work only: it skips startup collection, consumes a
# small unprofiled warmup budget inside perf_probe, and then toggles collection
# on the shared runtime stepping helper that matches the workload type.
# Usage: just perf-callgrind [workload] [runs] [output-stem]
perf-callgrind workload="sandbox-medium-regression-sim-only" runs="1" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    command -v valgrind >/dev/null 2>&1 || { echo "perf-callgrind requires valgrind; install it to profile perf_probe workloads under Callgrind" >&2; exit 1; }
    command -v callgrind_annotate >/dev/null 2>&1 || { echo "perf-callgrind requires callgrind_annotate; install the Valgrind Callgrind tools to inspect the generated profile" >&2; exit 1; }

    base="{{output}}"
    case "$base" in
        *.json) base="${base%.json}" ;;
        *.callgrind) base="${base%.callgrind}" ;;
        *.txt) base="${base%.txt}" ;;
    esac

    if [ -z "$base" ]; then
        mkdir -p target/perf-probes
        base="target/perf-probes/{{workload}}-callgrind-$(date +%s)"
    else
        mkdir -p "$(dirname "$base")"
    fi

    artifact_path="${base}.json"
    callgrind_path="${base}.callgrind"
    annotation_path="${base}.txt"

    just perf-warm-profiling callgrind perf_probe >/dev/null
    export LD_LIBRARY_PATH="$PWD/target/profiling:$PWD/target/profiling/deps:$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

    case "{{workload}}" in
        procgen-startup-*)
            toggle_collect_target="gatherers2::gameplay::testing::performance::workload::run_profiled_procgen_startup_bootstrap"
            ;;
        *-live-loop-*)
            toggle_collect_target="gatherers2::gameplay::testing::runtime::cadence_probe::run_profiled_live_loop_updates_until_target"
            ;;
        *)
            toggle_collect_target="gatherers2::gameplay::testing::runtime::step_driver::run_profiled_gameplay_loop_steps"
            ;;
    esac

    valgrind --tool=callgrind --callgrind-out-file="$callgrind_path" \
        --collect-atstart=no --toggle-collect="$toggle_collect_target" \
        ./target/profiling/perf_probe "{{workload}}" --callgrind-runtime-only --runs "{{runs}}" --output "$artifact_path"
    callgrind_annotate --auto=yes --threshold=0.001 "$callgrind_path" > "$annotation_path"

    echo "artifact: $artifact_path"
    echo "callgrind: $callgrind_path"
    echo "annotation: $annotation_path"

# Runs a deterministic performance workload under Tracy CLI capture and writes
# sibling JSON and saved Tracy timeline outputs from the same workload run.
# The JSON artifact is for workload metadata and completion only: its timing
# fields reflect tracing overhead and should not be used with perf-compare.
# Usage: just perf-tracy [workload] [runs] [output-stem]
perf-tracy workload="sandbox-medium-regression-sim-only" runs="1" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    command -v tracy-capture >/dev/null 2>&1 || {
        echo "perf-tracy requires tracy-capture; install the Tracy command-line capture tool and verify it matches this repo's Bevy Tracy stack with 'cargo tree --features profiling-tracy | grep tracy' plus the rust_tracy_client version support table" >&2
        exit 1
    }

    base="{{output}}"
    case "$base" in
        *.json) base="${base%.json}" ;;
        *.tracy) base="${base%.tracy}" ;;
    esac

    if [ -z "$base" ]; then
        mkdir -p target/perf-probes
        base="target/perf-probes/{{workload}}-tracy-$(date +%s)"
    else
        mkdir -p "$(dirname "$base")"
    fi

    artifact_path="${base}.json"
    trace_path="${base}.tracy"

    just profiling-build tracy perf_probe >/dev/null
    ln -snf "$PWD/assets" target/profiling/assets
    export LD_LIBRARY_PATH="$PWD/target/profiling:$PWD/target/profiling/deps:$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

    capture_log="$(mktemp)"
    tracy-capture -o "$trace_path" >"$capture_log" 2>&1 &
    capture_pid=$!
    sleep 1

    if ! kill -0 "$capture_pid" 2>/dev/null; then
        cat "$capture_log" >&2
        rm -f "$capture_log"
        echo "perf-tracy could not start tracy-capture. Install the Tracy capture tools and verify their version with 'cargo tree --features profiling-tracy | grep tracy' plus the rust_tracy_client version support table." >&2
        exit 1
    fi

    if ./target/profiling/perf_probe "{{workload}}" --runs "{{runs}}" --output "$artifact_path"; then
        :
    else
        perf_probe_status=$?
        kill "$capture_pid" 2>/dev/null || true
        wait "$capture_pid" 2>/dev/null || true
        rm -f "$capture_log"
        exit "$perf_probe_status"
    fi

    if ! wait "$capture_pid"; then
        cat "$capture_log" >&2
        rm -f "$capture_log"
        echo "perf-tracy capture failed. Verify tracy-capture matches this repo's Bevy Tracy stack with 'cargo tree --features profiling-tracy | grep tracy' plus the rust_tracy_client version support table." >&2
        exit 1
    fi

    rm -f "$capture_log"
    echo "artifact: $artifact_path"
    echo "tracy: $trace_path"

# Runs a deterministic performance workload under Bevy's Chrome trace backend
# and writes sibling JSON and Perfetto-friendly trace outputs from the same run.
# The trace JSON is for timeline inspection only and should not be used with
# perf-compare.
# Usage: just perf-trace-chrome [workload] [runs] [output-stem]
perf-trace-chrome workload="sandbox-medium-regression-sim-only" runs="1" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    base="{{output}}"
    case "$base" in
        *.perfetto.json) base="${base%.perfetto.json}" ;;
        *.json) base="${base%.json}" ;;
    esac

    if [ -z "$base" ]; then
        mkdir -p target/perf-probes
        base="target/perf-probes/{{workload}}-trace-chrome-$(date +%s)"
    else
        mkdir -p "$(dirname "$base")"
    fi

    artifact_path="${base}.json"
    trace_path="${base}.perfetto.json"

    just profiling-build trace-chrome perf_probe >/dev/null
    ln -snf "$PWD/assets" target/profiling/assets
    export LD_LIBRARY_PATH="$PWD/target/profiling:$PWD/target/profiling/deps:$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    export TRACE_CHROME="$trace_path"

    ./target/profiling/perf_probe "{{workload}}" --runs "{{runs}}" --output "$artifact_path"

    echo "artifact: $artifact_path"
    echo "perfetto: $trace_path"

# Runs a deterministic performance workload through cargo flamegraph and writes
# sibling JSON and SVG outputs from the same run. The SVG is for code-level
# hotspot exploration, not for perf-compare or structural budget workflows.
# Usage: just perf-flamegraph [workload] [runs] [output-stem]
perf-flamegraph workload="sandbox-medium-regression-sim-only" runs="1" output="":
    #!/usr/bin/env bash
    set -euo pipefail

    cargo flamegraph --help >/dev/null 2>&1 || {
        echo "perf-flamegraph requires cargo-flamegraph; install it with 'cargo install flamegraph' and rerun the command" >&2
        exit 1
    }
    command -v perf >/dev/null 2>&1 || {
        echo "perf-flamegraph requires perf; on locked-down hosts use 'just perf-callgrind' instead" >&2
        exit 1
    }

    base="{{output}}"
    case "$base" in
        *.json) base="${base%.json}" ;;
        *.svg) base="${base%.svg}" ;;
    esac

    if [ -z "$base" ]; then
        mkdir -p target/perf-probes
        base="target/perf-probes/{{workload}}-flamegraph-$(date +%s)"
    else
        mkdir -p "$(dirname "$base")"
    fi

    artifact_path="${base}.json"
    flamegraph_path="${base}.svg"

    mkdir -p target/profiling
    ln -snf "$PWD/assets" target/profiling/assets
    export LD_LIBRARY_PATH="$PWD/target/profiling:$PWD/target/profiling/deps:$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-C force-frame-pointers=y"

    cargo flamegraph --profile profiling --bin perf_probe --output "$flamegraph_path" -- \
        "{{workload}}" --runs "{{runs}}" --output "$artifact_path"

    echo "artifact: $artifact_path"
    echo "flamegraph: $flamegraph_path"

fmt-docs:
    @bash -c 'changed=$(npx prettier --list-different "**/*.{md,yml,yaml,json}" --ignore-unknown 2>/dev/null); if [ -n "$changed" ]; then npx prettier --write $changed --ignore-unknown >/dev/null 2>&1; echo "$changed"; fi'

fmt-ron:
    while IFS= read -r -d '' file; do case "$file" in *.ron) fmtron --input "$file" && rm -f "$file.bak" ;; esac; done < <(git --no-pager ls-files -z)

fmt-rust:
    cargo fmt

fmt: fmt-docs fmt-ron fmt-rust

clippy:
    cargo clippy -- \
        -D warnings \
        -D clippy::all \

clippy-fix:
    cargo clippy --fix --allow-dirty --allow-staged

fix: fmt clippy-fix

# Uses the repo-pinned toolchain from rust-toolchain.toml and requires the cargo-llvm-cov subcommand.
coverage:
    @cargo llvm-cov --version >/dev/null 2>&1 || { echo "install cargo-llvm-cov with 'cargo install cargo-llvm-cov --locked'" >&2; exit 1; }
    cargo llvm-cov clean --workspace
    cargo llvm-cov --workspace --no-report
    cargo llvm-cov --no-report run -q --bin visual_harness_validate
    cargo llvm-cov report --summary-only
    cargo llvm-cov report --html
    @echo "coverage html report: target/llvm-cov/html/index.html"

validate: test clippy fmt

runs := "100"
jobs := "16"

flaky target="all":
    #!/usr/bin/env bash
    set -euo pipefail

    runs="{{runs}}"
    jobs="{{jobs}}"
    target="{{target}}"

    case "$target" in
        all)
            test_command=(cargo test -- --nocapture)
            ;;
        guided-medium)
            test_command=(cargo test --lib gameplay::world::tests::guided::guided_opening_medium_duration_regression_probe_stays_stable -- --exact --nocapture)
            ;;
        sandbox-medium)
            test_command=(cargo test --lib gameplay::world::tests::sandbox::sandbox_medium_duration_regression_probe_stays_stable_through_first_winter -- --exact --nocapture)
            ;;
        sandbox-progression-medium)
            test_command=(cargo test --lib gameplay::world::tests::sandbox::sandbox_second_wave_progression_probe_records_timing_and_side_effects -- --exact --nocapture)
            ;;
        guided-soak)
            test_command=(cargo test --lib gameplay::world::tests::guided::guided_opening_five_minute_soak_emits_autonomy_trace_artifact -- --ignored --exact --nocapture)
            ;;
        sandbox-soak)
            test_command=(cargo test --lib gameplay::world::tests::sandbox::sandbox_five_minute_soak_emits_autonomy_trace_artifact -- --ignored --exact --nocapture)
            ;;
        *)
            # Treat as a direct test path/name
            test_command=(cargo test --lib "$target" -- --exact --nocapture)
            ;;
    esac

    log_dir="flaky-logs/$target"
    mkdir -p "$log_dir"
    echo "Running $target $runs times with $jobs parallel jobs"

    i=1
    running=0

    while [ "$i" -le "$runs" ]; do
        run_id=$i

        (
            echo "▶ Run $run_id"
            if ! RUST_TEST_THREADS=1 "${test_command[@]}" > "$log_dir/run-$run_id.log" 2>&1; then
                echo "❌ FAIL $run_id (see $log_dir/run-$run_id.log)"
            else
                rm -f "$log_dir/run-$run_id.log"
            fi
        ) &

        running=$((running+1))

        if [ "$running" -ge "$jobs" ]; then
            wait -n
            running=$((running-1))
        fi

        i=$((i+1))
    done

    wait
    echo "Done. Remaining logs in $log_dir = failures."

index:
    npx codebase-indexer index .
