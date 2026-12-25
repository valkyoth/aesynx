use std::env;
use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

use trace_decode::decode_serial_trace;

const MAX_TRACE_LOG_BYTES: u64 = 16 * 1024 * 1024;

fn read_bounded(reader: impl Read) -> io::Result<String> {
    // A live serial log can grow after the metadata check.
    let mut bytes = Vec::new();
    reader
        .take(MAX_TRACE_LOG_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_TRACE_LOG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "trace exceeds 16 MiB",
        ));
    }
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn read_log(file: File) -> io::Result<String> {
    if file.metadata()?.len() > MAX_TRACE_LOG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "trace exceeds 16 MiB",
        ));
    }
    read_bounded(file)
}

fn main() -> ExitCode {
    let mut args = env::args();
    let _program = args.next();
    let Some(path) = args.next() else {
        print_help();
        return ExitCode::from(2);
    };

    if path == "--help" || path == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    if args.next().is_some() {
        eprintln!("trace-decode: expected exactly one serial log path");
        return ExitCode::from(2);
    }

    let input = match File::open(&path).and_then(read_log) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("trace-decode: failed to read {path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let export = match decode_serial_trace(&input) {
        Ok(export) => export,
        Err(error) => {
            eprintln!("trace-decode: failed to decode trace: {error:?}");
            return ExitCode::FAILURE;
        }
    };

    for line in export.into_lines() {
        println!("{line}");
    }

    ExitCode::SUCCESS
}

fn print_help() {
    println!("usage: trace-decode <serial-log>");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_exact_log_limit() -> io::Result<()> {
        let log = read_bounded(io::repeat(b'a').take(MAX_TRACE_LOG_BYTES))?;
        assert_eq!(log.len() as u64, MAX_TRACE_LOG_BYTES);
        Ok(())
    }

    #[test]
    fn stops_after_one_excess_byte_without_waiting_for_eof() {
        let mut reader = io::repeat(b'x').take(MAX_TRACE_LOG_BYTES + 10);
        assert_eq!(
            read_bounded(&mut reader).map_err(|e| e.kind()),
            Err(io::ErrorKind::InvalidData),
        );
        assert_eq!(reader.limit(), 9);
    }

    #[test]
    fn invalid_utf8_is_not_a_partial_trace() {
        assert_eq!(
            read_bounded(&b"log\n\xff"[..]).map_err(|e| e.kind()),
            Err(io::ErrorKind::InvalidData)
        );
    }
}
