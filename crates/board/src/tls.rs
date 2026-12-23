//! What a failed read or write of a TLS connection means for the client. ESP-TLS tells it with a
//! negative number of mbedTLS. The client needs three things told apart: a wait that ran out,
//! which is never the end of the stream, a clean end, and a failure.

use std::io;

pub const WANT_READ: i32 = -0x6900;
pub const WANT_WRITE: i32 = -0x6880;
pub const TIMEOUT: i32 = -0x6800;
pub const PEER_CLOSE_NOTIFY: i32 = -0x7880;
pub const CONN_EOF: i32 = -0x7280;
pub const CONN_RESET: i32 = -0x0050;

/// The error of a read, or `Ok(0)` for the end that the other side announced.
pub fn read_error(code: i32) -> io::Result<usize> {
    match code {
        WANT_READ | WANT_WRITE | TIMEOUT => Err(io::ErrorKind::TimedOut.into()),
        PEER_CLOSE_NOTIFY => Ok(0),
        CONN_EOF => Err(io::ErrorKind::UnexpectedEof.into()),
        CONN_RESET => Err(io::ErrorKind::ConnectionReset.into()),
        other => Err(io::Error::other(format!("tls read failed ({other})"))),
    }
}

/// The error of a write.
pub fn write_error(code: i32) -> io::Error {
    match code {
        WANT_READ | WANT_WRITE | TIMEOUT => io::ErrorKind::TimedOut.into(),
        PEER_CLOSE_NOTIFY | CONN_EOF => io::ErrorKind::BrokenPipe.into(),
        CONN_RESET => io::ErrorKind::ConnectionReset.into(),
        other => io::Error::other(format!("tls write failed ({other})")),
    }
}

/// The error of a connect that failed at `stage`, with the code of ESP-IDF.
pub fn connect_error(stage: &str, code: i32) -> io::Error {
    io::Error::other(format!("tls {stage} failed ({code})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_that_ran_out_is_a_timeout_and_never_an_end() {
        for code in [WANT_READ, WANT_WRITE, TIMEOUT] {
            let error = read_error(code).expect_err("not an end");
            assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{code}");
            assert_eq!(write_error(code).kind(), io::ErrorKind::TimedOut, "{code}");
        }
    }

    #[test]
    fn only_a_close_notify_is_a_clean_end_of_a_read() {
        assert_eq!(read_error(PEER_CLOSE_NOTIFY).expect("end"), 0);
        assert_eq!(
            read_error(CONN_EOF).expect_err("cut").kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(
            read_error(CONN_RESET).expect_err("reset").kind(),
            io::ErrorKind::ConnectionReset
        );
        assert_eq!(
            write_error(PEER_CLOSE_NOTIFY).kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn another_failure_names_the_code_and_nothing_else() {
        let read = read_error(-1).expect_err("failure");
        assert_eq!(read.to_string(), "tls read failed (-1)");
        assert_eq!(write_error(-2).to_string(), "tls write failed (-2)");
        assert_eq!(
            connect_error("handshake", -3).to_string(),
            "tls handshake failed (-3)"
        );
    }
}
