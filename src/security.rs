//! Admission to the desktop's secret entry fields.

#[cfg(target_os = "linux")]
#[path = "security/linux.rs"]
mod linux;

#[path = "security/memory.rs"]
pub(crate) mod memory;

/// Confirms the guarantees required before the window handles a secret.
pub fn enter() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::enter()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("Secret entry requires a verified Linux desktop in this prototype.".into())
    }
}

/// Allocate secret storage and verify its page guarantees before any input is copied.
pub fn buffer(capacity: usize) -> Result<secret_protection_core::Secret, String> {
    let value = secret_protection_core::Secret::locked(capacity).map_err(|e| e.to_string())?;
    if !value.is_out_of_dumps() || !value.is_out_of_children() {
        return Err("The secret buffer lacks required dump or child-process protection.".into());
    }
    Ok(value)
}

/// Requirements for the host transport and Core's protected stacks.
pub const GUARANTEES: &[secret_protection_core::Guarantee] = &[
    secret_protection_core::Guarantee::Locked,
    secret_protection_core::Guarantee::OutOfDumps,
    secret_protection_core::Guarantee::OutOfChildren,
];
