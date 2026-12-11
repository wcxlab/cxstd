//! Call `ecs.add_plugin(View3dPlugin::default())` to register
//! the View3d render system.
use cxstd::ecs::{IPlugin, PluginContext, ISystem, SystemContext};

#[derive(Default)]
pub(super) struct View3dPlugin;

impl IPlugin for View3dPlugin {
    type Deps = ();

    fn mount(&mut self, ctx: PluginContext, _deps: ()) -> anyhow::Result<()> {
        ctx.add_system("render", BuildView3dSystem)?;
        Ok(())
    }
}

pub(crate) struct BuildView3dSystem;

impl ISystem for BuildView3dSystem {
    type Deps = ();

    fn run(&mut self, _ctx: SystemContext, _deps: ()) -> anyhow::Result<()> {
        Ok(())
    }
}
