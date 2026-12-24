use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    for reference in ["HEAD", "packed-refs"] {
        if let Ok(output) = Command::new("git")
            .args(["rev-parse", "--git-path", reference])
            .output()
            && output.status.success()
        {
            let path = String::from_utf8_lossy(&output.stdout);
            println!("cargo:rerun-if-changed={}", path.trim());
        }
    }
    if let Ok(output) = Command::new("git")
        .args(["symbolic-ref", "-q", "HEAD"])
        .output()
        && output.status.success()
        && let Ok(path) = Command::new("git")
            .args([
                "rev-parse",
                "--git-path",
                String::from_utf8_lossy(&output.stdout).trim(),
            ])
            .output()
        && path.status.success()
    {
        println!(
            "cargo:rerun-if-changed={}",
            String::from_utf8_lossy(&path.stdout).trim()
        );
    }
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
