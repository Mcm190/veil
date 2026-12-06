"""Build one concept script into a FigCraft file and its PNGs, with the real Veil logo.

Usage: python build.py <script.py> <folder>
The script runs as `python script.py <steps.json>` and writes its steps there and, beside
them, `<steps.json>.logos`: a list of [step, x, y, size, index] for each logo, where step is
the index of the frame's node.create step and index the logo's place among the frame's
children (bottom first; null for the top). A dry run numbers the frames; the real run places
the logo into them, saves `<folder>/<folder>.figcraft` and exports one PNG per frame.
Used by start_ui.py, incall_ui.py and mobile_ui.py; the older scripts keep their own usage.
"""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

CLI = r"C:\Users\jerem\Apps\ArtCraft\figcraft-src\target\release\figcraft-cli.exe"
HERE = pathlib.Path(__file__).resolve().parent
LOGO = HERE.parents[2] / "crates" / "veil-app" / "assets" / "veil-256.png"


def run(args):
    done = subprocess.run(args, capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        sys.exit(f"{args[0]} failed:\n{done.stdout[-2000:]}\n{done.stderr[-2000:]}")
    return done.stdout


def main():
    script, folder = sys.argv[1], HERE / sys.argv[2]
    folder.mkdir(exist_ok=True)
    tmp = pathlib.Path(tempfile.mkdtemp())
    steps_path = tmp / "steps.json"
    run([sys.executable, str(HERE / script), str(steps_path)])
    steps = json.loads(steps_path.read_text(encoding="utf-8"))
    logos_path = pathlib.Path(str(steps_path) + ".logos")
    logos = json.loads(logos_path.read_text(encoding="utf-8")) if logos_path.exists() else []
    ids = {}
    if logos:
        for line in run([CLI, "run", str(steps_path), "--out", str(tmp / "dry.figcraft")]).splitlines():
            if line.startswith("{"):
                row = json.loads(line)
                if row.get("command") == "node.create":
                    ids[row["step"]] = row["result"]["id"]
    for step, x, y, size, index in logos:
        steps.append({"command": "image.place", "params": {
            "path": str(LOGO), "parent": ids[step], "x": x, "y": y, "width": size,
            "height": size, "name": "Veil logo", "mode": "fit"}})
        if index is not None:
            steps.append({"command": "node.reparent", "params": {"parent": ids[step],
                                                                 "index": index}})
    final = tmp / "final.json"
    final.write_text(json.dumps(steps, ensure_ascii=False), encoding="utf-8")
    out = folder / f"{folder.name}.figcraft"
    run([CLI, "run", str(final), "--out", str(out)])
    for old in folder.glob("*.png"):
        os.remove(old)
    run([CLI, "export", str(out), "--out", str(folder), "--format", "png", "--scale", "1"])
    print(f"{len(list(folder.glob('*.png')))} PNGs in {folder}")


if __name__ == "__main__":
    main()
