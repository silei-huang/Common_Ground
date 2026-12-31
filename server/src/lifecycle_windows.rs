//! Windows half of the cross-process data-directory lifecycle gate.
use crate::platform_private::{lifecycle_gate, LifecycleGate};
use std::{io, path::Path};

pub(crate) fn shared_for_ledger(path: &Path) -> io::Result<Vec<LifecycleGate>> {
    let root = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing ledger parent"))?;
    let mut roots = vec![root.to_path_buf()];
    if root.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "server" | "controller" | "web"
        )
    }) {
        if let Some(parent) = root.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    roots.sort();
    roots.dedup();
    roots.iter().map(|root| lifecycle_gate(root)).collect()
}
