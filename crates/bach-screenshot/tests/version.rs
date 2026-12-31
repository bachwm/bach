use std::process::Command;

#[test]
fn its_name_and_version_come_first() {
    let says = |file: &str, name: &str| {
        let told = Command::new(file).arg("--version").output().unwrap();
        assert!(told.status.success(), "{told:?}");
        let told = String::from_utf8(told.stdout).unwrap();
        let first = format!("{name} {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(told.lines().next(), Some(&*first));
        assert_eq!(told.lines().count(), 2, "{told}");
    };
    says(env!("CARGO_BIN_EXE_bach-screenshot"), "bach-screenshot");
    says(env!("CARGO_BIN_EXE_bach-tablet"), "bach-tablet");
}
