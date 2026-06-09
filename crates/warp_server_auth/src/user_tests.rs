use super::*;

#[test]
fn test_local_user_fields() {
    let user = User::local();
    assert_eq!(user.local_id.as_str(), LOCAL_USER_UID);
    assert_eq!(user.metadata.email, LOCAL_USER_EMAIL);
    assert!(user.is_onboarded);
    assert!(!user.needs_sso_link);
    assert!(user.anonymous_user_type.is_none());
    assert!(user.linked_at.is_none());
}

#[test]
fn test_local_user_is_not_anonymous() {
    assert!(!User::local().is_user_anonymous());
}

#[test]
fn test_user_global_skills_defaults_to_empty() {
    assert_eq!(User::test().global_skills, Vec::<String>::new());
}

#[test]
fn test_local_user_email_is_valid() {
    // LOCAL_USER_EMAIL must contain '@' and a dot; is_user_anonymous() relies on email being non-empty.
    let email = LOCAL_USER_EMAIL;
    assert!(email.contains('@'), "LOCAL_USER_EMAIL must contain '@'");
    assert!(email.contains('.'), "LOCAL_USER_EMAIL must contain '.'");
    assert!(!email.is_empty(), "LOCAL_USER_EMAIL must not be empty");
}
