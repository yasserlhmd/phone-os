//! Checking the current PIN with PAM, as the lock screen does (pam_unix
//! through `/etc/pam.d/phoneos-pin`), and looking up the caller's name.
//! We never read or store the PIN ourselves.
//!
//! The C interface needs unsafe; it is kept to this one small file.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_void, CStr, CString};
use std::ptr;

use pam_sys::{
    raw, PamConversation, PamHandle, PamMessage, PamMessageStyle, PamResponse, PamReturnCode,
};

/// The PAM service file in /etc/pam.d.
pub const SERVICE: &str = "phoneos-pin";

/// The account name for a uid.
pub fn user_name(uid: u32) -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: getpwuid_r writes into `pw` and `buf`, both owned here and
    // big enough (it reports ERANGE otherwise); we copy the name out
    // before they are dropped.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut out: *mut libc::passwd = ptr::null_mut();
        let rc = libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out);
        if rc != 0 || out.is_null() || pw.pw_name.is_null() {
            return None;
        }
        Some(CStr::from_ptr(pw.pw_name).to_string_lossy().into_owned())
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
    fn looks_up_names() {
        assert_eq!(user_name(0).as_deref(), Some("root"));
        assert_eq!(user_name(4_000_000_000), None);
    }
}
