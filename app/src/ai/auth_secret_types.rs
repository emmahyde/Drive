use anyhow::{anyhow, Result};
use warp_cli::agent::Harness;

pub struct AuthSecretTypeField {
    pub label: &'static str,
    pub placeholder: Option<&'static str>,
    pub optional: bool,
    pub sensitive: bool,
}

pub struct AuthSecretTypeInfo {
    pub display_name: &'static str,
    pub fields: &'static [AuthSecretTypeField],
    pub learn_more_url: &'static str,
}

pub fn auth_secret_types_for_harness(_harness: Harness) -> &'static [AuthSecretTypeInfo] {
    &[]
}

pub fn learn_more_url_for_harness(_harness: Harness) -> &'static str {
    "https://github.com/warpdotdev/drive"
}

pub fn build_managed_secret_value(
    _info: &AuthSecretTypeInfo,
    _field_values: &[String],
) -> Result<String> {
    Err(anyhow!("Managed secrets not supported in Drive"))
}
