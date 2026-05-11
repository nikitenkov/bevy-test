use super::super::*;
use crate::gameplay::read_model::{StructureViewContext, StructureViewQueries};

pub fn collect_structure_view(world: &mut World, entity: Entity) -> Option<StructureViewContext> {
    super::ensure_construction_catalog_resource(world);
    let mut system_state = SystemState::<StructureViewQueries>::new(world);
    let queries = system_state.get(world);
    queries.collect_structure_view_context(entity)
}
