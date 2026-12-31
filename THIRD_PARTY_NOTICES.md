# Third-party dependency notices

Dependency metadata inventory for the source tree and standalone distributions. Third-party packages are not relicensed under the project license. Dependencies are obtained by the build tools and selected runtime dependencies are included in standalone distributions; this inventory includes platform-specific and development dependencies and is not a complete binary redistribution notice. Consult the upstream license and copyright notices before redistributing dependencies or compiled artifacts. Rust and npm package names and versions are inventoried from `server/Cargo.lock` and `client/package-lock.json`; Python entries reflect the tested environment, not a fully locked transitive dependency set. The license column records declared metadata, not an independent legal determination. External tools such as cloudflared are not bundled.

| Ecosystem | Package | Version | Declared license |
|---|---|---|---|
| Python | aiohappyeyeballs | 2.7.1 | PSF-2.0 |
| Python | aiohttp | 3.14.5 | Apache-2.0 AND MIT |
| Python | aiosignal | 1.4.0 | Apache 2.0 |
| Python | attrs | 26.1.0 | MIT |
| Python | cffi | 2.1.1 | MIT-0 |
| Python | cryptography | 46.0.7 | Apache-2.0 OR BSD-3-Clause |
| Python | frozenlist | 1.8.0 | Apache-2.0 |
| Python | idna | 3.22 | BSD-3-Clause |
| Python | multidict | 7.3.0 | Apache-2.0 |
| Python | portalocker | 3.2.0 | See bundled package license |
| Python | pywin32 (Windows only) | 311 | See bundled package license |
| Python | propcache | 0.5.4 | Apache-2.0 |
| Python | pycparser | 3.12 | BSD-3-Clause |
| Python | typing_extensions | 4.16.0 | PSF-2.0 |
| Python | yarl | 1.25.1 | Apache-2.0 |
| Rust | adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| Rust | base64ct | 1.8.3 | Apache-2.0 OR MIT |
| Rust | bitflags | 2.13.2 | MIT OR Apache-2.0 |
| Rust | block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| Rust | bytes | 1.12.2 | MIT |
| Rust | cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| Rust | const-oid | 0.9.6 | Apache-2.0 OR MIT |
| Rust | cpufeatures | 0.2.17 | MIT OR Apache-2.0 |
| Rust | crc32fast | 1.5.5 | MIT OR Apache-2.0 |
| Rust | crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| Rust | curve25519-dalek | 4.1.3 | BSD-3-Clause |
| Rust | curve25519-dalek-derive | 0.1.1 | MIT/Apache-2.0 |
| Rust | data-encoding | 2.11.1 | MIT |
| Rust | der | 0.7.10 | Apache-2.0 OR MIT |
| Rust | digest | 0.10.7 | MIT OR Apache-2.0 |
| Rust | ed25519 | 2.2.3 | Apache-2.0 OR MIT |
| Rust | ed25519-dalek | 2.2.0 | BSD-3-Clause |
| Rust | errno | 0.3.15 | MIT OR Apache-2.0 |
| Rust | fiat-crypto | 0.2.9 | MIT OR Apache-2.0 OR BSD-1-Clause |
| Rust | flate2 | 1.1.11 | MIT OR Apache-2.0 |
| Rust | fs2 | 0.4.3 | MIT/Apache-2.0 |
| Rust | futures-core | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-macro | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-sink | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-task | 0.3.34 | MIT OR Apache-2.0 |
| Rust | futures-util | 0.3.34 | MIT OR Apache-2.0 |
| Rust | generic-array | 0.14.7 | MIT |
| Rust | getrandom | 0.2.17 | MIT OR Apache-2.0 |
| Rust | getrandom | 0.3.4 | MIT OR Apache-2.0 |
| Rust | http | 1.5.0 | MIT OR Apache-2.0 |
| Rust | httparse | 1.10.1 | MIT OR Apache-2.0 |
| Rust | itoa | 1.0.19 | MIT OR Apache-2.0 |
| Rust | libc | 0.2.191 | MIT OR Apache-2.0 |
| Rust | lock_api | 0.4.14 | MIT OR Apache-2.0 |
| Rust | log | 0.4.35 | MIT OR Apache-2.0 |
| Rust | memchr | 2.8.3 | Unlicense OR MIT |
| Rust | miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| Rust | mio | 1.2.5 | MIT |
| Rust | parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| Rust | parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| Rust | pin-project-lite | 0.2.17 | Apache-2.0 OR MIT |
| Rust | pkcs8 | 0.10.2 | Apache-2.0 OR MIT |
| Rust | ppv-lite86 | 0.2.21 | MIT OR Apache-2.0 |
| Rust | proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| Rust | quote | 1.0.47 | MIT OR Apache-2.0 |
| Rust | r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| Rust | rand | 0.9.5 | MIT OR Apache-2.0 |
| Rust | rand_chacha | 0.9.0 | MIT OR Apache-2.0 |
| Rust | rand_core | 0.6.4 | MIT OR Apache-2.0 |
| Rust | rand_core | 0.9.5 | MIT OR Apache-2.0 |
| Rust | redox_syscall | 0.5.18 | MIT |
| Rust | rustc_version | 0.4.1 | MIT OR Apache-2.0 |
| Rust | scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| Rust | semver | 1.0.28 | MIT OR Apache-2.0 |
| Rust | serde | 1.0.229 | MIT OR Apache-2.0 |
| Rust | serde_core | 1.0.229 | MIT OR Apache-2.0 |
| Rust | serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| Rust | serde_json | 1.0.154 | MIT OR Apache-2.0 |
| Rust | sha1 | 0.10.7 | MIT OR Apache-2.0 |
| Rust | sha2 | 0.10.9 | MIT OR Apache-2.0 |
| Rust | signal-hook-registry | 1.4.8 | MIT OR Apache-2.0 |
| Rust | signature | 2.2.0 | Apache-2.0 OR MIT |
| Rust | simd-adler32 | 0.3.10 | MIT |
| Rust | slab | 0.4.12 | MIT |
| Rust | smallvec | 1.16.6 | MIT OR Apache-2.0 |
| Rust | socket2 | 0.6.5 | MIT OR Apache-2.0 |
| Rust | spki | 0.7.3 | Apache-2.0 OR MIT |
| Rust | subtle | 2.6.1 | BSD-3-Clause |
| Rust | syn | 2.0.119 | MIT OR Apache-2.0 |
| Rust | syn | 3.0.10 | MIT OR Apache-2.0 |
| Rust | thiserror | 2.0.21 | MIT OR Apache-2.0 |
| Rust | thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| Rust | tokio | 1.54.1 | MIT |
| Rust | tokio-macros | 2.7.2 | MIT |
| Rust | tokio-tungstenite | 0.26.2 | MIT |
| Rust | tungstenite | 0.26.2 | MIT OR Apache-2.0 |
| Rust | typenum | 1.20.1 | MIT OR Apache-2.0 |
| Rust | unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| Rust | utf-8 | 0.7.6 | MIT OR Apache-2.0 |
| Rust | version_check | 0.9.5 | MIT/Apache-2.0 |
| Rust | wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Rust | wasip2 | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Rust | winapi | 0.3.9 | MIT/Apache-2.0 |
| Rust | winapi-i686-pc-windows-gnu | 0.4.0 | MIT/Apache-2.0 |
| Rust | winapi-x86_64-pc-windows-gnu | 0.4.0 | MIT/Apache-2.0 |
| Rust | windows-link | 0.2.1 | MIT OR Apache-2.0 |
| Rust | windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| Rust | wit-bindgen | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| Rust | zerocopy | 0.8.63 | BSD-2-Clause OR Apache-2.0 OR MIT |
| Rust | zerocopy-derive | 0.8.63 | BSD-2-Clause OR Apache-2.0 OR MIT |
| Rust | zeroize | 1.9.2 | Apache-2.0 OR MIT |
| Rust | zlib-rs | 0.6.8 | Zlib |
| Rust | zmij | 1.0.23 | MIT |
| npm | node_modules/@esbuild/aix-ppc64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/android-arm | 0.25.12 | MIT |
| npm | node_modules/@esbuild/android-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/android-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/darwin-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/darwin-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/freebsd-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/freebsd-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-arm | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-ia32 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-loong64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-mips64el | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-ppc64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-riscv64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-s390x | 0.25.12 | MIT |
| npm | node_modules/@esbuild/linux-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/netbsd-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/netbsd-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/openbsd-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/openbsd-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/openharmony-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/sunos-x64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/win32-arm64 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/win32-ia32 | 0.25.12 | MIT |
| npm | node_modules/@esbuild/win32-x64 | 0.25.12 | MIT |
| npm | node_modules/@rollup/rollup-android-arm-eabi | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-android-arm64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-android-x64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-darwin-arm64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-darwin-x64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-freebsd-arm64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-freebsd-x64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-arm-gnueabihf | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-arm-musleabihf | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-arm64-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-arm64-musl | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-loong64-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-loong64-musl | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-ppc64-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-ppc64-musl | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-riscv64-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-riscv64-musl | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-s390x-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-x64-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-linux-x64-musl | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-openbsd-x64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-openharmony-arm64 | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-win32-arm64-msvc | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-win32-ia32-msvc | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-win32-x64-gnu | 4.68.7 | MIT |
| npm | node_modules/@rollup/rollup-win32-x64-msvc | 4.68.7 | MIT |
| npm | node_modules/@types/estree | 1.0.10 | MIT |
| npm | node_modules/esbuild | 0.25.12 | MIT |
| npm | node_modules/fdir | 6.5.0 | MIT |
| npm | node_modules/fsevents | 2.3.3 | MIT |
| npm | node_modules/nanoid | 3.3.20 | MIT |
| npm | node_modules/picocolors | 1.1.1 | ISC |
| npm | node_modules/picomatch | 4.0.7 | MIT |
| npm | node_modules/postcss | 8.5.33 | MIT |
| npm | node_modules/rollup | 4.68.7 | MIT |
| npm | node_modules/source-map-js | 1.2.3 | BSD-3-Clause |
| npm | node_modules/tinyglobby | 0.2.17 | MIT |
| npm | node_modules/typescript | 5.8.3 | Apache-2.0 |
| npm | node_modules/vite | 6.4.6 | MIT |

## Evidence scope

License files were collected for 117 of 171 dependency records. The remaining 54 platform-specific esbuild, Rollup and winapi packages have no collected package-level license text. Upstream references do not establish complete binary redistribution compliance. Dependencies and their binaries are not bundled in the source snapshot. Standalone distributions include selected dependencies and a Python runtime; consult the accompanying `licenses/` directory and generated dependency inventories for the actual platform-specific contents. The historical collection counts above predate the standalone distribution inventory and do not establish its coverage.
