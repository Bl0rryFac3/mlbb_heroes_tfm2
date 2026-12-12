MLBB Heroes v3.10.0 — Paquito
Teamfight Manager 2 0.8.0 · 44 heroes · mod 1.1.247

The Windows download is mlbb_heroes_tfm2_v3.10.0.zip.
Both GitHub source archives contain the editable mod, art and stable ABI 13 SDK.

From the extracted repository root, run
    cargo test --locked --manifest-path sdk/candidate/Cargo.toml

To rebuild on Windows with Rust and the MSVC build tools, run these commands in PowerShell
    .\sdk\candidate\build.ps1
    Copy-Item .\sdk\candidate\mlbb_heroes.dll .\mlbb_heroes.dll -Force
    python tools/build_release_zip.py --library mlbb_heroes.dll mlbb_heroes_tfm2_v3.10.0.zip
