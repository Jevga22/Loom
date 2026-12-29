import contextlib
import io
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest


TOOL = Path(__file__).with_name("lint-bridges")
lint = runpy.run_path(str(TOOL))


class BridgeTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.rust = self.root / "rust"
        self.headers = self.rust / "bridge/include"
        self.headers.mkdir(parents=True)
        self.source = self.rust / "lib.rs"
        self.source.write_text('#[no_mangle] pub extern "C" fn first() {}')
        self.header = self.headers / "api.h"
        self.header.write_text("void first(void);")
        self.original = self.inventory()

    def inventory(self):
        return lint["inventory"](self.rust)

    def failures(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return list(lint["compare"](self.inventory(), self.original))

    def test_attributes_and_non_code(self):
        self.source.write_text(r'''
            #[cfg_attr(feature = "host", unsafe ( no_mangle ))]
            #[inline] pub(crate) unsafe extern "C" fn first() {}
            # [ unsafe ( no_mangle ) ] fn r#type() {}
            #[unsafe(export_name = "third")] fn internal() {}
            #[safer_ffi::ffi_export] pub fn fourth() {}
            #[no_mangle] static FLAG: u32 = 0;
            /* /* nested */ #[no_mangle] fn ghost() {} */
            // #[unsafe(no_mangle)] fn ghost() {}
            const TEXT: &str = r##" #[unsafe(no_mangle)] fn ghost() {} "##;
            const OTHER: &str = "#[no_mangle] fn ghost() {}";
        ''')
        self.assertEqual(self.inventory()["exports"], {"first", "type", "third", "fourth"})

    def test_macro_definitions_are_not_exports(self):
        self.source.write_text('''
            macro_rules! control_calls {
                ($(fn $name:ident($arg:ident:$ty:ty);)*) => {
                    $(#[unsafe(no_mangle)] extern "C" fn $name($arg:$ty) {})*
                }
            }
            macro_rules! border {
                ($(answer $name:ident = $work:expr;)*) => {
                    $(#[no_mangle] pub fn $name() { $work() })*
                };
                ($(fill $name:ident = $work:expr;)*) => {
                    $(#[no_mangle] pub fn $name() { $work() })*
                }
            }
            macro_rules! expose {
                ($symbol:ident) => { #[no_mangle] fn $symbol() {} }
            }
        ''')
        (self.rust / "other.rs").write_text('''
            control_calls! { fn first(x:u32); fn second(operation:u8); }
            crate::border! { answer third = run; }
            border! (fill fourth = run;);
            expose![fifth];
            // expose!(ignored);
        ''')
        current = self.inventory()
        self.assertEqual(current["exports"], {"first", "second", "third", "fourth", "fifth"})
        self.assertEqual(current["selectors"], {"second.operation"})

    def test_ffi_names_are_the_external_names(self):
        self.source.write_text('''
            #[ffi_export(rename = "first")] fn open_path() {}
            #[safer_ffi::ffi_export(rename = "second")] fn open_bytes(ask: extern "C" fn()) {}
        ''')
        current = self.inventory()
        self.assertEqual(current["exports"], {"first", "second"})
        self.assertEqual(current["callbacks"], {"second.ask"})
        self.source.write_text('#[unsafe(export_name = concat!("loom_", "go"))] fn internal() {}')
        with self.assertRaisesRegex(ValueError, "unsupported export name"):
            self.inventory()

    def test_callback_slots_are_independent(self):
        self.source.write_text('''
            type Ask = extern "C" fn(u32);
            #[repr(C)] struct Host { read: extern "C" fn(), ready: Option<Ask> }
            #[no_mangle] fn first(a: Ask, b: Option<Ask>, c: Option<extern "C" fn()>) {}
            unsafe extern "C" { fn swift_reply(value: u32); }
        ''')
        self.header.write_text('''
            typedef void (*Ask)(int);
            typedef struct { int (*read)(void); } Host;
            extern void first(Ask a, Ask b, void (* _Nullable c)(void));
            /* void hidden(); */
        ''')
        current = self.inventory()
        self.assertEqual(current["callbacks"], {"Host.read", "Host.ready", "first.a", "first.b", "first.c"})
        self.assertEqual(current["imports"], {"swift_reply"})
        self.assertEqual(current["declarations"], {"first"})
        self.assertEqual(current["header_callbacks"], {"api.h:Ask", "api.h:read", "api.h:c"})

    def test_each_direction_has_its_own_limit(self):
        self.source.write_text("#[no_mangle] fn renamed() {}")
        self.assertFalse(self.failures())
        self.header.write_text("int renamed(int value); void extra(void);")
        self.assertIn("declarations grew", self.failures()[0])
        self.header.write_text("void first(void);")
        self.source.write_text("#[no_mangle] fn first() {} #[no_mangle] fn extra() {}")
        self.assertIn("exports grew", self.failures()[0])

    def test_dispatch_fails_even_after_removals_or_reusing_a_name(self):
        self.original["exports"].update(["second", "third"])
        self.source.write_text("#[no_mangle] fn first(opcode: u32) {}")
        self.assertIn("first.opcode", self.failures()[0])
        self.source.write_text("#[no_mangle] fn other() {}")
        self.header.write_text("void other(\n uint16_t mode\n);")
        self.assertIn("other.mode", self.failures()[0])
        self.header.write_text("void other(unsigned operationID);")
        self.assertIn("other.operationID", self.failures()[0])
        self.header.write_text("void other(void);")
        self.source.write_text("#[no_mangle] fn other(mode_number: u16) {}")
        self.assertIn("other.mode_number", self.failures()[0])

    def test_target_does_not_grant_extra_exports(self):
        self.source.write_text("#[no_mangle] fn first() {} #[no_mangle] fn loom_page_open_hosted() {}")
        self.assertIn("exports grew", self.failures()[0])
        self.assertEqual(self.inventory()["exports"] - lint["TARGET"], {"first"})

    def test_update_never_records_growth_or_reuses_old_savings(self):
        tools = self.root / "tools"
        tools.mkdir()
        program = tools / TOOL.name
        program.write_bytes(TOOL.read_bytes())
        baseline = tools / "lint-bridges.baseline.json"
        self.original["exports"].add("gone")
        baseline.write_text(json.dumps(self.original, default=sorted))
        command = [sys.executable, "-B", str(program)]
        subprocess.run(command + ["--update-baseline"], check=True, capture_output=True)
        reduced = baseline.read_bytes()
        self.assertEqual(json.loads(reduced)["exports"], ["first"])
        self.source.write_text("#[no_mangle] fn first() {} #[no_mangle] fn gone() {}")
        for flag in ("--ci", "--update-baseline"):
            self.assertNotEqual(subprocess.run(command + [flag], capture_output=True).returncode, 0)
            self.assertEqual(baseline.read_bytes(), reduced)


if __name__ == "__main__":
    unittest.main()
