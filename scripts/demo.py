"""Measure the bytes needed to report export timing statistics on a synthetic log."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    exe = sys.argv[1] if len(sys.argv) > 1 else "workkit"
    data = "".join(
        f"job={i:04d} step=export ms={i % 100 + 1} status=ok\n"
        for i in range(1000)
    ).encode("utf-8")
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "timings.txt"
        path.write_bytes(data)
        output = subprocess.check_output(
            [exe, "metrics", str(path), "ms", "--query", "step=export", "--limit", "3"]
        ).rstrip(b"\r\n")
    report = json.loads(output)
    expected = dict(count=1000, skipped=0, median=50.5, p90=90, max=100, tail=[98, 99, 100])
    if report != expected:
        raise ValueError(f"Unexpected report: {report!r}")
    print(output.decode("utf-8"))
    print(f"{len(data):,} input bytes -> {len(output)} JSON bytes (excluding final newline)")


if __name__ == "__main__":
    main()
