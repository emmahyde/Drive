use std::sync::Arc;

use futures::StreamExt as _;

use super::{ConvertToAPITypeError, RequestParams, ResponseStream};
use crate::ai::agent::redaction;
use crate::server::server_api::AIApiError;
use ai::local_backend::{LocalMultiAgentBackend, RequestParams as BackendRequestParams};

use super::convert_to::convert_input;

pub async fn generate_multi_agent_output_local(
    backend: Arc<LocalMultiAgentBackend>,
    mut params: RequestParams,
    cancellation_rx: futures::channel::oneshot::Receiver<()>,
) -> Result<ResponseStream, ConvertToAPITypeError> {
    use warp_multi_agent_api as api;

    if params.should_redact_secrets {
        redaction::redact_inputs(&mut params.input);
    }

    let input = convert_input(params.input)?;

    let request = api::Request {
        task_context: Some(api::request::TaskContext {
            tasks: params.tasks,
        }),
        input: Some(input),
        settings: Some(api::request::Settings {
            model_config: Some(api::request::settings::ModelConfig {
                base: params.model.into(),
                cli_agent: params.cli_agent_model.into(),
                computer_use_agent: params.computer_use_model.into(),
                base_model_context_window_limit: params.context_window_limit.unwrap_or(0),
                ..Default::default()
            }),
            api_keys: params.api_keys,
            custom_model_providers: params.custom_model_providers,
            // Wave-2.3: planning_enabled, mcp_context, autonomy_level, isolation_level, etc. deferred — stub backend ignores them.
            ..Default::default()
        }),
        ..Default::default()
    };

    let stream = backend
        .backend()
        .stream_request(BackendRequestParams { request })
        .await;

    let mapped = stream
        .map(|ev| ev.map_err(|e| Arc::new(AIApiError::Other(e))))
        .take_until(cancellation_rx);

    Ok(Box::pin(mapped))
}
