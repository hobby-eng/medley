//! Privilege removal before entering the ordinary desktop startup path.
#![allow(unsafe_code, reason = "Single-threaded libc identity setup")]
use std::{
    ffi::{CStr, CString, OsString},
    io,
    os::unix::ffi::OsStrExt,
};

pub(super) struct Account {
    pub uid: u32,
    pub gid: u32,
    pub name: OsString,
    pub home: OsString,
}

pub(super) fn caller(method: &str) -> Result<Account, String> {
    // SAFETY: scalar identity queries.
    let (uid, euid) = unsafe { (libc::getuid(), libc::geteuid()) };
    let wanted = match method {
        "inherited" if uid != 0 && uid == euid => uid,
        "pkexec" | "sudo" if uid == 0 && euid == 0 => {
            let key = if method == "pkexec" {
                "PKEXEC_UID"
            } else {
                "SUDO_UID"
            };
            let text = std::env::var(key).map_err(|_| "Missing authenticated caller.")?;
            text.parse::<u32>()
                .map_err(|_| "Invalid authenticated caller.")?
        }
        _ => return Err("Memory bootstrap requires a normal user or system authorization.".into()),
    };
    if wanted == 0 {
        return Err("A root GUI is not permitted.".into());
    }
    let mut storage = vec![0_u8; 65536];
    let mut result = std::ptr::null_mut();
    let mut record = std::mem::MaybeUninit::<libc::passwd>::uninit();
    // SAFETY: buffers are live and sized; result is checked before reading the initialized record.
    let rc = unsafe {
        libc::getpwuid_r(
            wanted,
            record.as_mut_ptr(),
            storage.as_mut_ptr().cast(),
            storage.len(),
            &mut result,
        )
    };
    if rc != 0 || result.is_null() {
        return Err("Cannot resolve the authenticated account.".into());
    }
    // SAFETY: getpwuid_r succeeded and returned a non-null result.
    let record = unsafe { record.assume_init() };
    if record.pw_uid != wanted
        || record.pw_gid == 0
        || record.pw_name.is_null()
        || record.pw_dir.is_null()
    {
        return Err("Invalid desktop account.".into());
    }
    // SAFETY: successful getpwuid_r returned NUL-terminated strings backed by storage.
    let name = unsafe { CStr::from_ptr(record.pw_name) }.to_bytes();
    // SAFETY: same live passwd storage as name above.
    let home = unsafe { CStr::from_ptr(record.pw_dir) }.to_bytes();
    Ok(Account {
        uid: wanted,
        gid: record.pw_gid,
        name: std::ffi::OsStr::from_bytes(name).to_owned(),
        home: std::ffi::OsStr::from_bytes(home).to_owned(),
    })
}

pub(super) fn disable_dumps() -> Result<(), String> {
    let limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: live read-only limit and scalar prctl arguments.
    if unsafe {
        libc::setrlimit(libc::RLIMIT_CORE, &limit) != 0
            || libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) != 0
    } {
        return Err(io::Error::last_os_error().to_string());
    }
    Ok(())
}

pub(super) fn drop_to(account: &Account) -> Result<(), String> {
    let name = CString::new(account.name.as_bytes()).map_err(|_| "Invalid account name.")?;
    // SAFETY: single-threaded startup; name is NUL-terminated, IDs came from passwd.
    let failed = unsafe {
        libc::prctl(libc::PR_SET_KEEPCAPS, 0, 0, 0, 0) != 0
            || libc::prctl(
                libc::PR_CAP_AMBIENT,
                libc::PR_CAP_AMBIENT_CLEAR_ALL,
                0,
                0,
                0,
            ) != 0
            || libc::initgroups(name.as_ptr(), account.gid) != 0
            || libc::setresgid(account.gid, account.gid, account.gid) != 0
            || libc::setresuid(account.uid, account.uid, account.uid) != 0
    };
    if failed {
        return Err(format!(
            "Cannot drop administrative privileges: {}",
            io::Error::last_os_error()
        ));
    }
    clear_capabilities()?;
    verify(account)?;
    // SAFETY: attempting to regain uid 0 must fail after all saved IDs and capabilities are gone.
    if unsafe { libc::setuid(0) } == 0 {
        return Err("Privilege removal was not permanent.".into());
    }
    disable_dumps()
}

pub(super) fn verify(account: &Account) -> Result<(), String> {
    let (mut r, mut e, mut s) = (0, 0, 0);
    let (mut gr, mut ge, mut gs) = (0, 0, 0);
    // SAFETY: all output pointers are live and disjoint.
    let failed = unsafe {
        libc::getresuid(&mut r, &mut e, &mut s) != 0
            || libc::getresgid(&mut gr, &mut ge, &mut gs) != 0
    };
    if failed || [r, e, s] != [account.uid; 3] || [gr, ge, gs] != [account.gid; 3] {
        return Err("Ordinary-user credentials did not read back.".into());
    }
    let status = std::fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
    for key in ["CapInh:", "CapPrm:", "CapEff:", "CapAmb:"] {
        if status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|v| u64::from_str_radix(v.trim(), 16).ok())
            != Some(0)
        {
            return Err("Unexpected capabilities remain; refusing to start the desktop.".into());
        }
    }
    Ok(())
}

/// Dropping uid clears permitted/effective capabilities, but preserves inheritable ones.
/// Clear all three sets explicitly before checking the unprivileged desktop boundary.
pub(super) fn clear_capabilities() -> Result<(), String> {
    #[repr(C)]
    struct Header {
        version: u32,
        pid: i32,
    }
    #[repr(C)]
    struct Data {
        effective: u32,
        permitted: u32,
        inheritable: u32,
    }
    let header = Header {
        version: 0x2008_0522,
        pid: 0,
    };
    let data = [
        Data {
            effective: 0,
            permitted: 0,
            inheritable: 0,
        },
        Data {
            effective: 0,
            permitted: 0,
            inheritable: 0,
        },
    ];
    // SAFETY: Linux capability ABI v3 uses one header and two live data words.
    // pid 0 changes only the calling thread; this path runs before threads start.
    if unsafe { libc::syscall(libc::SYS_capset, &header, data.as_ptr()) } != 0 {
        return Err(format!(
            "Cannot clear inherited capabilities: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}
