//! Comparación de solo lectura para la biblioteca de Linux.
use rustix::fs::{openat2, Mode, OFlags, ResolveFlags, CWD};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
use std::path::{Component, Path, PathBuf};

fn open_root(path: &Path) -> io::Result<File> {
    Ok(openat2(
        CWD,
        path,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )?
    .into())
}

// O_PATH identifica el objeto sin abrir su dispositivo ni consumir una FIFO.
fn pin(root: &File, path: &Path) -> io::Result<Option<File>> {
    classify_open(openat2(
        root,
        path,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
    ))
}

fn classify_open(result: rustix::io::Result<std::os::fd::OwnedFd>) -> io::Result<Option<File>> {
    match result {
        Ok(fd) => Ok(Some(fd.into())),
        Err(
            rustix::io::Errno::NOENT
            | rustix::io::Errno::NOTDIR
            | rustix::io::Errno::LOOP
            | rustix::io::Errno::XDEV
            | rustix::io::Errno::ACCESS
            | rustix::io::Errno::AGAIN,
        ) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

type Stamp = (u64, u64, u64, i64, i64);
fn stamp(m: Metadata) -> Option<Stamp> {
    (m.is_file() && m.nlink() == 1 && m.len() > 0)
        .then(|| (m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec()))
}

fn observe(root: &File, p: &Path) -> io::Result<Option<Stamp>> {
    Ok(pin(root, p)?
        .map(|fd| fd.metadata())
        .transpose()?
        .and_then(stamp))
}

/// Rutas relativas. Un resultado representa un escaneo, nunca permiso para borrar.
pub fn find_dup_groups(library: &Path, songs: &[PathBuf]) -> io::Result<Vec<Vec<PathBuf>>> {
    scan(library, songs, |_| {})
}

fn scan(
    library: &Path,
    songs: &[PathBuf],
    mut after_chunk: impl FnMut(&Path),
) -> io::Result<Vec<Vec<PathBuf>>> {
    let root = open_root(library)?;
    let mut seen = HashSet::new();
    let mut by_size = HashMap::<_, Vec<_>>::new();
    for p in songs {
        if p.as_os_str().is_empty()
            || !p.components().all(|c| matches!(c, Component::Normal(_)))
            || !seen.insert(p)
        {
            continue;
        }
        if let Some(id) = observe(&root, p)? {
            by_size.entry(id.2).or_default().push((p, id));
        }
    }
    let mut groups = Vec::new();
    let mut buf = [0; 65536];
    for candidates in by_size.into_values().filter(|v| v.len() > 1) {
        let mut by_hash = HashMap::<_, Vec<_>>::new();
        for (p, id) in candidates {
            let Some(fd) = pin(&root, p)? else { continue };
            if stamp(fd.metadata()?) != Some(id) {
                continue;
            }
            // Reabrir el mismo inodo regular fijado; la ruta original puede cambiar.
            let mut file = match File::open(format!("/proc/self/fd/{}", fd.as_raw_fd())) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => continue,
                Err(e) => return Err(e),
            };
            if stamp(file.metadata()?) != Some(id) {
                continue;
            }
            let mut hash = Sha256::new();
            let mut bytes = 0;
            while bytes < id.2 {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                bytes += n as u64;
                after_chunk(p);
            }
            if bytes == id.2
                && stamp(file.metadata()?) == Some(id)
                && observe(&root, p)? == Some(id)
            {
                by_hash.entry(hash.finalize()).or_default().push((p, id));
            }
        }
        for matches in by_hash.into_values().filter(|v| v.len() > 1) {
            groups.push(matches);
        }
    }
    let current_root = open_root(library)?.metadata()?;
    let original_root = root.metadata()?;
    if (current_root.dev(), current_root.ino()) != (original_root.dev(), original_root.ino()) {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for group in groups {
        let mut stable = Vec::new();
        for (p, id) in group {
            if observe(&root, p)? == Some(id) {
                stable.push(p.clone());
            }
        }
        if stable.len() > 1 {
            stable.sort_by_key(|p| (crate::song_name(p).chars().count(), p.clone()));
            result.push(stable);
        }
    }
    result.sort();
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn unreadable_song_does_not_hide_other_matches() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let paths = ["a", "b", "privado"].map(PathBuf::from);
        for p in &paths {
            fs::write(dir.path().join(p), b"abc").unwrap();
        }
        let private = dir.path().join("privado");
        fs::set_permissions(&private, fs::Permissions::from_mode(0)).unwrap();
        // Un proceso privilegiado sí puede leer el archivo con modo 000.
        let expected = match File::open(&private) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => paths[..2].to_vec(),
            Ok(_) => paths.to_vec(),
            Err(e) => panic!("{e}"),
        };
        assert_eq!(find_dup_groups(dir.path(), &paths).unwrap(), vec![expected]);
    }
    #[test]
    fn unsupported_resolution_is_an_error() {
        for e in [rustix::io::Errno::NOSYS, rustix::io::Errno::INVAL] {
            assert_eq!(
                classify_open(Err(e)).unwrap_err().raw_os_error(),
                Some(e.raw_os_error())
            );
        }
    }
    #[test]
    fn changes_during_hash_are_excluded() {
        for replace in [false, true] {
            let fixture = tempfile::tempdir().unwrap();
            let lib = fixture.path();
            let content = vec![7; 150000];
            let paths = ["uno", "dos"].map(PathBuf::from);
            for p in &paths {
                fs::write(lib.join(p), &content).unwrap();
            }
            let mut done = false;
            let groups = scan(lib, &paths, |p| {
                if done || p != Path::new("dos") {
                    return;
                }
                done = true;
                if replace {
                    let replacement = lib.join("nuevo");
                    fs::write(&replacement, &content).unwrap();
                    fs::rename(replacement, lib.join(p)).unwrap();
                } else {
                    // Cambiar un byte ya leído: el digest solo no detectaría la carrera.
                    use std::io::Write;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .open(lib.join(p))
                        .unwrap()
                        .write_all(&[8])
                        .unwrap();
                }
            })
            .unwrap();
            assert!(done && groups.is_empty());
        }
    }
    #[test]
    fn special_files_hardlinks_and_redirected_roots() {
        use rustix::fs::{mkfifoat, Mode, CWD};
        let f = tempfile::tempdir().unwrap();
        let r = f.path();
        fs::write(r.join("a"), b"abc").unwrap();
        fs::hard_link(r.join("a"), r.join("alias")).unwrap();
        fs::write(r.join("b"), b"abc").unwrap();
        mkfifoat(CWD, r.join("fifo"), Mode::RUSR).unwrap();
        fs::create_dir(r.join("dir")).unwrap();
        let _sock = std::os::unix::net::UnixListener::bind(r.join("socket")).unwrap();
        let paths = ["a", "alias", "b", "fifo", "dir", "socket"].map(PathBuf::from);
        assert!(find_dup_groups(r, &paths).unwrap().is_empty());
        symlink(r, r.join("link")).unwrap();
        assert!(find_dup_groups(&r.join("link"), &paths).is_err());
        assert!(find_dup_groups(&r.join("a"), &paths).is_err());
        assert!(
            find_dup_groups(Path::new("/dev"), &["null", "zero"].map(PathBuf::from))
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn only_matching_content_inside_library() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        let lib = root.join("musica");
        for dir in ["a", "b"] {
            fs::create_dir_all(lib.join(dir)).unwrap();
        }
        let names = [
            "a/Tema.mp3",
            "b/Tema.mp3",
            "Copycat.mp3",
            "Cat.mp3",
            "Intro (1).mp3",
            "Intro (2).mp3",
            "Tema live.mp3",
            "Igual.mp3",
        ];
        let mut paths: Vec<_> = names.iter().map(PathBuf::from).collect();
        for (i, p) in paths.iter().enumerate() {
            fs::write(lib.join(p), [if i == 7 { 0 } else { i as u8 }; 8]).unwrap();
        }
        fs::write(root.join("otro.mp3"), [0; 8]).unwrap();
        symlink(root.join("otro.mp3"), lib.join("enlace.mp3")).unwrap();
        symlink(&root, lib.join("fuera")).unwrap();
        paths.extend(
            ["enlace.mp3", "fuera/otro.mp3", "../otro.mp3", "a/Tema.mp3"].map(PathBuf::from),
        );
        let groups = find_dup_groups(&lib, &paths).unwrap();
        assert_eq!(
            groups,
            vec![vec![
                PathBuf::from("a/Tema.mp3"),
                PathBuf::from("Igual.mp3")
            ]]
        );
        for (i, p) in names.iter().enumerate() {
            assert_eq!(
                fs::read(lib.join(p)).unwrap(),
                [if i == 7 { 0 } else { i as u8 }; 8]
            );
        }
        assert_eq!(fs::read(root.join("otro.mp3")).unwrap(), [0; 8]);
    }
}
