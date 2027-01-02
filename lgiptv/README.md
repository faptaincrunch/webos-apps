# LGIPTV in English

A native IPTV app (Rust) for LG webOS TVs, translated to English.

Based on LGIPTV 1.1.8 from [monscriser/LUMAPROJECT](https://github.com/monscriser/LUMAPROJECT/tree/main/lgiptv-rust)
(commit 7c57d32), which rewrites [sharktie/lg-iptv](https://github.com/sharktie/lg-iptv). That repository carries an MIT license; see `licencas/`.

Changes from the original:

- English text on the TV and on the phone setup page
- 12-hour times and month/day dates
- US new releases and artwork; the subtitle option looks for English
- shorter channel names on screen (country and quality tags only where channels would look the same), gray shows with the selected row and the channel that is on in red, and the green button opens the guide from Live
- a fresh launch opens the guide
- Back in the guide returns to the channel that is on, full screen; the Home button above the list leaves the guide
- compiled for webOS 24 and newer TVs
- its own app ID (`com.faptaincrunch.lgiptv`), so it installs beside the original
- taken from the original 1.2.7 (190506b): episode history, OK skips the intro, number keys jump in movies and series, retries for the episode list, and the yellow button working from every page

The app comes with no channels or accounts. Add your own Xtream login or M3U playlist in **Settings**.

## Build

    cargo test --lib
    WEBOS_NDK=<webOS toolchain> SDL_WEBOS=<built SDL-webOS> sh tools/build-webos.sh --release
    node tools/package.mjs target/armv7-unknown-linux-gnueabi/release/lgiptv <SDL_WEBOS> <ares-package.js> com.faptaincrunch.lgiptv <version> LGIPTV

Change the version in `Cargo.toml` and `Cargo.lock`. It is the original's patch number times 100, plus a revision.
