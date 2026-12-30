# WorkKit AI

**给编程助手和脚本用的本地文件分析工具。** 先让 WorkKit 在本机搜索文件、统计日志或检查交付物，再按需要把简短的 JSON 结果交给模型。

[English](README.md) · [15 个命令详解](docs/commands.md) · [接入 Codex 和 Claude Code](docs/agents.md) · [MIT 许可证](LICENSE)

## 这批导出任务耗时多久？

```sh
workkit metrics examples/timings.txt ms --query step=export
```

```json
{"count":3,"max":30.0,"median":18.0,"p90":30.0,"skipped":0,"tail":[18.0,30.0,12.0]}
```

三次导出的耗时中位数为 **18 毫秒**。同一份日志里还有一次耗时 99 毫秒的渲染，过滤后它不会影响导出统计。想核对原文，可以运行 `workkit grep examples step=export --limit 2`。

用 1,000 行合成日志并加上 `--limit 3` 时，**输入为 36,920 字节，输出为 88 字节**。运行 `python scripts/demo.py` 可复现并校验统计值。这里比较的是 UTF-8 字节数，输出不计末尾换行。实际 Token 用量、时间和费用取决于模型和调用方式。

## 安装和试用

**已有二进制压缩包**可直接解压。在解压目录打开 PowerShell，执行以下命令。

```powershell
.\workkit.exe --help-zh
.\workkit.exe grep examples failed --limit 1
.\workkit.exe verify examples --require trials.json
.\workkit.exe doctor
```

其余示例中的 `workkit` 可换成 `.\workkit.exe`，在 Unix 上换成 `./workkit`。复现演示时可执行 `python scripts/demo.py .\workkit.exe`。

**从源码安装**需要当前稳定版 Rust 和本机链接器。进入仓库根目录运行以下命令。

```sh
cargo install --path . --locked
workkit --version
workkit --help-zh
```

Windows x64 已在本机测试。仓库配置了 Windows、Linux、macOS 三个平台的持续集成。

## 从 0.1.0 升级

用 `workkit scan --help-zh` 查看子命令支持的选项。无效选项和空扩展名会报错。扫描默认读取各级 `.gitignore`，并新增跳过 `build`、`out`、`vendor`。可分别用 `--no-ignore` 和 `--no-default-excludes` 取消这两类限制。读取 Windows 云端占位文件的内容可能触发下载。DXF 默认上限为 64 MiB，可用 `--max-bytes N` 调整。

## 常用操作

| 想知道什么 | 示例命令 |
| --- | --- |
| 哪些文件占用空间最多 | `workkit scan examples --limit 3` |
| 文件名中哪里出现了 timing | `workkit find examples timing` |
| 哪些文件内容相同 | `workkit dupes examples` |
| 预览在哪一帧失败 | `workkit doc examples/notes.txt --query preview` |
| 候选版本是否全部通过且有稳定改进 | `workkit trials examples/trials.json` |
| 两张同尺寸图片的差异在什么位置 | `workkit diff-image before.png after.png --out delta.png` |
| 视频九个时间点的画面是什么 | `workkit sheet clip.mp4 --out frames.jpg` |

[命令手册](docs/commands.md)还包括图片尺寸、透明图集、音视频参数和 CAD 初筛。[智能助手配置示例](docs/agents.md)介绍如何让支持终端的助手调用 WorkKit。程序本身无需模型账户、密钥或后台服务。

## 可选组件

运行 `workkit doctor` 检查依赖，缺失时对应字段为 `null`。只安装用到的组件，程序会在 PATH 的绝对路径中查找。

| 功能 | 需要的组件 |
| --- | --- |
| PDF 文字层提取及 PDF 验收 | Python 和 PyMuPDF |
| 音视频参数、流检查 | FFprobe |
| 多图预览 | FFmpeg |
| 视频九帧图 | FFmpeg 和 FFprobe |

程序会按 PATH 顺序查找能在隔离模式下导入 PyMuPDF 的 Python。也可将 `WORKKIT_PYTHON` 设为解释器绝对路径，显式指定的路径无效时会报错。需要 PDF 功能时，可激活虚拟环境后运行 `python -m pip install pymupdf`，再用 `python -I -c "import pymupdf"` 检查。可选组件独立安装。搜索、DOCX 提取、图片尺寸和像素比较只需主程序。

## 接入自动化前

- 只处理可信本地文件。输出可能含路径、文档内容或错误信息，发给模型或提交问题前先检查。
- **退出码 0** 表示命令完成，批量操作仍要检查 `errors`、`skipped`、`limit_reached`。**退出码 1** 表示参数或处理错误，查看标准错误。**退出码 2** 表示 `verify` 或 `trials` 验收未通过，标准输出中仍有 JSON 报告。
- 预览只在指定 `--out` 时新建文件，不覆盖已有文件。查重不会删除文件。像素比较是否达标取决于 `changed_pixels` 等字段。
- [参与贡献](CONTRIBUTING.md) · [敏感问题报告](SECURITY.md) · [许可证](LICENSE)
