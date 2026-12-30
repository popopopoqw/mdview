"""Package the native release binary from a GitHub Actions matrix job."""
import hashlib
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

target = sys.argv[1]
windows = "windows" in target
binary = Path("target", target, "release", "mdview.exe" if windows else "mdview")
version = subprocess.check_output([str(binary), "--version"], text=True).strip().split()[1]
stem = f"mdview-{version}-{target}"
output = Path("dist")
output.mkdir(exist_ok=True)
files = [binary, Path("README.md"), Path("LICENSE")]

if windows:
    package = output / f"{stem}.zip"
    with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED) as archive:
        for file in files:
            archive.write(file, f"{stem}/{file.name}")
else:
    package = output / f"{stem}.tar.gz"
    with tarfile.open(package, "w:gz") as archive:
        for file in files:
            archive.add(file, arcname=f"{stem}/{file.name}")

digest = hashlib.sha256(package.read_bytes()).hexdigest()
(output / f"{package.name}.sha256").write_bytes(f"{digest}  {package.name}\n".encode())
print(package)
