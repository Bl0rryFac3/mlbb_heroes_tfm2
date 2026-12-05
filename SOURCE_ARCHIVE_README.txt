MLBB Heroes — v3.9.0 editable source
Teamfight Manager 2 0.7.4
In-game build 1.1.240

This archive contains editable source, art and the stable SDK for the matching
Windows release. The root includes the Windows library from the install ZIP.

On Windows, install the Rust MSVC toolchain and run this from the extracted
source folder in PowerShell:

    .\sdk\candidate\build.ps1

The rebuilt library is written to sdk/candidate/mlbb_heroes.dll. Copy it to the
source folder root to create a Windows package. To package with Python 3.11 or
newer, run:

    python tools/build_release_zip.py --library mlbb_heroes.dll output.zip

Raw art is under source/. Packaged art is under sprite/, champions/ and effects/.
Use the separate Windows ZIP for a normal game installation.
