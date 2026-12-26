# Building the aarch64 handheld binaries locally

This cross-builds the browser from x86_64, against an `unslot` checkout beside this one.

```
tools/arm64/build.sh                      # unslot-browser.aarch64 -> dist/arm64/
tools/arm64/build.sh universal            # the generic binary
tools/arm64/package.sh                    # the binary, its libraries, fonts and licences,
                                          # as unslot's System/browser -> dist/arm64/browser/

RETSURF_SERVO_SRC=~/Repos/servo tools/arm64/build.sh       # against a local fork
```

`task browser` in `unslot` runs both and takes the result for its pack.

Caches live in `~/.cache/unslot-browser-arm64` (`RETSURF_ARM64_CACHE`). `RETSURF_ARM64_LTO=thin`
links in less RAM for a slower binary; `RETSURF_ARM64_OPT=s` builds a smaller, slower one.
The `target/` cache belongs to one base image: after changing the image, delete it, or every
cached build script dies on `GLIBC_2.34 not found`.

## Ubuntu 20.04, for the glibc floor

A binary needs a glibc at least as new as the one it was built against. focal's 2.31 keeps
the link at `glibc-floor` (2.30, what ArkOS ships); jammy's 2.35 would not. `build.sh` fails
if the binary drifts above the floor.

What follows from the old base:

- **GCC 10, libstdc++ linked statically.** SpiderMonkey needs GCC 10.1; GCC 12's libstdc++
  needs glibc 2.32; the devices carry a GCC 9 runtime.
- **libclang 19 and Python 3.11 from outside the archive**, for `mozjs_sys` and Servo's
  WebIDL codegen.
- **`MOZJS_FROM_SOURCE=1`.** The prebuilt SpiderMonkey is built on 22.04, above the floor
  and against libstdc++ 11.
- **Debian multiarch, not a sysroot**: set `PKG_CONFIG_LIBDIR` and `PKG_CONFIG_ALLOW_CROSS`,
  and leave `PKG_CONFIG_SYSROOT_DIR` unset. apt's existing sources are pinned to
  `[arch=amd64]` before arm64 is added.

## Two binaries

Both run on any ARMv8.0 core.

| | for | atomics | panic |
|---|---|---|---|
| `aarch64` | every handheld package | LL/SC (`llsc-atomics`) | abort |
| `universal` | other installs | the toolchain's pick per core | unwind |

Each variant's `RUSTFLAGS` rebuild the whole Rust graph; SpiderMonkey (~20 minutes) is reused.

## Not failures

- **`unstable feature specified for -Ctarget-feature: outline-atomics`** in the `aarch64`
  build: the flag that gives it LL/SC atomics, as intended.
- **`patch ... was not used in the crate graph`** under `RETSURF_SERVO_SRC`: the path patch
  replaced the git source, as intended. To confirm, `strings` the binary for text only the
  local checkout has.
- **A missing `.pc` late in the build**: a `-dev` package. The image now asks pkg-config for every package the graph probes, so this fails early.
