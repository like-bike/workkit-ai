use serde_json::Value;
use std::process::Command;

fn workkit() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workkit"));
    cmd.env_remove("WORKKIT_PYTHON").env("PATH", "");
    cmd
}

#[test]
fn invalid_python_override_is_explicit_and_scoped_to_pdf_helpers() {
    let directory = std::env::temp_dir();
    for value in [std::path::Path::new("python"), directory.as_path()] {
        for args in [&["doctor"][..], &["doc", "example.pdf"]] {
            let output = workkit()
                .env("WORKKIT_PYTHON", value)
                .args(args)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1));
            let err: Value = serde_json::from_slice(&output.stderr).unwrap();
            assert!(err["error"].as_str().unwrap().contains("WORKKIT_PYTHON"));
        }
    }
    let text = workkit()
        .env("WORKKIT_PYTHON", "invalid")
        .args(["doc", "examples/notes.txt"])
        .output()
        .unwrap();
    assert!(text.status.success());
}

#[cfg(unix)]
#[test]
fn probe_skips_broken_python_and_caches_one_choice_per_run() {
    use std::{env, fs, os::unix::fs::PermissionsExt};
    let dir = env::temp_dir().join(format!("workkit python {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let bad = dir.join("first");
    let good = dir.join("second");
    for (folder, name, script) in [
        (&bad, "python", "exit 1"),
        (
            &good,
            "python3",
            r#"
            [ "$1" = "-I" ] && [ "$2" = "-c" ] || exit 1
            if [ "$#" = 3 ]; then
                echo probe >> probes.txt
                echo 1.2.3
            else
                echo 1
            fi"#,
        ),
    ] {
        fs::create_dir(folder).unwrap();
        let exe = folder.join(name);
        fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    }
    for name in ["a.pdf", "b.pdf"] {
        fs::write(dir.join(name), "stub").unwrap();
    }
    let paths = env::join_paths([&bad, &good]).unwrap();
    let verify = workkit()
        .current_dir(&dir)
        .env("PATH", &paths)
        .args(["verify", ".", "--require", "a.pdf", "--require", "b.pdf"])
        .output()
        .unwrap();
    assert!(verify.status.success());
    assert_eq!(
        fs::read_to_string(dir.join("probes.txt")).unwrap(),
        "probe\n"
    );
    let configured = workkit()
        .current_dir(&dir)
        .env("WORKKIT_PYTHON", good.join("python3"))
        .arg("doctor")
        .output()
        .unwrap();
    let info: Value = serde_json::from_slice(&configured.stdout).unwrap();
    assert_eq!(info["pymupdf"], "1.2.3");
    let invalid = workkit()
        .current_dir(&dir)
        .env("PATH", paths)
        .env("WORKKIT_PYTHON", bad.join("python"))
        .arg("doctor")
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(1));
    fs::remove_dir_all(dir).unwrap();
}
