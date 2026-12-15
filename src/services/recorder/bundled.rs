//! Windows release builds carry their own FFmpeg. Only the recording worker
//! unpacks it. Never resolve a bundled executable through PATH or the CWD.
use std::{
    fs,
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
};

const BUNDLE: &[u8] = include_bytes!(env!("SKAR_FFMPEG_ZIP"));
const FILES: &[&str] = &[
    "NOTICE.txt",
    "COPYING.GPLv2",
    "LICENSE.md",
    "x264-COPYING",
    "ffmpeg.exe",
];

pub(super) fn executable() -> io::Result<PathBuf> {
    let cache = dirs::cache_dir()
        .filter(|dir| dir.is_absolute())
        .ok_or_else(|| io::Error::other("LocalAppData unavailable"))?;
    unpack(&cache.join("skar/ffmpeg"))
}

fn unpack(root: &Path) -> io::Result<PathBuf> {
    let mut archive = zip::ZipArchive::new(Cursor::new(BUNDLE))?;
    // CRC selects a cache directory only. Compare every byte before use.
    let dir = root.join(format!("{:08x}", archive.by_name("ffmpeg.exe")?.crc32()));
    fs::create_dir_all(&dir)?;
    for name in FILES {
        let mut bytes = Vec::new();
        archive.by_name(name)?.read_to_end(&mut bytes)?;
        let path = dir.join(name);
        if fs::read(&path).is_ok_and(|old| old == bytes) {
            continue;
        }
        // Another Skar instance must never see a partially written executable.
        let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let written = file.write_all(&bytes);
        drop(file);
        if let Err(err) = written.and_then(|_| fs::rename(&temp, &path)) {
            let _ = fs::remove_file(temp);
            if !fs::read(&path).is_ok_and(|old| old == bytes) {
                return Err(err);
            }
        }
    }
    Ok(dir.join("ffmpeg.exe"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_encoder_runs_without_path_dependencies() {
        use super::super::{configure_child_process, ffmpeg_command};
        let mut command = ffmpeg_command().unwrap();
        configure_child_process(&mut command);
        let output = command
            .env("PATH", "")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=64x64:rate=30",
                "-frames:v",
                "3",
                "-c:v",
                "libx264",
                "-f",
                "mp4",
                "-movflags",
                "+frag_keyframe+empty_moov",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.windows(4).any(|w| w == b"mdat"));
    }

    #[test]
    fn restores_changed_cache_and_missing_notices() {
        use super::*;
        let root = std::env::temp_dir().join(format!("skar-bundle-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let exe = unpack(&root).unwrap();
        let expected = fs::read(&exe).unwrap();
        assert!(expected.starts_with(b"MZ"));
        let notice = exe.with_file_name("NOTICE.txt");
        fs::remove_file(&notice).unwrap();
        fs::write(&exe, b"invalid").unwrap();
        assert_eq!(fs::read(unpack(&root).unwrap()).unwrap(), expected);
        assert!(notice.is_file());
        fs::remove_dir_all(root).unwrap();
    }
}
