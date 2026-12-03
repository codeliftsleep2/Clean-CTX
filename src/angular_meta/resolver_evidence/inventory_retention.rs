//! Separate discovery ownership, validation scratch and rendered scope capacity.
use super::inventory::Inventory;
use crate::ir::source_observations::{
    bounded,
    request_budget::{Cost, Request, Stop},
};
use crate::ir::typescript_resolution::Witness;
use std::path::Path;

#[derive(Default, serde::Serialize)]
pub(super) struct Accounting {
    pub host_live_bytes: u64,
    pub proof_bytes: u64,
    pub validation_lookup_bytes: u64,
    pub dto_bytes: u64,
    pub predecessor_dto_estimate: u64,
    pub witness_count: usize,
    pub directory_entry_paths: usize,
    pub directory_entries_enumerated: usize,
    pub eligible_sources_discovered: u64,
}

/// Two scope arrays (enumerated and unexamined) can contain each discovered path.
/// Per occurrence: owned JSON string + growing vector slot, escaped encoding and
/// a counting/serialization scratch copy. Six bytes bound JSON escaping per UTF-8
/// byte; 256 covers Value/vector/allocator headers and the excluded object/reason.
/// No directory witness entry list is rendered into either scope array.
fn dto_path_cost(path: &Path) -> Result<u64, Stop> {
    let bytes = path.to_str().ok_or(Stop::RetainedBytes)?.len() as u64;
    let occurrence = bytes
        .checked_mul(2 + 6 + 6)
        .and_then(|n| n.checked_add(256))
        .ok_or(Stop::RetainedBytes)?;
    occurrence.checked_mul(2).ok_or(Stop::RetainedBytes)
}
impl Inventory {
    pub(super) fn reserve_dto_path(&mut self, request: &Request, path: &Path) -> Result<(), Stop> {
        let bytes = dto_path_cost(path)?;
        let permit = request.reserve_nested(
            Cost {
                retained_bytes: bytes,
                ..Cost::default()
            },
            true,
        )?;
        self.accounting.dto_bytes = self
            .accounting
            .dto_bytes
            .checked_add(bytes)
            .ok_or(Stop::RetainedBytes)?;
        self.dto_reservations.push(permit);
        Ok(())
    }
    pub(super) fn finalize_proof(&mut self, request: &Request, proof: Vec<Witness>) {
        self.accounting.host_live_bytes =
            self._reservations.iter().map(|p| p.reserved_bytes()).sum();
        self.accounting.witness_count = proof.len();
        self.accounting.directory_entry_paths = proof
            .iter()
            .map(|w| match w {
                Witness::Directory { entries, .. } => entries.len(),
                _ => 0,
            })
            .sum();
        let result = (|| {
            let bytes = bounded::proof_cost(&proof)?;
            self.accounting.predecessor_dto_estimate =
                bytes.checked_mul(16).ok_or(Stop::RetainedBytes)?;
            // The host-to-owned proof envelope and Boundary::seen's witness clone
            // are simultaneously live. Neither is a DTO or a wire representation.
            let owned = request.reserve_nested(
                Cost {
                    retained_bytes: bytes,
                    ..Cost::default()
                },
                true,
            )?;
            let lookup = request.reserve_nested(
                Cost {
                    retained_bytes: bytes,
                    ..Cost::default()
                },
                true,
            )?;
            self.accounting.proof_bytes = bytes;
            self.accounting.validation_lookup_bytes = bytes;
            self._reservations.extend([owned, lookup]);
            Ok::<_, Stop>(())
        })();
        match result {
            Ok(()) => {
                self.witnesses = proof;
                self.proof_ready = true;
            }
            Err(stop) => {
                // Drop the unfinalized proof, not the independently metered paths.
                // A completed walk is not a validated current inventory.
                self.omissions
                    .push(format!("inventory proof finalization: {stop:?}"));
            }
        }
    }
}
