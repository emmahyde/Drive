use warp_graphql::queries::get_user::UserOutput as GqlUserOutput;

use super::user::User;
use super::UserUid;
use crate::convert_to_server_experiment;
use crate::server::experiments::ServerExperiment;

/// Intermediate app model state converted from a user response returned by the auth client.
pub(crate) struct UserProperties {
    pub(crate) user: User,
    pub(crate) server_experiments: Vec<ServerExperiment>,
    pub(crate) llms: crate::ai::llms::ModelsByFeature,
}

impl From<GqlUserOutput> for UserProperties {
    fn from(user_output: GqlUserOutput) -> Self {
        let principal_type = warp_server_auth::user::PrincipalType::User;
        let user_properties = user_output.user;

        let is_on_work_domain = user_properties.is_on_work_domain;
        let is_onboarded = user_properties.is_onboarded;
        let global_skills = user_properties.global_skills;

        let linked_at = user_properties
            .anonymous_user_info
            .as_ref()
            .and_then(|info| info.linked_at);

        let user_profile = user_properties.profile;
        let local_id = UserUid::new(user_profile.uid.as_str());
        let needs_sso_link = user_profile.needs_sso_link;

        let server_experiments: Vec<ServerExperiment> = user_properties
            .experiments
            .and_then(|experiments| convert_to_server_experiment!(experiments))
            .unwrap_or_default();

        // Convert LLM model choices from the GraphQL response.
        let llms = user_properties.llms.try_into().unwrap_or_default();

        let metadata = warp_server_auth::user::UserMetadata {
            email: user_profile.email.unwrap_or_default(),
            display_name: user_profile.display_name,
            photo_url: user_profile.photo_url,
        };

        let user = User {
            is_onboarded,
            local_id,
            metadata,
            needs_sso_link,
            anonymous_user_type: None,
            is_on_work_domain,
            linked_at: linked_at
                .map(|ts| warp_server_auth::user::ServerTimestamp::new(ts.utc())),
            personal_object_limits: None,
            principal_type,
            global_skills,
        };

        UserProperties {
            user,
            server_experiments,
            llms,
        }
    }
}
