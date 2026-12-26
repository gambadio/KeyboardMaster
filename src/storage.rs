use crate::Library;
use directories::ProjectDirs;
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Store(pub PathBuf);
impl Store {
    pub fn open() -> io::Result<Self> {
        let dir = ProjectDirs::from("app", "Keyloom", "Keyloom")
            .ok_or_else(|| io::Error::other("No application data directory"))?
            .data_local_dir()
            .to_owned();
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        Ok(Self(dir))
    }
    pub fn load(&self) -> io::Result<Library> {
        match fs::read(self.0.join("library.json")) {
            Ok(data) => {
                let lib: Library = serde_json::from_slice(&data)?;
                if !lib.valid() {
                    return Err(io::Error::other(
                        "Invalid or unsupported library. Original file preserved.",
                    ));
                }
                Ok(lib)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Library::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, lib: &Library) -> io::Result<()> {
        if !lib.valid() {
            return Err(io::Error::other(
                "Check layout names, key positions and actions.",
            ));
        }
        self.atomic("library.json", &serde_json::to_vec_pretty(lib)?)
    }
    pub fn add_photo(&self, jpeg: &[u8]) -> io::Result<String> {
        let name = format!(
            "{}.jpg",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        self.atomic(&name, jpeg)?;
        Ok(name)
    }
    fn atomic(&self, name: &str, data: &[u8]) -> io::Result<()> {
        let tmp = self.0.join(format!(".{name}.{}.tmp", std::process::id()));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        let outcome = (|| {
            file.write_all(data)?;
            file.sync_all()?;
            fs::rename(&tmp, self.0.join(name))
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(tmp);
        }
        outcome
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{template, Action, Keyboard};
    #[test]
    fn photo_layout_round_trip_and_reject_corrupt_save() {
        let dir = std::env::temp_dir().join(format!("keyloom-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let s = Store(dir);
        let mut lib = s.load().unwrap();
        let (keys, a) = template(2);
        let photo = s.add_photo(b"photo").unwrap();
        lib.keyboards
            .push(Keyboard::new("Pad".into(), keys, a, Some(photo.clone())));
        lib.selected = 1;
        lib.board_mut().bind(3, 82).unwrap();
        lib.board_mut().current_mut().actions[3] = Action::Shell("echo ok".into());
        s.save(&lib).unwrap();
        lib.selected = 100;
        assert!(s.save(&lib).is_err());
        let loaded = s.load().unwrap();
        assert_eq!(loaded.board().name, "Pad");
        assert_eq!(
            loaded.board().mappings().get(&82),
            Some(&Action::Shell("echo ok".into()))
        );
        assert_eq!(fs::read(s.0.join(photo)).unwrap(), b"photo");
        fs::remove_dir_all(s.0).unwrap();
    }
}
