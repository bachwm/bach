use std::path::Path;
use std::process::Command;

#[test]
fn the_scripts_that_measure_a_compositor_pass_their_own_tests() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/test_measure.py");
    let ran = Command::new("python3")
        .arg("-B")
        .arg(tests)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    let count = said.split_once("\nRan ").and_then(|(_, rest)| {
        let (count, _) = rest.split_once(' ')?;
        count.parse::<u32>().ok()
    });
    assert!(ran.status.success() && count > Some(0), "{said}");
}
