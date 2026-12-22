#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use crate::transport::UnixStream;

const READ: usize = 256 * 1024;
const MAX_FDS: usize = 16;

pub(crate) struct FdLines {
    stream: UnixStream,
    buf: Vec<u8>,
    start: usize,
    scanned: usize,
    base: u64,
    fds: VecDeque<(std::ops::Range<u64>, Vec<OwnedFd>)>,
}

impl FdLines {
    pub(crate) fn new(stream: UnixStream) -> Self {
        Self { stream, buf: Vec::new(), start: 0, scanned: 0, base: 0, fds: VecDeque::new() }
    }

    pub(crate) fn read_line(&mut self, line: &mut String) -> io::Result<(usize, u64)> {
        loop {
            if let Some(i) = memchr::memchr(b'\n', &self.buf[self.scanned..]) {
                let end = self.scanned + i + 1;
                return self.take(line, end);
            }
            self.scanned = self.buf.len();
            if self.start > 0 {
                self.buf.drain(..self.start);
                self.base += self.start as u64;
                self.scanned -= self.start;
                self.start = 0;
            }
            if self.recv()? == 0 {
                let end = self.buf.len();
                return self.take(line, end);
            }
        }
    }

    pub(crate) fn take_fds(&mut self, at: u64) -> Vec<OwnedFd> {
        match self.fds.iter().position(|(range, _)| range.contains(&at)) {
            Some(i) => self.fds.remove(i).map(|(_, fds)| fds).unwrap_or_default(),
            None => Vec::new(),
        }
    }

    fn take(&mut self, line: &mut String, end: usize) -> io::Result<(usize, u64)> {
        let at = self.base + self.start as u64;
        while self.fds.front().is_some_and(|(range, _)| range.end <= at) {
            self.fds.pop_front();
        }
        let bytes = &self.buf[self.start..end];
        line.push_str(std::str::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?);
        let n = end - self.start;
        self.start = end;
        self.scanned = end;
        Ok((n, at))
    }

    fn recv(&mut self) -> io::Result<usize> {
        self.buf.reserve(READ);
        let len = self.buf.len();
        let at = self.base + len as u64;
        let spare = self.buf.capacity() - len;
        let mut iov = libc::iovec { iov_base: unsafe { self.buf.as_mut_ptr().add(len) }.cast(), iov_len: spare };
        let space = unsafe { libc::CMSG_SPACE((MAX_FDS * size_of::<i32>()) as u32) } as usize;
        let mut control = vec![0u64; space.div_ceil(8)];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = space as _;
        let n = loop {
            let n = unsafe { libc::recvmsg(self.stream.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC) };
            if n >= 0 {
                break n as usize;
            }
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        };
        unsafe { self.buf.set_len(len + n) };
        let mut fds = Vec::new();
        unsafe {
            let mut header = libc::CMSG_FIRSTHDR(&msg);
            while !header.is_null() {
                if (*header).cmsg_level == libc::SOL_SOCKET && (*header).cmsg_type == libc::SCM_RIGHTS {
                    let data = libc::CMSG_DATA(header).cast::<i32>();
                    let count = ((*header).cmsg_len as usize).saturating_sub(libc::CMSG_LEN(0) as usize) / size_of::<i32>();
                    for i in 0..count {
                        fds.push(OwnedFd::from_raw_fd(data.add(i).read_unaligned()));
                    }
                }
                header = libc::CMSG_NXTHDR(&msg, header);
            }
        }
        if !fds.is_empty() {
            self.fds.push_back((at..at + n as u64, fds));
        }
        if msg.msg_flags & libc::MSG_CTRUNC != 0 {
            eprintln!("browser: the engine sent more descriptors than one read takes; some were lost");
        }
        Ok(n)
    }
}