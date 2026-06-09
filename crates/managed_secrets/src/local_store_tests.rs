use std::collections::HashMap;

use crate::local_store::{LocalSecretsStore, StoreError};
use crate::secret_value::ManagedSecretValue;

fn temp_store() -> (tempfile::TempDir, LocalSecretsStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("secrets.enc");
    let key = LocalSecretsStore::generate_key();
    let store = LocalSecretsStore::open(path, key).expect("open");
    (dir, store)
}

#[test]
fn empty_store_lists_no_secrets() {
    let (_dir, store) = temp_store();
    let secrets = store.list().expect("list");
    assert!(secrets.is_empty());
}

#[test]
fn insert_and_retrieve_roundtrip() {
    let (_dir, mut store) = temp_store();
    store
        .insert(
            "MY_KEY".to_string(),
            ManagedSecretValue::raw_value("super_secret"),
            None,
        )
        .expect("insert");

    let entry = store.get("MY_KEY").expect("get").expect("entry present");
    match &entry.value {
        ManagedSecretValue::RawValue { value } => assert_eq!(value.as_str(), "super_secret"),
        other => panic!("unexpected variant: {other:?}"),
    }
}

#[test]
fn insert_persists_across_reopen() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("secrets.enc");
    let key = LocalSecretsStore::generate_key();

    {
        let mut store = LocalSecretsStore::open(path.clone(), key).expect("open");
        store
            .insert(
                "API_KEY".to_string(),
                ManagedSecretValue::anthropic_api_key("sk-ant-test"),
                Some("my anthropic key".to_string()),
            )
            .expect("insert");
    }

    let store2 = LocalSecretsStore::open(path, key).expect("reopen");
    let entry = store2.get("API_KEY").expect("get").expect("present");
    match &entry.value {
        ManagedSecretValue::AnthropicApiKey { api_key } => {
            assert_eq!(api_key.as_str(), "sk-ant-test")
        }
        other => panic!("unexpected variant: {other:?}"),
    }
    assert_eq!(entry.description.as_deref(), Some("my anthropic key"));
}

#[test]
fn remove_deletes_entry() {
    let (_dir, mut store) = temp_store();
    store
        .insert(
            "TO_DELETE".to_string(),
            ManagedSecretValue::raw_value("value"),
            None,
        )
        .expect("insert");

    store.remove("TO_DELETE").expect("remove");
    assert!(store.get("TO_DELETE").expect("get").is_none());
}

#[test]
fn update_replaces_value() {
    let (_dir, mut store) = temp_store();
    store
        .insert(
            "KEY".to_string(),
            ManagedSecretValue::raw_value("old"),
            None,
        )
        .expect("insert");

    store
        .update(
            "KEY",
            Some(ManagedSecretValue::raw_value("new")),
            Some("updated description".to_string()),
        )
        .expect("update");

    let entry = store.get("KEY").expect("get").expect("present");
    match &entry.value {
        ManagedSecretValue::RawValue { value } => assert_eq!(value.as_str(), "new"),
        other => panic!("unexpected variant: {other:?}"),
    }
    assert_eq!(entry.description.as_deref(), Some("updated description"));
}

#[test]
fn update_description_only_preserves_value() {
    let (_dir, mut store) = temp_store();
    store
        .insert(
            "KEY".to_string(),
            ManagedSecretValue::raw_value("unchanged"),
            None,
        )
        .expect("insert");

    store
        .update("KEY", None, Some("new desc".to_string()))
        .expect("update");

    let entry = store.get("KEY").expect("get").expect("present");
    match &entry.value {
        ManagedSecretValue::RawValue { value } => assert_eq!(value.as_str(), "unchanged"),
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn wrong_key_fails_to_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("secrets.enc");
    let key1 = LocalSecretsStore::generate_key();
    let key2 = LocalSecretsStore::generate_key();

    {
        let mut store = LocalSecretsStore::open(path.clone(), key1).expect("open");
        store
            .insert("K".to_string(), ManagedSecretValue::raw_value("v"), None)
            .expect("insert");
    }

    let result = LocalSecretsStore::open(path, key2);
    assert!(
        matches!(result, Err(StoreError::Decrypt(_))),
        "expected decrypt error, got: {result:?}"
    );
}

#[test]
fn list_returns_all_entries() {
    let (_dir, mut store) = temp_store();
    store
        .insert("A".to_string(), ManagedSecretValue::raw_value("1"), None)
        .expect("insert A");
    store
        .insert("B".to_string(), ManagedSecretValue::raw_value("2"), None)
        .expect("insert B");

    let names: Vec<String> = store.list().expect("list");
    let mut names_sorted = names.clone();
    names_sorted.sort();
    assert_eq!(names_sorted, vec!["A", "B"]);
}

#[test]
fn local_secrets_client_roundtrip() {
    use crate::local_client::LocalSecretsClient;

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("client_secrets.enc");
    let key = LocalSecretsStore::generate_key();
    let client = LocalSecretsClient::new(path, key).expect("client");

    client
        .insert(
            "OPENAI_KEY".to_string(),
            ManagedSecretValue::openai_api_key("sk-test", None),
            None,
        )
        .expect("insert");

    let secrets: HashMap<String, ManagedSecretValue> = client.get_all().expect("get_all");
    assert!(secrets.contains_key("OPENAI_KEY"));
}

#[cfg(unix)]
#[test]
fn store_file_has_mode_0600_after_flush() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("secrets.enc");
    let key = LocalSecretsStore::generate_key();
    let mut store = LocalSecretsStore::open(path.clone(), key).expect("open");
    store
        .insert("K".to_string(), ManagedSecretValue::raw_value("v"), None)
        .expect("insert triggers flush");

    let mode = std::fs::metadata(&path)
        .expect("metadata")
        .permissions()
        .mode();
    // Mask off file-type bits; only permission bits matter.
    assert_eq!(
        mode & 0o777,
        0o600,
        "store file must be owner-read/write only (got {mode:#o})"
    );
}

/// Verify that the on-disk store file does not contain the plaintext secret value.
/// This is the correctness side of the Zeroizing<Vec<u8>> fix: if `flush()` wrote
/// plaintext instead of ciphertext, the secret would appear verbatim in the file.
#[test]
fn flush_does_not_write_plaintext_to_disk() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("secrets.enc");
    let key = LocalSecretsStore::generate_key();
    let secret = "s3cr3t-value-must-not-appear-on-disk";

    let mut store = LocalSecretsStore::open(path.clone(), key).expect("open");
    store
        .insert(
            "SENTINEL".to_string(),
            ManagedSecretValue::raw_value(secret),
            None,
        )
        .expect("insert");

    let raw = std::fs::read(&path).expect("read file");
    // The file is AES-256-GCM ciphertext; the secret plaintext must not appear.
    assert!(
        !raw.windows(secret.len()).any(|w| w == secret.as_bytes()),
        "plaintext secret found in encrypted store file — flush() is not encrypting correctly"
    );
}
