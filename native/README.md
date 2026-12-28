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
./dist/aot-preview/MoonFall.exe
```

The optional preview exercises direct AOT jobs for Luna, provider editing and the four WAV previews. Its executable needs the adjacent assets and runtime. It has no authentication or desktop agent. Keep it separate from the complete app. Never distribute local preferences or logs.
