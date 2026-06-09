use std::sync::Arc;

pub struct LocalAIClient {
    // Prevents direct struct-literal construction; all callers must go through `new()`.
    _private: (),
}

impl LocalAIClient {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { _private: () })
    }
}

impl Default for LocalAIClient {
    fn default() -> Self {
        Self { _private: () }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_returns_arc() {
        let client = LocalAIClient::new();
        assert_eq!(Arc::strong_count(&client), 1);
    }

    #[test]
    fn default_constructs_without_panic() {
        let _ = LocalAIClient::default();
    }
}
