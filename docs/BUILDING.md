# Building from source

The browser builds with plain `cargo`, next to an `unslot` checkout (`../unslot`), whose
drawing crates it uses; rustup installs the Rust version pinned in
[`rust-toolchain.toml`](../rust-toolchain.toml). Servo brings C/C++ dependencies of its
own, so the first build is long.

## Linux

```sh
sudo apt-get install -y build-essential clang cmake curl git gperf pkg-config python3 \
  libssl-dev libdbus-1-dev libfreetype6-dev libglib2.0-dev \
  libgl1-mesa-dev libegl1-mesa-dev libgles2-mesa-dev \
  libharfbuzz-dev liblzma-dev libudev-dev libunwind-dev libsdl2-dev
```

```sh
cargo run
```

## Cargo features

| Feature | Default | What it does |
| --- | --- | --- |
| `webgl` | on | WebGL over SDL's EGL display |
| `software` | off | CPU rendering for devices without a GPU |
| `sdl2-bundled` | off | Build SDL2 from source |
| `sdl2-static-link` | off | Link SDL2 statically |

A software build has no GL, so it turns the defaults off:

```sh
cargo build --release --no-default-features --features software
```

## Tests

```sh
cargo test                           # unit tests + the engine-source guard
python3 tests/run_pages.py           # the pages, in a headless browser
```

The page runner needs a release binary, `Xvfb`, `xdotool` and `ffmpeg`. It loads each page
from `tests/serve.py` and checks the results the page reports.

## Handhelds

```sh
tools/arm64/build.sh                 # aarch64 handheld binary -> dist/arm64/
```

Details: [`tools/arm64/README.md`](../tools/arm64/README.md), [Rendering](RENDERING.md).
