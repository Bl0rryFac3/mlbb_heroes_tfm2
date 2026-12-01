MLBB Heroes v3.6.0
Teamfight Manager 2 0.7.4
Internal build 1.1.227

This archive contains the editable source, art and stable SDK for the matching
Windows release. The root includes a copy of the shipped Windows library.

On Windows, install the Rust MSVC toolchain and run this from the extracted
source folder in PowerShell:

    .\sdk\candidate\build.ps1

The rebuilt library is written to sdk/candidate/mlbb_heroes.dll. Copy it to
the source folder root to create your own Windows package. To package with
Python 3, run:

    python tools/build_release_zip.py --library mlbb_heroes.dll output.zip

Raw art is under source/. Packaged animation tracks and sheets are under
sprite/, champions/ and effects/. On Windows, use the separate Windows ZIP
for a normal installation.
