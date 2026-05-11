use crate::prelude::*;
use bevy::ecs::message::{Message, Messages};

pub fn drain_messages<T: Message>(app: &mut App) -> Vec<T> {
    app.world_mut()
        .resource_mut::<Messages<T>>()
        .drain()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Message)]
    struct BuilderMessage(u8);

    #[test]
    fn drain_messages_collects_and_clears_pending_messages() {
        let mut app = App::new();
        app.add_message::<BuilderMessage>();
        app.world_mut()
            .resource_mut::<Messages<BuilderMessage>>()
            .write(BuilderMessage(3));
        app.world_mut()
            .resource_mut::<Messages<BuilderMessage>>()
            .write(BuilderMessage(7));

        let messages = drain_messages::<BuilderMessage>(&mut app);

        assert_eq!(
            messages
                .into_iter()
                .map(|message| message.0)
                .collect::<Vec<_>>(),
            vec![3, 7]
        );
        assert!(
            app.world_mut()
                .resource_mut::<Messages<BuilderMessage>>()
                .drain()
                .next()
                .is_none()
        );
    }
}
