# Native MoonFall linker for Windows x64

This tool calls Mikasa's managed compiler, writes its x64 functions to a COFF text section and puts the metadata in read-only data. MSVC links them with the runtime archive. The app enters the linked functions through the runtime context. It does not reopen its own executable to extract code.

Use PowerShell 7, Rust with the x64 MSVC target, Visual Studio C++ tools and the Windows SDK. The development checkout expects MoonFall and Mikasa under the same parent directory. The latter must include the managed crate, its standard libraries and the run_linked runtime entry. The local checkout already includes that entry. runtime.patch records the change for a matching checkout missing it.

From MoonFall, run the following after building the renderer with aot/tools/build.ps1.

```powershell
./aot/tools/native-link/build.ps1 -Debug -Probe
```

The probe compiles and runs the module suites, checks failure exits for contracts, checks a standalone executable without source, then opens the real UI hidden under a separate application data directory for five ticks and checks its live signals. Keep the compiler, runtime archive and Windows import library together when building. The application also needs mui_host.dll, moonfall_native.dll, gecko.js, moonfall.ico and the ui folder. The probe checks the MCP handshake and tool list via redirected standard input and output.

To package a release using the same linker with the existing packaging script, run the following in a fresh PowerShell session.

```powershell
./aot/tools/build.ps1 -NativeLink
```

Each linked package goes into a fresh directory under dist/aot-native. Pass -Debug for a debug runtime, and -SkipRenderer only when both release DLLs already exist under dist/rust/target/release. The default packaging path remains available while the full application is being ported. The renderer is a separate native DLL. Building a GUI executable does not establish feature parity with the desktop host.

For speech, packaging also copies the x64 ONNX Runtime pinned in aot/src/ort.mika. Set MOONFALL_ONNX_RUNTIME to the matching DLL or install the Nemotron streaming model locally. The app checks the digest before loading the library. The inbox Windows version may be too old for the Parakeet model.
