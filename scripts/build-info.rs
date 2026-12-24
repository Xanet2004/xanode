use std::process::Command;

fn main() {
    let mut revision = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|result| result.status.success())
        .and_then(|result| String::from_utf8(result.stdout).ok())
        .map_or_else(
            || "source-archive".to_owned(),
            |value| value.trim().to_owned(),
        );
    if Command::new("git")
        .args(["diff", "--quiet", "HEAD", "--"])
        .status()
        .is_ok_and(|status| status.code() == Some(1))
    {
        revision.push_str("-dirty");
    }
    println!("cargo:rustc-env=XANODE_BUILD_ID={revision}");
}
