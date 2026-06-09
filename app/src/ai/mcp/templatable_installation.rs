use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use handlebars::{get_arguments, render_template};
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};
use siphasher::sip::SipHasher;
use uuid::Uuid;

use crate::ai::mcp::{TemplatableMCPServer, TemplateVariable};

lazy_static! {
    static ref HASHER: SipHasher = SipHasher::new_with_keys(0, 0);
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum VariableType {
    Text,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VariableValue {
    pub variable_type: VariableType,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TemplatableMCPServerInstallation {
    uuid: Uuid,
    templatable_mcp_server: TemplatableMCPServer,
    variable_values: HashMap<String, VariableValue>,
}

impl TemplatableMCPServerInstallation {
    pub fn new(
        uuid: Uuid,
        templatable_mcp_server: TemplatableMCPServer,
        variable_values: HashMap<String, VariableValue>,
    ) -> TemplatableMCPServerInstallation {
        TemplatableMCPServerInstallation {
            uuid,
            templatable_mcp_server,
            variable_values,
        }
    }

    /// Returns a consistent hash for the installation based on the MCP server's name, JsonTemplate, and variable values.
    /// Returns None if the variable values cannot be serialized.
    pub fn hash(&self) -> Option<u64> {
        let mut hasher = *HASHER;

        let name = self.templatable_mcp_server.name.as_str();
        let template_json = self.templatable_mcp_server.template.json.as_str();

        // Converts the variable values to a sorted BTreeMap for consistent hashing
        let variable_values: BTreeMap<String, String> = self
            .variable_values
            .iter()
            .map(|(key, value)| (key.clone(), value.value.clone()))
            .collect();
        let variable_values_json = match serde_json::to_string(&variable_values) {
            Ok(json) => json,
            Err(err) => {
                log::error!("Failed to serialize variable values for hashing: {err}");
                return None;
            }
        };

        // Hashes the name, template JSON, and variable values
        (name, template_json, variable_values_json).hash(&mut hasher);

        Some(hasher.finish())
    }

    pub fn uuid(&self) -> Uuid {
        self.uuid
    }

    pub fn templatable_mcp_server(&self) -> &TemplatableMCPServer {
        &self.templatable_mcp_server
    }

    pub fn template_uuid(&self) -> Uuid {
        self.templatable_mcp_server.uuid
    }

    pub fn template_json(&self) -> &str {
        &self.templatable_mcp_server.template.json
    }

    pub fn template_variables(&self) -> &Vec<TemplateVariable> {
        &self.templatable_mcp_server.template.variables
    }

    pub fn variable_values(&self) -> &HashMap<String, VariableValue> {
        &self.variable_values
    }

    /// Apply Warp-managed secrets to the installation's variable values.
    ///
    /// Precedence for each template variable:
    /// 1. Explicit reference: if the current value contains `{{secret_name}}`
    ///    placeholders, they are rendered against the secrets map. Any other
    pub fn apply_secrets(&mut self, secrets: &HashMap<String, String>) {
        for variable in self.templatable_mcp_server.template.variables.iter() {
            let has_explicit_refs = self
                .variable_values
                .get(&variable.key)
                .is_some_and(|v| !get_arguments(&v.value).is_empty());

            if has_explicit_refs {
                let rendered =
                    render_template(&self.variable_values[&variable.key].value, secrets);
                self.variable_values.insert(
                    variable.key.clone(),
                    VariableValue {
                        variable_type: VariableType::Text,
                        value: rendered,
                    },
                );
            } else if let Some(value) = secrets.get(&variable.key) {
                self.variable_values.insert(
                    variable.key.clone(),
                    VariableValue {
                        variable_type: VariableType::Text,
                        value: value.clone(),
                    },
                );
            }
        }
    }

    pub fn gallery_uuid(&self) -> Option<Uuid> {
        self.templatable_mcp_server
            .gallery_data
            .as_ref()
            .map(|g| g.gallery_item_id)
    }

    pub fn gallery_version(&self) -> Option<i32> {
        self.templatable_mcp_server
            .gallery_data
            .as_ref()
            .map(|g| g.version)
    }
}
