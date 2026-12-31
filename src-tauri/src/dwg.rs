//! DWG drawings, read by converting them to DXF with `dwg2dxf` from GNU LibreDWG. It is a separate
//! program (GPL-3.0-or-later), run on a private copy of the drawing: it parses untrusted binary
//! data, so a crash or hang there must not take the app with it.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::cad::dxf;

const TIME_LIMIT: Duration = Duration::from_secs(60);
/// Release 13 and 14 samples lost block contents in conversion, and older ones worse.
const OLDEST_READABLE: u32 = 1015;

const NOT_CONVERTED: &str = "This DWG could not be converted. It may be damaged or use a newer \
    format. In your CAD program, save it as ASCII DXF and add that.";

/// Where the bundled converter is, below the app's resource folder.
pub fn converter_in(resources: &Path) -> PathBuf {
    resources
        .join("converter")
        .join(format!("dwg2dxf{}", std::env::consts::EXE_SUFFIX))
}

/// The DXF text of the DWG in `bytes`, at most `dxf::MAX_FILE_BYTES` long.
pub fn to_dxf(converter: &Path, bytes: &[u8]) -> Result<Vec<u8>, String> {
    convert(converter, bytes, TIME_LIMIT, dxf::MAX_FILE_BYTES)
}

fn convert(
    converter: &Path,
    bytes: &[u8],
    time_limit: Duration,
    max_output: u64,
) -> Result<Vec<u8>, String> {
    // A DWG starts with its format number: AC1015 is AutoCAD 2000, AC1032 is 2018.
    let version = bytes
        .strip_prefix(b"AC")
        .and_then(|b| b.get(..4))
        .and_then(|b| std::str::from_utf8(b).ok());
    let version = version.ok_or("The file is not a DWG drawing.")?;
    if !matches!(version.parse::<u32>(), Ok(v) if v >= OLDEST_READABLE) {
        return Err(
            "This DWG is older than AutoCAD 2000. Save it in a newer DWG format or as ASCII DXF."
                .into(),
        );
    }
    if !converter.is_file() {
        return Err("This copy of Photo Mapper has no DWG converter. Add an ASCII DXF.".into());
    }

    let work = WorkDir::new().map_err(|_| "The DWG could not be prepared for reading.")?;
    let out = work.0.join("out.dxf");
    std::fs::write(work.0.join("in.dwg"), bytes)
        .map_err(|_| "The DWG could not be prepared for reading.")?;

    let mut command = Command::new(converter);
    command
        .args(["-y", "-o", "out.dxf", "in.dwg"])
        .current_dir(&work.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "The DWG converter could not be started.")?;

    let started = Instant::now();
    let too_large = || {
        format!(
            "The drawing is larger than {} MiB once converted. Remove what you do not need, then \
             add it again.",
            max_output / (1024 * 1024)
        )
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(_) => break Err(NOT_CONVERTED.to_string()),
        }
        if std::fs::metadata(&out).is_ok_and(|m| m.len() > max_output) {
            break Err(too_large());
        }
        if started.elapsed() > time_limit {
            break Err("Converting this DWG took too long, so it was stopped.".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let status = match status {
        Ok(status) => status,
        Err(message) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(message);
        }
    };
    if !status.success() {
        return Err(NOT_CONVERTED.into());
    }

    let mut file = std::fs::File::open(&out).map_err(|_| NOT_CONVERTED)?;
    let length = file.metadata().map_err(|_| NOT_CONVERTED)?.len();
    if length > max_output {
        return Err(too_large());
    }
    // The converter can report success after writing only part of a file, so the end marker is
    // required.
    let mut tail = Vec::new();
    file.seek(SeekFrom::Start(length.saturating_sub(32)))
        .and_then(|_| file.read_to_end(&mut tail))
        .map_err(|_| NOT_CONVERTED)?;
    if !tail.trim_ascii_end().ends_with(b"EOF") {
        return Err(NOT_CONVERTED.into());
    }
    std::fs::read(&out).map_err(|_| NOT_CONVERTED.into())
}

/// A new folder only this user can read, removed with everything in it when dropped.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new() -> std::io::Result<WorkDir> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "photo-mapper-dwg-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Only Unix needs the mode call, so only Unix mutates the builder.
        #[cfg(unix)]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(not(unix))]
        let builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(WorkDir(path))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::test_support::Scratch;

    /// A stand-in converter: a shell script run in the work folder.
    #[cfg(unix)]
    pub(crate) fn fake(dir: &Scratch, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir
            .path()
            .join(format!("fake{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        // Written by another program: a file this one has open to write cannot be run, and a test
        // starting its own converter meanwhile would carry that open file along.
        let written = Command::new("sh")
            .args(["-c", "printf '%s' \"$1\" > \"$0\""])
            .arg(&path)
            .arg(format!("#!/bin/sh\n{body}\n"))
            .status()
            .unwrap();
        assert!(written.success());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[test]
    fn old_and_foreign_files_are_refused_before_anything_runs() {
        let none = Path::new("no-converter");
        for old in [&b"AC1014rest"[..], b"AC1009", b"AC2.10", b"AC1.40"] {
            let err = to_dxf(none, old).unwrap_err();
            assert!(err.contains("older than AutoCAD 2000"), "{err}");
        }
        for other in [&b""[..], b"AC", b"0\nSECTION\n"] {
            assert!(to_dxf(none, other).unwrap_err().contains("not a DWG"));
        }
        let err = to_dxf(none, b"AC1015").unwrap_err();
        assert!(err.contains("no DWG converter"), "{err}");
    }

    #[cfg(unix)]
    fn run(body: &str, limit: Duration, max: u64) -> Result<Vec<u8>, String> {
        let dir = Scratch::new("dwg-run");
        let converter = fake(&dir, body);
        convert(&converter, b"AC1027 synthetic", limit, max)
    }

    #[cfg(unix)]
    #[test]
    fn output_is_taken_only_from_a_converter_that_finished_it() {
        let slow = Duration::from_secs(20);
        // The script sees the drawing under the name it is given, and its folder is removed.
        let out = run(
            "grep -q synthetic in.dwg && pwd > out.dxf && echo EOF >> out.dxf",
            slow,
            1000,
        )
        .unwrap();
        let work = String::from_utf8(out).unwrap();
        assert!(!Path::new(work.lines().next().unwrap()).exists());

        for bad in [
            "exit 1",
            "echo EOF > out.dxf; exit 1",
            "true",
            "printf '0\\nSECTION\\n' > out.dxf",
            "kill -SEGV $$",
        ] {
            let err = run(bad, slow, 1000).unwrap_err();
            assert!(err.contains("could not be converted"), "{bad}: {err}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_converter_that_runs_on_or_writes_too_much_is_stopped() {
        let err = run("exec sleep 30", Duration::from_millis(200), 1000).unwrap_err();
        assert!(err.contains("too long"), "{err}");
        let err = run(
            "head -c 4000 /dev/zero > out.dxf; exec sleep 30",
            Duration::from_secs(20),
            1000,
        )
        .unwrap_err();
        assert!(err.contains("once converted"), "{err}");
        let err = run(
            "head -c 4000 /dev/zero > out.dxf",
            Duration::from_secs(20),
            1000,
        )
        .unwrap_err();
        assert!(err.contains("once converted"), "{err}");
    }
}
