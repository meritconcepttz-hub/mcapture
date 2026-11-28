# mCapture

Tethered shooting for Nikon cameras, on a Mac or an iPad, over Wi-Fi. Part of mSuite.

You see live view on the big screen, change the camera's settings, take the picture from the app, and every shot lands on screen seconds later with its focus and exposure already checked.

## What it does today

- **Connect over Wi-Fi.** Finds cameras on the network (Bonjour on the Mac, plus a scan of the local network that also works on iPad), or connects by address, including the camera's own hotspot at 192.168.1.1.
- **One-time PIN pairing** for the ZR, Z8, Z9, Zf and other recent bodies: both screens show the same code, you confirm, press OK on the camera, and mCapture reconnects by itself. The Z 7II and older need no pairing.
- **Live view** with tap-to-move focus point, autofocus, manual focus nudges, grids (thirds, golden ratio, centre, diagonals), crop guides (4:5, 1:1, 9:16, 16:9, 2:3, 5:7), focus peaking, clipping warnings, a live histogram, and a ghost overlay of any earlier shot for matching angles across a series.
- **Camera settings** from the app: shutter, aperture, ISO, exposure compensation, white balance, focus mode, metering, release mode, image quality, image size, and where files are saved (camera card and this device, or this device only).
- **Every shot reviewed as it arrives.** RAW, JPEG or both; the full-size JPEG inside each NEF is used for review. Each shot gets a sharpness score at the focus point, a warning when the sharpest area is somewhere else (focus missed the subject), highlight and shadow clipping, an RGB histogram and a sharpness map. A 100% focus check reads the full-resolution picture. Compare any shot with the one before.
- **Projects.** One folder per project in `Pictures/mCapture`, files named by a template (`{project}_{seq}` by default), ratings, pick or reject, colour labels and notes. Ratings and labels go into `.xmp` sidecars that Lightroom reads.
- **Lightroom, Photoshop, Affinity.** Each original can also be copied into a folder Lightroom Classic auto-imports from. On the Mac, open any shot in Photoshop, Lightroom or Affinity, or show it in Finder.
- **Client view.** Turn it on and a client or art director opens a link (or scans the QR code) on their own iPad, phone or laptop on the same Wi-Fi. They see shots as they arrive and can pick, rate and leave notes; they cannot touch the camera.

## Tested so far, and what is not

Everything above has been run end to end against a **simulated Nikon camera** (`crates/ptp/src/sim.rs`). It speaks the same PTP/IP protocol, does the ZR's PIN pairing, streams live view, and captures NEF and JPEG files whose focus and exposure follow the settings. The automated tests cover pairing, reconnecting, settings, capture, download and the focus verdicts.

**It has not yet met a real camera.** The protocol follows libgphoto2 and the ZR pairing sequence documented in libgphoto2 issue #1314, but Nikon bodies differ in small ways. The first session with your Z 7II and ZR is where the rough edges will show. Run the engine from the terminal with `RUST_LOG=debug`, and send me what it prints when something misbehaves.

- **D810:** it has no built-in Wi-Fi, so it needs USB. USB is the next step: it goes through Apple's ImageCaptureCore framework on both Mac and iPad.
- **Sharpness scores** are tuned on the simulator. Expect to adjust the scale (`SHARP_SCALE` in `crates/engine/src/analysis.rs`) after a real product, food and portrait session.
- **Bonjour on iPad** needs a multicast entitlement from Apple; until then the iPad finds cameras by scanning the network, which works.

## Run it on your Mac

You need Xcode (with its command line tools), Rust (`curl https://sh.rustup.rs -sSf | sh`) and Node.js 20 or newer.

```bash
git clone https://github.com/meritconcepttz-hub/mcapture && cd mcapture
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
| L | Switch between live view and review |
| F | Autofocus |
| Z | Check focus at 100% |
| P | Focus peaking |
| C | Clipping |
| G | Next grid |
| B | Compare with the previous shot |
| ← → | Previous or next shot |
| 1–5, 0 | Rating |
| U / X | Pick / reject |
| Esc | Close the focus check, back to live view |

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
