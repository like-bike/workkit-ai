# WorkKit AI

**Local file inspection for coding agents and shell scripts.** Ask a focused question about a directory, log or build artifact. Get one JSON result you can check before opening the original.

[简体中文](README.zh-CN.md) · [Command reference](docs/commands.md) · [Codex & Claude Code](docs/agents.md) · [MIT](LICENSE)

## What took so long to export?

```sh
workkit metrics examples/timings.txt ms --query step=export
```

```json
{"count":3,"max":30.0,"median":18.0,"p90":30.0,"skipped":0,"tail":[18.0,30.0,12.0]}
```

The export step took a median of **18 ms**. The unrelated render job never enters the calculation. Ask for a few matching lines with `workkit grep examples step=export --limit 2` when you need the underlying evidence.

On a synthetic 1,000-line log, the same metric query with `--limit 3` turns **36,920 bytes of input into 88 bytes of JSON**. Run `python scripts/demo.py` to check the numbers. This measures one summary in UTF-8 bytes, excluding the final newline. Token counts, elapsed time and model costs depend on the surrounding workflow.

## Install and try it

From a source checkout with current stable Rust and a native linker, run the following in the repository root. The binary is named `workkit`.

```sh
cargo install --path . --locked
workkit --version
workkit grep examples failed --limit 1
workkit verify examples --require trials.json
```

Already have a binary ZIP? Extract it and run `.\workkit.exe --help` in PowerShell or `./workkit --help` on Unix. Use that same prefix in the examples unless the executable is on your PATH. Pass the executable path to the demo if needed, e.g. `python scripts/demo.py .\workkit.exe`.

Windows x64 is tested locally. CI is configured for Windows, Linux and macOS. Use `workkit --help-zh` for Chinese help.

## Upgrading from 0.1.0

Use `workkit scan --help` for command-specific options. Unsupported flags and empty extension filters now fail. Walks honor nested `.gitignore` files and also skip `build`, `out` and `vendor`. Use `--no-ignore` and `--no-default-excludes` to include those paths. Reading cloud files on Windows may download their contents. DXF inspection defaults to 64 MiB, adjustable with `--max-bytes N`.

## Pick a question

| Question | Try this |
| --- | --- |
| What is in this folder? | `workkit scan examples --limit 3` |
| Where is the timing log? | `workkit find examples timing` |
| Which files have identical contents? | `workkit dupes examples` |
| What does the note say about the preview? | `workkit doc examples/notes.txt --query preview` |
| Did every candidate run pass and a case improve consistently? | `workkit trials examples/trials.json` |
| What changed in these pixels? | `workkit diff-image before.png after.png --out delta.png` |
| What is in this video? | `workkit sheet clip.mp4 --out frames.jpg` |

The [15-command reference](docs/commands.md) also covers image dimensions, sprite sheets, stream metadata and CAD inspection. [Add a short rule to your agent instructions](docs/agents.md) to use the CLI from a shell. WorkKit runs without an AI service, account or background process.

## Optional tools

Run `workkit doctor` to check availability. Missing helpers appear as `null`.

| Feature | Local dependency |
| --- | --- |
| PDF text and PDF verification | Python with PyMuPDF importable in isolated mode (`python -I -c "import pymupdf"`) |
| Media metadata and stream checks | FFprobe |
| Image contact sheets | FFmpeg |
| Video contact sheets | FFmpeg and FFprobe |

WorkKit probes Python interpreters on PATH until PyMuPDF imports successfully in isolated mode. To select one explicitly, set `WORKKIT_PYTHON` to its absolute path. An invalid override fails without fallback. Install only what you use. For PDF support, activate a virtual environment and run `python -m pip install pymupdf`. External tools are resolved from absolute PATH entries and distributed separately. Ordinary search, DOCX extraction, image dimensions and pixel comparisons work with just the binary.

## Before automating

- Use trusted local files. Results can contain filenames, document text and errors. Review them before sharing with an agent or posting to an issue.
- Read `errors`, `skipped` and `limit_reached` even on exit **0**. Exit **1** reports an invalid invocation or processing error on stderr. Exit **2** means a completed `verify` or `trials` check failed. Its report is on stdout.
- Preview commands create a new file only when given `--out`. WorkKit never deletes duplicates. An image diff can succeed with changed pixels.
- [Contributing](CONTRIBUTING.md) · [Reporting sensitive issues](SECURITY.md) · [License](LICENSE)
