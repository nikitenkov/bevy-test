# `gathering` — Harvest and Hunt Job Planning

Computes the desired harvest and hunt job sets from fixed-owned dirty-settlement refresh by
combining settlement demand with live world state (resource nodes, fauna). Gathering dirtiness is
derived in `JobsFixedSet::GatheringDemandDirtying`, then the family refreshes run separately in
`JobsFixedSet::HarvestRefresh` and `JobsFixedSet::HuntRefresh`.

## Systems

### `sync_harvest_jobs` (`mod.rs`)

1. Collects reachable harvest node demands via `HarvestNodeQueries::collect_demands`.
2. For each settlement in `JobsPlanningSnapshot`, calls `derive_harvest_resource_demands` to
   determine exact raw-resource demand and unresolved policy provider-pool demand.
3. Allocates exact demand first, then scores plural provider-pool candidates by actionability,
   distance, ready amount, authored provider order, resource id, and entity id until the shared
   conceptual demand is covered. If only blocked candidates remain, one best blocked source keeps
   the provider-pool demand visible without spawning a job for every blocked source.
4. Produces one `DesiredHarvestJob` per `(settlement, node, resource, delivery sink)` identity for
   exact demand. Public-stock rows can still aggregate where routing policy is identical, but
   construction-site sinks remain distinct so the claimed activity plan can route harvested
   materials directly to the requesting site.
5. Delegates to `sync_non_transfer_job_family::<HarvestJobFamily>`.

### `sync_hunt_jobs` (`mod.rs`)

1. Collects live fauna candidates via `hunt_prey_candidates_from_inputs`.
2. For each settlement, checks `FoodDemandSnapshot::finite_raw_stable_reserve_demand()` to decide
   whether hunting should support the stable winter-store target.
3. Resolves the currently accepted hunt yield during sync, stores it on the desired job payload,
   and lets worker planning consume that payload instead of reopening the food selector mapping.
4. Produces one `DesiredHuntJob` per huntable prey entity whose position is reachable.
5. Delegates to `sync_non_transfer_job_family::<HuntJobFamily>`.

## Exploration And Visibility Seams

- Harvest and fishing planning should consume `WorldExplorationRead::static_source_is_known(...)`.
  Once a static node is discovered it may remain valid even after current visibility moves away.
- Hunt planning should consume the shared current-visibility seam instead. A historically discovered
  animal that is no longer visible is not a valid hunt candidate, open hunt job, or claimed hunt
  source.
- Discovery and visibility revisions are also the dirtying contract: discovered-revision changes
  wake harvest/fishing refresh, visible-revision changes wake hunt refresh, and debug full vision
  must never widen either family's valid-source set.

## `SystemParam` types

**`HarvestNodeQueries`** — joins `ResourceNode` entities with their `HarvestFacet` children.
The parent carries kind/position; each facet carries stock, access kind, renewal, and seasonal
state. Pre-grouping happens via `collect_harvest_node_demands`.

**`GatheringJobCatalogs`** — bundles catalog and taxonomy-query `Res` references. If
`RecipeCatalog` is not yet present as a resource it falls back to loading from asset files, so the
system does not panic during early startup.

## `candidates.rs` — Pure input processing

Both functions here take plain structs (not ECS queries) to stay testable without a full app.

### `group_harvest_node_demands(inputs) → BTreeMap<ResourceId, Vec<NodeDemand>>`

- Filters out nodes where `blocked == true` (e.g. another worker is already extracting).
- Groups remaining nodes by resource.
- Stable-sorts each group by entity index for deterministic job ordering across frames.

### `hunt_prey_candidates_from_inputs(inputs) → Vec<HuntPreyCandidate>`

- Filters to `LifeState::Alive` fauna.
- Restricts to huntable species (`Deer`, `WildPig`).
- Requires `has_interaction_cells` (at least one navigable adjacent cell).
- Stable-sorts by entity index.

Both are unit-tested in `candidates.rs`.

## `demand.rs` — Sink-aware harvest demand

### `derive_harvest_resource_demands(summary, targets, food_demand, outstanding_construction, resource_catalog, taxonomy_queries) → HarvestDemandPlan`

Builds a `HarvestDemandPlan` for harvest planning. Exact resource demand uses the shared
`jobs::demand::SinkAwareDemandMap`, while food procurement keeps policy provider pools intact until
planning has collected candidate sources for every acceptable resource. The plan tracks _why_ a
resource is needed, not just _how much_:

```
ResourceSink::PublicStock                 — general settlement inventory targets
ResourceSink::Construction { site }       — specific construction site needing materials
```

1. Derives resource-target deficits using `derive_target_deficits`.
2. Adds food-specific demands from `FoodDemandSnapshot::procurement_requests()` (direct edible
   harvest, renewable raw survival, renewable stable raw, finite stable raw).
3. Walks `outstanding_construction` entries; if the required resource is harvestable, adds a
   construction-sink demand.
4. Accumulates demands, skipping resources that are outside the authored `world_harvest_role`
   taxonomy group (e.g. processed goods).

**`HarvestDemandPlan`** queries:

```rust
plan.extend_resources(resources)  // add exact and provider-pool resources to a BTreeSet
plan.exact_demands_for_resource(resource) // exact stock/construction demands by sink
```

### Important details

- A resource can appear under multiple sinks simultaneously (public stock deficit + construction
  need). Exact harvest jobs preserve those sinks in desired job identity and payload, while
  `priority_for_demand` avoids linearly amplifying priority across parallel requester-scoped sinks.
- `JobHarvestDeliverySink` carries the desired sink through non-transfer reconciliation and claimed
  job planning. The legacy `JobDestination(JobEndpoint::AnyPublicStorage)` surface remains on open
  harvest jobs for compatibility; claim-time routing consumes the persisted sink payload.
- Node capacity is allocated across all sinks for the same source/resource so split jobs do not
  overbook a finite harvest node.
- Exact resource demand reserves node capacity before provider pools are scored, so a ready-food
  harvest pool cannot consume capacity needed by an explicit stock target or construction material
  demand for the same resource.
- Provider-pool blocked work is bounded: actionable sources are planned first, and any unfilled
  remainder is represented by at most one concrete blocked source so normal job wakeups still know
  which source or route can make the work actionable.
- Exploration-gated diagnostics should usually omit undiscovered providers entirely. When an
  aggregate summary still needs to explain scarcity, use "known source/provider" vocabulary rather
  than implying a hidden entity is actionable somewhere off-screen.
- Non-renewable nodes (`ResourceNodeRenewal` absent) are also included; it is the economy layer's
  job to decide whether harvesting a finite node is worthwhile.

## Validation Expectations

- Keep the focused harvest/hunting visibility tests updated when changing discovery rules, especially
  the fishing static-source and hunt current-visibility scenarios.
- Use the `sandbox-world-exploration-pressure` performance workload when changing discovery dirtying,
  gather/hunt visibility gates, or exploration-aware presentation refresh behavior so the jobs family
  stays aligned with the shared exploration contract.
