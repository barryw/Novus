import unittest
import tempfile

from pathlib import Path
from runpy import run_path


host_spec = run_path(str(Path(__file__).with_name("build-toolchain.py")))["host_spec"]
install_rust = run_path(str(Path(__file__).with_name("build-toolchain.py")))["install_rust"]


class HostSpecTests(unittest.TestCase):
    def test_supported_hosts(self):
        self.assertEqual(host_spec("Darwin", "arm64"), ("aarch64-apple-darwin", "AArch64"))
        self.assertEqual(host_spec("Linux", "x86_64"), ("x86_64-unknown-linux-gnu", "X86"))
        self.assertEqual(host_spec("Windows", "AMD64"), ("x86_64-pc-windows-msvc", "X86"))

    def test_unsupported_host_fails(self):
        with self.assertRaises(ValueError):
            host_spec("FreeBSD", "x86_64")

    def test_reinstall_replaces_stale_artifacts(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stage1 = root / "stage1"
            (stage1 / "bin").mkdir(parents=True)
            (stage1 / "bin/rustc").write_text("new compiler")
            cargo = root / "cargo"
            cargo.write_text("new cargo")
            analyzer = root / "rust-analyzer"
            analyzer.write_text("analyzer")
            (stage1 / "libexec").mkdir()
            (stage1 / "libexec/rust-analyzer-proc-macro-srv").write_text("macro server")
            source = root / "source"
            library = source / "library"
            library.mkdir(parents=True)
            (library / "Cargo.toml").write_text("[workspace]")
            rust_source = stage1 / "lib/rustlib/src/rust"
            rust_source.parent.mkdir(parents=True)
            rust_source.symlink_to(source)
            output = root / "dist/rust"
            (output / "bin").mkdir(parents=True)
            (output / "stale").write_text("old")
            install_rust(stage1, [cargo, analyzer], library, output)
            self.assertEqual((output / "bin/rustc").read_text(), "new compiler")
            self.assertEqual((output / "bin/cargo").read_text(), "new cargo")
            self.assertEqual((output / "bin/rust-analyzer").read_text(), "analyzer")
            self.assertEqual((output / "libexec/rust-analyzer-proc-macro-srv").read_text(), "macro server")
            packaged_source = output / "lib/rustlib/src/rust"
            self.assertFalse(packaged_source.is_symlink())
            self.assertEqual((packaged_source / "library/Cargo.toml").read_text(), "[workspace]")
            (library / "Cargo.toml").write_text("changed")
            self.assertEqual((packaged_source / "library/Cargo.toml").read_text(), "[workspace]")
            self.assertFalse((output / "stale").exists())


if __name__ == "__main__":
    unittest.main()
