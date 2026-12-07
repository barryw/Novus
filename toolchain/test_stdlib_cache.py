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

            selected = {"CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS": "-C target-cpu=M68040"}
            fingerprint_rustflags(selected, root / "src", (tool,))
            self.assertNotIn("RUSTFLAGS", selected)
            self.assertIn("-C target-cpu=M68040 -C metadata=novus",
                          selected["CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS"])

            mixed = {"RUSTFLAGS": "-C opt-level=s",
                     "CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS": "-C target-cpu=M68040"}
            fingerprint_rustflags(mixed, root / "src", (tool,))
            self.assertIn("-C opt-level=s -C target-cpu=M68040 -C metadata=novus",
                          mixed["RUSTFLAGS"])

            encoded = {"CARGO_ENCODED_RUSTFLAGS": "-C\x1fopt-level=s",
                       "CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS": "-C target-cpu=M68040"}
            fingerprint_rustflags(encoded, root / "src", (tool,))
            self.assertIn("-C\x1ftarget-cpu=M68040\x1f-C\x1fmetadata=novus",
                          encoded["CARGO_ENCODED_RUSTFLAGS"])

            configured = {"CARGO_BUILD_RUSTFLAGS": "-C opt-level=s",
                          "CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS": "-C target-cpu=M68040"}
            fingerprint_rustflags(configured, root / "src", (tool,))
            self.assertIn("-C opt-level=s -C target-cpu=M68040 -C metadata=novus",
                          configured["CARGO_TARGET_M68020_UNKNOWN_AMIGAOS_RUSTFLAGS"])

            host = {}
            fingerprint_rustflags(host, root / "src", (tool,), host=True)
            self.assertIn("-C metadata=novus", host["RUSTFLAGS"])
            tool.write_bytes(b"new compiler")
            rebuilt = {}
            fingerprint_rustflags(rebuilt, root / "src", (tool,), host=True)
            self.assertNotEqual(host["RUSTFLAGS"], rebuilt["RUSTFLAGS"])
            host_configured = {"CARGO_BUILD_RUSTFLAGS": "-C opt-level=s"}
            fingerprint_rustflags(host_configured, root / "src", (tool,), host=True)
            self.assertIn("-C opt-level=s -C metadata=novus", host_configured["RUSTFLAGS"])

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

    def test_rebuilt_compiler_invalidates_host_artifacts_of_target_builds(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "src").mkdir()
            (root / "src/lib.rs").write_text("pub fn value() {}")
            tool = root / "rustc"
            tool.write_bytes(b"compiler")

            first = {"CARGO_HOST_RUSTFLAGS": "-C debuginfo=0"}
            fingerprint_rustflags(first, root / "src", (tool,))
            self.assertEqual(first["CARGO_UNSTABLE_HOST_CONFIG"], "true")
            self.assertEqual(first["CARGO_TARGET_APPLIES_TO_HOST"], "false")
            self.assertTrue(first["CARGO_HOST_RUSTFLAGS"].startswith("-C debuginfo=0 -C metadata=novus"))

            tool.write_bytes(b"compiler, rebuilt")
            second = {}
            fingerprint_rustflags(second, root / "src", (tool,))
            self.assertNotEqual(first["CARGO_HOST_RUSTFLAGS"].split("metadata=")[1],
                                second["CARGO_HOST_RUSTFLAGS"].split("metadata=")[1])

            driver = {}
            fingerprint_rustflags(driver, root / "src", (tool,), host=True)
            self.assertNotIn("CARGO_HOST_RUSTFLAGS", driver)


if __name__ == "__main__":
    unittest.main()
