"""Check that Linux wheels need nothing newer than their platform tag allows.

Usage: python check_linux_wheel_tags.py <wheel> [<wheel> ...]   (needs pyelftools)

Reads every ELF shared object in each wheel directly, without resolving libraries on the
host (auditwheel's ldd step fails on runners whose library paths hold non-ELF files):

- manylinux2014 / manylinux_2_17 wheels: every GLIBC_x.y symbol version needed is at most
  2.17, and the libraries needed are only those manylinux2014 allows;
- musllinux_1_2 wheels: no GLIBC symbol version is needed, and libc is musl's.
"""
import io
import re
import sys
import zipfile

from elftools.elf.dynamic import DynamicSection
from elftools.elf.elffile import ELFFile
from elftools.elf.gnuversions import GNUVerNeedSection

# PEP 599 (manylinux2014) external library allowlist.
MANYLINUX2014_LIBS = {
    "libgcc_s.so.1", "libstdc++.so.6", "libm.so.6", "libdl.so.2", "librt.so.1", "libc.so.6",
    "libnsl.so.1", "libutil.so.1", "libpthread.so.0", "libresolv.so.2", "libX11.so.6",
    "libXext.so.6", "libXrender.so.1", "libICE.so.6", "libSM.so.6", "libGL.so.1",
    "libgobject-2.0.so.0", "libgthread-2.0.so.0", "libglib-2.0.so.0", "ld-linux-x86-64.so.2",
}


def elf_needs(data):
    elf = ELFFile(io.BytesIO(data))
    needed, versions = set(), set()
    for section in elf.iter_sections():
        if isinstance(section, DynamicSection):
            needed |= {t.needed for t in section.iter_tags() if t.entry.d_tag == "DT_NEEDED"}
        if isinstance(section, GNUVerNeedSection):
            for _, auxes in section.iter_versions():
                versions |= {a.name for a in auxes}
    return needed, versions


def check(path):
    problems = []
    musl = "musllinux_1_2" in path
    if not musl and "manylinux_2_17" not in path and "manylinux2014" not in path:
        return [f"{path}: not a manylinux2014 or musllinux_1_2 wheel"]
    shared = 0
    with zipfile.ZipFile(path) as wheel:
        for name in wheel.namelist():
            if not re.search(r"\.so(\.\d+)*$", name):
                continue
            shared += 1
            needed, versions = elf_needs(wheel.read(name))
            glibc = sorted({tuple(map(int, v.split("_", 1)[1].split("."))) for v in versions if v.startswith("GLIBC_")})
            print(f"{name}: needs {sorted(needed)}; newest GLIBC {glibc[-1] if glibc else None}")
            if musl:
                if glibc:
                    problems.append(f"{name}: musllinux wheel needs GLIBC {glibc[-1]}")
                if any(lib.startswith("libc.so.6") for lib in needed):
                    problems.append(f"{name}: musllinux wheel links glibc")
            else:
                if glibc and glibc[-1] > (2, 17):
                    problems.append(f"{name}: needs GLIBC {glibc[-1]}, manylinux2014 allows 2.17")
                extra = sorted(needed - MANYLINUX2014_LIBS)
                if extra:
                    problems.append(f"{name}: links libraries outside manylinux2014: {extra}")
    if not shared:
        problems.append(f"{path}: no shared object found")
    return problems


def main():
    problems = [p for wheel in sys.argv[1:] for p in check(wheel)]
    if not sys.argv[1:]:
        problems.append("no wheels given")
    if problems:
        sys.exit("\n".join(problems))
    print(f"{len(sys.argv) - 1} Linux wheel(s) match their platform tags")


if __name__ == "__main__":
    main()
