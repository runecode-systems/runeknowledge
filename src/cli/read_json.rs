use runeknowledge::{Error, read};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::ExitCode;

pub(super) fn command(root: &Path, name: &OsStr) -> ExitCode {
    let result = name
        .to_str()
        .ok_or(Error::Invalid("expected a valid UTF-8 relative path"))
        .and_then(|path| read(root, name).map(|bytes| (path, bytes)));
    write_stdout(|stdout| write_response(stdout, result))
}

pub(super) fn write_stdout(
    response: impl FnOnce(&mut io::BufWriter<File>) -> io::Result<u8>,
) -> ExitCode {
    // Use the descriptor directly so a closed stdout is an output error.
    let output = io::stdout().as_fd().try_clone_to_owned().and_then(|fd| {
        let mut stdout = io::BufWriter::new(File::from(fd));
        let status = response(&mut stdout)?;
        stdout.flush()?;
        Ok(status)
    });
    match output {
        Ok(status) => ExitCode::from(status),
        Err(_) => {
            let _ = writeln!(io::stderr().lock(), "rkn: JSON response output failed");
            ExitCode::from(5)
        }
    }
}

fn write_response(out: &mut impl Write, result: Result<(&str, Vec<u8>), Error>) -> io::Result<u8> {
    match result {
        Ok((path, bytes)) => {
            let content = str::from_utf8(&bytes).expect("read returns validated UTF-8");
            out.write_all(br#"{"schema":1,"ok":true,"path":"#)?;
            write_string(out, path)?;
            out.write_all(br#","content":"#)?;
            write_string(out, content)?;
            out.write_all(b"}\n")?;
            Ok(0)
        }
        Err(error) => {
            let (code, status) = filesystem_error(error);
            writeln!(
                out,
                r#"{{"schema":1,"ok":false,"error":{{"code":"{code}"}}}}"#
            )?;
            Ok(status)
        }
    }
}

pub(super) fn filesystem_error(error: Error) -> (&'static str, u8) {
    match error {
        Error::Invalid(_) => ("invalid_input", 2),
        Error::Busy => ("unavailable", 3),
        Error::Stale => ("stale", 4),
        Error::Io(cause)
            if matches!(
                cause.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            ("unavailable", 5)
        }
        _ => ("io_error", 5),
    }
}

pub(super) fn write_string(out: &mut impl Write, value: &str) -> io::Result<()> {
    out.write_all(b"\"")?;
    let mut start = 0;
    // Only ASCII bytes need escaping, so each split preserves UTF-8.
    for (index, byte) in value.bytes().enumerate() {
        let escape = match byte {
            b'"' => b"\\\"".as_slice(),
            b'\\' => b"\\\\",
            0..=31 => {
                out.write_all(&value.as_bytes()[start..index])?;
                write!(out, "\\u{byte:04x}")?;
                start = index + 1;
                continue;
            }
            _ => continue,
        };
        out.write_all(&value.as_bytes()[start..index])?;
        out.write_all(escape)?;
        start = index + 1;
    }
    out.write_all(&value.as_bytes()[start..])?;
    out.write_all(b"\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_every_c0_control_and_preserves_unicode() {
        let input: String = ('\0'..='\u{1f}').chain("\"\\雪🪶".chars()).collect();
        let mut out = Vec::new();
        write_string(&mut out, &input).unwrap();
        assert_eq!(
            str::from_utf8(&out).unwrap(),
            concat!(
                r#""\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007"#,
                r#"\u0008\u0009\u000a\u000b\u000c\u000d\u000e\u000f"#,
                r#"\u0010\u0011\u0012\u0013\u0014\u0015\u0016\u0017"#,
                r#"\u0018\u0019\u001a\u001b\u001c\u001d\u001e\u001f\"\\雪🪶""#
            )
        );
    }

    #[test]
    fn stale_and_io_errors_use_fixed_codes() {
        for (error, status, code) in [
            (Error::Stale, 4, "stale"),
            (Error::Io(io::Error::other("private detail")), 5, "io_error"),
        ] {
            let mut out = Vec::new();
            assert_eq!(write_response(&mut out, Err(error)).unwrap(), status);
            assert_eq!(
                str::from_utf8(&out).unwrap(),
                format!("{{\"schema\":1,\"ok\":false,\"error\":{{\"code\":\"{code}\"}}}}\n")
            );
        }
    }
}
