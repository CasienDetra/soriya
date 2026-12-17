//! Minimal WinHTTP client: one HTTPS GET, into memory or straight to a file.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use super::wide;

type Handle = isize;

const ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const FLAG_SECURE: u32 = 0x0080_0000;
const HTTPS_PORT: u16 = 443;
const QUERY_STATUS_CODE: u32 = 19;
const QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connect: Handle,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        buffer_len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(request: Handle, available: *mut u32) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpSetTimeouts(
        session: Handle,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
}

fn split(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    Some(match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    })
}

/// GETs `url` and hands each body chunk to `sink`. Returns true on a complete
/// 200 response, or when the sink says to stop.
fn get(url: &str, mut sink: impl FnMut(&[u8]) -> bool) -> bool {
    let Some((host, path)) = split(url) else {
        return false;
    };
    let agent = wide("Soriya");
    let host = wide(host);
    let path = wide(path);
    let verb = wide("GET");
    let headers = wide("User-Agent: Soriya\r\nAccept: */*\r\n");
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session == 0 {
            return false;
        }
        WinHttpSetTimeouts(session, 5_000, 5_000, 5_000, 10_000);
        let connect = WinHttpConnect(session, host.as_ptr(), HTTPS_PORT, 0);
        let request = if connect == 0 {
            0
        } else {
            WinHttpOpenRequest(
                connect,
                verb.as_ptr(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                FLAG_SECURE,
            )
        };
        let mut ok = false;
        if request != 0
            && WinHttpSendRequest(
                request,
                headers.as_ptr(),
                u32::MAX,
                std::ptr::null(),
                0,
                0,
                0,
            ) != 0
            && WinHttpReceiveResponse(request, std::ptr::null_mut()) != 0
        {
            let mut status = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            let queried = WinHttpQueryHeaders(
                request,
                QUERY_STATUS_CODE | QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut size,
                std::ptr::null_mut(),
            ) != 0;
            if queried && status == 200 {
                ok = true;
                let mut buffer = vec![0u8; 16 * 1024];
                loop {
                    let mut available = 0u32;
                    if WinHttpQueryDataAvailable(request, &mut available) == 0 {
                        ok = false;
                        break;
                    }
                    // Zero bytes available means the body ended cleanly.
                    if available == 0 {
                        break;
                    }
                    let mut read = 0u32;
                    let want = available.min(buffer.len() as u32);
                    if WinHttpReadData(request, buffer.as_mut_ptr() as *mut c_void, want, &mut read)
                        == 0
                        || read == 0
                    {
                        ok = false;
                        break;
                    }
                    if !sink(&buffer[..read as usize]) {
                        ok = false;
                        break;
                    }
                }
            }
        }
        if request != 0 {
            WinHttpCloseHandle(request);
        }
        if connect != 0 {
            WinHttpCloseHandle(connect);
        }
        WinHttpCloseHandle(session);
        ok
    }
}

pub fn get_bytes(url: &str) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    get(url, |chunk| {
        body.extend_from_slice(chunk);
        true
    })
    .then_some(body)
}

/// Downloads `url` to `path`. A failed or partial download is removed.
pub fn download(url: &str, path: &Path) -> bool {
    let Ok(mut file) = File::create(path) else {
        return false;
    };
    let ok = get(url, |chunk| file.write_all(chunk).is_ok());
    drop(file);
    if !ok {
        let _ = std::fs::remove_file(path);
    }
    ok
}
