use bevy::app::PostStartup;

use super::super::EconomyFixedRuntimeSet;
use super::super::runtime_requests::EconomyRuntimeRequestSet;
use super::super::settlement_aggregation::SettlementStorageContext;
use super::super::storage_summary_builder::SettlementStorageSummaryBuilder;
use super::membership::{ReservationMemberOfSettlement, StorageMemberOfSettlement};

use crate::prelude::*;

#[derive(Resource, Debug, Default)]
struct DirtySettlementStorageSummaries(BTreeSet<Entity>);

impl DirtySettlementStorageSummaries {
    fn mark(&mut self, settlement: Entity) {
        self.0.insert(settlement);
    }

    fn drain(&mut self) -> BTreeSet<Entity> {
        std::mem::take(&mut self.0)
    }
}

#[derive(SystemParam)]
pub struct SettlementStorageSummaryDirtying<'w, 's> {
    dirty: Option<ResMut<'w, DirtySettlementStorageSummaries>>,
    simulation_dirty: SettlementSimulationDirtying<'w, 's>,
    settlements: Query<'w, 's, (), With<Settlement>>,
    memberships: Query<'w, 's, &'static BelongsToSettlement>,
}

impl SettlementStorageSummaryDirtying<'_, '_> {
    pub fn mark_entities_dirty(&mut self, entities: impl IntoIterator<Item = Entity>) {
        if self.dirty.is_none() {
            return;
        }

        let settlements = entities
            .into_iter()
            .filter_map(|entity| self.settlement_for_dirty_entity(entity))
            .collect::<BTreeSet<_>>();
        let Some(dirty) = self.dirty.as_deref_mut() else {
            return;
        };
        for settlement in settlements.iter().copied() {
            dirty.mark(settlement);
        }
        self.simulation_dirty.mark_settlements_dirty(
            settlements.iter().copied(),
            SettlementSimulationDirtyReason::StorageSummary,
        );
        self.simulation_dirty.mark_settlements_dirty(
            settlements,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );
    }

    fn settlement_for_dirty_entity(&self, entity: Entity) -> Option<Entity> {
        if self.settlements.get(entity).is_ok() {
            Some(entity)
        } else {
            self.memberships
                .get(entity)
                .ok()
                .map(|belongs_to| belongs_to.settlement())
        }
    }
}

/// Probe/test helper that marks summary-owning settlements dirty without waiting for runtime observers.
pub fn mark_dirty_settlement_storage_summaries(
    world: &mut World,
    entities: impl IntoIterator<Item = Entity>,
) {
    let mut state = SystemState::<SettlementStorageSummaryDirtying>::new(world);
    let mut dirtying = state.get_mut(world);
    dirtying.mark_entities_dirty(entities);
}

#[derive(Debug, Clone, Copy)]
struct RuntimeMembershipState {
    belongs_to: Option<BelongsToSettlement>,
    has_inventory: bool,
    has_access: bool,
    is_reservation: bool,
    indexed_storage_member: Option<StorageMemberOfSettlement>,
    indexed_reservation_member: Option<ReservationMemberOfSettlement>,
}

impl RuntimeMembershipState {
    fn desired_storage_member(self) -> Option<StorageMemberOfSettlement> {
        self.belongs_to
            .filter(|_| self.has_inventory && self.has_access)
            .map(|belongs_to| StorageMemberOfSettlement(belongs_to.settlement()))
    }

    fn desired_reservation_member(self) -> Option<ReservationMemberOfSettlement> {
        self.belongs_to
            .filter(|_| self.is_reservation)
            .map(|belongs_to| ReservationMemberOfSettlement(belongs_to.settlement()))
    }
}

type RuntimeMembershipQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static BelongsToSettlement>,
        Has<Inventory>,
        Has<StorageAccess>,
        Has<ResourceReservation>,
        Option<&'static StorageMemberOfSettlement>,
        Option<&'static ReservationMemberOfSettlement>,
    ),
>;

#[derive(SystemParam)]
struct RuntimeMembershipChanges<'w, 's> {
    changed: Query<
        'w,
        's,
        Entity,
        Or<(
            Changed<BelongsToSettlement>,
            Changed<Inventory>,
            Changed<StorageAccess>,
            Changed<ResourceReservation>,
            Changed<Reservation>,
            Changed<ReservesTarget>,
        )>,
    >,
    removed_belongs_to: RemovedComponents<'w, 's, BelongsToSettlement>,
    removed_inventory: RemovedComponents<'w, 's, Inventory>,
    removed_access: RemovedComponents<'w, 's, StorageAccess>,
    removed_reservation_marker: RemovedComponents<'w, 's, ResourceReservation>,
    removed_reservation: RemovedComponents<'w, 's, Reservation>,
    removed_reservation_target: RemovedComponents<'w, 's, ReservesTarget>,
}

impl RuntimeMembershipChanges<'_, '_> {
    fn collect_entities(&mut self) -> BTreeSet<Entity> {
        let mut entities = self.changed.iter().collect::<BTreeSet<_>>();
        entities.extend(self.removed_belongs_to.read());
        entities.extend(self.removed_inventory.read());
        entities.extend(self.removed_access.read());
        entities.extend(self.removed_reservation_marker.read());
        entities.extend(self.removed_reservation.read());
        entities.extend(self.removed_reservation_target.read());
        entities
    }
}

fn runtime_membership_state(
    memberships: &RuntimeMembershipQuery<'_, '_>,
    entity: Entity,
) -> Option<RuntimeMembershipState> {
    let (
        belongs_to,
        has_inventory,
        has_access,
        is_reservation,
        indexed_storage_member,
        indexed_reservation_member,
    ) = memberships.get(entity).ok()?;

    Some(RuntimeMembershipState {
        belongs_to: belongs_to.copied(),
        has_inventory,
        has_access,
        is_reservation,
        indexed_storage_member: indexed_storage_member.copied(),
        indexed_reservation_member: indexed_reservation_member.copied(),
    })
}

fn mark_membership_settlement(
    dirty: &mut DirtySettlementStorageSummaries,
    settlement: Option<Entity>,
) {
    if let Some(settlement) = settlement {
        dirty.mark(settlement);
    }
}

fn mark_dirty_from_membership_state(
    dirty: &mut DirtySettlementStorageSummaries,
    state: RuntimeMembershipState,
) {
    mark_membership_settlement(
        dirty,
        state
            .indexed_storage_member
            .map(StorageMemberOfSettlement::settlement),
    );
    mark_membership_settlement(
        dirty,
        state
            .indexed_reservation_member
            .map(ReservationMemberOfSettlement::settlement),
    );
    mark_membership_settlement(
        dirty,
        state
            .desired_storage_member()
            .map(StorageMemberOfSettlement::settlement),
    );
    mark_membership_settlement(
        dirty,
        state
            .desired_reservation_member()
            .map(ReservationMemberOfSettlement::settlement),
    );
}

fn sync_membership_component<C: Component + Copy + Eq>(
    commands: &mut Commands,
    entity: Entity,
    current: Option<C>,
    desired: Option<C>,
) {
    if current == desired {
        return;
    }

    match desired {
        Some(member) => {
            commands.entity(entity).try_insert(member);
        }
        None => {
            commands.entity(entity).try_remove::<C>();
        }
    }
}

fn sync_membership_indexes_and_mark_dirty(
    entity: Entity,
    state: RuntimeMembershipState,
    commands: &mut Commands,
    dirty: &mut DirtySettlementStorageSummaries,
) {
    // This runtime only maintains derived settlement-membership bookkeeping.
    // Actual entity lifetime stays with the owning gameplay/runtime code.
    mark_dirty_from_membership_state(dirty, state);
    sync_membership_component::<StorageMemberOfSettlement>(
        commands,
        entity,
        state.indexed_storage_member,
        state.desired_storage_member(),
    );
    sync_membership_component::<ReservationMemberOfSettlement>(
        commands,
        entity,
        state.indexed_reservation_member,
        state.desired_reservation_member(),
    );
}

fn mark_removed_membership_dirty(
    settlement: Option<Entity>,
    dirty: &mut DirtySettlementStorageSummaries,
) {
    mark_membership_settlement(dirty, settlement);
}

fn on_storage_member_removed(
    trigger: On<Remove, StorageMemberOfSettlement>,
    members: Query<&StorageMemberOfSettlement>,
    mut dirty: ResMut<DirtySettlementStorageSummaries>,
) {
    mark_removed_membership_dirty(
        members
            .get(trigger.entity)
            .ok()
            .map(|member| member.settlement()),
        &mut dirty,
    );
}

fn on_reservation_member_removed(
    trigger: On<Remove, ReservationMemberOfSettlement>,
    members: Query<&ReservationMemberOfSettlement>,
    mut dirty: ResMut<DirtySettlementStorageSummaries>,
) {
    mark_removed_membership_dirty(
        members
            .get(trigger.entity)
            .ok()
            .map(|member| member.settlement()),
        &mut dirty,
    );
}

fn reconcile_runtime_membership_indexes_and_mark_dirty(
    mut changes: RuntimeMembershipChanges,
    memberships: RuntimeMembershipQuery<'_, '_>,
    mut commands: Commands,
    mut dirty: ResMut<DirtySettlementStorageSummaries>,
) {
    for entity in changes.collect_entities() {
        let Some(state) = runtime_membership_state(&memberships, entity) else {
            continue;
        };

        sync_membership_indexes_and_mark_dirty(entity, state, &mut commands, &mut dirty);
    }
}

fn mark_dirty_from_new_settlements(
    settlements: Query<Entity, Added<Settlement>>,
    mut dirty: ResMut<DirtySettlementStorageSummaries>,
) {
    for settlement in &settlements {
        dirty.mark(settlement);
    }
}

fn refresh_dirty_settlement_storage_summaries(
    mut dirty: ResMut<DirtySettlementStorageSummaries>,
    mut simulation_dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut settlements: Query<&mut SettlementStorageSummary, With<Settlement>>,
    mut storage: SettlementStorageContext,
) {
    let dirty = dirty.drain();
    if dirty.is_empty() {
        return;
    }

    for settlement_entity in dirty {
        let Ok(mut summary) = settlements.get_mut(settlement_entity) else {
            continue;
        };

        *summary = SettlementStorageSummaryBuilder::build(&mut storage, settlement_entity);
        if let Some(simulation_dirty) = simulation_dirty.as_deref_mut() {
            simulation_dirty.clear_reason(
                settlement_entity,
                SettlementSimulationDirtyReason::StorageSummary,
            );
            simulation_dirty.mark(
                settlement_entity,
                SettlementSimulationDirtyReason::JobsPlanningInputs,
            );
        }
    }
}

/// Probe/test helper that eagerly refreshes storage summaries outside the normal app schedule.
pub fn run_storage_summary_runtime(world: &mut World) {
    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            mark_dirty_from_new_settlements,
            reconcile_runtime_membership_indexes_and_mark_dirty,
            refresh_dirty_settlement_storage_summaries,
        )
            .chain(),
    );
    schedule.run(world);
}

pub fn build_storage_runtime(app: &mut App) {
    app.init_resource::<DirtySettlementStorageSummaries>();
    app.add_observer(on_reservation_member_removed);
    app.add_observer(on_storage_member_removed);
    app.add_systems(
        PostStartup,
        (
            mark_dirty_from_new_settlements,
            reconcile_runtime_membership_indexes_and_mark_dirty,
            refresh_dirty_settlement_storage_summaries,
        )
            .chain(),
    );
    app.add_systems(
        FixedUpdate,
        (
            mark_dirty_from_new_settlements,
            reconcile_runtime_membership_indexes_and_mark_dirty,
            refresh_dirty_settlement_storage_summaries,
        )
            .chain()
            .in_set(GameplaySimulationSet::Economy)
            .after(EconomyRuntimeRequestSet::Process)
            .after(EconomyFixedRuntimeSet::Spoilage),
    );
}
