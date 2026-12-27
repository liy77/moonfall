# MoonFall native AOT preview

Run these commands from the repository root with the Windows x64 Mikasa toolchain and its matching mui-native and mikasa-rt binaries on PATH.

~~~powershell
.\tools\build-aot.ps1
python tests/test_native_package.py
.\dist\native\MoonFall.exe
~~~

The package uses the direct native backend. The MUI window is packaged with precompiled Mikasa jobs for Luna, the provider list and local playback. Distribute MoonFall.exe, assets/ and runtime/ together. Never distribute .data/, which contains user-specific preferences and logs.

The preview currently supports the gallery, listing, adding, removing and restoring providers, and playback of the four Kokoro examples on Windows. It does not yet authenticate accounts, transcribe audio, run the agent, automate the desktop, or synthesize free-form responses. Keep it separate from production and avoid entering credentials. The source tests exercise the compiled workers using the same input framing as Mocida.
