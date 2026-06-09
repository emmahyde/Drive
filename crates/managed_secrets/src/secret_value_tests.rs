use crate::secret_value::ManagedSecretValue;

#[test]
fn test_serialize_raw_value() {
    let secret = ManagedSecretValue::RawValue {
        value: "secret".to_string().into(),
    };
    let serialized = serde_json::to_string(&secret).expect("failed to serialize");
    assert_eq!(serialized, "{\"kind\":\"RawValue\",\"value\":\"secret\"}");
}

#[test]
fn test_debug_representation_no_secrets() {
    let secret = ManagedSecretValue::RawValue {
        value: "secret".to_string().into(),
    };
    let debug_representation = format!("{:?}", secret);
    assert!(
        !debug_representation.contains("secret"),
        "debug representation contains secret value: {debug_representation}"
    );
}

#[test]
fn test_serialize_anthropic_api_key() {
    let secret = ManagedSecretValue::AnthropicApiKey {
        api_key: "sk-ant-test-key".to_string().into(),
    };
    let serialized = serde_json::to_string(&secret).expect("failed to serialize");
    assert_eq!(
        serialized,
        "{\"kind\":\"AnthropicApiKey\",\"api_key\":\"sk-ant-test-key\"}"
    );
}

#[test]
fn test_debug_representation_no_secrets_anthropic_api_key() {
    let secret = ManagedSecretValue::AnthropicApiKey {
        api_key: "sk-ant-secret-key".to_string().into(),
    };
    let debug_representation = format!("{:?}", secret);
    assert!(
        !debug_representation.contains("sk-ant-secret-key"),
        "debug representation contains secret value: {debug_representation}"
    );
}

#[test]
fn test_serialize_anthropic_bedrock_api_key() {
    let secret = ManagedSecretValue::AnthropicBedrockApiKey {
        aws_bearer_token_bedrock: "test-token".to_string().into(),
        aws_region: "us-east-1".to_string().into(),
    };
    let serialized = serde_json::to_string(&secret).expect("failed to serialize");
    assert_eq!(
        serialized,
        "{\"kind\":\"AnthropicBedrockApiKey\",\"aws_bearer_token_bedrock\":\"test-token\",\"aws_region\":\"us-east-1\"}"
    );
}

#[test]
fn test_serialize_anthropic_bedrock_access_key() {
    let secret = ManagedSecretValue::AnthropicBedrockAccessKey {
        aws_access_key_id: "AKIAIOSFODNN7EXAMPLE".to_string().into(),
        aws_secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_string().into(),
        aws_session_token: Some("FwoGZXIvYXdzEBY".to_string().into()),
        aws_region: "us-east-1".to_string().into(),
    };
    let serialized = serde_json::to_string(&secret).expect("failed to serialize");
    assert_eq!(
        serialized,
        "{\"kind\":\"AnthropicBedrockAccessKey\",\"aws_access_key_id\":\"AKIAIOSFODNN7EXAMPLE\",\"aws_secret_access_key\":\"wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY\",\"aws_session_token\":\"FwoGZXIvYXdzEBY\",\"aws_region\":\"us-east-1\"}"
    );
}

#[test]
fn test_serialize_anthropic_bedrock_access_key_without_session_token() {
    let secret = ManagedSecretValue::AnthropicBedrockAccessKey {
        aws_access_key_id: "AKIAIOSFODNN7EXAMPLE".to_string().into(),
        aws_secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_string().into(),
        aws_session_token: None,
        aws_region: "us-east-1".to_string().into(),
    };
    let serialized = serde_json::to_string(&secret).expect("failed to serialize");
    assert_eq!(
        serialized,
        "{\"kind\":\"AnthropicBedrockAccessKey\",\"aws_access_key_id\":\"AKIAIOSFODNN7EXAMPLE\",\"aws_secret_access_key\":\"wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY\",\"aws_region\":\"us-east-1\"}"
    );
    assert!(
        !serialized.contains("aws_session_token"),
        "aws_session_token must not appear in serialized JSON when None: {serialized}"
    );
}

#[test]
fn test_anthropic_bedrock_access_key_constructor_optional_session_token() {
    let with_token = ManagedSecretValue::anthropic_bedrock_access_key(
        "AKID",
        "secret",
        Some("token".to_string()),
        "us-east-1",
    );
    match &with_token {
        ManagedSecretValue::AnthropicBedrockAccessKey {
            aws_session_token, ..
        } => assert_eq!(aws_session_token.as_ref().map(|s| s.as_str()), Some("token")),
        _ => panic!("unexpected variant"),
    }

    let without_token =
        ManagedSecretValue::anthropic_bedrock_access_key("AKID", "secret", None, "us-east-1");
    match &without_token {
        ManagedSecretValue::AnthropicBedrockAccessKey {
            aws_session_token, ..
        } => assert!(aws_session_token.is_none()),
        _ => panic!("unexpected variant"),
    }
}

#[test]
fn test_debug_representation_no_secrets_anthropic_bedrock_access_key() {
    let secret = ManagedSecretValue::AnthropicBedrockAccessKey {
        aws_access_key_id: "AKIAIOSFODNN7EXAMPLE".to_string().into(),
        aws_secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_string().into(),
        aws_session_token: Some("FwoGZXIvYXdzEBY".to_string().into()),
        aws_region: "us-west-2".to_string().into(),
    };
    let debug_representation = format!("{:?}", secret);
    assert!(
        !debug_representation.contains("AKIAIOSFODNN7EXAMPLE"),
        "debug representation contains aws_access_key_id: {debug_representation}"
    );
    assert!(
        !debug_representation.contains("wJalrXUtnFEMI"),
        "debug representation contains aws_secret_access_key: {debug_representation}"
    );
    assert!(
        !debug_representation.contains("FwoGZXIvYXdzEBY"),
        "debug representation contains aws_session_token: {debug_representation}"
    );
    assert!(
        !debug_representation.contains("us-west-2"),
        "debug representation contains aws_region: {debug_representation}"
    );
}

#[test]
fn test_debug_representation_no_secrets_anthropic_bedrock_api_key() {
    let secret = ManagedSecretValue::AnthropicBedrockApiKey {
        aws_bearer_token_bedrock: "secret-token".to_string().into(),
        aws_region: "us-west-2".to_string().into(),
    };
    let debug_representation = format!("{:?}", secret);
    assert!(
        !debug_representation.contains("secret-token"),
        "debug representation contains secret value: {debug_representation}"
    );
    assert!(
        !debug_representation.contains("us-west-2"),
        "debug representation contains aws_region: {debug_representation}"
    );
}

/// Regression test: OpenaiApiKey without base_url must round-trip as OpenaiApiKey,
/// not be silently deserialized as AnthropicApiKey (which was the bug with
/// #[serde(untagged)] before we added #[serde(tag = "kind")]).
#[test]
fn openai_key_without_base_url_roundtrips_as_openai_not_anthropic() {
    let original = ManagedSecretValue::openai_api_key("sk-openai-secret", None);
    let json = serde_json::to_string(&original).expect("serialize");

    // The discriminant must appear in the wire format.
    assert!(
        json.contains("\"kind\":\"OpenaiApiKey\""),
        "missing kind discriminant in: {json}"
    );

    let roundtripped: ManagedSecretValue = serde_json::from_str(&json).expect("deserialize");
    assert!(
        matches!(roundtripped, ManagedSecretValue::OpenaiApiKey { .. }),
        "round-trip produced wrong variant; expected OpenaiApiKey"
    );
}

/// Regression test: AnthropicApiKey must also deserialize correctly with the tag.
#[test]
fn anthropic_api_key_roundtrips_correctly() {
    let original = ManagedSecretValue::anthropic_api_key("sk-ant-key");
    let json = serde_json::to_string(&original).expect("serialize");
    assert!(json.contains("\"kind\":\"AnthropicApiKey\""));

    let roundtripped: ManagedSecretValue = serde_json::from_str(&json).expect("deserialize");
    assert!(matches!(
        roundtripped,
        ManagedSecretValue::AnthropicApiKey { .. }
    ));
}
