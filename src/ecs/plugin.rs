//! ECS-owned plugins registered through `ecs.add_plugin(plugin)`.
//! PluginContext is always the first hook argument after self, followed by deps.
//! Mount and unmount use the same dependency extraction as systems.
//! Registrations are deferred until the hook returns successfully.
//!
//! ```
//! use cxstd::ecs::{PluginContext, Ecs, IPlugin, Res, ResMut, resource, ISystem, SystemContext};
//!
//! #[resource]
//! struct Initial(u32);
//! #[resource]
//! struct Count(u32);
//! struct CounterPlugin;
//! struct CounterSystem;
//!
//! impl ISystem for CounterSystem {
//!     type Deps = ResMut<'static, Count>;
//!
//!     fn run(&mut self, _ctx: SystemContext, deps: ResMut<Count>) -> anyhow::Result<()> {
//!         let mut count = deps;
//!         count.0 += 1;
//!         Ok(())
//!     }
//! }
//!
//! impl IPlugin for CounterPlugin {
//!     type Deps = Res<'static, Initial>;
//!
//!     fn mount(&mut self, ctx: PluginContext, deps: Res<Initial>) -> anyhow::Result<()> {
//!         let initial = deps;
//!         ctx.add_resource(Count(initial.0));
//!         ctx.add_stage("update");
//!         ctx.add_system("update", CounterSystem)?;
//!         Ok(())
//!     }
//! }
//!
//! # fn main() -> anyhow::Result<()> {
//! let runtime = tokio::runtime::Runtime::new()?;
//! let _entered = runtime.enter();
//! let mut ecs = Ecs::new()?;
//! ecs.add_resource(Initial(2))?;
//! let plugin = ecs.add_plugin(CounterPlugin)?;
//! ecs.run_stage("update")?;
//! assert_eq!(ecs.resource::<Count>()?.0, 3);
//! ecs.remove_plugin(plugin)?;
//! # Ok(())
//! # }
//! ```

use std::{
    num::NonZeroU64,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::Ref;

use super::{IDependences, Ecs, PluginContext};

/// Groups mount and unmount hooks behind an ECS-owned instance.
pub trait IPlugin<C: 'static = ()>: 'static {
    type Deps: IDependences<C>;

    /// Defaults to the Rust type name, including its module path.
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }

    fn mount(
        &mut self,
        ctx: PluginContext<'_, C>,
        deps: <Self::Deps as IDependences<C>>::Item<'_>,
    ) -> anyhow::Result<()>;

    /// Release plugin-owned entities and handles. After successful unmount, the
    /// ECS removes the systems and barriers registered by `mount`.
    fn unmount(
        &mut self,
        _ctx: PluginContext<'_, C>,
        _deps: <Self::Deps as IDependences<C>>::Item<'_>,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

static NEXT_PLUGIN: AtomicU64 = AtomicU64::new(1);

/// Compatibility name for a typed plugin handle.
pub type PluginRef<P> = Ref<P>;

impl<P> Ref<P> {
    pub(super) fn reserve_plugin() -> Self {
        let id = NonZeroU64::new(NEXT_PLUGIN.fetch_add(1, Ordering::Relaxed))
            .expect("plugin ID space exhausted");
        Self::from_id(id)
    }

    pub(super) fn plugin_id(self) -> anyhow::Result<NonZeroU64> {
        self.id().ok_or_else(|| anyhow::anyhow!("plugin reference is null"))
    }

    /// Borrow an initialized plugin through its owning ECS.
    pub fn read<C: 'static>(self, ecs: &Ecs<C>) -> anyhow::Result<&P>
    where
        P: IPlugin<C>,
    {
        ecs.plugin(self)
    }

    /// Mutably borrow an initialized plugin through its owning ECS.
    pub fn read_mut<C: 'static>(self, ecs: &mut Ecs<C>) -> anyhow::Result<&mut P>
    where
        P: IPlugin<C>,
    {
        ecs.plugin_mut(self)
    }
}
