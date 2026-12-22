<a href="https://github.com/OstellaDesign/OstellaDesign/blob/main/gradus/illuminator.md"><img src="assets/lamina.png" width="72" height="72" alt="Lamina app icon" align="right"></a>

# LAMINA

Compare two typefaces by sliding a divider through the same line of type. Both sides share a baseline, scale, and magnification. Lamina shapes each side independently, so a ligature can span three letters while the other font still shows three separate glyphs.

**[Download Lamina for Windows x64](https://github.com/OstellaDesign/lamina/releases/latest/download/lamina.exe)** · [Release notes, source, and checksums](https://github.com/OstellaDesign/lamina/releases/latest)

![A divider through Affinity compares Sitka Text on the left with Segoe UI Variable on the right. The inspector shows metrics and variation axes for both.](docs/studio.png)

## Run on Windows

Save `lamina.exe` and run it directly. The Windows x64 build uses DirectX 12. Drag the divider through the two f’s in **Affinity**, switch to **Overlay**, or select a single letter to inspect its outline in **Anatomy**.

The executable is unsigned. To check your download, run `Get-FileHash .\lamina.exe -Algorithm SHA256` in PowerShell from the download folder and compare the result with [SHA256SUMS.txt](https://github.com/OstellaDesign/lamina/releases/latest/download/SHA256SUMS.txt).

**A specimen you can reopen.** [Download the Affinity PNG](https://raw.githubusercontent.com/OstellaDesign/lamina/v0.1.0/docs/affinity.png) and drop the original file onto Lamina. It restores Cinzel Bold and Inter Medium using the bundled fonts. Try changing the sample and exporting your own version.

<details>
<summary>Font libraries, comparison controls, specimens, measurements, and CLI reference</summary>

### Start with a pair

Open the desktop program, then click **A** or **B** to search the font library. Windows discovery reads the system and current user’s Fonts folders. **Open files** reads uninstalled TTF, OTF, TTC, and OTC fonts. A single collection opens a face list. Drop two files together to load the first face of each in order. A single dropped file goes to the side under the pointer. The two arrows swap the pair.

Choose **Add folder** to scan a library, including subfolders, or drop a folder onto the studio. Select several files in **Open files** or drop three or more to add them together. **My library** shows imported fonts. Added folders are rescanned on startup. **Forget folders** stops future scans while leaving the files in place. **All fonts** returns to the full list. A scan leaves the current pair alone. It skips links, reparse points, unreadable files and fonts larger than 128 MiB. Lamina reads the files in place and does not upload them.

On first launch Windows starts with Sitka Text and Segoe UI Variable when available. Cinzel and Inter are the fallbacks. The application includes only the three open fonts and notices in [assets/fonts](assets/fonts). It reads fonts locally, without installing or modifying them.

| View | Try this |
| --- | --- |
| Compare | Type **AV office**, toggle kerning and ligatures on one side, then drag anywhere on the proof. The divider clips cached renderings. Use **Overlay** to see both inks. **Center** aligns advance centers. Turn it off to align the two origins. |
| Anatomy | Click a letter below the proof or a row under **Glyph sequence** in the inspector. Switch A and B, hover over points to see their design coordinates, or turn off **Ink** for wireframes. Enter a glyph ID to reach unencoded outlines. |
| Coverage | Choose a Unicode block or filter to characters in both fonts or just one. Search by character, block name or a code like **U+03A9**. Click either half of a tile to inspect its glyph. |
| Changes | Choose an older font as A and a revision as B. Inspect additions, removals, outline changes and spacing differences. Both font versions appear in the left column when the font provides them. |

**Same as A** or **Same as B** copies a face, its axes and its switches. Each side stays independently adjustable. **Waterfall** shows the sample at nine sizes from 8 to 72. **Auto optical size** follows each line within the available optical range. The OpenType rail combines tags from both fonts. A dash marks an unavailable feature.

**Save report** on Changes writes every changed glyph to JSON and a readable .txt summary, regardless of the current filter. The JSON `total` counts all glyphs compared. It uses the same report as `proof compare`.

Lamina stores the pair, paths, added folders, sample, settings, and window geometry locally in `%LOCALAPPDATA%\ARMISTICE\.LAMINA\session.json`. Fonts passed on the command line take precedence. Lamina retries unavailable fonts at the next launch and keeps their settings until you choose a replacement. An unreadable session is moved to `session.corrupt.json`, replacing the previous recovery copy.

Edit the shared sample directly at the top of the paper. Samples, zoom and Fit sit below the proof. Scroll over the proof to zoom. Shift-drag to pan. Double-click to fit the sample and recenter the divider. Click the divider and use the arrow keys for fine adjustments. Double-click an axis slider to reset it or edit its numeric value directly.

**Ctrl+1** or **Ctrl+O** opens picker A. **Ctrl+2** opens picker B. **Ctrl+S** saves a vector specimen. **Export specimen** offers SVG paths or an 1800 × 2400 PNG. The sheet includes your text and both fonts at the chosen variation settings, with alphabet, figure and spacing samples. Both sides use a common em size on each matching line, even when tall marks require scaling down. The SVG carries paths without embedding a font file.

### Reopen a specimen

Drop an original PNG or SVG specimen onto Lamina, choose **Open…** (**Ctrl+Shift+O**), or pass its path on launch. Lamina returns to Compare and fits the sample. The PNG carries a UTF-8 `LAMINA` text chunk and the SVG carries a `LAMINA` metadata element. Both store the sample, face names, filenames, collection indices, variation axes, OpenType switches and a checksum of each font file. The specimen omits folder paths, the rest of the library and the font files themselves. Keep the original export, since other editors may strip its metadata.

For editing, the same font revisions must be available locally. The checksum distinguishes revisions that share a name. If a face is missing, Lamina names it and keeps your current comparison. Add its folder to the library and reopen the specimen. You can still view the artwork independently in a PNG or SVG viewer.

Use `proof inspect FONT` for the available tags. Pass one or more values such as `--feature-a smcp=1 --feature-b tnum=1` to inspect, compare or specimen, using only the A side for inspect.

### Command line

The `proof` command also builds without the windowing dependencies.

```sh
cargo build --locked --release --no-default-features --bin proof
proof inspect font.ttf --text "AV office" --axis-a wght=635
proof compare old.otf new.otf --all
proof specimen first.ttc second.ttf sheet.svg --index-a 1 --no-liga-b
proof show sheet.svg
```

Use the binary in `target/release`. Inspect and compare print JSON. Collection indices start at zero. Repeat `--axis-a tag=value` or `--axis-b tag=value` to set multiple axes. The CLI refuses to overwrite a specimen. The [library](src/lib.rs) exposes the same shaping, comparison and [rendering](src/drawing.rs) code as the studio.

### Reading the measurements

- Windows symbol fonts such as Wingdings use the symbol codes recorded in the font. Coverage lists the original codes, including private-use characters. Ordinary keyboard input can map to those same glyphs during shaping.
- The inspector uses each font’s own design units. Run widths use ems. The kerning delta is the width difference against the same text shaped with kerning disabled. The glyph sequence shows each shaped advance and its difference from the nominal advance.
- **Changes** compares Unicode mappings, contour commands, advance widths and left side bearings at the current axis settings. It rounds normalized values to 0.00001 em. A reordered contour can count as a change even if the printed result is identical. Use the sample for contextual substitutions and positioning. Hinting, bitmap strikes, color layers and full OpenType layout table differences are outside this comparison.
- Text is shaped as a single horizontal run with Rustybuzz. For mixed scripts or opposite reading directions, inspect one run at a time. Unsupported characters have no automatic substitution from another font. The proof draws scalable outlines.

</details>

## Build

<details>
<summary>Rust toolchain, build commands, and local stress tests</summary>

This repository includes [the shared FERRUGO controls](crates/ferrugo_chrome). Build from the repository root with stable Rust and a native linker. On Windows, install the MSVC C++ build tools and Windows SDK, including the resource compiler. The Windows x64 release was built with Rust 1.100.1. Other platforms have not been tested for this release.

```sh
cargo run --release --locked
cargo test --locked --release
cargo clippy --locked --all-targets -- -D warnings
```

GitHub Actions runs `cargo test --locked --release` with the default desktop
features on Windows x64 using Rust 1.100.1. The ignored stress tests below
remain available for local runs.

For the Windows executable, run the following in a fresh PowerShell session. The release build also remaps local build paths.

```powershell
$env:RUSTFLAGS = '-Ctarget-feature=+crt-static'
$env:CARGO_PROFILE_RELEASE_STRIP = 'symbols'
cargo build --release --locked --bin lamina
```

### Local stress tests

Run `cargo test --release --locked --bin lamina stress_ -- --ignored --test-threads 1 --nocapture` to exercise layout changes, rapid swaps, and repeated library scans. The library test creates temporary groups of hard links to copies of Cinzel. The Windows grid benchmark uses SimSun-ExtB and MingLiU-ExtB in the Windows Fonts folder. Its timings measure building a UI frame in the test harness, excluding desktop presentation.

</details>

## Gradus identity

**[ILLUMINATOR](https://github.com/OstellaDesign/OstellaDesign/blob/main/gradus/illuminator.md) · The Illuminator.** Lamina belongs to FERRUGO, the Rust studios of ARMISTICE. The two colors distinguish the two sides of the proof. The fold in the icon is the divider you drag across the type.

## About this project

I’m a graphic designer who builds software as a hobby with AI assistance. Try it on your own setup before relying on it for important work. Bug reports and constructive feedback are welcome. Please include your Windows version, the font version, and a short sample that reproduces the issue. Only share fonts you have permission to redistribute.

Made by **OstellaDesign**. First-party code is available under [GPL-3.0-or-later](license.txt). [Third-party notices](third_party/index.md)
