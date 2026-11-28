# mCapture

Tethered shooting for Nikon cameras, on a Mac or an iPad, over Wi-Fi. Part of mSuite.

You see live view on the big screen, change the camera's settings, take the picture from the app, and every shot lands on screen seconds later with its focus and exposure already checked.

## What it does today

It looks and works like mLibrary: the camera and your projects on the left, the picture in the middle, details in a side panel you can hide. Everything is one click or one key.

- **Connect.** Plug the camera in with a USB-C cable and mCapture connects by itself; or over Wi-Fi, where cameras on the network appear in the sidebar and you click one. mCapture reconnects to the last camera when it opens. A ZR, Z8, Z9 or Zf shows a code the first time: check it, click Yes, press OK on the camera. The Z 7II needs nothing.
- **Shoot.** Click the picture to focus there, as on an iPhone. Shutter, aperture, ISO and exposure compensation sit under the picture; click one for its list or scroll over it like the camera's dial. The copper button (or Space) takes the picture. The rest of the camera's settings are in the side panel.
- **Check.** Each shot shows for three seconds as it lands, labelled In focus, Slightly soft, Focus missed the subject or Out of focus, and flagged when highlights are clipped. Double-click to see it at 100% from the full-resolution file; click to move around. Click any thumbnail to keep a shot on screen.
- **Rate.** One to five stars (or the keys 1–5), the heart for a favourite and the cross to reject. Lightroom reads them from the `.xmp` beside each raw file: the stars as its rating, a reject as rejected and a favourite as the keyword Favourite. The filmstrip shows all shots, three stars and up, or favourites.
- **View.** Grid, focus peaking, clipping, histogram and crop guides (4:5, 1:1, 9:16, 16:9, 2:3) are in the View menu. Right-click a thumbnail to lay it over live view, to match angles across a product series, or to open it in Photoshop, Lightroom or Affinity.
- **Projects.** One folder per project in `Pictures/mCapture`; switch or start one from the sidebar. Files are named by project and number (or by date, or as the camera names them).
- **Share with client.** One click shows a QR code. A client or art director on the same Wi-Fi follows the shoot on their iPad or phone and can mark favourites; they cannot touch the camera.

## Tested so far, and what is not

Everything above has been run end to end against a **simulated Nikon camera** (`crates/ptp/src/sim.rs`). It speaks the same PTP/IP protocol, does the ZR's PIN pairing, streams live view, and captures NEF and JPEG files whose focus and exposure follow the settings. The automated tests cover pairing, reconnecting, settings, capture, download and the focus verdicts.

**It has not yet met a real camera.** The protocol follows libgphoto2 and the ZR pairing sequence documented in libgphoto2 issue #1314, but Nikon bodies differ in small ways. The first session with your Z 7II and ZR is where the rough edges will show. Run the engine from the terminal with `RUST_LOG=debug`, and send me what it prints when something misbehaves.

- **USB** goes through Apple's ImageCaptureCore framework on both Mac and iPad (`crates/ptp/src/usb.rs`). It has been type-checked and built, not yet run with a camera on a cable. It is also how the D810, which has no built-in Wi-Fi, connects.
- **Sharpness scores** are tuned on the simulator. Expect to adjust the scale (`SHARP_SCALE` in `crates/engine/src/analysis.rs`) after a real product, food and portrait session.
- **Bonjour on iPad** needs a multicast entitlement from Apple; until then the iPad finds cameras by scanning the network, which works.

## Install it

- **App Store:** being prepared; the listing, screenshots and reviewer notes are in [docs/app-store](docs/app-store/README.md).
- **Mac:** download **mCapture.dmg** from https://github.com/meritconcepttz-hub/mcapture/releases/latest, open it and drag mCapture to Applications.
- **iPad:** through TestFlight, after a one-time setup in a browser.

The steps for both are in [INSTALL.md](INSTALL.md). Every tag `v*` builds both on GitHub's Macs (`.github/workflows`): the Mac app as a `.dmg` on the release, the iPad app sent to TestFlight. To build on your own Mac instead, `./scripts/install-mac.sh` does it in one command.

## Develop on your Mac

```bash
npm install && npm --prefix ui install
npm run build:ui
```

**Try it with the simulated camera first:**

```bash
npm run sim
```

Open http://127.0.0.1:8737, pick "Camera on this computer" and shoot. Use `npm run sim:zr` to try ZR-style pairing.

**With a real camera:** on the camera open Network menu › Connect to computer, set Connection type to Camera control, create a profile that joins the same Wi-Fi as the Mac (or "Direct connection to computer" and join the camera's network from the Mac), wait until it shows in green, then:

```bash
npm run engine
```

**Build the Mac app** (`mCapture.app` and a `.dmg` in `target/release/bundle/`):

```bash
npm run mac
```

## Run it on the iPad

Plug the iPad in (or pair it with Xcode over Wi-Fi), then:

```bash
rustup target add aarch64-apple-ios
npm run ipad:init
```

Open `src-tauri/gen/apple/mcapture.xcodeproj` in Xcode once, choose your team under Signing & Capabilities, then:

```bash
npm run ipad
```

Shots taken on the iPad are in the Files app under On My iPad › mCapture.

## Shortcuts

| Key | Does |
| --- | --- |
| Space | Take a picture |
| L | Live view or the last shot |
| ← → | Previous or next shot |
| 1–5, 0 | Stars, or none |
| F | Favourite |
| Delete | Reject |
| Z | 100% at the focus point |
| Esc | Back to the whole picture, then to live view |
| G, P, C, H | Grid, focus peaking, clipping, histogram |
| I | Side panel |
| ⌘ , | Settings |

## How it is built

```
crates/ptp     PTP and PTP/IP, Nikon's extensions and pairing, the simulated camera
crates/engine  the camera session, downloads, shot storage and checks, and an HTTP + WebSocket server
ui             the interface (React, TypeScript, Vite), served by the engine
src-tauri      the Mac and iPad app: starts the engine and opens a window onto it
```

The interface is a web app; the engine is Rust. The app shell exists only because browsers cannot open the raw network connections a Nikon camera needs, or write into folders Lightroom watches. The same engine also serves the client view to other screens.

```bash
cargo test                                         # protocol, simulator and end-to-end tests
cargo run -p ptp --bin mcapture-sim -- zr          # just the simulated camera, on port 15740
npm run ui                                         # interface with hot reload (needs `npm run engine` or `npm run sim`)
```

## Next

1. First session with the Z 7II and ZR; fix what the real bodies do differently.
2. USB (Mac and iPad) through ImageCaptureCore, which brings in the D810.
3. Focus stacking and exposure bracketing for product, food and architecture.
4. Shot lists per project, and subject names for headshot sessions.
5. Blink and closed-eye warnings for portraits (Apple's Vision framework).
6. Live view zoom, the camera's level, and LUT preview.
