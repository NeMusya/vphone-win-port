# vphone-win-port

**EARLY ALPHA.** This is a work-in-progress port of the vphone-linux GPU stack (reims-vgpu and
metal2vulkan) to native Windows. Nothing here runs a virtual machine yet. The code type-checks and
builds for Windows, and a handful of the individual pieces have been verified on real hardware,
but the full path has not.

## A message from NeMusya
guys its not dead, i got banned off claude so i had to abandon it. i'll try to start again later, tho. Don't use this yet, use atomsprout/vphone-windows instead.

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

The vphone-linux work uses the upstream branches `vphone-next4` (reims-vgpu, metal2vulkan) and
`vphone` (qemu-vphone). These are newer than the snapshots above. The patches and changes here are
against the snapshots, so they may need adjusting on the branches.

## Applying the patches

Lay the two projects out side by side, with the metal2vulkan folder named exactly `metal2vulkan`.
Apply in this order:

1. metal2vulkan (run from the metal2vulkan folder): `patch -p2 -i patches/metal2vulkan-windows-msvc.patch`,
   then `metal2vulkan-devtools-windows.patch`, then `metal2vulkan-runtime-tests-windows.patch`
2. reims-vgpu (run from the reims-vgpu folder): `patch -p1 -i patches/reims-vgpu-windows-msvc.patch`,
   then `reims-vgpu-tests-windows.patch`, then `reims-vgpu-tests-windows-2.patch`

Dry-run each one first with `--dry-run`. The guide has the full steps.

## Progress log

Results are listed in the order they were obtained. Each entry gives the command or check, the
result, and what it means.

### 1. Snapshot build and tests (reims-vgpu `83dcaf58`, Rust 1.98.1, MSVC)

- `cargo check -p reims-vgpu-c --features vulkan --target x86_64-pc-windows-msvc`: passes, 1m 29s.
  Warnings only (unused functions and imports).
- `cargo build -p reims-vgpu-c --features vulkan --release`: passes, 9m 35s. Warnings only
  (23 in metal2vulkan-runtime, 2 in reims-vgpu-c).
- `cargo test -p metal2vulkan-runtime --lib host_memory`: 11 passed, 0 failed. The host-memory
  fallback message did not appear, so the normal import path was used on this GPU.
- `cargo test -p reims-vgpu-vulkan --lib`: does not compile. Errors: unresolved `crate::os::PAGE`,
  `host_os::PAGE`, `host_os::mapped`, `host_os::writable`, and `CLOCKS`. The guide predicted the first
  four; `CLOCKS` was not mentioned there.

### 2. Probes (run on the AMD Radeon R9 360)

| Probe | Result | Notes |
|-------|--------|-------|
| `winmap-probe` | PASS, 13 of 13 | |
| `winvm-probe` | PASS, all checks | |
| `winvk-probe` | FAIL | 6 checks pass, then "a memory type both the buffer and the host pointer accept" fails. The probe stops there. |
| `winrelease-probe2` | 3 checks pass, then one unclear line | "reserve at page 1 (not granularity-aligned) failed, error 487" has no PASS or FAIL tag. 487 is `ERROR_INVALID_ADDRESS`. Whether this is expected is not decided. |

The `winvk-probe` failure is the spec-compliant import path. It is refused because the driver's buffer
takes none of the pointer's memory types. The probe does not implement the fallback, so the failure
is expected on this GPU and not a runtime regression.

### 3. Import fallback

- `winvk-probe-fallback` (in `probes/`): same probe, with the fallback added. When the spec buffer
  shares no memory type with the pointer, it creates a buffer without the host-allocation handle type
  and continues. On the R9 360 all checks pass, including a GPU copy into the imported memory, a GPU
  fill, and a host write read back by a GPU copy.
- `metal2vulkan-runtime`, `host_buffer`: the fallback is implemented as described in the patch. The
  silent failure was fixed: a driver error from `memory_types` used to be dropped by `.ok()`, and is now
  logged to stderr with the error code. Behaviour is unchanged (the spec buffer is kept). The change was
  checked in a copy first (11 of 11 tests pass), then applied to the original. Backup:
  `D:\backup\buffer_descriptor.rs.orig`.
- Not covered: none of the tests triggers the fallback or the new log line. The host-memory tests do
  not reach this path on the R9 360, so a regression there would not be caught.

### 4. Windows window backend (`reims-vgpu-window`)

- Found: `native/windows.rs` was a compile-only scaffold. Opening a window on Windows panicked.
  Linux and macOS have working SDL backends; Windows had none.
- Changes: the shared SDL module (`mod sdl`) is enabled for Windows (`lib.rs`); `sdl3-sys` is added for
  Windows (`Cargo.toml`); `native.rs` exports `sdl_os` for Windows; `native/windows.rs` now mirrors
  `linux.rs` and declares the modules `ui`, `render`, `sdl`, `input`, `keymap`, `control`.
- The Linux modules were copied into `native/windows/` as the starting point: `sdl.rs` (751 lines),
  `input.rs` (691), `render.rs` (414), `ui.rs` (371), `control.rs` (196, replaced by a stub), and
  `keymap.rs` (53). Total Linux-specific code: about 2,500 lines.
- `control.rs` on Windows is a type-only stub: it defines `Control`, `start()` and `send()`, with no
  socket. The Linux version uses a Unix socket enabled by `REIMS_VGPU_WINDOW_CONTROL`.
- SDL3 is built from its pinned source (3.4.18) through `sdl3-sys`; no system SDL is needed. CMake
  4.4.4 and MSVC are used.
- Result: `cargo check -p reims-vgpu-window --target x86_64-pc-windows-msvc` passes.
- Not done: the window has never been opened or drawn on Windows. The copied Linux code has not been
  reviewed for Linux-only behaviour (window hints, display geometry, Wayland/X11 handling). The
  control channel and toolbar are not implemented on Windows.

### 5. vphone-linux (the target program)

- `vphone-linux-0.5` is a shell-based launcher (`build.sh`, `run-vphone.sh`) for a virtual iPhone. It
  runs QEMU (`qemu-vphone`, machine `vresearch101`) with reims-vgpu and metal2vulkan for GPU output.
- The README says QEMU runs under TCG (software emulation of arm64). KVM is not needed, so the lack of
  KVM does not block the port. Supported hosts are Linux x86_64 and WSL2.
- The `.gitmodules` file pins three forks by branch: `qemu` (`vphone`), `reims-vgpu` (`vphone-next4`)
  and `metal2vulkan` (`vphone-next4`). The upstream checkout had no `.git`, so the commits the gitlinks
  pointed at are unknown; the branch heads were used instead.
- `reims-vgpu` on `vphone-next4` draws the button bar on Vulkan, but has no Windows window backend
  (no `native/windows.rs`).

### 6. Build environment for the full stack

- Clones: `reims-vgpu`, `metal2vulkan` (`vphone-next4`) and `qemu` (`vphone`, depth 1) are in
  `vphone-linux-0.5/` in the folders named by `.gitmodules`.
- MSYS2 (`C:\msys64`): installed MINGW64 packages: gcc 16.2, meson 1.12.1, ninja 1.13.2, pkgconf,
  glib 2.90.2, pixman 0.46, python 3.14.10, make 4.4.1. `libslirp` is not in the repository, so QEMU
  will need `--disable-slirp`.
- Rust: `nightly-2026-11-03` installed (MSVC host), with the `x86_64-pc-windows-gnu` target. The
  `rust-toolchain.toml` of reims-vgpu pins this nightly; it lists only macOS and Linux targets.

### 7. Full-stack build attempt (`reims-vgpu-c` for `x86_64-pc-windows-gnu`)

Problems found in order, and what was done about each:

1. `dlltool.exe: program not found`: the gnu target needs binutils from MinGW. Fixed by putting
   `C:\msys64\mingw64\bin` first on PATH for the build.
2. `shaders.metallib ... was not built from this tree's sources`: `build.rs` on non-Mac hosts compares
   SHA-256 hashes of the committed `.metallib` inputs. The working tree had CRLF line endings (Git
   `autocrlf=true` from the system config), which changed the hashes. Fixed by converting all text
   files with LF in the index from CRLF to LF in each clone (reims-vgpu 7,619 files, metal2vulkan 5,858,
   qemu 4,232). Git still reports these files as modified because of stale index stat data; the contents
   match the index (`git diff --ignore-cr-at-eol` is empty).
3. `reims-graphics` fails to compile for Windows: POSIX APIs (`std::os::fd`, `libc::mmap`, `poll`,
   `fcntl`, `clock_gettime`). This is the current blocker, with 33 errors in that crate alone.

Scope of the POSIX dependency (from a text search of `reims-vgpu/crates`): about 460 matching lines in
about 60 files. The largest areas are `reims-graphics`, `reims-vgpu` (device, graphics, platform) and
`reims-vgpu-vulkan/src/os/linux/`, which holds guest memory, dma-buf import, threads, clocks, files and
host RAM.

## Status

Verified on the target hardware:
- Build for `x86_64-pc-windows-msvc` (reims-vgpu-c, release, with the `vulkan` feature).
- `metal2vulkan` host-memory tests: 11 of 11.
- The Windows VM (placeholder memory with run splitting): probe passes, 25 checks.
- Vulkan import of VM memory on the R9 360 with the spec-departing buffer setup.
- Import fallback on the R9 360: `probes/winvk-probe-fallback` passes all checks.

Built or type-checked, not run:
- `reims-vgpu-window` for Windows with the SDL3 backend. No window has been opened.

Not working yet:
- `libreims_vgpu_c` for `x86_64-pc-windows-gnu`: POSIX dependencies in `reims-graphics` and
  `reims-vgpu` (see section 7).
- The reims-vgpu-vulkan test suite does not compile on Windows (`PAGE`, `mapped`, `writable`, `CLOCKS`).
- `xtask dist` has no Windows module, so the upstream `build.sh` cannot run on Windows.
- QEMU has not been configured. The upstream configure uses `--enable-hvf`, which is macOS-only.
- The `winrelease-probe2` result for "reserve at page 1 ... error 487" is unclassified.
- The window control channel and toolbar on Windows (named pipe, `button <id>` events).
- The VOL+/VOL-/POWER control window (planned as an egui client).

## reims-graphics on Windows (patches/reims-graphics-windows.patch)

Applies to the `vphone-next4` branch of reims-vgpu (clone state at the time of writing; the
working tree was normalised to LF, so `git status` lists every file as modified until the index
is refreshed; the diff is what counts).

- `sys.rs`: one name for the host handle (`OwnedFd`/`OwnedHandle`), `raw()`, `INVALID_RAW`,
  `monotonic_ns()` (CLOCK_MONOTONIC / QueryPerformanceCounter), `Mapping` (mmap / VirtualAlloc),
  and the few Win32 declarations needed, with no new crate.
- `wake.rs`: Windows wake is a manual-reset event waited on with `WaitForMultipleObjects`
  together with the host's doorbell event; the Unix path is unchanged.
- `region.rs`, `keep.rs`, `device.rs`: moved onto `sys`. `set_doorbell` now takes `RawHandle`.
- The Unix build of the changed crate still type-checks (`cargo check --target
  x86_64-unknown-linux-gnu`). Not run on Linux.

Verified on this PC:
- `cargo check -p reims-graphics --target x86_64-pc-windows-gnu`: passes (33 errors before).
- Windows test run, each test in its own process (`tools/run-tests-isolated.ps1`): 127 of 127 pass.
- Run as a single process (`--test-threads=1`): 124 of 127 pass, 3 ignored, 0 failed (27 s).
  Earlier this run failed with `ERROR_COMMITMENT_LIMIT` (1455); fixed (see below).

Cause of the single-process failure, now fixed: the refresh thread slept for a whole refresh
period, and `end()` did not wake it. The device's last reference lived as long as that sleep, so
the 1 GiB region it held was not given back before later tests mapped theirs. The sleep is now in
slices of at most 10 ms and checks the end flag. Single-process run: 124 passed, 0 failed, 3 ignored.

Windows commits the whole region when it is made. `SEC_RESERVE` pagefile sections were tried for
demand commit and fault on first touch, so they are not usable here.

`tools/normalize-eol.ps1` converts a clone's text files from CRLF to LF. `tools/run-tests-isolated.ps1`
runs the reims-graphics test binary one test per process.

## Next steps

1. Windows OS layer for reims-vgpu-vulkan (`src/os/windows/`), mirroring `src/os/linux/`.
2. Replace the POSIX calls in `reims-graphics` and `reims-vgpu` with portable code or the new OS layer.
3. Make `libreims_vgpu_c` build for `x86_64-pc-windows-gnu` (needed for QEMU's static linking).
4. A Windows build step in place of `xtask dist`: static library, `reims-vgpu.pc`, option ROM.
5. Configure QEMU for Windows with `--enable-pvg` and no hvf or slirp; build `qemu-system-aarch64`.
6. Open a window with the SDL3 backend on the R9 360 and present one frame.
7. Windows control channel (named pipe) and toolbar; then the control window.

## Open questions

- Whether the `vphone-next4` branches need the patches re-based from the snapshots above.
- Whether the POSIX port should be done inside the upstream crates or behind a new OS layer.
- Whether to run the full stack in WSL2 in parallel. The README says it works there, but Vulkan goes
  through lavapipe (software), which is slow.

## Environment

- Windows 11, Visual Studio Build Tools 2026 (MSVC 14.51), CMake 4.4.4, Git 2.56.
- MSYS2 at `C:\msys64` (MINGW64 packages above).
- Rust: stable 1.98.1 (MSVC) for the window crates; nightly-2026-11-03 for reims-vgpu.
- For MSVC builds, load `vcvars64.bat` first:
  `call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat"`.
- For the gnu target, put `C:\msys64\mingw64\bin` first on PATH (binutils, gcc).
- Working trees must be LF (`core.autocrlf=false`), or the reims-vgpu `build.rs` metallib check fails.
- Upstream forks: https://github.com/YahiaAngelo/reims-vgpu (`vphone-next4`),
  https://github.com/YahiaAngelo/metal2vulkan (`vphone-next4`),
  https://github.com/YahiaAngelo/qemu-vphone (`vphone`).

## Licensing

The upstream projects are licensed under GPL-2.0 and LGPL-3.0. This repository carries patches
and notes only. Apple firmware is not included and must not be added.

## Contact me:

E-Mail: abaton045@gmail.com
