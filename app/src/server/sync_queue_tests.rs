// Transport removed (ADR-0006): the original 1842-line test file exercised the
// live GraphQL transport path that no longer exists. These replacement tests
// verify the zero-egress stub contract:
//   - enqueue() is a no-op (returns a valid id, emits no SyncQueueEvent)
//   - is_dequeueing() is always false
//   - start_dequeueing / stop_dequeueing / clear compile and are no-ops
//   - spawned_futures() and queue() always return empty slices

use std::sync::Arc;

use cloud_object_client::MockObjectClient;
use warpui::{App, Entity, SingletonEntity};

use crate::cloud_object::{CloudObjectEventEntrypoint, ObjectType, Owner};
use crate::server::cloud_objects::update_manager::InitiatedBy;
use crate::server::ids::ClientId;
use crate::server::server_api::ServerApiProvider;
use crate::server::sync_queue::{QueueItem, SyncQueueEvent};
use crate::system::SystemStats;
use crate::{NetworkStatus, SyncQueue};

fn initialize_app(app: &mut App) {
    app.add_singleton_model(|_| ServerApiProvider::new_for_test());
    app.add_singleton_model(|_| NetworkStatus::new());
    app.add_singleton_model(|_| SystemStats::new());
}

fn make_sync_queue(app: &mut App) -> warpui::ModelHandle<SyncQueue> {
    let mock = MockObjectClient::new();
    app.add_singleton_model(|ctx| SyncQueue::new(vec![], Arc::new(mock), ctx))
}

/// enqueue() must return a fresh id without panicking and without emitting any
/// SyncQueueEvent — the stub holds no transport.
#[test]
fn enqueue_is_noop_emits_no_event() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let sq = make_sync_queue(&mut app);

        #[derive(Default)]
        struct Sink(Vec<SyncQueueEvent>);
        impl Entity for Sink {
            type Event = ();
        }
        let sink = app.add_model(|_| Sink::default());
        sink.update(&mut app, |_, ctx| {
            ctx.subscribe_to_model(&sq, |me, ev, _| me.0.push(ev.clone()));
        });

        sq.update(&mut app, |sq, ctx| {
            sq.enqueue(
                QueueItem::CreateObject {
                    object_type: ObjectType::Notebook,
                    owner: Owner::mock_current_user(),
                    id: ClientId::default(),
                    title: None,
                    serialized_model: None,
                    initial_folder_id: None,
                    entrypoint: CloudObjectEventEntrypoint::default(),
                    initiated_by: InitiatedBy::User,
                },
                ctx,
            );
        });

        sink.read(&app, |s, _| {
            assert!(s.0.is_empty(), "stub must emit no SyncQueueEvent");
        });
    });
}

/// is_dequeueing() must always return false — no transport, never starts.
#[test]
fn is_dequeueing_always_false() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let sq = make_sync_queue(&mut app);

        sq.update(&mut app, |sq, ctx| {
            assert!(!sq.is_dequeueing());
            sq.start_dequeueing(ctx);
            assert!(!sq.is_dequeueing(), "still false after start_dequeueing");
            sq.stop_dequeueing();
            assert!(!sq.is_dequeueing(), "still false after stop_dequeueing");
        });
    });
}

/// spawned_futures() and queue() return empty slices regardless of enqueue calls.
#[test]
fn stub_introspection_always_empty() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let sq = make_sync_queue(&mut app);

        sq.update(&mut app, |sq, ctx| {
            sq.enqueue(
                QueueItem::CreateObject {
                    object_type: ObjectType::Notebook,
                    owner: Owner::mock_current_user(),
                    id: ClientId::default(),
                    title: None,
                    serialized_model: None,
                    initial_folder_id: None,
                    entrypoint: CloudObjectEventEntrypoint::default(),
                    initiated_by: InitiatedBy::User,
                },
                ctx,
            );
            assert_eq!(sq.spawned_futures().len(), 0);
            assert_eq!(sq.queue().len(), 0);
        });
    });
}

/// clear() is a no-op on the stub; must not panic.
#[test]
fn clear_is_noop() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let sq = make_sync_queue(&mut app);
        sq.update(&mut app, |sq, _ctx| sq.clear());
    });
}
