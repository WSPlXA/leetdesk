"""Compile the Java examples shown in the offline course reader and check stdout."""
import argparse
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ASSETS = Path(__file__).resolve().parents[1] / "assets"


def check(java, javac, course, source):
    if not re.fullmatch(r"[a-z0-9-]+", course["id"]):
        raise ValueError(f"Invalid course id: {course['id']}")
    with tempfile.TemporaryDirectory(prefix=f"leetdesk-{course['id']}-") as temp:
        path = Path(temp) / "Main.java"
        path.write_text(source, encoding="utf-8")
        compile_result = subprocess.run(
            [javac, "--release", "17", "-encoding", "UTF-8", path.name],
            cwd=temp, capture_output=True, text=True, encoding="utf-8", timeout=45,
        )
        compile_result.check_returncode()
        run_result = subprocess.run(
            [java, "-Dfile.encoding=UTF-8", "-cp", ".", "Main"],
            cwd=temp, capture_output=True, text=True, encoding="utf-8", timeout=15,
        )
        run_result.check_returncode()
        if run_result.stdout.strip() != course["output"].strip():
            raise ValueError(
                f"Expected:\n{course['output']}\nActual:\n{run_result.stdout}"
            )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--only", nargs="+", help="check specific course IDs")
    p.add_argument("--jobs", type=int, default=4, help="number of parallel Java compilers")
    args = p.parse_args()

    java, javac = shutil.which("java"), shutil.which("javac")
    if not java or not javac:
        raise SystemExit("JDK 17 or later is required.")
    courses = {c["id"]: c for c in json.loads((ASSETS / "curriculum.json").read_text(encoding="utf-8"))}
    examples = json.loads((ASSETS / "curriculum-java.json").read_text(encoding="utf-8"))
    if examples.keys() - courses.keys():
        raise SystemExit(f"Examples without a course: {sorted(examples.keys() - courses.keys())}")
    ids = args.only if args.only is not None else list(courses)
    if missing := set(ids) - examples.keys():
        raise SystemExit(f"Missing Java examples: {', '.join(sorted(missing))}")

    failures = []
    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        checks = [(key, executor.submit(check, java, javac, courses[key], examples[key])) for key in ids]
        for key, future in checks:
            try:
                future.result()
                print(f"PASS {key}", flush=True)
            except (subprocess.SubprocessError, ValueError) as error:
                failures.append(key)
                print(f"FAIL {key}: {getattr(error, 'stderr', None) or error}", flush=True)
    if failures:
        raise SystemExit(f"{len(failures)}/{len(ids)} Java experiments failed.")
    print(f"Validated {len(ids)} Java course experiments with --release 17.")


if __name__ == "__main__":
    main()
