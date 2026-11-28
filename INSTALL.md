# Installing mCapture

## On a Mac

1. Open the newest release: https://github.com/meritconcepttz-hub/mcapture/releases/latest
2. Download **mCapture.dmg**, open it, and drag **mCapture** onto **Applications**.
3. Open mCapture from Applications. If macOS says it cannot check it for malware, click **Done**, then open **System Settings › Privacy & Security**, scroll down and click **Open Anyway**. You do this once.
4. When it asks to find devices on your local network, click **Allow**. Without it, mCapture cannot see the camera.

It runs on Apple Silicon and Intel Macs with macOS 13 or later.

The warning in step 3 goes away once the Mac app is signed with the company's Developer ID: add the signing secrets listed at the top of `.github/workflows/mac.yml`.

### Updates

mCapture updates itself. It checks when it opens and every three hours, installs a new version quietly, and offers **Restart now** (or it starts the next time you open mCapture). Every change to the app's code is built and published as a new version by GitHub (`.github/workflows/mac.yml`).

For that, the builds need a public place to publish to and two secrets, set up once:

1. Create a **public** repository named `mcapture-releases` under meritconcepttz-hub, empty. It holds installers only, like `mnotch-releases`.
2. Create a token that can publish there: on GitHub, **Settings › Developer settings › Personal access tokens › Fine-grained tokens › Generate new token**. Resource owner **meritconcepttz-hub**, repository access **Only select repositories › mcapture-releases**, permission **Contents: Read and write**. Copy the token.
3. In https://github.com/meritconcepttz-hub/mcapture/settings/secrets/actions add:

   | Name | Value |
   | --- | --- |
   | `RELEASES_TOKEN` | the token from step 2 |
   | `TAURI_SIGNING_PRIVATE_KEY` | the whole text of `mcapture-updater.key` (the update signing key) |

Keep a copy of the signing key somewhere safe, such as a password manager. Installed copies accept only updates signed with it; with a new key, everyone has to download mCapture once more by hand.

## On an iPad

Apple only lets apps onto an iPad through the App Store or TestFlight. mCapture goes through TestFlight. You set it up once, in a browser, and after that every new version arrives like an App Store update.

### Once, on the Mac, in a browser

1. **Register the app's ID.** On https://developer.apple.com/account/resources/identifiers, click **+**, choose **App IDs › App**, describe it as mCapture, and enter the Bundle ID `com.msuite.mcapture` (Explicit). Continue and Register.
2. **Create the app.** On https://appstoreconnect.apple.com, go to **Apps › + › New App**. Platform **iOS**, name **mCapture**, language English, Bundle ID **com.msuite.mcapture**, SKU `mcapture`. Create.
3. **Make a key for GitHub.** In App Store Connect, open **Users and Access › Integrations › App Store Connect API**, and generate a **Team key** with **Admin** access (signing in the cloud needs it). Note the **Issuer ID** (above the table) and the **Key ID**, and download the key (the `.p8` file; you can only download it once).
4. **Give GitHub the key.** In https://github.com/meritconcepttz-hub/mcapture/settings/secrets/actions, add four secrets with **New repository secret**:

   | Name | Value |
   | --- | --- |
   | `APPLE_API_KEY_ID` | the Key ID |
   | `APPLE_API_ISSUER` | the Issuer ID |
   | `APPLE_API_KEY_P8` | the whole text of the `.p8` file (open it in TextEdit and copy everything) |
   | `APPLE_TEAM_ID` | your Team ID, from https://developer.apple.com/account › Membership details |

5. **Build it.** Open https://github.com/meritconcepttz-hub/mcapture/actions/workflows/ipad.yml, click **Run workflow**. In 15 to 25 minutes the build reaches TestFlight; Apple then takes a few minutes more to process it.
6. **Let yourself test it.** In App Store Connect, open mCapture › **TestFlight › Internal Testing**, add a group, and add yourself (and anyone else on the team).

### On the iPad

1. Install **TestFlight** from the App Store.
2. Open the email invitation on the iPad (or open TestFlight: the app is listed there), and tap **Install**.
3. Open mCapture and tap **Allow** when it asks to find devices on the local network.

New versions appear in TestFlight by themselves. Each TestFlight build works for 90 days; releasing a new version resets that.

## Connecting the camera by USB cable (simplest)

1. On the camera, open **Network menu › USB** and choose **MTP/PTP**. If the camera is connected to a computer over Wi-Fi, end that first (**Connect to computer › Network settings › End current connection**): the camera won't take USB while Wi-Fi is in use.
2. Plug the camera into the Mac (or the iPad's USB-C port) with a USB-C **data** cable. A charge-only cable powers the camera but won't connect it.
3. mCapture finds the camera and connects by itself. The first time, macOS or iPadOS asks whether mCapture may use the camera: allow it.

If Photos or Image Capture opens when you plug the camera in, close it. To stop that, open Image Capture, choose the camera, and set **Connecting this camera opens** to **No application**.

The Mac keeps its own Wi-Fi and internet, live view is quicker, and each RAW file arrives in a second or two.

## Connecting the camera over Wi-Fi

You set the camera up once. These are the Nikon ZR's menus; other Z cameras are close.

1. On the camera, turn **Airplane mode** off, and end any **Connect to smart device** (SnapBridge) connection: the camera talks to one kind of device at a time.
2. Open **Network menu › Connect to computer**. If there is a **Connection type**, choose **Camera control**.
3. Choose **Network settings › Create profile**, keep the name, then **Search for Wi-Fi network** and pick the Wi-Fi the Mac or iPad is on. Enter its password and choose **Obtain automatically**.
   Away from Wi-Fi, choose **Direct connection to computer** instead, and join the network the camera shows (its name and password are on the camera's screen) from the Mac or iPad.
4. The camera then says **Start pairing** and asks for Nikon's Wireless Transmitter Utility. You don't need it: leave the camera on that screen and open mCapture. The camera appears in the sidebar within a few seconds. Click it, check the code matches the camera's, click **Yes, pair**, and press OK on the camera.
5. From then on, switch the profile on in **Connect to computer** (it shows in green) and mCapture connects by itself.
