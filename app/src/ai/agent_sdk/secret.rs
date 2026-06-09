use anyhow::Result;
use warp_cli::secret::SecretCommand;
use warp_cli::GlobalOptions;
use warpui::AppContext;

pub fn run(
    _ctx: &mut AppContext,
    _global_options: GlobalOptions,
    _command: SecretCommand,
) -> Result<()> {
    Err(anyhow::anyhow!(
        "Managed secrets CLI not supported in Drive"
    ))
}
