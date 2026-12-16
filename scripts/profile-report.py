"""Name where a LARP_PROFILE run's CPU time went, as a Markdown report.

The profile (crates/larp-gpu/src/profiler.rs) holds sampled code addresses
of the title's threads and of the layer's frame threads. The report splits
each group's samples by part (game code, the layer, D3D12, the graphics
driver, Windows), lists the busiest threads, and names the layer's hottest
functions and source lines from moonshine-runtime.pdb through Windows' own dbghelp.dll.
Game code is named by function start, from the title image's unwind table.

Only samples taken while the game was in play count, when the profile knows
the play state; --all counts every sample.

The layer is named only from the moonshine-runtime.exe the profile ran: the --exe given
(by default the one the profile names, then the build output) must have the
same link time, with its moonshine-runtime.pdb beside it or where it was built.
Exit 0 on a report, 2 on unreadable input.
"""

from __future__ import annotations

import argparse
import bisect
import ctypes
from collections import Counter, defaultdict
from dataclasses import dataclass
from pathlib import Path
import struct
import sys

WINDOWS = {
    "ntdll.dll", "kernel32.dll", "kernelbase.dll", "win32u.dll", "user32.dll", "gdi32.dll",
    "gdi32full.dll", "ucrtbase.dll", "combase.dll", "rpcrt4.dll", "sechost.dll", "advapi32.dll",
    "ws2_32.dll", "bcrypt.dll", "bcryptprimitives.dll", "msvcrt.dll", "winmm.dll", "powrprof.dll",
    "cfgmgr32.dll", "setupapi.dll", "ole32.dll", "oleaut32.dll", "shell32.dll", "shlwapi.dll",
    "imm32.dll", "dwmapi.dll", "uxtheme.dll", "xinput1_4.dll", "hid.dll", "dinput8.dll",
    "mmdevapi.dll", "audioses.dll", "avrt.dll", "wintypes.dll", "windows.storage.dll",
}
D3D12 = {"d3d12.dll", "d3d12core.dll", "d3d12sdklayers.dll", "dxgi.dll", "dxcore.dll"}
DRIVERS = ("nvwgf2", "nvldumd", "nvgpucomp", "amdxc", "amdxx", "amdihk", "igd12", "igc64",
           "igdgmm", "igdumd", "igd10i", "igdml")
UPSCALERS = ("nvngx", "sl.", "libxess", "amd_fidelityfx", "ffx_")

PARTS = [
    ("game", "Game code"),
    ("layer", "Our layer"),
    ("d3d12", "D3D12 and DXGI"),
    ("driver", "Graphics driver"),
    ("upscaler", "Upscalers"),
    ("windows", "Windows"),
    ("other", "Other modules"),
    ("none", "Outside any module"),
]
GROUPS = [("title", "Title threads"), ("layer", "Layer frame threads")]


@dataclass(frozen=True)
class Module:
    base: int
    size: int
    link_time: int
    path: str

    @property
    def name(self) -> str:
        return self.path.replace("/", "\\").rsplit("\\", 1)[-1]


@dataclass
class Profile:
    period_us: int
    visits: int
    elapsed_ms: int
    modules: list[Module]
    threads: dict[int, tuple[str, str]]
    samples: list[tuple[int, str, int, int]]


def load(path: Path) -> Profile:
    meta: dict[str, int] = {}
    modules: list[Module] = []
    threads: dict[int, tuple[str, str]] = {}
    samples: list[tuple[int, str, int, int]] = []
    with path.open(encoding="utf-8", errors="replace") as lines:
        for number, line in enumerate(lines, 1):
            kind, _, rest = line.rstrip("\r\n").partition(",")
            try:
                if kind == "sample":
                    tid, play, at, count = rest.split(",")
                    samples.append((int(tid), play, int(at, 16), int(count)))
                elif kind == "module":
                    base, size, time, module = rest.split(",", 3)
                    modules.append(Module(int(base, 16), int(size, 16), int(time, 16), module))
                elif kind == "thread":
                    tid, group, name = rest.split(",", 2)
                    threads[int(tid)] = (group, name)
                elif kind == "larp-profile":
                    if rest != "1":
                        raise ValueError(f"version {rest} is not one this script reads")
                elif kind in ("period_us", "visits", "elapsed_ms"):
                    meta[kind] = int(rest)
                elif kind:
                    raise ValueError(f"unknown line kind {kind!r}")
            except ValueError as error:
                raise ValueError(f"{path}:{number}: {error}") from None
    if "visits" not in meta:
        raise ValueError(f"{path}: not a profile, or written before its first 10 seconds")
    modules.sort(key=lambda m: m.base)
    return Profile(meta.get("period_us", 0), meta["visits"], meta.get("elapsed_ms", 0),
                   modules, threads, samples)


class Modules:
    def __init__(self, modules: list[Module]):
        self.modules = modules
        self.bases = [m.base for m in modules]

    def find(self, at: int) -> Module | None:
        i = bisect.bisect_right(self.bases, at) - 1
        if i >= 0 and at < self.modules[i].base + self.modules[i].size:
            return self.modules[i]
        return None


def part_of(module: Module | None, ours: str) -> str:
    if module is None:
        return "none"
    name = module.name.lower()
    if name == ours:
        return "layer"
    if name.startswith("larp-image-"):
        return "game"
    if name in D3D12:
        return "d3d12"
    if name.startswith(DRIVERS):
        return "driver"
    if name.startswith(UPSCALERS):
        return "upscaler"
    if name in WINDOWS or name.startswith(("api-ms-win", "msvcp", "vcruntime")):
        return "windows"
    return "other"


def pe_link_time(path: Path) -> int | None:
    try:
        with path.open("rb") as f:
            f.seek(0x3C)
            (pe,) = struct.unpack("<I", f.read(4))
            f.seek(pe + 8)
            (time,) = struct.unpack("<I", f.read(4))
            return time
    except (OSError, struct.error):
        return None


def unwind_ranges(path: Path) -> list[tuple[int, int]]:
    """The image's function ranges (start and end RVAs) from its exception directory."""
    try:
        with path.open("rb") as f:
            f.seek(0x3C)
            (pe,) = struct.unpack("<I", f.read(4))
            f.seek(pe + 4)
            _, sections, _, _, _, optional_size, _ = struct.unpack("<HHIIIHH", f.read(20))
            optional = f.read(optional_size)
            if struct.unpack_from("<H", optional, 0)[0] != 0x20B:
                return []
            rva, size = struct.unpack_from("<II", optional, 112 + 3 * 8)
            table = []
            for _ in range(sections):
                header = f.read(40)
                vsize, vaddr, raw_size, raw_at = struct.unpack_from("<IIII", header, 8)
                table.append((vaddr, max(vsize, raw_size), raw_at))
            for vaddr, span, raw_at in table:
                if vaddr <= rva < vaddr + span:
                    f.seek(raw_at + rva - vaddr)
                    data = f.read(size)
                    break
            else:
                return []
    except (OSError, struct.error):
        return []
    return sorted((b, e) for b, e, _ in struct.iter_unpack("<III", data[: len(data) // 12 * 12]))


def system_dir() -> str:
    buffer = ctypes.create_unicode_buffer(260)
    ctypes.windll.kernel32.GetSystemDirectoryW(buffer, 260)
    return buffer.value


class Symbols:
    """moonshine-runtime.exe's functions and lines, through dbghelp."""

    class SymbolInfo(ctypes.Structure):
        _fields_ = [("SizeOfStruct", ctypes.c_uint32), ("TypeIndex", ctypes.c_uint32),
                    ("Reserved", ctypes.c_uint64 * 2), ("Index", ctypes.c_uint32),
                    ("Size", ctypes.c_uint32), ("ModBase", ctypes.c_uint64),
                    ("Flags", ctypes.c_uint32), ("Value", ctypes.c_uint64),
                    ("Address", ctypes.c_uint64), ("Register", ctypes.c_uint32),
                    ("Scope", ctypes.c_uint32), ("Tag", ctypes.c_uint32),
                    ("NameLen", ctypes.c_uint32), ("MaxNameLen", ctypes.c_uint32),
                    ("Name", ctypes.c_wchar * 1)]

    class Line(ctypes.Structure):
        _fields_ = [("SizeOfStruct", ctypes.c_uint32), ("Key", ctypes.c_void_p),
                    ("LineNumber", ctypes.c_uint32), ("FileName", ctypes.c_wchar_p),
                    ("Address", ctypes.c_uint64)]

    class ModuleInfo(ctypes.Structure):
        _fields_ = [("SizeOfStruct", ctypes.c_uint32), ("BaseOfImage", ctypes.c_uint64),
                    ("ImageSize", ctypes.c_uint32), ("TimeDateStamp", ctypes.c_uint32),
                    ("CheckSum", ctypes.c_uint32), ("NumSyms", ctypes.c_uint32),
                    ("SymType", ctypes.c_uint32), ("ModuleName", ctypes.c_wchar * 32),
                    ("ImageName", ctypes.c_wchar * 256), ("LoadedImageName", ctypes.c_wchar * 256),
                    ("LoadedPdbName", ctypes.c_wchar * 256)]

    BASE = 0x140000000
    NAME_ROOM = 1024

    def __init__(self, exe: Path):
        self.dbghelp = ctypes.WinDLL(str(Path(system_dir()) / "dbghelp.dll"))
        d = self.dbghelp
        d.SymLoadModuleExW.restype = ctypes.c_uint64
        d.SymLoadModuleExW.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_wchar_p,
                                       ctypes.c_wchar_p, ctypes.c_uint64, ctypes.c_uint32,
                                       ctypes.c_void_p, ctypes.c_uint32]
        d.SymFromAddrW.argtypes = [ctypes.c_void_p, ctypes.c_uint64,
                                   ctypes.POINTER(ctypes.c_uint64), ctypes.c_void_p]
        d.SymGetLineFromAddrW64.argtypes = [ctypes.c_void_p, ctypes.c_uint64,
                                            ctypes.POINTER(ctypes.c_uint32), ctypes.c_void_p]
        d.SymGetModuleInfoW64.argtypes = [ctypes.c_void_p, ctypes.c_uint64, ctypes.c_void_p]
        self.handle = ctypes.c_void_p(0x4C415250)
        # Undecorated names, lines, and no dialogs.
        d.SymSetOptions(0x2 | 0x10 | 0x200 | 0x80000)
        if not d.SymInitializeW(self.handle, str(exe.parent), False):
            raise OSError("dbghelp did not start")
        if not d.SymLoadModuleExW(self.handle, None, str(exe), None, self.BASE, 0, None, 0):
            raise OSError(f"dbghelp could not load {exe}")
        info = self.ModuleInfo()
        info.SizeOfStruct = ctypes.sizeof(info)
        d.SymGetModuleInfoW64(self.handle, self.BASE, ctypes.byref(info))
        if info.SymType != 3:
            raise OSError(f"no moonshine-runtime.pdb matching {exe}")
        self.buffer = ctypes.create_string_buffer(ctypes.sizeof(self.SymbolInfo) + 2 * self.NAME_ROOM)
        self.info = ctypes.cast(self.buffer, ctypes.POINTER(self.SymbolInfo)).contents

    def function(self, rva: int) -> tuple[str, int] | None:
        self.info.SizeOfStruct = ctypes.sizeof(self.SymbolInfo)
        self.info.MaxNameLen = self.NAME_ROOM
        displacement = ctypes.c_uint64()
        if not self.dbghelp.SymFromAddrW(self.handle, self.BASE + rva, ctypes.byref(displacement),
                                         self.buffer):
            return None
        at = ctypes.addressof(self.info) + self.SymbolInfo.Name.offset
        return ctypes.wstring_at(at, self.info.NameLen), rva - displacement.value

    def line(self, rva: int) -> tuple[str, int] | None:
        line = self.Line()
        line.SizeOfStruct = ctypes.sizeof(line)
        displacement = ctypes.c_uint32()
        if not self.dbghelp.SymGetLineFromAddrW64(self.handle, self.BASE + rva,
                                                  ctypes.byref(displacement), ctypes.byref(line)):
            return None
        return line.FileName, line.LineNumber


def short(path: str) -> str:
    path = path.replace("\\", "/")
    for marker in ("/crates/", "/apps/", "/rustc/", "/.cargo/registry/src/"):
        if marker in path:
            return marker.strip("/").split("/")[0] + "/" + path.split(marker, 1)[1]
    return path.rsplit("/", 1)[-1]


def pct(part: int, whole: int) -> str:
    return f"{100 * part / whole:.1f}%" if whole else "-"


def report(profile: Profile, exe: Path | None, ours: str, count_all: bool, top: int) -> str:
    modules = Modules(profile.modules)
    known_play = any(play != "-" for _, play, _, _ in profile.samples)
    counted = [s for s in profile.samples if count_all or not known_play or s[1] == "1"]
    total = sum(c for *_, c in counted)
    out: list[str] = ["# CPU profile", ""]
    seconds = profile.elapsed_ms / 1000
    out.append(f"{seconds:.0f} s sampled, {profile.visits} visits about every "
               f"{profile.period_us / 1000:g} ms. {sum(c for *_, c in profile.samples)} samples, "
               f"{total} counted here "
               + ("(all of them)." if count_all or not known_play else "(those in play).")
               + ("" if known_play else " The play state was never known, so every sample counts."))
    groups_seen = Counter(group for group, _ in profile.threads.values())
    out.append(f"Threads sampled: {groups_seen['title']} of the title's, "
               f"{groups_seen['layer']} of the layer's frame threads.")
    out.append("")
    out.append("A sample is a thread caught running, or just stopped running, at an address, "
               "so shares approximate CPU time. Windows includes threads caught as they began "
               "to wait.")
    out.append("")

    by_group = defaultdict(Counter)
    by_thread = defaultdict(Counter)
    layer_at = defaultdict(Counter)
    game_at = defaultdict(Counter)
    module_hits = Counter()
    for tid, _, at, count in counted:
        group = profile.threads.get(tid, ("title", ""))[0]
        module = modules.find(at)
        part = part_of(module, ours)
        by_group[group][part] += count
        by_thread[tid][part] += count
        if part == "layer":
            layer_at[at - module.base][group] += count
        elif part == "game":
            game_at[(module, at - module.base)][group] += count
        if part not in ("game", "layer"):
            module_hits[module.name if module else "(none)"] += count

    out += ["## Where each group's time went", "",
            "| Part | " + " | ".join(label for _, label in GROUPS) + " | Both |",
            "|---|" + "---|" * (len(GROUPS) + 1)]
    for key, label in PARTS:
        cells = [pct(by_group[g][key], sum(by_group[g].values())) for g, _ in GROUPS]
        both = sum(by_group[g][key] for g, _ in GROUPS)
        if both:
            out.append(f"| {label} | " + " | ".join(cells) + f" | {pct(both, total)} |")
    out.append("")

    out += ["## Busiest threads", "",
            "| Thread | Group | Share of counted samples | Game | Layer | D3D12 | Driver | Windows |",
            "|---|---|---|---|---|---|---|---|"]
    for tid, parts in sorted(by_thread.items(), key=lambda kv: -sum(kv[1].values()))[:15]:
        group, name = profile.threads.get(tid, ("?", ""))
        n = sum(parts.values())
        cells = [pct(parts[p], n) for p in ("game", "layer", "d3d12", "driver", "windows")]
        out.append(f"| {name or tid} | {group} | {pct(n, total)} | " + " | ".join(cells) + " |")
    out.append("")

    out += ["## Our layer's hottest functions", ""]
    symbols = None
    layer_module = next((m for m in profile.modules if m.name.lower() == ours), None)
    if layer_module is None:
        out += [f"No {ours} among the profile's modules.", ""]
    else:
        candidates = [exe] if exe else [Path(layer_module.path), DEFAULT_EXE]
        problems = []
        for candidate in candidates:
            if not candidate.is_file():
                problems.append(f"{candidate}: not found")
                continue
            if pe_link_time(candidate) != layer_module.link_time:
                problems.append(f"{candidate}: a different build (link time)")
                continue
            try:
                symbols = Symbols(candidate)
                break
            except OSError as error:
                problems.append(str(error))
        if symbols is None:
            out += ["The layer's functions cannot be named: " + "; ".join(problems) + ".", ""]
    if symbols:
        functions = defaultdict(Counter)
        names = {}
        start_of = {}
        for rva, groups in layer_at.items():
            found = symbols.function(rva)
            key = found[1] if found else rva & ~0xFFF
            names.setdefault(key, found[0] if found else f"{ours}+0x{key:x}")
            start_of[rva] = key
            functions[key].update(groups)
        ranked = sorted(functions.items(), key=lambda kv: -sum(kv[1].values()))
        out += ["Share of all counted samples.", "",
                "| Function | Title threads | Layer frame threads | Both |", "|---|---|---|---|"]
        for start, groups in ranked[:top]:
            name = names[start].replace("|", "\\|")
            out.append(f"| `{name}` | {pct(groups['title'], total)} | "
                       f"{pct(groups['layer'], total)} | {pct(sum(groups.values()), total)} |")
        out.append("")
        out += ["### Hottest lines of the top ten", ""]
        for start, groups in ranked[:10]:
            lines = Counter()
            for rva, g in layer_at.items():
                if start_of[rva] == start:
                    where = symbols.line(rva)
                    lines[f"{short(where[0])}:{where[1]}" if where else f"+0x{rva - start:x}"] += sum(g.values())
            n = sum(groups.values())
            spots = ", ".join(f"{spot} ({pct(c, n)})" for spot, c in lines.most_common(4))
            out.append(f"- `{names[start]}`: {spots}")
        out.append("")

    out += ["## Hottest game functions", ""]
    ranges = {}
    game_functions = defaultdict(Counter)
    for (module, rva), groups in game_at.items():
        if module.path not in ranges:
            ranges[module.path] = unwind_ranges(Path(module.path))
        table = ranges[module.path]
        i = bisect.bisect_right(table, (rva, 0xFFFFFFFF)) - 1
        start = table[i][0] if i >= 0 and table[i][0] <= rva < table[i][1] else rva & ~0xFFF
        game_functions[f"{module.name}+0x{start:x}"].update(groups)
    if game_functions:
        out += ["Share of all counted samples. Named by image and function start; the title's "
                "images carry no names.", "",
                "| Function | Title threads | Layer frame threads |", "|---|---|---|"]
        for name, groups in sorted(game_functions.items(), key=lambda kv: -sum(kv[1].values()))[:15]:
            out.append(f"| {name} | {pct(groups['title'], total)} | {pct(groups['layer'], total)} |")
    else:
        out.append("No samples in game code.")
    out.append("")

    out += ["## Other modules", ""]
    if module_hits:
        out += ["| Module | Share of counted samples |", "|---|---|"]
        for name, count in module_hits.most_common(12):
            out.append(f"| {name} | {pct(count, total)} |")
    else:
        out.append("No samples outside the game and the layer.")
    out.append("")
    return "\n".join(out)


DEFAULT_EXE = Path(__file__).resolve().parent.parent / "target" / "x86_64-pc-windows-msvc" / "release" / "moonshine-runtime.exe"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("profile", type=Path)
    parser.add_argument("--exe", type=Path, help="the moonshine-runtime.exe the profile ran")
    parser.add_argument("--ours", default="moonshine-runtime.exe", help="the layer's module name")
    parser.add_argument("--all", action="store_true", help="count samples outside play too")
    parser.add_argument("--top", type=int, default=40, help="layer functions to list")
    parser.add_argument("--out", type=Path, help="write the report here instead of printing it")
    args = parser.parse_args()
    try:
        profile = load(args.profile)
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2
    text = report(profile, args.exe, args.ours.lower(), args.all, args.top)
    if args.out:
        args.out.write_text(text + "\n", encoding="utf-8")
    else:
        sys.stdout.reconfigure(encoding="utf-8")
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
