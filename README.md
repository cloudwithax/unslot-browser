# unslot browser

The web browser of [unslot](https://github.com/cloudwithax/unslot), for Anbernic
H700 and TrimUI A133P handhelds. The pages are drawn by Servo; everything around
them is unslot's own: an address bar the pointer can reach, a start page of
bookmarks, a docked keyboard, and unslot's menus and lists.

It is a modified version of retsurf. The engine side is kept; the interface, the
themes, Game Mode, the shaders and the icons are gone. It is not made or endorsed
by the authors of retsurf.

## Controls

| Button | Does |
| --- | --- |
| D-pad, left stick | Move the pointer, over the page and the bar above it |
| A | Click |
| B | Back, then the start page |
| X | Type an address or a search |
| Y | Reload; on the start page, remove the bookmark under the pointer |
| Right stick | Scroll |
| L2, R2 | Page up, page down |
| L1, R1 | Previous tab, next tab |
| Start, Menu | Menu |

The bar has back, forward, the address, reload, the bookmark star, tabs and the
menu. The keyboard docks under the page: L1 and R1 move the caret, B erases.

While typing into a field of the page, Start sends the form.

## Building

Needs the unslot repository beside this one, as `../unslot`.

- Desktop: `cargo build --release`, see [docs/BUILDING.md](docs/BUILDING.md).
- Handheld: `tools/arm64/build.sh`, which writes `dist/arm64/unslot-browser.aarch64`.

## Credits

- Based on [retsurf](https://github.com/mxmgorin/retsurf) by Maxim Gorin
- Web rendering by [Servo](https://servo.org)
- [SDL2](https://libsdl.org) through [rust-sdl2](https://github.com/Rust-SDL2/rust-sdl2)
  for window, input and audio
- [egui](https://github.com/emilk/egui) puts the interface on screen
- Blocking by Brave's [adblock-rust](https://github.com/brave/adblock-rust), over
  [EasyList](https://easylist.to/) and EasyPrivacy
- Reader view by Mozilla's [Readability](https://github.com/mozilla/readability)
- Media by [Symphonia](https://github.com/pdeljanov/Symphonia) and
  [openh264](https://github.com/ralfbiedert/openh264-rs) over Cisco's codec
- TLS by [rustls](https://github.com/rustls/rustls)

## License

Copyright (C) 2025-2026 Maxim Gorin, with changes for unslot. Free software under
the [GNU General Public License v3.0 or later](LICENSE), with the additional terms
in [NOTICE](NOTICE). The name and logo of retsurf are not part of this program:
[TRADEMARKS.md](TRADEMARKS.md).
