#!/usr/bin/env python3
"""Stage the save editor with the smallest Python it can run on.

Copies bridge.py, the engine and its data files, and (on Windows) a private
Python made of the interpreter, its DLLs and only the standard library
modules the editor can import, found with modulefinder. A ._pth file pins
sys.path so the user's own Python installation and site-packages never load.
Prints the staged files, relative to the output folder, one per line.
"""

import argparse
import modulefinder
import os
from pathlib import Path
import shutil
import sys
import sysconfig

ENGINE_DATA = ("bodysliders.json",)
MAP_DATA = "ui/map/ground.bin.gz"
ALWAYS = ("encodings",)


def copy(src: Path, dest: Path, staged: list[Path], root: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest)
    staged.append(dest.relative_to(root))


def stage_editor(repo: Path, out: Path, staged: list[Path]) -> None:
    engine = repo / "third_party" / "save-garage" / "engine"
    for path in sorted((repo / "launcher" / "save-editor").glob("*.py")):
        copy(path, out / path.name, staged, out)
    for path in sorted(engine.iterdir()):
        if path.suffix == ".py" or path.name in ENGINE_DATA:
            copy(path, out / "engine" / path.name, staged, out)
    copy(repo / "third_party" / "save-garage" / MAP_DATA, out / MAP_DATA, staged, out)


def stdlib_modules(out: Path) -> list[Path]:
    lib = Path(sysconfig.get_paths()["stdlib"])
    finder = modulefinder.ModuleFinder(path=[str(out), str(out / "engine"), *sys.path])
    finder.run_script(str(out / "bridge.py"))
    for folder in (out, out / "engine"):
        for name in os.listdir(folder):
            if name.endswith(".py") and name != "bridge.py":
                finder.import_hook(name[:-3])
    files: set[Path] = set()
    for name in ALWAYS:
        files.update(p for p in (lib / name).rglob("*.py"))
    for module in finder.modules.values():
        if not module.__file__:
            continue
        path = Path(module.__file__)
        try:
            path.relative_to(lib)
        except ValueError:
            continue
        if "site-packages" in path.parts or "test" in path.relative_to(lib).parts[:1]:
            continue
        files.add(path)
        if module.__path__:
            files.add(path.parent / "__init__.py")
    return sorted(files)


def stage_python(out: Path, staged: list[Path]) -> None:
    base = Path(sys.base_prefix)
    lib = Path(sysconfig.get_paths()["stdlib"])
    dest = out / "python"
    version = f"{sys.version_info.major}{sys.version_info.minor}"
    for name in ("python.exe", f"python{version}.dll", "python3.dll", "vcruntime140.dll",
                 "vcruntime140_1.dll", "LICENSE.txt"):
        copy(base / name, dest / name, staged, out)
    finder_files = stdlib_modules(out)
    for path in finder_files:
        copy(path, dest / "Lib" / path.relative_to(lib), staged, out)
    dlls = base / "DLLs"
    for module in ("_uuid",):
        pyd = next(dlls.glob(f"{module}.pyd"), None)
        if pyd:
            copy(pyd, dest / "DLLs" / pyd.name, staged, out)
    pth = dest / f"python{version}._pth"
    pth.write_text("Lib\nDLLs\n", encoding="ascii")
    staged.append(pth.relative_to(out))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("repo", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--no-python", action="store_true")
    args = parser.parse_args()
    if args.out.exists():
        raise SystemExit(f"{args.out} already exists")
    staged: list[Path] = []
    stage_editor(args.repo, args.out, staged)
    if not args.no_python:
        if os.name != "nt":
            raise SystemExit("The private Python is only staged on Windows")
        stage_python(args.out, staged)
    for path in staged:
        print(path.as_posix())


if __name__ == "__main__":
    main()
