//! Directory locking for filesystems without advisory locks. The shared directory names
//! its owner. A marker locked on the device's temp filesystem proves that owner has exited.

use super::*;

pub(in crate::calendar::store) struct DirectoryLock {
    shared: PathBuf,
    token: String,
    local: PathBuf,
    guard: Option<File>,
}

impl Drop for DirectoryLock {
    fn drop(&mut self) {
        if self.guard.is_some() && retire(&self.shared, &self.token).is_ok() {
            drop(self.guard.take());
            let _ = fs::remove_file(&self.local);
        }
    }
}

pub(in crate::calendar::store) fn lock_directory(dir: &Path) -> io::Result<DirectoryLock> {
    let shared = dir.join("calendar.writing");
    match shared.symlink_metadata() {
        Ok(meta) if meta.is_dir() => recover(&shared).map_err(|_| busy())?,
        Ok(_) => return Err(busy()),
        Err(why) if why.kind() == ErrorKind::NotFound => {}
        Err(why) => return Err(why),
    }
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|why| io::Error::other(why.to_string()))?;
    let token = format!("{:032x}", u128::from_le_bytes(random));
    let local = marker_path(&token);
    let guard = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&local)?;
    // Publish the directory with its owner already inside. No empty lock is left if Veil
    // stops while preparing it. Renaming over a non-empty directory fails.
    let staged = shared.with_extension(format!("writing-{token}"));
    let publish = (|| {
        guard.try_lock()?;
        fs::create_dir(&staged)?;
        let named = staged.join(&token);
        // Windows won't rename a directory while a file inside it is open.
        let published = File::create_new(&named)
            .map(drop)
            .and_then(|()| fs::rename(&staged, &shared));
        if let Err(why) = published {
            let _ = fs::remove_file(named);
            let _ = fs::remove_dir(staged);
            return Err(if shared.exists() { busy() } else { why });
        }
        Ok(())
    })();
    if let Err(why) = publish {
        drop(guard);
        let _ = fs::remove_file(local);
        return Err(why);
    }
    Ok(DirectoryLock {
        shared,
        token,
        local,
        guard: Some(guard),
    })
}

fn recover(shared: &Path) -> io::Result<()> {
    let mut owners = fs::read_dir(shared)?;
    let owner = owners.next().transpose()?.ok_or_else(busy)?;
    let name = owner.file_name();
    let token = name
        .to_str()
        .filter(|name| name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(busy)?;
    if owners.next().is_some() || !owner.file_type()?.is_file() {
        return Err(busy());
    }
    drop(owners);
    // A missing marker could belong to a different machine (or a cleared temp folder).
    // A timestamp alone can't distinguish a crashed process from a suspended one.
    let local = marker_path(token);
    let guard = OpenOptions::new().read(true).write(true).open(&local)?;
    guard.try_lock()?;
    retire(shared, token)?;
    drop(guard);
    let _ = fs::remove_file(local);
    Ok(())
}

fn retire(shared: &Path, token: &str) -> io::Result<()> {
    // Another owner may have replaced the directory before we acquired the local lock.
    if !shared.join(token).is_file() {
        return Err(busy());
    }
    let closed = shared.with_extension(format!("closed-{token}"));
    fs::rename(shared, &closed)?;
    let _ = fs::remove_file(closed.join(token));
    let _ = fs::remove_dir(closed);
    Ok(())
}

fn marker_path(token: &str) -> PathBuf {
    std::env::temp_dir().join(format!("veil-calendar-{token}.lock"))
}

fn busy() -> io::Error {
    io::Error::new(
        ErrorKind::WouldBlock,
        "Another Veil instance is using the calendar. If all copies of Veil have closed, remove the calendar.writing directory in Veil's folder and try again.",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_crashed_local_owner_is_reaped_before_the_next_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut crashed = lock_directory(dir.path()).unwrap();
        drop(crashed.guard.take());
        assert!(crashed.shared.join(&crashed.token).is_file());
        let next = lock_directory(dir.path()).unwrap();
        assert!(!crashed.local.exists());
        drop(next);
        assert!(!crashed.shared.exists());
    }
}
