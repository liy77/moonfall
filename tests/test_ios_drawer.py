"""Exercise the iOS conversation drawer directly in the ARM64 app."""
import os
from pathlib import Path
import tempfile
import unittest


@unittest.skipUnless(os.getenv("MOONFALL_TEST_ARM64"), "requires LLVM, Mikasa ARM64 and Unicorn")
class DrawerTests(unittest.TestCase):
    def test_rows_and_date_groups(self):
        if __package__:
            from .test_ios_voice import ROOT, image, machine
        else:
            from test_ios_voice import ROOT, image, machine

        with tempfile.TemporaryDirectory() as tmp:
            data, symbols, calls = image(Path(tmp), "ios-arm64", "arm64-apple-ios16.0",
                                         "ios", ROOT / "ios/app.mika")
        for english in (False, True):
            with self.subTest(english=english):
                self.check_drawer(machine(data, symbols), symbols, calls, english)

    def check_drawer(self, cpu, symbols, calls, english):
        from unicorn import UC_HOOK_CODE
        from unicorn.arm64_const import UC_ARM64_REG_X0 as X0, UC_ARM64_REG_PC
        dates = [20260102, 20260102, 20260101, 20251231, 20251226]
        titles = ["Uma", "Duas", "Três", "Quatro", "Cinco"]
        labels, tags, document = [], [], []
        reads = {"luna_chat_date": [], "luna_chat_title": [], "luna_date": []}
        heap = 0x101000

        def string(value):
            nonlocal heap
            data = value.encode() + b"\0"
            cpu.mem_write(heap, data)
            heap += len(data)
            return heap - len(data)

        def text(ptr):
            return bytes(cpu.mem_read(ptr, 128)).split(b"\0")[0].decode()

        def handle(cpu, address, size, context):
            name = calls[address]
            a, b, c = [cpu.reg_read(X0 + i) for i in range(3)]
            result = 0
            if name in reads:
                reads[name].append(a)
            if name == "luna_chats":
                result = len(titles)
            elif name == "luna_chat_current":
                result = -1
            elif name == "luna_date":
                result = dates[0]
            elif name == "luna_chat_date":
                result = dates[a]
            elif name == "luna_chat_title":
                result = string(titles[a])
            elif name == "luna_chat_provider":
                result = string("")
            elif name == "luna_translate":
                result = b if english else a
            elif name == "mikasa_rt_text_from_c":
                result = a
            elif name == "mikasa_rt_text_equal":
                result = int(text(a) == text(b))
            elif name == "mikasa_rt_text_join":
                result = string(text(a) + text(b))
            elif name == "UINativeApp_Add":
                if a in (1, 71):  # text and accessible hit areas
                    labels.append(text(c))
                result = len(labels) + 3
            elif name == "UINativeApp_Tag":
                tags.append(b)
            elif name == "UINativeApp_Document":
                document.append((a, b))
            elif not name.startswith("UINativeApp_"):
                self.fail(name)
            cpu.reg_write(X0, result & 0xffffffffffffffff)

        for address in calls:
            cpu.hook_add(UC_HOOK_CODE, handle, begin=address, end=address)
        cpu.reg_write(X0, 2)
        cpu.reg_write(X0 + 1, 320)
        cpu.emu_start(symbols["_mika.draw_chats"], 0x100000, count=200000)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), 0x100000)
        self.assertEqual(len(reads["luna_date"]), 1)
        self.assertEqual(reads["luna_chat_date"], list(range(5)))
        self.assertEqual(reads["luna_chat_title"], list(range(5)))
        headers = ({0: "Today", 2: "Yesterday", 3: "Previous 7 days", 4: "Older"} if english else
                   {0: "Hoje", 2: "Ontem", 3: "Últimos 7 dias", 4: "Mais antigas"})
        expected = []
        for i, title in enumerate(titles):
            if i != 1:
                expected.append(headers[i])
            expected.extend([title, title, ("Options for " if english else "Opções de ") + title])
        self.assertEqual(labels, expected)
        self.assertEqual(tags, [base + i for i in range(5) for base in (1000, 1500)])
        self.assertEqual(document, [(2, 4 * 40 + 5 * 46 + 16)])
