import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parent
TYPES = ("cli", "workbench", "commodity", "library", "device", "handler", "boopsi", "datatype", "rom")


class ProjectScaffoldTests(unittest.TestCase):
    def test_every_imported_type(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            shutil.copytree(ROOT / "crates/projects", root / "crates/projects")
            shutil.copy2(ROOT / "new-project.sh", root / "new-project.sh")
            for kind in TYPES:
                name = f"example-{kind}"
                subprocess.run(["sh", root / "new-project.sh", kind, name], check=True, capture_output=True)
                project = root / "crates/projects" / name
                self.assertIn(f'name = "{name}"', (project / "Cargo.toml").read_text())
                self.assertIn(name, (project / "README.md").read_text())
                source = project / "src/main.rs"
                if not source.exists():
                    source = project / "src/lib.rs"
                self.assertIn("#![forbid(unsafe_code)]", source.read_text())
            datatype_source = (root / "crates/projects/example-datatype/src/lib.rs").read_text()
            self.assertIn('name = "example-datatype.datatype"', datatype_source)
            boopsi_source = (root / "crates/projects/example-boopsi/src/lib.rs").read_text()
            self.assertIn('name = "example-boopsi.image"', boopsi_source)
            device_source = (root / "crates/projects/example-device/src/lib.rs").read_text()
            self.assertIn('name = "example-device.device"', device_source)
            for args in (("cli", "example-cli"), ("cli", "../escape"), ("unknown", "example")):
                result = subprocess.run(["sh", root / "new-project.sh", *args], capture_output=True)
                self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
