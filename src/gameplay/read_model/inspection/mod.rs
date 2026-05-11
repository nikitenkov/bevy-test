use crate::gameplay::presentation::support::InspectableEntity;
use crate::gameplay::read_model::diagnostics::SettlementDiagnosticsSnapshot;
use crate::gameplay::world::{GameTimeDuration, WORLD_CALENDAR};

mod descriptions;
mod document;
mod economy_rows;
mod entities;
mod model;
mod overview;
mod queries;

pub use self::document::build_inspection_document;
pub use self::economy_rows::{SettlementEconomyRowOptions, build_settlement_economy_rows};
pub use self::entities::{
    collect_citizen_inspection_view, collect_cultivated_field_inspection_view,
    collect_job_inspection_view, collect_resource_node_inspection_view,
    collect_starter_stash_inspection_view, collect_wildlife_inspection_view,
    try_collect_building_inspection_view, try_collect_site_inspection_view,
};
pub use self::model::*;
pub use self::overview::collect_settlement_overview_view;
pub use self::queries::InspectionProjectionQueries;

pub fn collect_inspection_content_view(
    queries: &InspectionProjectionQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
    selected_inspectable: Option<InspectableEntity>,
) -> InspectionContentView {
    let Some(_settlement) = diagnostics.settlement else {
        return InspectionContentView::NoSettlement;
    };

    match selected_inspectable {
        None => InspectionContentView::SettlementOverview(collect_settlement_overview_view(
            queries,
            diagnostics,
        )),
        Some(InspectableEntity::Citizen(entity)) => {
            InspectionContentView::Citizen(collect_citizen_inspection_view(queries, entity))
        }
        Some(InspectableEntity::Wildlife(entity)) => {
            InspectionContentView::Wildlife(collect_wildlife_inspection_view(queries, entity))
        }
        Some(InspectableEntity::ConstructionSite(entity)) => {
            try_collect_site_inspection_view(queries, entity).map_or(
                InspectionContentView::MissingInspectableData,
                InspectionContentView::ConstructionSite,
            )
        }
        Some(InspectableEntity::Building(entity)) => {
            try_collect_building_inspection_view(queries, entity).map_or(
                InspectionContentView::MissingInspectableData,
                InspectionContentView::Building,
            )
        }
        Some(InspectableEntity::StarterStash(entity)) => InspectionContentView::StarterStash(
            collect_starter_stash_inspection_view(queries, entity),
        ),
        Some(InspectableEntity::ResourceNode(entity)) => InspectionContentView::ResourceNode(
            collect_resource_node_inspection_view(queries, entity),
        ),
        Some(InspectableEntity::CultivatedField(entity)) => {
            collect_cultivated_field_inspection_view(queries, entity).map_or(
                InspectionContentView::MissingInspectableData,
                InspectionContentView::CultivatedField,
            )
        }
        Some(InspectableEntity::Job(entity)) => {
            InspectionContentView::Job(collect_job_inspection_view(queries, entity))
        }
    }
}

pub fn collect_inspection_document(
    queries: &InspectionProjectionQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
    selected_inspectable: Option<InspectableEntity>,
) -> InspectionDocument {
    let content = collect_inspection_content_view(queries, diagnostics, selected_inspectable);
    build_inspection_document(
        &content,
        queries.resource_catalog(),
        queries.construction_catalog(),
        queries.harvest_access_rules(),
        queries.recipe_catalog(),
    )
}

pub fn format_game_time_duration(duration: &GameTimeDuration) -> String {
    let hours = duration.as_hours();
    let days = hours / WORLD_CALENDAR.hours_per_day() as u32;
    let remaining_hours = hours % WORLD_CALENDAR.hours_per_day() as u32;

    if days > 0 && remaining_hours > 0 {
        format!("{}d {}h", days, remaining_hours)
    } else if days > 0 {
        format!("{} day{}", days, if days == 1 { "" } else { "s" })
    } else {
        format!("{} hour{}", hours, if hours == 1 { "" } else { "s" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::{
        ActivityPlanOwner, ActivityPrimitive, ClaimedSleepSlot, Drink, EnterBuilding, HarvestWork,
        MovementPrimitive, PerformPortableRecipeWork, RestWork,
    };
    use crate::gameplay::crafting::{CRAFT_WOODEN_HARPOON, RecipeExecutionContext};
    use crate::gameplay::jobs::{
        ClaimedByWorker, JobDestination, JobPriorityInputs, JobRecipe, JobRecipeExecutionContext,
        JobSource, JobWorkAmount,
    };
    use crate::gameplay::presentation::support::JobRecipeSnapshot;
    use crate::gameplay::read_model::testing::{
        collect_settlement_diagnostics_snapshot_from_world as collect_settlement_diagnostics_snapshot,
        with_inspection_projection_queries,
    };
    use crate::gameplay::testing::fixtures::{
        CitizenFixture, HouseholdFixtureBuilder, OwnershipGraphBuilder, ShelterFixture,
        wire_household_child, wire_household_couple,
    };
    use crate::gameplay::testing::runtime::{
        bootstrapped_gameplay_app, gameplay_test_app, run_update_step,
    };
    use crate::gameplay::ui::testing::UiInspectionFixture;
    use crate::prelude::*;

    #[test]
    fn inspection_document_builders_cover_representative_categories() {
        let mut app = bootstrapped_gameplay_app();
        let (overview, building_document, site_document, node_document) = {
            let settlement = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<PlayerControlledSettlement>>()
                    .iter(world)
                    .next()
                    .expect("settlement")
            };
            let diagnostics =
                collect_settlement_diagnostics_snapshot(app.world_mut(), Some(settlement));
            let building = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<Building>>()
                    .iter(world)
                    .next()
                    .expect("building")
            };
            let site = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<ConstructionSite>>()
                    .single(world)
                    .expect("site")
            };
            let node = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<ResourceNode>>()
                    .iter(world)
                    .next()
                    .expect("resource node")
            };

            with_inspection_projection_queries(app.world_mut(), |queries| {
                (
                    build_inspection_document(
                        &InspectionContentView::SettlementOverview(
                            collect_settlement_overview_view(queries, &diagnostics),
                        ),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                    build_inspection_document(
                        &InspectionContentView::Building(
                            try_collect_building_inspection_view(queries, building)
                                .expect("building should project"),
                        ),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                    build_inspection_document(
                        &InspectionContentView::ConstructionSite(
                            try_collect_site_inspection_view(queries, site)
                                .expect("site should project"),
                        ),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                    build_inspection_document(
                        &InspectionContentView::ResourceNode(
                            collect_resource_node_inspection_view(queries, node),
                        ),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                )
            })
        };

        let mut fixture = UiInspectionFixture::new();
        let settlement = fixture.settlement();
        let citizen = fixture.citizen("Aster", GridPosition::new(1, 1));
        let wildlife = fixture.wildlife(
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            GridPosition::new(2, 1),
        );
        let job = fixture
            .world_mut()
            .spawn((
                SettlementJobBundle::new("Harvest", settlement),
                JobKind::Harvest,
            ))
            .id();
        let (citizen_document, wildlife_document, job_document) =
            with_inspection_projection_queries(fixture.world_mut(), |queries| {
                (
                    build_inspection_document(
                        &InspectionContentView::Citizen(collect_citizen_inspection_view(
                            queries, citizen,
                        )),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                    build_inspection_document(
                        &InspectionContentView::Wildlife(collect_wildlife_inspection_view(
                            queries, wildlife,
                        )),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                    build_inspection_document(
                        &InspectionContentView::Job(collect_job_inspection_view(queries, job)),
                        queries.resource_catalog(),
                        queries.construction_catalog(),
                        queries.harvest_access_rules(),
                        queries.recipe_catalog(),
                    ),
                )
            });

        assert_eq!(overview.title, "Inspect");
        assert_eq!(
            overview
                .sections
                .first()
                .and_then(|section| section.title.as_deref()),
            Some("Overview")
        );
        assert!(
            overview
                .sections
                .iter()
                .any(|section| section.title.as_deref() == Some("Economy"))
        );

        assert_eq!(citizen_document.title, "Aster");
        assert_eq!(citizen_document.sections.len(), 2);
        assert_eq!(
            citizen_document.sections[0].title.as_deref(),
            Some("Identity")
        );
        assert_eq!(citizen_document.sections[1].title.as_deref(), Some("State"));

        assert_eq!(wildlife_document.title, "Wild Pig (Male)");
        assert_eq!(wildlife_document.sections.len(), 1);
        assert_eq!(
            wildlife_document.sections[0].title.as_deref(),
            Some("State")
        );

        assert!(!building_document.title.is_empty());
        assert!(
            building_document
                .sections
                .iter()
                .any(|section| section.title.as_deref() == Some("Work"))
        );

        assert!(!site_document.title.is_empty());
        assert_eq!(site_document.sections.len(), 1);
        assert_eq!(site_document.sections[0].title.as_deref(), Some("Progress"));

        assert!(!node_document.title.is_empty());
        assert_eq!(node_document.sections[0].title.as_deref(), Some("Summary"));
        assert!(node_document.sections.len() >= 2);

        assert_eq!(job_document.title, "Harvest");
        assert_eq!(job_document.sections.len(), 1);
        assert_eq!(job_document.sections[0].title.as_deref(), Some("Summary"));
    }

    #[test]
    fn citizen_and_job_projections_surface_handcraft_context() {
        let mut fixture = UiInspectionFixture::new();
        let settlement = fixture.settlement();
        let world = fixture.world_mut();
        let job = world
            .spawn((
                SettlementJobBundle::new("Handcraft harpoon", settlement),
                JobKind::RecipeExecution,
                JobLifecycle::Claimed,
                JobSource(JobEndpoint::AnyPublicStorage),
                JobDestination(JobEndpoint::AnyPublicStorage),
                JobWorkAmount(60),
                JobRecipe(CRAFT_WOODEN_HARPOON),
                JobRecipeExecutionContext(RecipeExecutionContext::Portable),
                JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
            ))
            .id();
        let citizen = world
            .spawn((
                CitizenBundle::new("Aster", settlement),
                CurrentIntention::ExecuteSettlementJob(job),
                CurrentActivityPlan::new(
                    ActivityPlanOwner::Job(job),
                    vec![ActivityPrimitive::instant(PerformPortableRecipeWork {
                        recipe: CRAFT_WOODEN_HARPOON,
                        amount: 60,
                    })],
                ),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        world.entity_mut(job).insert(ClaimedByWorker(citizen));

        let job_view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_job_inspection_view(queries, job)
        });
        assert_eq!(job_view.source, JobEndpointView::AnyPublicStorage);
        assert_eq!(job_view.destination, JobEndpointView::AnyPublicStorage);
        assert_eq!(
            job_view.assigned_worker,
            WorkerAssignmentView::Assigned("Aster".to_string())
        );
        assert_eq!(
            job_view.recipe,
            Some(JobRecipeSnapshot {
                recipe: CRAFT_WOODEN_HARPOON,
                execution_context: RecipeExecutionContext::Portable,
                phase: crate::gameplay::jobs::RecipeExecutionPhase::Attended,
            })
        );

        let citizen_view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_citizen_inspection_view(queries, citizen)
        });
        assert_eq!(citizen_view.household, HouseholdInspectionView::None);
        assert_eq!(
            citizen_view.intention,
            CitizenIntentionView::ExecuteSettlementJob {
                job_name: "Handcraft harpoon".to_string(),
            }
        );
        assert_eq!(
            citizen_view.activity,
            Some(CitizenActivityView::PortableRecipeWork {
                recipe: CRAFT_WOODEN_HARPOON,
                amount: 60,
            })
        );
        assert_eq!(
            citizen_view.claimed_jobs,
            vec![NamedEntityView {
                name: "Handcraft harpoon".to_string(),
            }]
        );
        assert_eq!(citizen_view.carried.amount(test_id("sticks")), 2);
    }

    #[test]
    fn inspection_document_formats_sub_hour_timed_activity_durations_in_minutes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.settlement();
        let citizen = fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.world_mut().entity_mut(citizen).insert((
            CurrentIntention::Roam,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::timed(HarvestWork {
                    source: citizen,
                    resource: test_id("berries"),
                    amount: 1,
                    using_tool: true,
                    duration: GameTimeDuration::from_fixed_steps(12, &GameTimeConfig::default()),
                })],
            ),
        ));

        let document = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            build_inspection_document(
                &InspectionContentView::Citizen(collect_citizen_inspection_view(queries, citizen)),
                queries.resource_catalog(),
                queries.construction_catalog(),
                queries.harvest_access_rules(),
                queries.recipe_catalog(),
            )
        });

        assert!(document.sections.iter().any(|section| {
            section
                .rows
                .iter()
                .any(|row| row.compat_text().contains("45 min remaining"))
        }));
    }

    #[test]
    fn wildlife_projection_surfaces_species_and_need_state() {
        let mut fixture = UiInspectionFixture::new();
        let wildlife = fixture.wildlife(
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            GridPosition::new(6, 7),
        );
        {
            let world = fixture.world_mut();
            let mut needs = Needs::default();
            needs.get_mut(need_ids::THIRST).current = 56.0;
            world.entity_mut(wildlife).insert((
                CurrentIntention::SatisfyNeed(need_ids::THIRST),
                CurrentActivityPlan::new(
                    ActivityPlanOwner::Need(need_ids::THIRST),
                    vec![
                        ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(
                            4, 6, 3, 2,
                        ))),
                        ActivityPrimitive::instant(Drink {
                            need: need_ids::THIRST,
                            relief: 70.0,
                        }),
                    ],
                ),
                needs,
            ));
        }

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_wildlife_inspection_view(queries, wildlife)
        });
        assert_eq!(
            view.species,
            WildlifeSpeciesView::Known {
                id: WildlifeSpeciesId::from_authored_key("wild_pig"),
                label: "Wild Pig".to_string(),
            }
        );
        assert_eq!(view.life_state, LifeState::Alive);
        assert_eq!(
            view.intention,
            CitizenIntentionView::SatisfyNeed(need_ids::THIRST)
        );
        assert_eq!(
            view.activity,
            Some(CitizenActivityView::MoveToArea {
                center_x: 5,
                center_y: 7,
            })
        );
        assert!((view.needs.get(need_ids::THIRST).current - 56.0).abs() < f32::EPSILON);
    }

    #[test]
    fn wildlife_projection_surfaces_unavailable_species_when_missing() {
        let mut fixture = UiInspectionFixture::new();
        let wildlife = fixture.wildlife(
            WildlifeSpeciesId::from_authored_key("deer"),
            GridPosition::new(6, 7),
        );
        fixture
            .world_mut()
            .entity_mut(wildlife)
            .remove::<WildlifeSpeciesId>();

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_wildlife_inspection_view(queries, wildlife)
        });

        assert_eq!(view.species, WildlifeSpeciesView::Unavailable);
        assert_eq!(view.life_state, LifeState::Alive);
    }

    #[test]
    fn citizen_projection_reports_residence_rest_target_and_quality_bonus() {
        let mut fixture = UiInspectionFixture::new();
        let settlement = fixture.settlement();
        let spawned = HouseholdFixtureBuilder::new(fixture.world_mut(), settlement)
            .single_citizen_household(
                ShelterFixture::hut(GridPosition::new(3, 3), 2, 1),
                CitizenFixture::adult("Aster", CitizenSex::Female),
            );
        fixture.world_mut().entity_mut(spawned.citizen).insert((
            CurrentIntention::SatisfyNeed(need_ids::REST),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::REST),
                vec![
                    ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(spawned.residence)),
                    ActivityPrimitive::instant(EnterBuilding {
                        building: spawned.residence,
                    }),
                    ActivityPrimitive::timed(RestWork {
                        need: need_ids::REST,
                        target_exhaustion: 0.0,
                        recovery_per_hour: 10.0,
                        duration: GameTimeDuration::from_hours(6),
                    }),
                ],
            ),
        ));

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_citizen_inspection_view(queries, spawned.citizen)
        });

        let rest = view.rest.expect("rest inspection should be present");
        assert_eq!(
            rest.target,
            RestTargetInspectionView::Residence {
                name: "Hut".to_string(),
            }
        );
        let quality = rest.quality.expect("rest quality should be present");
        assert_eq!(quality.source, RestQualitySourceView::AuthoredShelter);
        assert!(quality.residence_bonus);
        assert!((quality.source_multiplier - 1.1).abs() < f32::EPSILON);
        assert!((quality.effective_multiplier - 1.265).abs() < f32::EPSILON);
    }

    #[test]
    fn citizen_projection_reports_claimed_rest_spot_quality() {
        let mut fixture = UiInspectionFixture::new();
        let settlement = fixture.settlement();
        let spawned = HouseholdFixtureBuilder::new(fixture.world_mut(), settlement)
            .single_citizen_household(
                ShelterFixture::hut(GridPosition::new(3, 3), 2, 1),
                CitizenFixture::adult("Aster", CitizenSex::Female),
            );
        fixture.world_mut().entity_mut(spawned.residence).insert(
            crate::gameplay::construction::components::RestSpotDefinitions::new([
                crate::gameplay::construction::components::RestSpotDefinition {
                    quality_multiplier: 1.1,
                },
            ]),
        );
        fixture.world_mut().entity_mut(spawned.citizen).insert((
            CurrentIntention::SatisfyNeed(need_ids::REST),
            ClaimedSleepSlot::new(spawned.residence).with_rest_spot_slot(0),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::REST),
                vec![
                    ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(spawned.residence)),
                    ActivityPrimitive::instant(EnterBuilding {
                        building: spawned.residence,
                    }),
                    ActivityPrimitive::timed(RestWork {
                        need: need_ids::REST,
                        target_exhaustion: 0.0,
                        recovery_per_hour: 10.0,
                        duration: GameTimeDuration::from_hours(6),
                    }),
                ],
            ),
        ));

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_citizen_inspection_view(queries, spawned.citizen)
        });

        let rest = view.rest.expect("rest inspection should be present");
        let quality = rest.quality.expect("rest quality should be present");
        assert_eq!(quality.source, RestQualitySourceView::RestSpot);
        assert!(quality.residence_bonus);
        assert!((quality.source_multiplier - 1.1).abs() < f32::EPSILON);
        assert!((quality.effective_multiplier - 1.265).abs() < f32::EPSILON);
    }

    #[test]
    fn citizen_projection_keeps_in_place_rest_distinct_from_shelter_recovery() {
        let mut fixture = UiInspectionFixture::new();
        let citizen = fixture.citizen("Aster", GridPosition::new(4, 4));
        fixture.world_mut().entity_mut(citizen).insert((
            CurrentIntention::SatisfyNeed(need_ids::REST),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::REST),
                vec![ActivityPrimitive::timed(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 9.0,
                    duration: GameTimeDuration::from_hours(8),
                })],
            ),
        ));

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_citizen_inspection_view(queries, citizen)
        });

        let rest = view.rest.expect("rest inspection should be present");
        assert_eq!(rest.target, RestTargetInspectionView::InPlace);
        let quality = rest.quality.expect("rest quality should be present");
        assert_eq!(quality.source, RestQualitySourceView::InPlaceBaseline);
        assert!(!quality.residence_bonus);
        assert!((quality.source_multiplier - 0.75).abs() < f32::EPSILON);
        assert!((quality.effective_multiplier - 0.75).abs() < f32::EPSILON);
    }

    #[test]
    fn citizen_projection_reports_missing_settlement_for_rest_diagnostics() {
        let mut fixture = UiInspectionFixture::new();
        let citizen = fixture.citizen("Aster", GridPosition::new(5, 5));
        fixture
            .world_mut()
            .entity_mut(citizen)
            .remove::<BelongsToSettlement>();
        fixture
            .world_mut()
            .entity_mut(citizen)
            .insert(CurrentIntention::SatisfyNeed(need_ids::REST));

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_citizen_inspection_view(queries, citizen)
        });

        assert_eq!(
            view.rest,
            Some(RestInspectionView {
                target: RestTargetInspectionView::Unavailable {
                    reason: RestPlanAvailabilityView::MissingSettlement,
                },
                quality: None,
            })
        );
    }

    #[test]
    fn citizen_projection_reports_invalid_residence_for_rest_diagnostics() {
        let mut fixture = UiInspectionFixture::new();
        let settlement = fixture.settlement();
        let workshop = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(6, 6),
        );
        let household = fixture
            .world_mut()
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(workshop),
            ))
            .id();
        let citizen = fixture.citizen("Aster", GridPosition::new(6, 5));
        fixture.world_mut().entity_mut(citizen).insert((
            BelongsToHousehold(household),
            CurrentIntention::SatisfyNeed(need_ids::REST),
        ));

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_citizen_inspection_view(queries, citizen)
        });

        assert_eq!(
            view.rest,
            Some(RestInspectionView {
                target: RestTargetInspectionView::Unavailable {
                    reason: RestPlanAvailabilityView::InvalidResidence,
                },
                quality: None,
            })
        );
    }

    #[test]
    fn settlement_overview_projection_reports_population_split_and_housing_blocker() {
        let mut app = gameplay_test_app();
        let (settlement, home, household, parent_a, parent_b, child) = {
            let world = app.world_mut();
            let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(84), "Village");
            let settlement = graph.settlement();
            let home = graph.building();
            let household = graph.household();
            let parent_a = graph.citizen("Aster");
            let parent_b = graph.citizen("Bram");
            let child = graph.citizen("Mina");
            (settlement, home, household, parent_a, parent_b, child)
        };

        {
            let world = app.world_mut();
            world.entity_mut(home).insert((
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                ),
                GridPosition::new(3, 3),
            ));
            world.flush();
            world.entity_mut(home).insert(ShelterCapacity {
                occupant_capacity: 2,
                household_capacity: 1,
            });
            world.entity_mut(household).insert(HouseholdResidence(home));
            wire_household_couple(world, household, parent_a, parent_b);
            world.entity_mut(child).insert((
                CitizenLifeStage::Child,
                CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
                crate::gameplay::settlement::ChildMaturation::default(),
            ));
            wire_household_child(world, household, child, [parent_a, parent_b]);
            world
                .entity_mut(settlement)
                .insert(PopulationGrowthStatus::Blocked {
                    household,
                    blocker: PopulationGrowthBlocker::Housing,
                });
        }

        let diagnostics =
            collect_settlement_diagnostics_snapshot(app.world_mut(), Some(settlement));
        let view = with_inspection_projection_queries(app.world_mut(), |queries| {
            collect_settlement_overview_view(queries, &diagnostics)
        });

        assert_eq!(view.population.total, 3);
        assert_eq!(view.population.adults, 2);
        assert_eq!(view.population.children, 1);
        assert_eq!(
            view.growth,
            SettlementGrowthInspectionView::Blocked {
                household: HouseholdInspectionView::Household,
                blocker: PopulationGrowthBlocker::Housing,
                residence: ResidenceInspectionView::Residence {
                    name: "Hut".to_string(),
                    occupant_usage: Some((3, 2)),
                    household_usage: Some((1, 1)),
                },
            }
        );
    }

    #[test]
    fn site_projection_reports_material_and_work_progress() {
        let mut app = bootstrapped_gameplay_app();
        crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
        let site = {
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<ConstructionSite>>()
                .single(world)
                .unwrap()
        };

        {
            let world = app.world_mut();
            let mut site_entity = world.entity_mut(site);
            site_entity
                .get_mut::<Inventory>()
                .unwrap()
                .add_stable(test_id("sticks"), 4);
            site_entity
                .get_mut::<Inventory>()
                .unwrap()
                .add_stable(test_id("stone"), 3);
            *site_entity.get_mut::<RemainingConstructionWork>().unwrap() =
                RemainingConstructionWork(20);
        }

        let view = with_inspection_projection_queries(app.world_mut(), |queries| {
            try_collect_site_inspection_view(queries, site).expect("site should project")
        });
        assert_eq!(view.blocker, ConstructionSiteBlockerView::None);
        assert_eq!(view.completed_work, 15);
        assert_eq!(
            view.material_progress,
            vec![
                ConstructionMaterialProgressView {
                    resource: test_id("sticks"),
                    delivered: 4,
                    required: 12,
                },
                ConstructionMaterialProgressView {
                    resource: test_id("stone"),
                    delivered: 3,
                    required: 8,
                },
            ]
        );
        assert_eq!(
            view.outstanding,
            vec![
                ResourceAmountView {
                    resource: test_id("sticks"),
                    amount: 8,
                },
                ResourceAmountView {
                    resource: test_id("stone"),
                    amount: 5,
                },
            ]
        );
    }

    #[test]
    fn building_projection_reports_household_birth_progress() {
        use crate::gameplay::settlement::{HouseholdCouple, HouseholdGrowthState};

        let mut app = gameplay_test_app();
        let (building, household, parent_a, parent_b) = {
            let world = app.world_mut();
            let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(87), "Growers");
            let building = graph.building();
            let household = graph.household();
            let parent_a = graph.citizen("Mom");
            let parent_b = graph.citizen("Dad");
            (building, household, parent_a, parent_b)
        };

        {
            let world = app.world_mut();
            world.entity_mut(building).insert(
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
                ),
            );
            world
                .entity_mut(household)
                .insert(HouseholdResidence(building));
            world
                .entity_mut(parent_a)
                .insert(BelongsToHousehold(household));
            world
                .entity_mut(parent_b)
                .insert(BelongsToHousehold(household));
            wire_household_couple(world, household, parent_a, parent_b);
            world.entity_mut(household).insert(
                HouseholdGrowthState::default()
                    .with_couple(HouseholdCouple::new(parent_a, parent_b))
                    .with_elapsed(crate::gameplay::world::GameTimeDuration::from_hours(240)),
            );
        }

        run_update_step(&mut app);

        let view = with_inspection_projection_queries(app.world_mut(), |queries| {
            try_collect_building_inspection_view(queries, building)
                .expect("building should project")
        });
        let growth = view
            .household_growth
            .expect("building should project household growth");
        assert!(growth.has_couple);
        assert_eq!(growth.birth_progress_display, "10 days");
        assert_eq!(growth.birth_interval_display, "30 days");
    }

    #[test]
    fn building_projection_reports_tent_shelter_and_storage_from_structure_definition() {
        let mut app = gameplay_test_app();
        let settlement = app
            .world_mut()
            .spawn(SettlementBundle::new(SettlementId::new(88), "Tent Village"))
            .id();
        let building = app
            .world_mut()
            .spawn((
                BuildingBundle::new(
                    settlement,
                    crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
                ),
                GridPosition::new(5, 6),
            ))
            .id();

        run_update_step(&mut app);
        app.world_mut()
            .get_mut::<Inventory>(building)
            .expect("tent should expose public storage inventory")
            .add_stable(test_id("sticks"), 3);

        let view = with_inspection_projection_queries(app.world_mut(), |queries| {
            try_collect_building_inspection_view(queries, building)
                .expect("tent building should project")
        });

        assert_eq!(view.name, "Tent");
        assert_eq!(
            view.kind,
            crate::gameplay::construction::prelude::BuildingContentId::from("tent")
        );
        assert_eq!(
            view.storage,
            Some(StorageView {
                access: StorageAccess::Public,
                capacity: 8,
                stored: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
            })
        );
        assert_eq!(
            view.shelter,
            Some(ShelterCapacity {
                occupant_capacity: 3,
                household_capacity: 1,
            })
        );
        assert_eq!(view.assigned_household, HouseholdInspectionView::None);
        assert_eq!(view.occupant_usage, Some((0, 3)));
        assert_eq!(view.household_usage, Some((0, 1)));
        assert!(view.workstation.is_none());
    }

    #[test]
    fn resource_node_projection_reports_optional_tool_boost_and_access() {
        let mut fixture = UiInspectionFixture::new();
        fixture.with_navigation(UVec2::new(6, 6));
        fixture.stock(test_id("wooden_harpoon"), 1, 1);
        let node = fixture.fishing_spot(GridPosition::new(3, 3), 4);
        fixture.world_mut().entity_mut(node).insert(
            HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.875)).with_tool(
                HarvestToolProfile::new(
                    test_id("wooden_harpoon"),
                    false,
                    GameTimeDuration::from_hours_f32(0.75),
                ),
            ),
        );

        let view = with_inspection_projection_queries(fixture.world_mut(), |queries| {
            collect_resource_node_inspection_view(queries, node)
        });
        assert_eq!(
            view.facets[0].harvest_work,
            Some(HarvestWorkView {
                base_work_duration: GameTimeDuration::from_hours_f32(1.875),
                tool_support: ResourceNodeToolSupportView::Tool {
                    resource: test_id("wooden_harpoon"),
                    mode: HarvestToolModeView::Optional,
                    boosted_duration: GameTimeDuration::from_hours_f32(0.75),
                    access: ToolAccessView::Public(1),
                },
            })
        );
    }
}
