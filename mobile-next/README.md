# Rift for iPhone and Android

The phone app for [Rift](../README.md): pairs with the Rift remote gateway on your computers,
shows their tabs and panes, and lets you type into them, run commands, answer what a coding
agent asks and get notified when a command finishes. The terminal itself is drawn by Rift's
Rust core (`../crates/rift-mobile`, through the `modules/rift-term` native view), the rest is
Expo (SDK 58) and React Native.

The wire format is [docs/remote-protocol.md](../docs/remote-protocol.md): a binary WebSocket
carrying `Noise_XX_25519_ChaChaPoly_BLAKE2s` with the gateway key pinned at pairing, the same
over the relay. The tests decode the shared fixtures in `../crates/rift-remote/fixtures/`.

## Run

```sh
pnpm install
pnpm core:ios        # the Rust core as modules/rift-term/ios/RiftMobile.xcframework
pnpm core:android    # the Rust core into modules/rift-term/android/src/main/jniLibs
pnpm start           # Metro on port 8091, for a development build (pnpm ios / pnpm android)
```

A Release build on an iPhone (a free Apple ID signs it for 7 days):

```sh
RIFT_NO_APNS=1 npx expo prebuild -p ios --no-install && (cd ios && pod install)
cd ios && xcodebuild -workspace Rift.xcworkspace -scheme Rift -configuration Release \
  -destination 'generic/platform=iOS' -derivedDataPath <scratch> \
  DEVELOPMENT_TEAM=<team> CODE_SIGN_STYLE=Automatic -allowProvisioningUpdates build
xcrun devicectl device install app --device <UDID> <scratch>/Build/Products/Release-iphoneos/Rift.app
```

`RIFT_NO_APNS=1` (`plugins/withoutApns.js`) drops the Push Notifications and Time Sensitive
capabilities, which a free Apple ID cannot sign; alerts while the app is closed then come
through ntfy (below).

Pair from the app's first page: scan the QR code Rift shows (Settings › Remote access › Pair a
phone, or `rift-terminal remote pair`), or paste the `rift-remote://pair?…` link.

## Over-the-air updates

Release builds carry `expo-updates` on the `production` channel (`app.json` › `updates`,
`runtimeVersion` policy `fingerprint`). The owner and EAS project come from the environment or
`~/.config/rift-release/expo.env` (`app.config.js`); without them a build gets neither updates
nor Expo push. While the app runs it checks every 15 minutes and on each return to the
foreground (`src/ota.ts`), then offers a restart once an update has downloaded.

An update reaches only builds with the same fingerprint: a change to native code, a config
plugin or a native dependency needs a new build. `/release` (`.claude/skills/release`) decides
which, writes `CHANGELOG.md` (embedded as `src/changelog.data.ts` by `pnpm changelog`; the app
shows it as What's New) and `src/release.ts`, and publishes with `scripts/eas.sh`, which runs
`eas` with the token in `~/.config/rift-release/expo-token`.

## Push and ntfy

With notifications allowed and a push project in the build, the app sends its Expo push token
to every paired computer, which then alerts through the Expo push service while the app is
closed ([protocol › Push](../docs/remote-protocol.md#push-alerts-while-the-app-is-closed)).
Without one (a `RIFT_NO_APNS` build), turn on Settings › While the app is closed ›
**Alerts through ntfy**: the computers post the same alerts to an
[ntfy](https://ntfy.sh) topic (or a self-hosted server), which the ntfy app shows.

**Try an alert** on the hidden Diagnostics page (`rift://diagnostics`) posts a local sample of each alert (`src/trySamples.ts`,
worded by `notifyText.ts` and `notify.ts` as the real ones) and shows the in-app messages in
place, with no computer paired. A sample's data names no computer, so `tapTarget` opens and
answers nothing; each sample has one identifier, so tapping it again replaces the alert shown.

## Checks

```sh
pnpm typecheck
pnpm lint
pnpm test        # vitest
```

`scripts/gates.sh mobile` runs all three from the repository root (after
`pnpm install --frozen-lockfile`); `scripts/gates.sh mobile-core` checks the Rust core for the
phones.
