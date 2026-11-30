import tempfile
import unittest
from pathlib import Path

from stdlib_cache import fingerprint_rustflags, verify_packaged_source


class CacheFingerprintTests(unittest.TestCase):
    def test_source_change_invalidates_cargo_flags(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "src/lib.rs"
            source.parent.mkdir()
            source.write_text("pub fn value() -> u32 { 1 }")
            tool = root / "rustc"
            tool.write_bytes(b"compiler")

            first = {"RUSTFLAGS": "-C target-cpu=M68040"}
            fingerprint_rustflags(first, root / "src", (tool,))
            self.assertIn("-C target-cpu=M68040 -C metadata=novus", first["RUSTFLAGS"])

            source.write_text("pub fn value() -> u32 { 2 }")
            second = {"CARGO_ENCODED_RUSTFLAGS": "-C\x1ftarget-cpu=M68040"}
            fingerprint_rustflags(second, root / "src", (tool,))
            self.assertTrue(second["CARGO_ENCODED_RUSTFLAGS"].startswith("-C\x1ftarget-cpu=M68040\x1f-C\x1fmetadata=novus"))
            self.assertNotEqual(first["RUSTFLAGS"].split("metadata=")[1],
                                second["CARGO_ENCODED_RUSTFLAGS"].split("metadata=")[1])

    def test_packaged_source_must_match_fork(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            packaged = root / "packaged"
            source.mkdir()
            packaged.mkdir()
            (source / "lib.rs").write_text("fn main() {}")
            (packaged / "lib.rs").write_text("fn main() {}")
            verify_packaged_source(source, packaged)
            (source / "lib.rs").write_text("fn main() { println!(\"new\") }")
            with self.assertRaisesRegex(ValueError, "packaged Rust library differs"):
                verify_packaged_source(source, packaged)
            (packaged / "lib.rs").write_text((source / "lib.rs").read_text())
            (source / "docs.md").write_text("included documentation")
            with self.assertRaisesRegex(ValueError, "packaged Rust library differs"):
                verify_packaged_source(source, packaged)


if __name__ == "__main__":
    unittest.main()
