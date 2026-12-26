use std::process::Command;

#[expect(
    clippy::disallowed_methods,
    reason = "a test starts Bach itself, and holds no handle a program could keep"
)]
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
    says(env!("CARGO_BIN_EXE_bach"), "bach");
}
