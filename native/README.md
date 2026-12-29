# MoonFall on Windows

Run `./tools/build-aot.ps1 -SkipIcon` from the repository root using a Mikasa compiler that supports both the native backend and Precise. The complete application is copied to `dist/aot/MoonFall.exe`.

The Windows build compiles `native/engine.mika` directly to x64 and runs it once to generate the immutable recipe and animation tables in `app/plans.mika`. The tables ship as constants in the full Precise host, which uses native LTO for the GUI, accessibility, speech, networking and agent. No process starts on a frame or a game command. The checked-in tables support cross builds. After changing the plans or the shared frame function, regenerate them with `./tools/build-plans.ps1` and run `python tests/test_plans.py`.

## Commands without a text provider

- “Pesquise na web por astronomia” sends the search to DuckDuckGo, falls back to Bing when no results are returned, and displays the first two titles and domains. Network access is required. Plain “pesquise astronomia” keeps opening the browser.
- “Como fazer uma picareta no Minecraft?” prints three rows. Each digit stands for a hotbar slot. A dash means an empty cell.
- “Minecraft pule”, “Minecraft avance”, “Minecraft volte”, “Minecraft mine” and “Minecraft coloque bloco” send a single bounded action after confirmation. Use the usual Java key bindings, with the game in front and no menu open.
- For “craftar uma picareta de madeira no Minecraft”, open a **3×3 crafting table** in windowed Java Edition with default textures. Empty the grid and cursor, put three matching planks in hotbar slot 1 and two sticks in slot 2, and leave slot 9 empty. Call Luna over that window. Confirm to make one batch. Esc or losing focus stops further inputs. Check the cursor and grid after interruption.

The helper recognizes the table geometry and whether slots look occupied. It cannot identify the material, verify the item name, gather materials, or navigate the world autonomously. Use a local test world. All recipes use the same slot convention: slot 1 contains the primary material, slot 2 contains sticks for tools/torches or planks for beds. A furnace and a chest share the same pattern.

## Isolated direct-backend preview

```powershell
./tools/build-preview.ps1
python tests/test_native_package.py
./dist/aot-preview/direct/MoonFall.exe
```

Use Windows x64 with `mikasa.exe`, `mikasa-rt.exe` and the native Mocida package. The compiler can locate the runtime and `mui-native.exe` alongside itself. Use `MIKASA_RT_BIN` and `MUI_NATIVE_BIN` to select other builds. Run `./tools/build-preview.ps1 -Tab 5` to start on appearance settings.

The compiler embeds the MUI document and job configuration. It builds the Luna animation, provider editor, appearance and local voice sample jobs as machine code. The provider editor and Luna animation read the signal pipe directly. The appearance and voice sample jobs use the runtime for system services. Use a compiler with native_stdin_ready support and pass its absolute path with -Mikasa when testing a local compiler build. Display detection runs at startup and when changing settings tabs. The preview remembers themes, display choice, local switches and provider order. It uses light and dark ink for explicit themes. Adaptive desktop brightness, global shortcuts, account authentication, transcription, agent execution and free-form speech still require the full host.

Distribute only `MoonFall.exe`, `assets/` and `runtime/` from `dist/aot-preview/direct/`. The adjacent `src/` directory is a build input. Never distribute `.data/`, which contains local preferences and logs. The preview is for testing with local data. Avoid entering credentials.
