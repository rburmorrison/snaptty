use std::io::{self, Read};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;

use crate::cli::TimeoutSetting;

const READER_BUFFER_SIZE: usize = 8192;

enum StdinReadOutcome {
    Completed(Vec<u8>),
    LimitExceeded { limit_bytes: usize },
    IoError(io::Error),
}

pub(super) fn capture_stdin(
    timeout: TimeoutSetting,
    max_capture_bytes: usize,
) -> anyhow::Result<Vec<u8>> {
    read_stream_with_limit(io::stdin(), timeout, max_capture_bytes)
}

pub(super) fn read_stream_with_limit<R: Read + Send + 'static>(
    mut reader: R,
    timeout: TimeoutSetting,
    max_capture_bytes: usize,
) -> anyhow::Result<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    let reader_handle = thread::spawn(move || {
        let outcome = read_all_bounded(&mut reader, max_capture_bytes);
        let _ = tx.send(outcome);
    });

    let outcome = match timeout {
        TimeoutSetting::Disabled => rx
            .recv()
            .map_err(|_| anyhow::anyhow!("Internal stdin reader worker terminated unexpectedly"))?,
        TimeoutSetting::Limited(duration) => match rx.recv_timeout(duration) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => return Err(stdin_timeout_error(timeout)),
            Err(RecvTimeoutError::Disconnected) => {
                anyhow::bail!("Internal stdin reader worker terminated unexpectedly");
            }
        },
    };

    reader_handle
        .join()
        .map_err(|_| anyhow::anyhow!("Internal stdin reader thread panicked"))?;

    match outcome {
        StdinReadOutcome::Completed(bytes) => Ok(bytes),
        StdinReadOutcome::LimitExceeded { limit_bytes } => {
            anyhow::bail!("Stdin input exceeded the maximum capture limit of {limit_bytes} bytes");
        }
        StdinReadOutcome::IoError(error) => {
            Err(anyhow::Error::new(error).context("Failed to read stdin input"))
        }
    }
}

fn read_all_bounded(reader: &mut dyn Read, max_capture_bytes: usize) -> StdinReadOutcome {
    let mut captured = Vec::new();
    let mut buffer = [0_u8; READER_BUFFER_SIZE];

    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return StdinReadOutcome::Completed(captured),
            Ok(bytes_read) => {
                if captured.len().saturating_add(bytes_read) > max_capture_bytes {
                    return StdinReadOutcome::LimitExceeded {
                        limit_bytes: max_capture_bytes,
                    };
                }

                if let Some(chunk) = buffer.get(..bytes_read) {
                    captured.extend_from_slice(chunk);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return StdinReadOutcome::IoError(error),
        }
    }
}

fn stdin_timeout_error(timeout: TimeoutSetting) -> anyhow::Error {
    match timeout {
        TimeoutSetting::Limited(duration) => {
            anyhow::anyhow!(
                "Stdin input timed out after {}",
                humantime::format_duration(duration)
            )
        }
        TimeoutSetting::Disabled => anyhow::anyhow!("Stdin input timed out"),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor, Read};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    struct InterruptedOnceReader {
        chunks: Vec<Vec<u8>>,
        index: usize,
        interrupted_once: bool,
    }

    impl Read for InterruptedOnceReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if !self.interrupted_once {
                self.interrupted_once = true;
                return Err(io::Error::new(io::ErrorKind::Interrupted, "EINTR"));
            }

            let Some(chunk) = self.chunks.get(self.index) else {
                return Ok(0);
            };
            self.index += 1;

            let copy_len = chunk.len().min(buf.len());
            buf[..copy_len].copy_from_slice(&chunk[..copy_len]);
            Ok(copy_len)
        }
    }

    struct ChannelReader {
        rx: mpsc::Receiver<Vec<u8>>,
    }

    impl Read for ChannelReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.rx.recv() {
                Ok(chunk) if chunk.is_empty() => Ok(0),
                Ok(chunk) => {
                    let copy_len = chunk.len().min(buf.len());
                    buf[..copy_len].copy_from_slice(&chunk[..copy_len]);
                    Ok(copy_len)
                }
                Err(_) => Ok(0),
            }
        }
    }

    #[test]
    fn reads_empty_and_multi_chunk_streams_and_retries_interrupts() {
        let empty = read_stream_with_limit(
            Cursor::new(Vec::<u8>::new()),
            TimeoutSetting::Limited(Duration::from_secs(1)),
            1024,
        )
        .expect("empty stdin succeeds");
        assert_eq!(empty, b"");

        let reader = InterruptedOnceReader {
            chunks: vec![b"hello ".to_vec(), b"stdin\n".to_vec()],
            index: 0,
            interrupted_once: false,
        };
        let captured = read_stream_with_limit(reader, TimeoutSetting::Disabled, 1024)
            .expect("interrupted reader completes");
        assert_eq!(captured, b"hello stdin\n");
    }

    #[test]
    fn enforces_max_capture_bytes_limit() {
        let exact = read_stream_with_limit(
            Cursor::new(vec![b'a'; 16]),
            TimeoutSetting::Limited(Duration::from_secs(1)),
            16,
        )
        .expect("exact limit succeeds");
        assert_eq!(exact.len(), 16);

        let over = read_stream_with_limit(
            Cursor::new(vec![b'a'; 17]),
            TimeoutSetting::Limited(Duration::from_secs(1)),
            16,
        )
        .expect_err("exceeding limit fails");
        assert!(
            over.to_string()
                .contains("maximum capture limit of 16 bytes"),
            "unexpected error: {over:#}"
        );
    }

    #[test]
    fn times_out_promptly_when_stdin_stalls() {
        let (tx, rx) = mpsc::channel();
        let started = Instant::now();

        let error = read_stream_with_limit(
            ChannelReader { rx },
            TimeoutSetting::Limited(Duration::from_millis(80)),
            1024,
        )
        .expect_err("stalled stdin should time out");

        assert!(
            started.elapsed() < Duration::from_secs(2),
            "timeout took too long: {:?}",
            started.elapsed()
        );
        assert!(
            error.to_string().contains("Stdin input timed out"),
            "unexpected timeout error: {error:#}"
        );

        drop(tx);
    }
}
