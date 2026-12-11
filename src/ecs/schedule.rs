use anyhow::Context as _;
use std::num::NonZeroU64;

use super::{EcsContext, IIntoSystem, World, system::SystemRunner};

enum Step<C> {
    System(SystemRunner<C>),
    ApplyDeferred,
}

/// Ordered systems and explicit command barriers for an application-owned host.
/// `Schedule<C>` retains systems across runs; `C` defaults to unit for ECS-only use.
pub struct Schedule<C = ()> {
    steps: Vec<(Option<NonZeroU64>, Step<C>)>,
}

impl<C> Default for Schedule<C> {
    fn default() -> Self {
        Self { steps: Vec::new() }
    }
}

impl<C: 'static> Schedule<C> {
    pub(super) fn add_registered_system(
        &mut self,
        system: SystemRunner<C>,
        owner: Option<NonZeroU64>,
    ) {
        self.steps.push((owner, Step::System(system)));
    }

    pub fn add_system<M>(&mut self, system: impl IIntoSystem<C, M>) -> &mut Self {
        self.add_registered_system(system.into_system(), None);
        self
    }

    /// Insert a command barrier at this position. There is no implicit final flush.
    pub fn add_apply_deferred(&mut self) -> &mut Self {
        self.add_registered_barrier(None);
        self
    }

    pub(super) fn add_registered_barrier(&mut self, owner: Option<NonZeroU64>) {
        self.steps.push((owner, Step::ApplyDeferred));
    }

    pub(super) fn remove_plugin_steps(&mut self, owner: NonZeroU64) {
        self.steps
            .retain(|(step_owner, _)| *step_owner != Some(owner));
    }

    /// Run in registration order, stopping at the first error without rollback.
    pub fn run(
        &mut self,
        world: &mut World,
        context: &mut C,
        access: EcsContext<'_, C>,
    ) -> anyhow::Result<()> {
        for (_, step) in &mut self.steps {
            match step {
                Step::System(system) => {
                    let name = system.name().to_owned();
                    system
                        .run(world, context, access)
                        .with_context(|| format!("system {name} failed"))?;
                }
                Step::ApplyDeferred => {
                    access
                        .commands
                        .apply(world, context, access)
                        .context("command barrier failed")?;
                }
            }
        }
        Ok(())
    }
}
