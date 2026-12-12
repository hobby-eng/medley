//! Single-threaded bootstrap probe for a disposable Linux container only.
//! Run with --internal-memory-bootstrap and an authenticated synthetic account.
#[allow(
    dead_code,
    reason = "The probe reuses the production startup module only"
)]
#[path = "../../stegocode/src/security/memory.rs"]
mod memory;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if memory::dispatch()? {
        return Ok(());
    }
    let status = std::fs::read_to_string("/proc/self/status")?;
    for key in ["Uid:", "Gid:"] {
        let values = status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .ok_or("Missing identity")?;
        if !values.split_whitespace().all(|id| id == "1000") {
            return Err("Unexpected test identity".into());
        }
    }
    for key in ["CapInh:", "CapPrm:", "CapEff:", "CapAmb:"] {
        let value = status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .ok_or("Missing capabilities")?;
        if u64::from_str_radix(value.trim(), 16)? != 0 {
            return Err("Capabilities survived exec".into());
        }
    }
    memory::check_work(128 * 1024)?;
    let secret = secret_protection_core::Secret::locked(16 * 1024 * 1024)?;
    if !secret.is_locked() {
        return Err("The test allocation was not locked".into());
    }
    println!(
        "Fresh exec: uid/gid 1000; all capability sets zero; 16 MiB SPC allocation locked. {}",
        memory::limits_text()
    );
    Ok(())
}
