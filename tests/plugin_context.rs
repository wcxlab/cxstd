mod support;

use cxstd::ecs::{
    component, Entity, IPlugin, PluginContext, Query, Res, ResMut, resource, ISystem, SystemContext,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[resource]
struct Settings(u32);
#[component]
struct Position(u32);
#[derive(Default)]
#[resource]
struct Trace(Vec<u32>);
#[resource]
struct Ready;

struct MissingStage;
impl IPlugin for MissingStage {
    type Deps = ();

    fn mount(&mut self, ctx: PluginContext, _deps: ()) -> anyhow::Result<()> {
        ctx.add_resource(Ready);
        ctx.add_system(
            "missing",
            support::system(|_: SystemContext, _deps: ()| -> () { panic!("rejected system ran") }),
        )?;
        Ok(())
    }
}

#[test]
fn missing_plugin_stage_fails_before_setup_is_applied() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let error = ecs.add_plugin(MissingStage).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("stage \"missing\" is not registered")
    );
    assert!(ecs.resource::<Ready>().is_err());
    assert!(ecs.run_stage("missing").is_err());
    ecs.add_stage("missing");
    ecs.run_stage("missing")?;
    Ok(())
}

struct OrderedStage;
impl IPlugin for OrderedStage {
    type Deps = ();

    fn mount(&mut self, ctx: PluginContext, _deps: ()) -> anyhow::Result<()> {
        assert!(ctx.add_apply_deferred("later").is_err());
        assert!(
            ctx.add_system(
                "later",
                support::system(|_: SystemContext, _deps: ()| -> () {
                    panic!("registration before add_stage survived")
                },)
            )
            .is_err()
        );
        ctx.add_stage("later");
        ctx.add_system(
            "later",
            support::system(|_: SystemContext, mut trace: ResMut<Trace>| {
                trace.0.push(1);
            }),
        )?;
        Ok(())
    }
}

#[test]
fn plugin_stages_must_be_queued_before_their_systems() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    ecs.add_resource(Trace::default())?;
    ecs.add_plugin(OrderedStage)?;
    ecs.run_stage("later")?;
    assert_eq!(ecs.resource::<Trace>()?.0, [1]);
    Ok(())
}

struct Configure;

impl IPlugin for Configure {
    type Deps = (Res<'static, Settings>,);

    fn mount(&mut self, ctx: PluginContext, deps: (Res<Settings>,)) -> anyhow::Result<()> {
        let (settings,) = deps;
        assert_eq!(ctx.world().entities().count(), 0);
        ctx.add_resource(Settings(settings.0 + 1));
        ctx.add_resource(Trace::default());
        let mut entity = Entity::new();
        entity.add_component(Position(2));
        let entity = ctx.add_entity(entity);
        assert!(!ctx.world().contains(entity));
        ctx.add_stage("update");
        ctx.add_system("update", Update)?;
        Ok(())
    }
}

struct Update;

impl ISystem for Update {
    type Deps = (
        Res<'static, Settings>,
        ResMut<'static, Trace>,
        Query<'static, (cxstd::ecs::EntityId, &'static mut Position)>,
    );

    fn run(
        &mut self,
        ctx: SystemContext,
        deps: (
            Res<Settings>,
            ResMut<Trace>,
            Query<(cxstd::ecs::EntityId, &mut Position)>,
        ),
    ) -> anyhow::Result<()> {
        let (settings, mut trace, mut positions) = deps;
        assert!(ctx.resource_mut::<Trace>().is_err());
        for (entity, mut position) in positions.iter_mut() {
            assert!(ctx.world().component::<Position>(entity).is_err());
            position.0 += settings.0;
        }
        trace.0.push(settings.0);
        if trace.0.len() == 1 {
            ctx.add_resource(Ready)?;
            assert!(ctx.resource::<Ready>().is_err());
        }
        Ok(())
    }
}

#[test]
fn plugins_and_systems_share_context_without_exposing_ecs() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    ecs.add_resource(Settings(9))?;
    ecs.add_plugin(Configure)?;
    assert_eq!(ecs.resource::<Settings>()?.0, 10);
    assert_eq!(ecs.world().query::<Position>().next().unwrap().1.0, 2);
    ecs.run_stage("update")?;
    assert_eq!(ecs.resource::<Trace>()?.0, [10]);
    assert!(ecs.resource::<Ready>().is_ok());
    ecs.run_stage("update")?;
    assert_eq!(ecs.resource::<Trace>()?.0, [10, 10]);
    assert_eq!(ecs.world().query::<Position>().next().unwrap().1.0, 22);
    Ok(())
}

struct NeedsSettings(Rc<Cell<bool>>);
impl IPlugin for NeedsSettings {
    type Deps = Res<'static, Settings>;

    fn mount(&mut self, _: PluginContext, deps: Res<Settings>) -> anyhow::Result<()> {
        let _ = deps;
        self.0.set(true);
        Ok(())
    }
}

#[test]
fn missing_dependencies_fail_before_plugin_init_runs() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let called = Rc::new(Cell::new(false));
    assert!(ecs.add_plugin(NeedsSettings(called.clone())).is_err());
    assert!(!called.get());
    Ok(())
}

struct Conflicting(Rc<Cell<bool>>);
impl IPlugin for Conflicting {
    type Deps = (Res<'static, Settings>, ResMut<'static, Settings>);

    fn mount(
        &mut self,
        _: PluginContext,
        deps: (Res<Settings>, ResMut<Settings>),
    ) -> anyhow::Result<()> {
        let _ = deps;
        self.0.set(true);
        Ok(())
    }
}

#[test]
fn conflicting_dependencies_are_rejected_before_loading() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    ecs.add_resource(Settings(1))?;
    let called = Rc::new(Cell::new(false));
    let error = ecs.add_plugin(Conflicting(called.clone())).unwrap_err();
    assert!(error.to_string().contains("conflicting system access"));
    assert!(!called.get());
    Ok(())
}

#[resource]
struct Dropped(Rc<Cell<bool>>);
impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.set(true);
    }
}
struct Failing(Rc<Cell<bool>>);
impl IPlugin for Failing {
    type Deps = ResMut<'static, Settings>;

    fn mount(&mut self, ctx: PluginContext, deps: ResMut<Settings>) -> anyhow::Result<()> {
        let mut settings = deps;
        settings.0 = 7;
        ctx.add_resource(Dropped(self.0.clone()));
        ctx.add_stage("unused");
        ctx.add_system(
            "unused",
            support::system(|_: cxstd::ecs::SystemContext<'_, _>, _deps: ()| {}),
        )?;
        anyhow::bail!("expected initialization failure")
    }
}

#[test]
fn failed_init_discards_setup_and_releases_guards_without_rolling_back_mutations()
-> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    ecs.add_resource(Settings(1))?;
    let dropped = Rc::new(Cell::new(false));
    assert!(ecs.add_plugin(Failing(dropped.clone())).is_err());
    assert!(dropped.get());
    assert!(ecs.resource::<Dropped>().is_err());
    assert!(ecs.run_stage("unused").is_err());
    assert_eq!(ecs.resource_mut::<Settings>()?.0, 7);
    Ok(())
}

#[test]
fn context_registrations_remain_local_to_their_ecs() -> anyhow::Result<()> {
    let (_runtime1, mut first) = support::ecs::<()>()?;
    let (_runtime2, mut second) = support::ecs::<()>()?;
    first.context().add_resource(Settings(2))?;
    second.context().add_resource(Settings(8))?;
    first.flush()?;
    assert_eq!(first.resource::<Settings>()?.0, 2);
    assert!(second.resource::<Settings>().is_err());
    second.flush()?;
    assert_eq!(second.resource::<Settings>()?.0, 8);
    Ok(())
}

#[derive(Default)]
struct Host(u32);
struct Hosted;
impl IPlugin<Host> for Hosted {
    type Deps = ();

    fn mount(&mut self, ctx: PluginContext<Host>, _deps: ()) -> anyhow::Result<()> {
        ctx.queue_with(|_, host, _| {
            host.0 += 1;
            Ok(())
        });
        ctx.add_system("update", |host: &mut Host| host.0 += 1)?;
        Ok(())
    }

    fn unmount(&mut self, ctx: PluginContext<Host>, _deps: ()) -> anyhow::Result<()> {
        ctx.queue_with(|_, host, _| {
            host.0 += 10;
            Ok(())
        });
        Ok(())
    }
}

#[test]
fn plugin_lifecycle_supports_an_application_host() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<Host>()?;
    ecs.add_stage("update");
    let mut host = Host::default();
    let plugin = ecs.add_plugin_with(Hosted, &mut host)?;
    assert_eq!(host.0, 1);
    ecs.run_stage_with("update", &mut host)?;
    assert_eq!(host.0, 2);
    ecs.remove_plugin_with(plugin, &mut host)?;
    assert_eq!(host.0, 12);
    ecs.run_stage_with("update", &mut host)?;
    assert_eq!(host.0, 12);
    Ok(())
}

struct Inspected;
impl IPlugin for Inspected {
    type Deps = (Res<'static, Settings>, Query<'static, &'static Position>);

    fn mount(
        &mut self,
        ctx: PluginContext,
        deps: (Res<Settings>, Query<&Position>),
    ) -> anyhow::Result<()> {
        let (settings, positions) = deps;
        ctx.add_resource(Trace(vec![
            positions.iter().map(|position| position.0).sum::<u32>() + settings.0,
        ]));
        Ok(())
    }

    fn unmount(
        &mut self,
        ctx: PluginContext,
        (settings, positions): (Res<Settings>, Query<&Position>),
    ) -> anyhow::Result<()> {
        let total = positions.iter().map(|position| position.0).sum::<u32>();
        ctx.resource_mut::<Trace>()?.0.push(total + settings.0);
        Ok(())
    }
}

#[test]
fn plugin_mount_and_unmount_inject_current_dependencies() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let mut entity = Entity::new();
    entity.add_component(Position(3));
    ecs.world_mut().add_entity(entity);
    ecs.add_resource(Settings(4))?;
    let plugin = ecs.add_plugin(Inspected)?;
    assert_eq!(ecs.resource::<Trace>()?.0, [7]);
    ecs.add_resource(Settings(9))?;
    ecs.remove_plugin(plugin)?;
    assert_eq!(ecs.resource::<Trace>()?.0, [7, 12]);
    Ok(())
}

#[derive(Default)]
struct Managed {
    value: u32,
    log: Rc<RefCell<Vec<(&'static str, u32)>>>,
    fail_cleanup: bool,
}

impl IPlugin for Managed {
    type Deps = ();

    fn mount(&mut self, _: PluginContext, _deps: ()) -> anyhow::Result<()> {
        self.log.borrow_mut().push(("init", self.value));
        Ok(())
    }

    fn unmount(&mut self, _: PluginContext, _deps: ()) -> anyhow::Result<()> {
        anyhow::ensure!(!self.fail_cleanup, "expected cleanup failure");
        self.log.borrow_mut().push(("cleanup", self.value));
        Ok(())
    }
}

impl Drop for Managed {
    fn drop(&mut self) {
        self.log.borrow_mut().push(("drop", self.value));
    }
}

#[test]
fn ecs_owns_plugins_and_handles_access_the_stored_instance() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let log = Rc::new(RefCell::new(Vec::new()));
    let plugin = ecs.add_plugin(Managed {
        value: 1,
        log: log.clone(),
        ..Managed::default()
    })?;
    let copy = plugin;
    assert_eq!(plugin.read(&ecs)?.value, 1);
    copy.read_mut(&mut ecs)?.value = 2;
    assert_eq!(plugin.read(&ecs)?.value, 2);
    assert_eq!(*log.borrow(), [("init", 1)]);

    ecs.remove_plugin(plugin)?;
    assert_eq!(*log.borrow(), [("init", 1), ("cleanup", 2), ("drop", 2)]);
    assert!(copy.read(&ecs).is_err());
    assert!(ecs.remove_plugin(copy).is_err());
    assert_eq!(log.borrow().len(), 3);
    Ok(())
}

#[test]
fn deferred_plugin_handle_resolves_after_registrations_apply() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let mut plugin = cxstd::Ref::<Managed>::default();
    assert!(plugin.is_null());
    assert!(plugin.read(&ecs).is_err());
    assert!(plugin.read_mut(&mut ecs).is_err());
    plugin = ecs.context().input(&()).access.add_plugin(Managed {
        value: 5,
        log: Rc::default(),
        fail_cleanup: false,
    })?;
    assert!(!plugin.is_null());
    assert!(plugin.read(&ecs).is_err());
    ecs.flush()?;
    assert_eq!(plugin.read(&ecs)?.value, 5);
    Ok(())
}

#[test]
fn plugin_handles_distinguish_instances_and_ecs_owners() -> anyhow::Result<()> {
    let (_runtime, mut first) = support::ecs::<()>()?;
    let (_runtime2, mut second) = support::ecs::<()>()?;
    let one = first.add_plugin(Managed::default())?;
    let two = first.add_plugin(Managed {
        value: 2,
        log: Rc::default(),
        fail_cleanup: false,
    })?;
    let other = second.add_plugin(Managed::default())?;
    assert_ne!(one, two);
    assert!(one.read(&second).is_err());
    assert!(one.read_mut(&mut second).is_err());
    assert!(second.remove_plugin(one).is_err());
    assert!(other.read(&second).is_ok());
    first.remove_plugin(one)?;
    let replacement = first.add_plugin(Managed::default())?;
    assert_ne!(one, replacement);
    assert!(one.read(&first).is_err());
    assert_eq!(two.read(&first)?.value, 2);
    Ok(())
}

#[test]
fn failed_cleanup_retains_the_plugin_for_retry() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let log = Rc::new(RefCell::new(Vec::new()));
    let plugin = ecs.add_plugin(Managed {
        fail_cleanup: true,
        log: log.clone(),
        ..Managed::default()
    })?;
    assert!(ecs.remove_plugin(plugin).is_err());
    assert_eq!(*log.borrow(), [("init", 0)]);
    plugin.read_mut(&mut ecs)?.fail_cleanup = false;
    ecs.remove_plugin(plugin)?;
    assert_eq!(*log.borrow(), [("init", 0), ("cleanup", 0), ("drop", 0)]);
    Ok(())
}

#[test]
fn deferred_cleanup_retries_before_despawning_the_owner() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let owner = ecs.world_mut().add_entity(Entity::new());
    let plugin = ecs.add_plugin(Managed {
        value: 0,
        log: Rc::default(),
        fail_cleanup: true,
    })?;
    let access = ecs.context().input(&()).access;
    access.remove_plugin(plugin)?;
    access.despawn_after_registrations(owner)?;

    assert!(ecs.flush().is_err());
    assert!(ecs.world().contains(owner));
    plugin.read_mut(&mut ecs)?.fail_cleanup = false;

    ecs.flush()?;
    assert!(plugin.read(&ecs).is_err());
    assert!(!ecs.world().contains(owner));
    Ok(())
}

#[test]
fn plugin_handles_do_not_keep_instances_alive_after_ecs_destruction() -> anyhow::Result<()> {
    let (_runtime, mut ecs) = support::ecs::<()>()?;
    let log = Rc::new(RefCell::new(Vec::new()));
    let plugin = ecs.add_plugin(Managed {
        log: log.clone(),
        ..Managed::default()
    })?;
    drop(ecs);
    assert_eq!(*log.borrow(), [("init", 0), ("drop", 0)]);
    let (_runtime2, other) = support::ecs::<()>()?;
    assert!(plugin.read(&other).is_err());
    Ok(())
}
