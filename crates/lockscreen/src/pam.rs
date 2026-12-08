//! Checking the PIN with PAM, the system's login checker: the PIN is the
//! phone user's password, checked by the same rules as a login (pam_unix
//! through `/etc/pam.d/phoneos-lock`). We never read or store it ourselves.
//!
//! The C interface needs unsafe; it is kept to this one small file.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_void, CStr, CString};
use std::ptr;

use pam_sys::{
    raw, PamConversation, PamHandle, PamMessage, PamMessageStyle, PamResponse, PamReturnCode,
};

/// The PAM service file in /etc/pam.d.
pub const SERVICE: &str = "phoneos-lock";

/// Name of the user running this program.
pub fn current_user() -> Option<String> {
    // SAFETY: getpwuid returns a pointer into static storage (or null);
    // we copy the name out at once. This process is single-threaded here.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_name.is_null() {
            return None;
        }
        Some(CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned())
    }
}

/// True when `secret` is the password of `user` according to PAM `service`.
pub fn check(service: &str, user: &str, secret: &str) -> bool {
    let (Ok(service), Ok(user), Ok(secret)) = (
        CString::new(service),
        CString::new(user),
        CString::new(secret),
    ) else {
        return false;
    };
    let conv = PamConversation {
        conv: Some(converse),
        data_ptr: secret.as_ptr() as *mut c_void,
    };
    let mut handle: *const PamHandle = ptr::null();
    // SAFETY: all pointers are valid C strings / structs that outlive the
    // PAM transaction, which ends with pam_end below.
    unsafe {
        let rc = raw::pam_start(service.as_ptr(), user.as_ptr(), &conv, &mut handle);
        if rc != PamReturnCode::SUCCESS as c_int || handle.is_null() {
            return false;
        }
        let h = handle as *mut PamHandle;
        let mut rc = raw::pam_authenticate(h, 0);
        if rc == PamReturnCode::SUCCESS as c_int {
            rc = raw::pam_acct_mgmt(h, 0);
        }
        raw::pam_end(h, rc);
        rc == PamReturnCode::SUCCESS as c_int
    }
}

/// PAM asks questions; answer every hidden prompt with the PIN.
extern "C" fn converse(
    num_msg: c_int,
    msg: *mut *mut PamMessage,
    resp: *mut *mut PamResponse,
    data: *mut c_void,
) -> c_int {
    if num_msg <= 0 || msg.is_null() || resp.is_null() || data.is_null() {
        return PamReturnCode::CONV_ERR as c_int;
    }
    let n = num_msg as usize;
    // SAFETY: PAM gives `num_msg` messages and frees the replies with
    // free(), so they are allocated with calloc/strdup. `data` is the PIN
    // C string from `check`, alive for the whole transaction.
    unsafe {
        let replies = libc::calloc(n, std::mem::size_of::<PamResponse>()) as *mut PamResponse;
        if replies.is_null() {
            return PamReturnCode::BUF_ERR as c_int;
        }
        for i in 0..n {
            // Linux-PAM passes an array of pointers to messages.
            let m = *msg.add(i);
            if m.is_null() {
                continue;
            }
            let r = &mut *replies.add(i);
            if (*m).msg_style == PamMessageStyle::PROMPT_ECHO_OFF as c_int {
                r.resp = libc::strdup(data as *const libc::c_char);
            }
        }
        *resp = replies;
    }
    PamReturnCode::SUCCESS as c_int
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_service_or_user_is_refused() {
        // No such PAM service file: PAM falls back to "other" (deny on
        // most systems) or fails; either way not accepted.
        assert!(!check(
            "phoneos-no-such-service",
            "no-such-user-xyz",
            "1234"
        ));
    }

    #[test]
    fn nul_in_input_is_refused() {
        assert!(!check(SERVICE, "user", "12\u{0}34"));
    }

    #[test]
    fn knows_who_runs_it() {
        assert!(current_user().is_some_and(|u| !u.is_empty()));
    }
}
