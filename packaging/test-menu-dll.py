"""Load the actual x64 menu DLL. Use real Shell items without installing or invoking a verb."""
import argparse
import ctypes as c
from pathlib import Path
from tempfile import TemporaryDirectory
from uuid import UUID
from zipfile import ZipFile

PTR, DWORD, HR = c.c_void_p, c.c_uint32, c.c_long


def guid(text):
    return (c.c_byte * 16).from_buffer_copy(UUID(text).bytes_le)


def check(result):
    if result < 0:
        raise OSError(f"HRESULT {result:#x}")


def call(obj, slot, signature=(), *args):
    # IUnknown and Windows SDK IExplorerCommand / IEnumExplorerCommand method order.
    methods = c.cast(obj, c.POINTER(c.POINTER(PTR))).contents
    return c.WINFUNCTYPE(HR, PTR, *signature)(methods[slot])(obj, *args)


def shell_array(paths, shell, ole):
    ids = (PTR * len(paths))()
    try:
        for index, path in enumerate(paths):
            item = PTR()
            check(shell.SHParseDisplayName(str(path), None, c.byref(item), 0, None))
            ids[index] = item
        array = PTR()
        check(shell.SHCreateShellItemArrayFromIDLists(len(paths), ids, c.byref(array)))
        return array
    finally:
        for item in ids:
            ole.CoTaskMemFree(PTR(item))


def exercise(library, folder, shell, ole):
    root_id = guid("3e5a9c24-7b18-4e63-9d2a-6f0b8c4e1d57")
    factory_id = guid("00000001-0000-0000-c000-000000000046")
    command_id = guid("a08ce4d0-fa25-44ab-b57c-c7b1c323e0b9")
    factory, root, enum = PTR(), PTR(), PTR()
    children, actual = (PTR * 2)(), DWORD()
    check(library.DllGetClassObject(root_id, factory_id, c.byref(factory)))
    check(call(factory, 3, (PTR, PTR, PTR), None, command_id, c.byref(root)))
    flags = DWORD()
    check(call(root, 9, (PTR,), c.byref(flags)))
    if not flags.value & 1:
        raise AssertionError("Missing subcommands")
    check(call(root, 10, (PTR,), c.byref(enum)))
    check(call(enum, 3, (DWORD, PTR, PTR), 2, children, c.byref(actual)))
    if actual.value != 2:
        raise AssertionError("Expected two verbs")
    commands = [root, PTR(children[0]), PTR(children[1])]
    for cmd, title in zip(commands, ["操作", "压缩", "打开"]):
        text = PTR()
        check(call(cmd, 3, (PTR, PTR), None, c.byref(text)))
        value = c.wstring_at(text)
        ole.CoTaskMemFree(text)
        if title not in value:
            raise AssertionError(value)

    plain = folder / "文档 01.txt"
    plain.write_text("test")
    archive = folder / "备份 01.ZIP"
    with ZipFile(archive, "w") as z:
        z.write(plain, plain.name)
    directory = folder / "Folder.zip"
    directory.mkdir()
    cases = [("empty", [], [2, 2, 2]), ("file", [plain], [0, 0, 2]),
             ("zip", [archive], [0, 0, 0]), ("multiselect", [archive, plain], [0, 0, 2]),
             ("directory with .zip suffix", [directory], [0, 0, 2])]
    for ext in ["csa", "rar", "7z", "tar", "gz", "tgz", "xz", "bz2", "zst", "lz4",
                "br", "sz", "iso", "cab", "lzh", "cpio", "deb", "rpm", "wim", "img", "lha", "udeb", "swm", "esd",
                "Z01", "z99", "001", "099"]:
        path = folder / ("selection." + ext)
        path.touch()
        cases.append((ext, [path], [0, 0, 0]))
    for ext in ["000", "z00", "01", "2026", "txt"]:
        path = folder / ("other." + ext)
        path.touch()
        cases.append((ext, [path], [0, 0, 2]))
    failures = []
    for label, paths, expected in cases:
        array = shell_array(paths, shell, ole) if paths else None
        values = []
        for command in commands:
            result = DWORD()
            check(call(command, 7, (PTR, c.c_int, PTR), array, 0, c.byref(result)))
            values.append(result.value)
        if array:
            call(array, 2)
        if values != expected:
            failures.append((label, expected, values))
    for obj in [*reversed(commands), enum, factory]:
        call(obj, 2)
    if library.DllCanUnloadNow() != 0:
        raise AssertionError("COM object retained")
    print("Actual Shell selections", len(cases), "failures", failures)
    if failures:
        raise SystemExit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dll", type=Path, default=Path(__file__).resolve().parents[1] /
                        "menu/target/release/MioCompressionMenu.dll")
    args = parser.parse_args()
    ole, shell = c.WinDLL("ole32.dll"), c.WinDLL("shell32.dll")
    check(ole.CoInitializeEx(None, 2))
    try:
        with TemporaryDirectory() as tmp:
            exercise(c.WinDLL(str(args.dll.resolve())), Path(tmp), shell, ole)
    finally:
        ole.CoUninitialize()
