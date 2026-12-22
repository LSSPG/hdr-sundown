# HDR Sundown

[한국어](README.md)

A Windows program that turns HDR off while someone is connected through Parsec, and back on when they disconnect.

## Install

1. On the PC you connect to, download [HdrSundown.exe](https://github.com/LSSPG/hdr-sundown/releases/latest/download/HdrSundown.exe).
2. Run it and choose Yes.

If "Windows protected your PC" appears, click More info > Run anyway. After that it starts when you sign in.

## Settings

Click the sun icon in the taskbar. It becomes a moon during a session.

- Pause
- Start with Windows
- Delay before HDR turns back on (3 to 60 seconds)
- Hide the icon (open HDR Sundown from the Start menu to show it again)
- Show the log
- Uninstall

## Build

```
cargo build --release
```

[MIT](LICENSE)
