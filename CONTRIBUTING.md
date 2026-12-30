# Contributing to WorkKit AI

Issues and pull requests are welcome in English or Chinese. Use synthetic files for examples and regression tests. Keep machine-specific configuration, credentials, real documents and generated packages outside commits.

## Local checks

Use stable Rust with rustfmt, Clippy and a working linker. The Python demo and packaging scripts use Python 3.10+ and the standard library. From the repository root run

```sh
cargo fetch --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
python scripts/demo.py target/release/workkit
```

On Windows add `.exe` to the last argument. Optional PDF and media helpers are unnecessary for this suite. For a change to an optional integration, include the tool versions and a synthetic end-to-end test result.

Keep existing command names, output fields and exit conventions stable. Cover the normal case and an invalid input. When creating a file, test refusal to overwrite an existing destination. Update both help texts and the relevant documentation.

## Package a build

After the checks above, run `python scripts/package.py` on the native host. It reads the release binary and dependency license files from the Cargo cache. It recreates the matching ZIP and SHA-256 sidecar under `dist/`. Inspect the archive, verify the checksum and run the extracted binary before sharing. The CI workflow uploads test artifacts only. Publishing a GitHub release is a separate maintainer action. No crates.io publication is configured.

## 中文说明

欢迎中文问题和贡献。请使用合成样本，移除私人路径和凭据。修改命令时保留已有字段及退出码，覆盖正常、异常及防覆盖用例，并同步中英文帮助。按上面命令检查后可在本地打包，脚本不会上传文件。
