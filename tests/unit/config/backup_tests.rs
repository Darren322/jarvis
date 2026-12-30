use super::*;

#[test]
fn the_backup_is_off_without_a_disk_and_a_home() {
    let here = Path::new("/srv/jarvis");
    let home = || Some(PathBuf::from("/home/darren"));
    let cases = [
        (None, home(), None),
        (Some(""), home(), None),
        (Some("/mnt/photos"), None, None),
        (Some("/mnt/photos"), Some(PathBuf::new()), None),
        (Some("/mnt/photos"), home(), Some("/mnt/photos")),
        (Some("usb"), home(), Some("/srv/jarvis/usb")),
    ];
    for (disk, home, expected) in cases {
        let config = BackupConfig::from_values(disk.map(OsString::from), home.clone(), here);
        let expected = expected.map(|disk| BackupConfig {
            disk: PathBuf::from(disk),
            home: PathBuf::from("/home/darren"),
        });
        assert_eq!(config, expected, "{disk:?} {home:?}");
    }
}
