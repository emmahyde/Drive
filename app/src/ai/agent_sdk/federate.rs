use anyhow::Result;
use warp_cli::federate::FederateCommand;
use warp_cli::GlobalOptions;
use warpui::AppContext;

pub fn run(
    _ctx: &mut AppContext,
    _global_options: GlobalOptions,
    _command: FederateCommand,
) -> Result<()> {
    Err(anyhow::anyhow!(
        "Identity federation not supported in Drive"
    ))
}
