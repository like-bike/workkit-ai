# Command reference · 命令手册

[English quick start](../README.md) · [中文快速上手](../README.zh-CN.md) · [Agent examples](agents.md)

Use `workkit --help`, `workkit --help-zh` or `workkit --version`. Commands emit one JSON object. Diagnostics can include localized OS messages. Quote paths and terms containing spaces. In PowerShell, quote comma-separated filters such as `--ext 'rs,md'`.

| Option | Scope and limits |
| --- | --- |
| `--limit N` | Default 8, range 1–100. Limits displayed results, with exceptions below. |
| `--depth N` | Directory walk, default 5, range 0–32. Zero includes direct files only. |
| `--ext LIST` | Directory commands, comma-separated extensions, case-insensitive. |
| `--chars N` | Text budget for doc, default 1200, range 80–12000. |
| `--out PATH` | A new JPEG for images or sheet, a new PNG for diff-image. |

## Files · 文件检索

Walks skip links, Windows reparse points and common dependency or build directories including `.git`, `.agent`, `target`, `dist`, `.venv` and `node_modules`. A skipped ordinary directory can be passed explicitly. Other hidden files may be included. A walk does not use gitignore rules. Paths use OS separators. Use Unicode paths.

- **`scan DIR`** reports counts by extension and largest files. `--inventory all` lists every matching path and size in name order, ignoring the display limit. Depth, skips and filters still apply.
- **`find PATH TERM`** matches a literal substring of a filename ignoring case, newest first.
- **`grep PATH TERM`** searches UTF-8 lines ignoring case and stops at the hit limit. Directory searches use common text extensions unless overridden. Files over 16 MiB are skipped. A line over 512 KiB raises a file error.
- **`dupes PATH`** groups by size before hashing with SHA-256. Each displayed group shows at least two paths. Hard links can contribute to `repeated_bytes`, so it measures logical duplication.

目录默认下探 5 层，跳过链接及常见依赖、构建目录，但不会按 .gitignore 排除文件。完整清单不受显示条数限制。文本检索达到上限就停止。查重仅报告，不删除。

## Documents and drawings · 文档与图纸

- **`doc FILE [--query TERM] [--page N]`** extracts UTF-8 lines, DOCX body paragraphs or PDF text. The 32 MiB bound applies to text and the DOCX body XML. PDF pages start at 1. PyMuPDF returns at most one excerpt per checked page. Scans may need separate OCR.
- **`cad FILE`** checks DWG signature and size only. For text DXF it counts ENTITIES and layers. Lengths, radii and bounds use LINE and CIRCLE in raw XY drawing units. Block expansion and coordinate transforms are out of scope.

DOCX 以段落计行。PDF 仅读文字层，页码从 1 开始。DWG 只看文件头和大小，DXF 的几何统计仅覆盖原始 XY 中的直线与圆，精确核验请使用 CAD 软件。

## Images and video · 图像与视频

- **`images PATH [--out grid.jpg]`** reads header dimensions without EXIF rotation. A preview uses up to the first nine results within the limit.
- **`media PATH`** probes the first N candidates with FFprobe. Check `candidates`, `probed` and `errors`. Reports the first stream of each kind.
- **`sheet VIDEO --out frames.jpg`** samples the midpoint of each of nine time intervals into a 960 × 540 JPEG. Very short or irregular videos can fail.
- **`atlas FILE 4x3 [--tolerance 127]`** uses columns × rows, each 1–32. Pixels with alpha greater than the threshold contribute to a box in full-image coordinates. Zero-based `empty` and `edge` indices follow row-major order.
- **`diff-image A B [--tolerance 3] [--out diff.png]`** compares equal-size RGBA8 images. Any channel over tolerance counts, including RGB under transparent pixels. `identical` always tests exact equality. Check `changed_pixels` and `bbox_xywh` for the thresholded result.

Both pixel commands support PNG, JPEG, WebP and BMP up to 32 million pixels per image. Tolerance is 0–255, default 0. Boxes use zero-based top-left x, y, width and height.

多图拼图和九帧图只作初筛。像素命令不做缩放和方向校正。图集触边只表示需要检查。差异图标红超出容差的像素。

## Logs and checks · 统计与验收

- **`metrics FILE KEY [--query TEXT]...`** reads up to 64 MiB of UTF-8, with a 512 KiB line cap. All case-sensitive query substrings must match. Takes the first whitespace-delimited `KEY=number` on each selected line. Missing and non-finite values increment `skipped`. Reports median, nearest-rank P90, maximum and the last N samples in file order.
- **`trials FILE`** validates [paired results](../examples/trials.json), up to 8 MiB. Declare 1–1000 unique cases, each with 2–100 rounds. Every row is `[case, round, baseline_pass, candidate_pass]`, with one-based rounds and literal booleans. To pass, every candidate run must pass and at least one case must go from always failing to always passing. This command evaluates recorded outcomes. Do not count incomplete runs as failures.
- **`verify DIR --require FILE [--require FILE]...`** checks 1–100 relative paths and computes digests. For one file, add `--sha256 HEX` for an expected digest. Checks include image decoding, JSON parsing, PDF display lists, Office ZIP structure, archive reads and selected media streams. ZIP limits are 20,000 entries and 512 MiB uncompressed. For other types `bytes_only` checks only readability and nonzero length. Use domain-specific tools for content quality.
- **`doctor`** prints the CLI version, native capabilities and optional helper versions. A missing helper is `null`.

`metrics` 使用所有合法数值计算统计量，条数只限制末尾样本。`trials` 需要候选全过且至少一个用例从全错变为全对。验收清单只接受目录内的相对路径。未知格式只核对非空、可读与摘要。

**Exit status** · 0 completed, 1 invocation or processing error (stderr JSON), 2 failed verification or trial decision (stdout JSON). Batch reports may contain partial errors even on 0. Inspect the reported scope before relying on a negative result.
