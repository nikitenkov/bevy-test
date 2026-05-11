# AI Activity Primitives

This folder defines the action vocabulary shared by planning, execution, recovery, and read-model presentation. It is the lowest-level AI language: planners produce these values, executors perform them, and recovery reasons about their failures.

See the parent overview in [../README.md](../README.md).

## Files

| File     | Role                                                                                                                                  |
| -------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `mod.rs` | Declares failure enums, `NeedId`, movement/timed primitive enums, concrete instant activity structs, and the `InstantActivity` trait. |

## External Interfaces

- `ActivityPrimitive` is the wrapper planners use to build ordered step sequences.
- `MovementPrimitive` covers navigation-bound steps such as `MoveToEntity` and `MoveToArea`.
- `TimedPrimitive` covers work that spans multiple fixed ticks, such as rest, harvest, hunt, and construction work.
- `InstantActivity` is the polymorphic trait for one-frame actions like pickup, deposit, consume, drink, enter, and exit.
- `ActivityFailureReason`, `MovementFailureReason`, and `NeedId` are used across planning, execution, recovery, tests, and UI/read-model presentation.

## Expectations

- Keep primitives declarative. A primitive should describe what to do, not own runtime state.
- If you add a new instant activity, implement `execute`, `presentation_descriptor`, cloning, and equality so plans remain comparable in tests.
- If an action needs multiple ticks, add a timed primitive and execution support instead of hiding state in an instant action implementation.
- Prefer generic primitives that can be reused by multiple planners over job-specific one-offs.

## Important Internals

- Movement is deliberately split out of instant/timed actions because route planning, replanning, and stuck detection are handled elsewhere.
- Timed primitives are only the declarative input. Runtime countdown state lives in `ActiveTimedPrimitive` in `../intention_types.rs`.
- `RestWork` is the canonical example of a typed timed primitive: planners author the target exhaustion and recovery rate, while timed execution mutates live `Needs` each fixed step until the current rest exhaustion reaches the target.
- `presentation_descriptor()` is the bridge into the activity read model, so any new primitive should update presentation semantics at the same time.

## Start Here

1. Read the enums and trait definitions in `mod.rs`.
2. Skim a few concrete instant structs such as `PickUpFromInventory`, `DepositToPublicStorage`, and `EnterBuilding`, plus the timed `RestWork` primitive.
3. Then read [../execution/README.md](../execution/README.md) to see how these values are consumed.
