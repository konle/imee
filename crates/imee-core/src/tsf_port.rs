//! Frozen, minimal in-process document port for the TSF adapter.
//!
//! This is intentionally a tiny fixed binary ABI, not the evolving commit
//! router. TSF owns a document and can only expose three primitives: report
//! availability, apply one addressed plain-text edit, and return the real
//! completion through an opaque ticket. Routing, retries, leases, model/AI
//! behavior and higher protocols stay outside the DLL.

pub const PORT_CLASS: &str = "ImeeTsfDocumentPort.v1";
pub const PORT_MAGIC: usize = 0x494D_4431; // "IMD1"
pub const PORT_ABI_VERSION: u16 = 1;
pub const MAX_PORT_TEXT_BYTES: usize = 1024 * 1024;

pub const CAP_REGISTERED: u32 = 1 << 0;
pub const CAP_INSERT: u32 = 1 << 1;
pub const CAP_REPLACE_SELECTION: u32 = 1 << 2;
pub const CAP_DEFERRED_COMPLETION: u32 = 1 << 3;

pub const OP_PROBE: u8 = 1;
pub const OP_APPLY: u8 = 2;
pub const OP_COMPLETE: u8 = 3;

pub const INTENT_INSERT: u8 = 1;
pub const INTENT_REPLACE_SELECTION: u8 = 2;

pub const STATUS_APPLIED: u8 = 1;
pub const STATUS_PENDING: u8 = 2;
pub const STATUS_NOT_FOCUSED: u8 = 3;
pub const STATUS_TARGET_CHANGED: u8 = 4;
pub const STATUS_UNSUPPORTED_INTENT: u8 = 5;
pub const STATUS_REJECTED: u8 = 6;
pub const STATUS_BUSY: u8 = 7;
pub const STATUS_INVALID_REQUEST: u8 = 8;

const APPLY_HEADER: usize = 40;
const COMPLETION_LEN: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApplyRequest<'a> {
    pub ticket: u64,
    pub target_hwnd: u64,
    pub target_pid: u32,
    pub intent: u8,
    pub ack_hwnd: u64,
    pub text: &'a str,
}

pub fn encode_probe() -> [u8; 1] {
    [OP_PROBE]
}

/// Layout (little endian): op u8, intent u8, abi u16, text_len u32,
/// ticket u64, target_hwnd u64, target_pid u32, reserved u32, ack_hwnd u64,
/// followed by UTF-8 text.
pub fn encode_apply(
    ticket: u64,
    target_hwnd: u64,
    target_pid: u32,
    intent: u8,
    ack_hwnd: u64,
    text: &str,
) -> Result<Vec<u8>, &'static str> {
    if text.is_empty() || text.len() > MAX_PORT_TEXT_BYTES {
        return Err("invalid text length");
    }
    if !matches!(intent, INTENT_INSERT | INTENT_REPLACE_SELECTION) {
        return Err("invalid intent");
    }
    let mut out = Vec::with_capacity(APPLY_HEADER + text.len());
    out.push(OP_APPLY);
    out.push(intent);
    out.extend_from_slice(&PORT_ABI_VERSION.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&ticket.to_le_bytes());
    out.extend_from_slice(&target_hwnd.to_le_bytes());
    out.extend_from_slice(&target_pid.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&ack_hwnd.to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    Ok(out)
}

pub fn decode_apply(bytes: &[u8]) -> Result<ApplyRequest<'_>, &'static str> {
    if bytes.len() < APPLY_HEADER || bytes[0] != OP_APPLY {
        return Err("invalid apply header");
    }
    let intent = bytes[1];
    if u16::from_le_bytes([bytes[2], bytes[3]]) != PORT_ABI_VERSION {
        return Err("unsupported port abi");
    }
    let text_len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    if text_len == 0 || text_len > MAX_PORT_TEXT_BYTES || bytes.len() != APPLY_HEADER + text_len {
        return Err("invalid apply length");
    }
    if !matches!(intent, INTENT_INSERT | INTENT_REPLACE_SELECTION) {
        return Err("invalid intent");
    }
    let read_u64 =
        |offset: usize| u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap());
    let text = std::str::from_utf8(&bytes[APPLY_HEADER..]).map_err(|_| "text is not utf8")?;
    Ok(ApplyRequest {
        ticket: read_u64(8),
        target_hwnd: read_u64(16),
        target_pid: u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        intent,
        ack_hwnd: read_u64(32),
        text,
    })
}

pub fn encode_completion(ticket: u64, status: u8) -> [u8; COMPLETION_LEN] {
    let mut out = [0u8; COMPLETION_LEN];
    out[0] = OP_COMPLETE;
    out[1..9].copy_from_slice(&ticket.to_le_bytes());
    out[9] = status;
    out
}

pub fn decode_completion(bytes: &[u8]) -> Option<(u64, u8)> {
    if bytes.len() != COMPLETION_LEN || bytes[0] != OP_COMPLETE {
        return None;
    }
    let ticket = u64::from_le_bytes(bytes[1..9].try_into().ok()?);
    let status = bytes[9];
    matches!(status, STATUS_APPLIED | STATUS_REJECTED).then_some((ticket, status))
}

#[cfg(windows)]
mod windows_transport {
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA,
    };

    pub fn send_raw(hwnd: usize, bytes: &[u8], timeout_ms: u32) -> Option<usize> {
        if hwnd == 0 || bytes.is_empty() || bytes.len() > APPLY_HEADER + MAX_PORT_TEXT_BYTES {
            return None;
        }
        let cds = COPYDATASTRUCT {
            dwData: PORT_MAGIC,
            cbData: bytes.len() as u32,
            lpData: bytes.as_ptr() as *mut c_void,
        };
        let mut result = 0usize;
        let ok = unsafe {
            SendMessageTimeoutW(
                HWND(hwnd as *mut c_void),
                WM_COPYDATA,
                WPARAM(hwnd),
                LPARAM((&cds as *const COPYDATASTRUCT) as isize),
                SMTO_ABORTIFHUNG,
                timeout_ms,
                Some(&mut result),
            )
        };
        (ok.0 != 0).then_some(result)
    }

    /// Completion is intentionally one-way and bounded: the edit session must
    /// never block on the producer while the document thread is inside COM.
    pub fn send_completion(ack_hwnd: usize, ticket: u64, status: u8) -> bool {
        if ack_hwnd == 0 {
            return false;
        }
        let bytes = encode_completion(ticket, status);
        let cds = COPYDATASTRUCT {
            dwData: PORT_MAGIC,
            cbData: bytes.len() as u32,
            lpData: bytes.as_ptr() as *mut c_void,
        };
        let mut result = 0usize;
        let ok = unsafe {
            SendMessageTimeoutW(
                HWND(ack_hwnd as *mut c_void),
                WM_COPYDATA,
                WPARAM(0),
                LPARAM((&cds as *const COPYDATASTRUCT) as isize),
                SMTO_ABORTIFHUNG,
                300,
                Some(&mut result),
            )
        };
        ok.0 != 0 && result != 0
    }

    pub fn pack_probe(caps: u32) -> usize {
        let owner = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        ((u64::from(owner) << 32) | u64::from(caps)) as usize
    }
}

#[cfg(windows)]
pub use windows_transport::{pack_probe, send_completion, send_raw};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_round_trips_unicode_and_ticket() {
        let bytes = encode_apply(
            0x1122334455667788,
            0x1234,
            77,
            INTENT_REPLACE_SELECTION,
            0x5678,
            "最终文字\n第二行",
        )
        .unwrap();
        let parsed = decode_apply(&bytes).unwrap();
        assert_eq!(parsed.ticket, 0x1122334455667788);
        assert_eq!(parsed.target_hwnd, 0x1234);
        assert_eq!(parsed.target_pid, 77);
        assert_eq!(parsed.intent, INTENT_REPLACE_SELECTION);
        assert_eq!(parsed.ack_hwnd, 0x5678);
        assert_eq!(parsed.text, "最终文字\n第二行");
    }

    #[test]
    fn malformed_wrong_version_truncated_and_oversized_requests_are_rejected() {
        assert!(decode_apply(&[]).is_err());
        assert!(decode_apply(&[OP_PROBE]).is_err());
        assert!(encode_apply(1, 2, 3, INTENT_INSERT, 4, "").is_err());
        assert!(encode_apply(1, 2, 3, 99, 4, "x").is_err());
        assert!(
            encode_apply(
                1,
                2,
                3,
                INTENT_INSERT,
                4,
                &"x".repeat(MAX_PORT_TEXT_BYTES + 1)
            )
            .is_err()
        );
        let mut bytes = encode_apply(1, 2, 3, INTENT_INSERT, 4, "ok").unwrap();
        bytes[2] = 2;
        assert_eq!(decode_apply(&bytes), Err("unsupported port abi"));
        let mut bytes = encode_apply(1, 2, 3, INTENT_INSERT, 4, "ok").unwrap();
        bytes.pop();
        assert!(decode_apply(&bytes).is_err());
        let mut bytes = encode_apply(1, 2, 3, INTENT_INSERT, 4, "ok").unwrap();
        bytes[APPLY_HEADER] = 0xff;
        assert!(decode_apply(&bytes).is_err());
    }

    #[test]
    fn completion_is_opaque_ticket_and_terminal_status_only() {
        let bytes = encode_completion(55, STATUS_APPLIED);
        assert_eq!(decode_completion(&bytes), Some((55, STATUS_APPLIED)));
        assert_eq!(
            decode_completion(&encode_completion(56, STATUS_PENDING)),
            None
        );
        assert_eq!(decode_completion(&bytes[..9]), None);
    }
}
