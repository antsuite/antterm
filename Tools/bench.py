"""Mide antterm-core y compara medianas en la misma máquina."""
import argparse
import hashlib
import json
import platform
import statistics
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def run(*cmd):
    return subprocess.check_output(cmd, cwd=ROOT, text=True).strip()


def cpu():
    if platform.system() == "Darwin":
        return run("sysctl", "-n", "machdep.cpu.brand_string")
    for line in Path("/proc/cpuinfo").read_text().splitlines():
        if line.startswith("model name"):
            return line.split(":", 1)[1].strip()
    return platform.machine()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare", type=Path, help="informe JSON anterior")
    parser.add_argument("--output", type=Path, help="nuevo informe JSON")
    args = parser.parse_args()
    now = datetime.now(timezone.utc)
    output = args.output or ROOT / "build/bench" / now.strftime("%Y%m%dT%H%M%S%fZ.json")
    if output.exists():
        parser.error(f"Ya existe {output}. Elige otro nombre para conservar la referencia.")
    env = {
        "suite": hashlib.sha256((ROOT / "rust/core/benches/motor.rs").read_bytes()).hexdigest(),
        "platform": platform.platform(),
        "cpu": cpu(),
        "rustc": run("rustc", "-Vv"),
    }
    previous = {}
    if args.compare:
        base = json.loads(args.compare.read_text())
        if base["environment"] != env:
            parser.error("La suite, el sistema, la CPU o el compilador son distintos.")
        previous = base["cases"]
    report = {
        "utc": now.isoformat(),
        "commit": run("git", "rev-parse", "HEAD"),
        "dirty": bool(run("git", "status", "--porcelain")),
        "environment": env,
        "cases": {},
    }
    rows = run("cargo", "bench", "--locked", "--manifest-path", "rust/Cargo.toml",
               "-p", "antterm-core", "--bench", "motor")
    print(f"{'Caso':24} {'Mediana ms':>12} {'MAD ms':>11} {'Cambio':>10}")
    for row in rows.splitlines():
        name, batch, *samples = row.split("\t")
        times = [int(s) / int(batch) for s in samples]
        median = statistics.median(times)
        mad = statistics.median(abs(t - median) for t in times)
        report["cases"][name] = dict(batch=int(batch), samples_ns=times,
                                     median_ns=median, mad_ns=mad)
        delta = ""
        if previous:
            delta = f"{median / previous[name]['median_ns'] - 1:+.1%}"
        print(f"{name:24} {median / 1e6:12.4f} {mad / 1e6:11.4f} {delta:>10}")
    output.parent.mkdir(exist_ok=True, parents=True)
    with output.open("x") as f:
        json.dump(report, f, indent=2)
        f.write("\n")
    print(output)


if __name__ == "__main__":
    main()
