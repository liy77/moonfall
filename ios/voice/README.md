# MoonFall voice for iOS

This target is an independent entry point into MoonFall. It uses the existing Luna images
and reads editable Portuguese text with the system synthesizer. Reading can be stopped
and the next utterance can use one of three speeds. The draft lives in memory.
The desktop agent, providers, microphone input, wake word and overlay are outside this target.

## Integration

* Mikasa compiles `voice.mika` directly to an ARM64 Mach-O object. The object and
  `crates/astra-vm/runtime/mikasa_aot_rt.c` must come from compatible Mikasa revisions.
* Mocida owns UIApplicationMain, the safe area, keyboard layout, native scrolling
  and input events. Its `UINativeApp_Main` runs `mikasa_run` on the program thread.
  The program blocks in `Next(-1)` when idle, keeps control IDs across rotations,
  and reuses the same editor. It requests no polling timer.
* `entry.m` translates bundle paths and editor events. The main app can link
  `speech.m` with ARC and AVFoundation independently of this target. Import
  `MFSpeakText(text: str, speed: i32, language: i32)` and `MFStop()` via a
  static link in Mikasa. The header lists the integer conventions. Posted values
  0 and 1 are reserved here for cancellation and completion. A new producer
  of posted events should use separate codes and update the event dispatch.
  UIKit and speech stay on the main queue. The program copies edited text before
  calling Next again. No provider tokens or desktop assets other than Luna are bundled.

## Build on a Mac

Use the primary MoonFall checkout alongside `Projects/mocida` and `Projects/mikasa`.
Install Xcode and CMake 3.24 or later. Build the ARM64-capable Mikasa CLI on the Mac
or point `MIKASA` to its absolute path. Both SDKs target iOS 16 or later.

```sh
bash tools/build-ios-voice.sh simulator
bash tools/build-ios-voice.sh device
```

The device build is unsigned. To install on hardware, open the generated Xcode project
in `dist/ios/voice/ios-arm64`, select your team and a unique bundle identifier, then run.
On Apple Silicon, boot an iPhone simulator, install the .app path printed by the
simulator build with `xcrun simctl install booted PATH_TO_APP`, then run
`xcrun simctl launch booted org.moonfall.voice`.

Check that the keyboard and rotation preserve the draft and that dragging dismisses
the keyboard. Try blank input, accented text, each speed, Stop, and a second reading.
Check that the face and enabled controls reset after cancellation and completion.

## Cross-platform test

With Python, LLVM (clang, llvm-nm, ld64.lld), and the ARM64-capable Mikasa CLI
on PATH, set `MOONFALL_TEST_ARM64=1` and run
`uv run --no-project --with unicorn python tests/test_ios_voice.py -v`.
This links the two Mach-O targets with test doubles and runs the standalone
reader in Unicorn. To exercise the full app with the phone double, build
`ios/app.mika` for linux-arm64 and run `bash ios/tests/voice_layout.sh app.o`
on Linux with the dependencies of `ios/tests/run.sh`. It checks both languages,
the microphone button, transcript viewport and animation timer at ten heights.
Apple framework linking, audio, keyboard interaction and signing need the Mac checks above.
