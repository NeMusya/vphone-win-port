# vphone-win-port

**EARLY ALPHA.** This is a work-in-progress port of the vphone-linux GPU stack (reims-vgpu and
metal2vulkan) to native Windows. Nothing here runs a virtual machine yet. The code type-checks and
builds for Windows, and a handful of the individual pieces have been verified on real hardware,
but the full path has not.

## What is here

- `patches/`: patches against the upstream snapshots (see below).
- `probes/`: small standalone Windows programs that check one layer each: placeholder memory
  mapping, releasing split memory, the Windows VM itself, Vulkan import of that memory, and the
  import fallback that the driver needs (`winvk-probe-fallback`).
- `changes/`: source changes for the Windows window backend (`reims-vgpu-window`, SDL3) and the
  host-memory fallback fix (`metal2vulkan-runtime/src/buffer_descriptor.rs`), as full files.
- `diffs/`: `git diff --no-index` output for each changed file against its upstream original.
- `guide/windows-test-guide.md`: how to apply the patches, build, and run the tests.

## Upstream snapshots the patches apply to

| Project       | Snapshot                                       |
|---------------|------------------------------------------------|
| reims-vgpu    | `83dcaf58e484cff369996da7cc10a0cdd0dc8bc3`    |
| metal2vulkan  | `cd1a08ae5442065a11af0fb79d1bdc35c1f0e1b9`    |

The upstream sources are not included here. Get them from their original archives.

The vphone-linux work below uses the upstream branches `vphone-next4` (reims-vgpu, metal2vulkan) and
`vphone` (qemu-vphone), which are newer than these snapshots. The patches and changes here are
against the snapshots, so they may need adjusting on the branches.

## Applying the patches

Lay the two projects out side by side, with the metal2vulkan folder named exactly `metal2vulkan`.
Apply in this order:

1. metal2vulkan (run from the metal2vulkan folder): `patch -p2 -i patches/metal2vulkan-windows-msvc.patch`,
   then `metal2vulkan-devtools-windows.patch`, then `metal2vulkan-runtime-tests-windows.patch`
2. reims-vgpu (run from the reims-vgpu folder): `patch -p1 -i patches/reims-vgpu-windows-msvc.patch`,
   then `reims-vgpu-tests-windows.patch`, then `reims-vgpu-tests-windows-2.patch`

Dry-run each one first with `--dry-run`. The guide has the full steps.

## Status

Verified:
- Type-checks and builds for `x86_64-pc-windows-msvc`, including the release build of the C API
  (`reims-vgpu-c`, with the `vulkan` feature). Rust 1.98.1.
- Runtime host-memory tests pass on Windows (11 of 11).
- The Windows VM (placeholder-based memory with run splitting) passes its probe (25 checks).
- Vulkan import of VM memory works on an AMD Radeon R9 360, using a buffer setup that departs from
  the Vulkan specification (see the notes in the patch).
- The import fallback works on the R9 360: the spec buffer is refused by the driver, and a buffer
  without the host-allocation handle type shares a memory type with the pointer. All checks in
  `probes/winvk-probe-fallback` pass on that GPU. The original `winvk-probe` still stops at the
  refusal, because it does not implement the fallback.
- A driver error from the host-pointer memory-type query is now logged instead of being ignored
  (`changes/metal2vulkan-runtime/src/buffer_descriptor.rs`).

In progress:
- Window backend for Windows (`changes/reims-vgpu-window/`): the SDL3 backend is wired in
  (`sdl3-sys` for Windows, `mod sdl` enabled, `native/windows.rs` mirrors the Linux layout). It
  compiles for `x86_64-pc-windows-msvc`. Its control channel (`control.rs`) is a type-only stub.
  No window has been opened on Windows yet.
- Toolchain for the full vphone-linux build: MSYS2 MinGW64 (gcc 16.2, meson 1.12, ninja 1.13, glib 2.90,
  pixman 0.46, python 3.14, make), and nightly-2026-11-03 with the `x86_64-pc-windows-gnu` target.

## Not done

- The Windows OS layer has compile-only stubs for surfaces and window creation, which stop the
  process with a message naming what is missing.
- The C API still refuses guest-memory maps on Windows.
- `libreims_vgpu_c` does not build for `x86_64-pc-windows-gnu` yet. `reims-graphics`, `reims-vgpu`
  and the `reims-vgpu-vulkan` OS layer (`src/os/linux/`) use POSIX APIs (mmap, poll, fcntl, fd,
  clock_gettime) in about 460 places across about 60 files. A Windows OS layer is needed for guest
  memory, dma-buf import, threads, clocks and files.
- `xtask dist` (the reims-vgpu build tool) has no Windows module, so the upstream `build.sh` cannot
  run on Windows as is. A Windows build step is needed for the static library, `reims-vgpu.pc`, and
  the option ROM.
- QEMU has not been configured for Windows yet. The upstream build uses `--enable-hvf`, which is
  macOS-only, so it must be dropped. libslirp is not in the MSYS2 repository. QEMU's `apple-gfx`
  device is not yet adapted to Windows file mappings.
- NVIDIA has not been tested. The reims-vgpu reference platform is NVIDIA.
- The Vulkan import fallback departs from the specification and will be reported by validation
  layers.

## Environment notes

- The reims-vgpu `build.rs` on non-Mac hosts reads committed `.metallib` files and checks their
  SHA-256 against the sources. It fails if the sources have CRLF line endings. On Windows, keep the
  working trees in LF (`core.autocrlf=false`).
- The window crates are built with the MSVC toolchain from a shell with `vcvars64.bat` loaded
  (Visual Studio Build Tools 2026, MSVC 14.51).

## Licensing

The upstream projects are licensed under GPL-2.0 and LGPL-3.0. This repository carries patches
and notes only. Apple firmware is not included and must not be added.
