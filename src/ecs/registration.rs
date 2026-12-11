//! Owner-thread registration changes applied after borrowed plugin or system parameters drop.

use std::{cell::RefCell, collections::VecDeque, num::NonZeroU64, rc::Rc};

use crate::Ref;

use super::{Ecs, EntityId, IPlugin, Resources, system::SystemRunner};

pub(crate) trait InstallPlugin<C> {
    fn install(self: Box<Self>, ecs: &mut Ecs<C>, host: &mut C) -> anyhow::Result<()>
    where
        C: 'static;
}

impl<C: 'static, P: IPlugin<C>> InstallPlugin<C> for (Ref<P>, P) {
    fn install(self: Box<Self>, ecs: &mut Ecs<C>, host: &mut C) -> anyhow::Result<()> {
        let (handle, plugin) = *self;
        ecs.install_plugin(handle, plugin, host)
    }
}

pub(crate) trait RemovePlugin<C> {
    fn remove(&self, ecs: &mut Ecs<C>, host: &mut C) -> anyhow::Result<()>
    where
        C: 'static;
}

impl<C: 'static, P: IPlugin<C>> RemovePlugin<C> for Ref<P> {
    fn remove(&self, ecs: &mut Ecs<C>, host: &mut C) -> anyhow::Result<()> {
        ecs.remove_plugin_if_present(*self, host)
    }
}

pub(crate) enum Registration<C> {
    Resource(Box<dyn FnOnce(&Resources) -> anyhow::Result<()>>),
    System(String, SystemRunner<C>),
    Stage(String),
    ApplyDeferred(String),
    Plugin(Box<dyn InstallPlugin<C>>),
    RemovePlugin(Box<dyn RemovePlugin<C>>),
    Despawn(EntityId),
}

pub(crate) struct Registrations<C> {
    pending: Rc<RefCell<VecDeque<Registration<C>>>>,
}

impl<C> Default for Registrations<C> {
    fn default() -> Self {
        Self {
            pending: Rc::default(),
        }
    }
}

impl<C> Clone for Registrations<C> {
    fn clone(&self) -> Self {
        Self {
            pending: self.pending.clone(),
        }
    }
}

impl<C: 'static> Registrations<C> {
    pub(super) fn add_plugin<P: IPlugin<C>>(&self, plugin: P) -> Ref<P> {
        let handle = Ref::reserve_plugin();
        self.push(Registration::Plugin(Box::new((handle, plugin))));
        handle
    }

    pub(crate) fn push(&self, registration: Registration<C>) {
        self.pending.borrow_mut().push_back(registration);
    }

    pub(super) fn append(&self, registrations: Self) {
        self.pending
            .borrow_mut()
            .append(&mut registrations.pending.borrow_mut());
    }

    pub(crate) fn contains_stage(&self, stage: &str) -> bool {
        self.pending
            .borrow()
            .iter()
            .any(|entry| matches!(entry, Registration::Stage(name) if name == stage))
    }

    pub(crate) fn apply(&self, ecs: &mut Ecs<C>, host: &mut C) -> anyhow::Result<()> {
        self.apply_owned(ecs, host, None)
    }

    pub(super) fn apply_owned(
        &self,
        ecs: &mut Ecs<C>,
        host: &mut C,
        owner: Option<NonZeroU64>,
    ) -> anyhow::Result<()> {
        let mut batch = std::mem::take(&mut *self.pending.borrow_mut());
        while let Some(registration) = batch.pop_front() {
            let result = match registration {
                Registration::Resource(add) => add(ecs.resources()),
                Registration::System(stage, system) => {
                    ecs.add_registered_system(stage, system, owner)
                }
                Registration::Stage(stage) => {
                    ecs.add_stage(stage);
                    Ok(())
                }
                Registration::ApplyDeferred(stage) => ecs.add_registered_barrier(stage, owner),
                Registration::Plugin(install) => install.install(ecs, host),
                Registration::RemovePlugin(remove) => {
                    let result = remove.remove(ecs, host);
                    if result.is_err() {
                        batch.push_front(Registration::RemovePlugin(remove));
                    }
                    result
                }
                Registration::Despawn(entity) => {
                    ecs.event_dispatcher().remove_key(&entity);
                    ecs.world_mut().despawn(entity);
                    Ok(())
                }
            };
            if let Err(error) = result {
                batch.append(&mut self.pending.borrow_mut());
                *self.pending.borrow_mut() = batch;
                return Err(error);
            }
        }
        Ok(())
    }

    pub(crate) fn clear(&self) {
        self.pending.borrow_mut().clear();
    }
}
