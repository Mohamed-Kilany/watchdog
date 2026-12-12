//! Analyzer trait and registry.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::context::RunContext;
use crate::error::Result;
use crate::inputs::AnalyzerInput;
use crate::report::{AnalyzerOutcome, InputKind};

/// One pluggable analyzer.
///
/// Implementations are stateless: every run receives its input, validated
/// parameters, cancellation/progress context, and returns an [`AnalyzerOutcome`].
pub trait Analyzer: Send + Sync {
    /// Stable kebab-case identifier (never reused for a different meaning).
    fn id(&self) -> &'static str;

    /// Human and LLM-consumable description of what the analyzer detects.
    fn description(&self) -> &'static str;

    /// Input kinds the analyzer accepts. [`InputKind::Any`] accepts everything.
    fn inputs(&self) -> &'static [InputKind];

    /// JSON Schema for the analyzer's parameter object.
    fn params_schema(&self) -> Value;

    /// Default parameter object (merged under caller-supplied values).
    fn default_params(&self) -> Value {
        Value::Object(Map::new())
    }

    /// Analyzer crate version recorded in reports.
    fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    /// Run the analyzer. Implementations must check
    /// [`RunContext::is_cancelled`] between work units and return
    /// [`crate::AnalyzerError::Cancelled`] promptly.
    fn run(
        &self,
        input: &AnalyzerInput,
        params: &Value,
        ctx: &RunContext,
    ) -> Result<AnalyzerOutcome>;
}

/// Serialized description of a registered analyzer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzerInfo {
    /// Stable analyzer id.
    pub id: String,
    /// Analyzer crate version.
    pub version: String,
    /// Description.
    pub description: String,
    /// Accepted input kinds.
    pub inputs: Vec<InputKind>,
    /// Parameter JSON Schema.
    pub params_schema: Value,
    /// Default parameters.
    pub default_params: Value,
}

impl AnalyzerInfo {
    /// True when this analyzer accepts `kind`.
    #[must_use]
    pub fn accepts(&self, kind: InputKind) -> bool {
        kinds_accept(&self.inputs, kind)
    }
}

/// Whether an input-kind list accepts a concrete input kind.
#[must_use]
pub fn kinds_accept(kinds: &[InputKind], kind: InputKind) -> bool {
    kinds.contains(&InputKind::Any) || kinds.contains(&kind)
}

/// Registry of available analyzers, keyed by id.
#[derive(Default)]
pub struct Registry {
    analyzers: BTreeMap<&'static str, Box<dyn Analyzer>>,
}

impl Registry {
    /// Empty registry.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Registry with every built-in analyzer compiled into this crate.
    ///
    /// `stream_info` starts with the `PATH` `ffprobe`; the host replaces it
    /// with the bundled binary via
    /// [`crate::builtin::StreamInfo::with_ffprobe`].
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut registry = Self::empty();
        registry.register(crate::builtin::FileChecksum);
        registry.register(crate::builtin::StreamInfo::new());
        registry
    }

    /// Register (or replace) an analyzer.
    pub fn register<A: Analyzer + 'static>(&mut self, analyzer: A) {
        self.analyzers.insert(analyzer.id(), Box::new(analyzer));
    }

    /// Look up an analyzer by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&dyn Analyzer> {
        self.analyzers.get(id).map(Box::as_ref)
    }

    /// Ids of registered analyzers, sorted.
    #[must_use]
    pub fn ids(&self) -> Vec<&'static str> {
        self.analyzers.keys().copied().collect()
    }

    /// Whether the registry is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.analyzers.is_empty()
    }

    /// Serialized descriptions of every analyzer.
    #[must_use]
    pub fn list(&self) -> Vec<AnalyzerInfo> {
        self.analyzers
            .values()
            .map(|analyzer| AnalyzerInfo {
                id: analyzer.id().to_string(),
                version: analyzer.version().to_string(),
                description: analyzer.description().to_string(),
                inputs: analyzer.inputs().to_vec(),
                params_schema: analyzer.params_schema(),
                default_params: analyzer.default_params(),
            })
            .collect()
    }

    /// Every analyzer that accepts `kind`, in id order.
    #[must_use]
    pub fn accepting(&self, kind: InputKind) -> Vec<&dyn Analyzer> {
        self.analyzers
            .values()
            .filter(|analyzer| kinds_accept(analyzer.inputs(), kind))
            .map(Box::as_ref)
            .collect()
    }

    /// Number of registered analyzers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.analyzers.len()
    }
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("ids", &self.ids())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_registered() {
        let registry = Registry::with_builtins();
        assert!(registry.get("file_checksum").is_some());
        assert!(registry.get("stream_info").is_some());
        assert!(registry.get("nope").is_none());
        assert_eq!(registry.list()[0].id, "file_checksum");
        assert_eq!(registry.list()[1].id, "stream_info");
    }

    #[test]
    fn accepting_filters_by_kind() {
        let registry = Registry::with_builtins();
        assert_eq!(registry.accepting(InputKind::Video).len(), 2);
        assert_eq!(registry.accepting(InputKind::Audio).len(), 2);
        assert_eq!(registry.accepting(InputKind::Any).len(), 1);
        // file_checksum accepts anything, including images.
        assert_eq!(registry.accepting(InputKind::Image).len(), 1);
    }

    #[test]
    fn kinds_accept_handles_wildcards() {
        assert!(kinds_accept(&[InputKind::Video], InputKind::Video));
        assert!(!kinds_accept(&[InputKind::Video], InputKind::Image));
        assert!(kinds_accept(&[InputKind::Any], InputKind::Audio));
        assert!(!kinds_accept(&[InputKind::Video], InputKind::Any));
    }
}
