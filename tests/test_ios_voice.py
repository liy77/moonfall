"""Run the actual MoonFall ARM64 instructions with UIKit and speech test doubles."""
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
IOS = ROOT / "ios" / "voice"


def run(*cmd):
    return subprocess.check_output(cmd, text=True, cwd=ROOT)


def image(directory, target, sdk, platform, source=IOS / "voice.mika"):
    # Give each external API a unique address. Only the app is under test.
    obj, stub, binary = (directory / x for x in ["voice.o", "api.o", "voice"])
    run(os.getenv("MIKASA", "mikasa"), "build", "--backend", "native",
        "--target", target, source, "-o", obj)
    api = {line.split()[-1] for line in run("llvm-nm", "-u", obj).splitlines()}
    assembly = directory / "api.s"
    assembly.write_text(".text\n" + "".join(f".globl {s}\n{s}: ret\n" for s in sorted(api)))
    run("clang", "-target", sdk, "-c", assembly, "-o", stub)
    run(shutil.which("ld64.lld") or "ld64.lld", "-arch", "arm64", "-platform_version", platform, "16.0", "16.0",
        "-e", "_mikasa_main", obj, stub, "-o", binary, "-fatal_warnings")
    symbols = {}
    for line in run("llvm-nm", binary).splitlines():
        address, _, name = line.split(maxsplit=2)
        symbols[name] = int(address, 16)
    return binary.read_bytes(), symbols, {symbols[name]: name[1:] for name in api}


def machine(data, symbols):
    from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM
    from unicorn.arm64_const import UC_ARM64_REG_LR, UC_ARM64_REG_SP

    cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
    offset = 32
    for _ in range(struct.unpack_from("<I", data, 16)[0]):
        cmd, size = struct.unpack_from("<II", data, offset)
        if cmd == 0x19:
            vm, length, pos, count = struct.unpack_from("<4Q", data, offset + 24)
            if count:
                cpu.mem_map(vm, (length + 4095) & ~4095)
                cpu.mem_write(vm, data[pos:pos + count])
        offset += size
    cpu.mem_map(0x100000, 0x100000)
    cpu.reg_write(UC_ARM64_REG_SP, 0x1ffff0)
    cpu.reg_write(UC_ARM64_REG_LR, 0x100000)
    cpu.mem_write(symbols["_mikasa_stack_limit"], struct.pack("<Q", 0x110000))
    return cpu


def simulate(data, symbols, calls):
    from unicorn import UC_HOOK_CODE
    from unicorn.arm64_const import UC_ARM64_REG_X0, UC_ARM64_REG_PC

    cpu = machine(data, symbols)
    events = iter([-2, 5, 4, 7, 5, 6, -4, -2, 7, 5, -4, -3])
    sizes = iter([(320, 280), (844, 340)])
    state = dict(size=(390, 760), text=False, status=[], speeds=[], buttons={}, rows=[], frames={}, face=[])
    def cstr(address):
        return bytes(cpu.mem_read(address, 128)).split(b"\0")[0].decode()

    def check_layout():
        frames = state["frames"]
        w, h = state["size"]
        assert frames[0] == (0, 0, w, h)
        assert len(frames) == 8
        for i in range(1, 8):
            x, y, width, height = frames[i]
            assert x >= 0 and y >= 0 and width > 0 and height > 0
            assert x + width <= w - 24 and y + height <= state["doc"]
        assert frames[5][0] + frames[5][2] <= frames[6][0]
        state["rows"].append((w, h))

    def handle(cpu, address, size, context):
        name = calls[address]
        a, b, c, d, e = [cpu.reg_read(UC_ARM64_REG_X0 + i) for i in range(5)]
        result = 0
        if name == "UINativeApp_Begin":
            assert cstr(a) == "MoonFall" and (b, c, d) == (390, 760, 2)
            state["count"] = 0
        elif name == "UINativeApp_Add":
            result = state["count"]
            assert a == [9, 6, 1, 1, 32, 2, 2, 2][result]
            assert b & 0xffffffff == (0 if result else 0xffffffff)
            state["count"] += 1
        elif name == "UINativeApp_Width":
            result = state["size"][0]
        elif name == "UINativeApp_Height":
            result = state["size"][1]
        elif name == "UINativeApp_Document":
            state["doc"] = b
        elif name == "UINativeApp_Place":
            state["frames"][a] = (b, c, d, e)
        elif name == "UINativeApp_Show":
            result = 1
        elif name == "UINativeApp_Next":
            assert a & 0xffffffff == 0xffffffff
            check_layout()
            result = next(events)
            if result == -2:
                state["size"] = next(sizes)
            if result in (5, 6, 7):
                assert not state["buttons"].get(result)
        elif name == "UINativeApp_EventValue":
            result = int(len(state["speeds"]) == 2)
        elif name == "UINativeApp_Value":
            state["buttons"][a] = b
        elif name == "UINativeApp_Text":
            if a == 3:
                state["status"].append(cstr(b))
        elif name == "MFSetLuna":
            state["face"].append(b)
        elif name == "MFSaveEdit":
            state["text"] = True
        elif name == "MFSpeak":
            if state["text"]:
                state["speeds"].append(a)
                result = 1
        elif name not in ("UINativeApp_Font", "MFStop"):
            raise AssertionError(name)
        cpu.reg_write(UC_ARM64_REG_X0, result & 0xffffffff)

    for address in calls:
        cpu.hook_add(UC_HOOK_CODE, handle, begin=address, end=address)
    cpu.emu_start(symbols["_mikasa_main"], 0x100000, count=100000)
    assert cpu.reg_read(UC_ARM64_REG_PC) == 0x100000
    assert list(events) == []
    assert state["face"] == [0, 1, 0, 1, 0]
    assert state["speeds"] == [1, 2]
    assert state["status"] == ["Escreva um texto antes de ouvir.", "Luna está lendo…",
                               "Leitura interrompida.", "Luna está lendo…", "Leitura concluída."]
    assert len(set(state["rows"])) == 3


class VoiceTests(unittest.TestCase):
    def test_bundle(self):
        plist = plistlib.loads((IOS / "Info.plist.in").read_bytes())
        self.assertFalse(plist["UIApplicationSceneManifest"]["UIApplicationSupportsMultipleScenes"])
        self.assertTrue((ROOT / "ui/assets/icons/mic.png").is_file())
        frames = [f"motion-{i:03}.png" for i in range(96)]
        frames.extend(f"talk-{i}.png" for i in range(8))
        for name in ["0.png", *frames]:
            self.assertTrue((ROOT / "ui/assets/luna" / name).is_file())

    @unittest.skipUnless(os.getenv("MOONFALL_TEST_ARM64"), "requires LLVM, Mikasa ARM64 and Unicorn")
    def test_voice(self):
        for target, sdk, platform in [
            ("ios-arm64", "arm64-apple-ios16.0", "ios"),
            ("ios-simulator-arm64", "arm64-apple-ios16.0-simulator", "ios-simulator"),
        ]:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as tmp:
                simulate(*image(Path(tmp), target, sdk, platform))

    @unittest.skipUnless(os.getenv("MOONFALL_TEST_ARM64"), "requires LLVM, Mikasa ARM64 and Unicorn")
    def test_app_link(self):
        for target, sdk, platform in [
            ("ios-arm64", "arm64-apple-ios16.0", "ios"),
            ("ios-simulator-arm64", "arm64-apple-ios16.0-simulator", "ios-simulator"),
        ]:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as tmp:
                _, symbols, calls = image(Path(tmp), target, sdk, platform, ROOT / "ios/app.mika")
                self.assertIn("_mikasa_main", symbols)
                self.assertTrue({"UINativeApp_Next", "luna_say", "luna_listen"} <= set(calls.values()))


if __name__ == "__main__":
    unittest.main()
