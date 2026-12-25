# Bundled fonts

The fonts the text generators offer on every platform (forge `docs/plans/generators.md` §10). `sampo3d-text` compiles these files in with its default `bundled-fonts` feature, so iOS, Android and the web draw the same bytes. Each folder holds one family's file, most of them subset (and some instanced) as *Changes made* says, and its licence file as published. They're never sold on their own. The Swift package's `Sampo3DLicenses` product carries these licence texts for apps to show ([`rust/NOTICE.md`](../../rust/NOTICE.md) says how they're kept current).

## Source
Every file comes from the [google/fonts](https://github.com/google/fonts) repository at commit `ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9`, from `ofl/<family>/` or `apache/<family>/`, with the licence file beside it there (`OFL.txt` or `LICENSE.txt`).

## Changes made
- **Variable fonts are instanced** to one weight with fontTools' instancer (`--static --update-name-table`), so the file holds that weight alone.
- **Files are subset** to Latin (with Latin Extended), Greek and Cyrillic, plus common punctuation and symbols. Subsetting keeps every glyph shape, the shaping tables (`GSUB`, `GPOS`, `kern`) and the name table; it drops hinting, which printing doesn't use.
- **Reserved Font Names:** five fonts' licences reserve their names: Allerta Stencil ("Allerta"), Dancing Script ("Dancing Script"), Leckerli One ("Leckerli", "Leckerli One"), Lobster ("Lobster") and Titan One ("Titan" in its licence, which covers "Titan One", the name in the font's name table). OFL §3 forbids a modified version from using a reserved name, so these files are exactly as google/fonts publishes them: neither subset nor instanced. Dancing Script stays variable; `sampo3d-text` draws it at weight 700.

The commands, with fontTools 4.69.1 (MIT), where `<axes>` is the instance in the table below:

```sh
uv run --no-project --with fonttools==4.69.1 python -m fontTools.varLib.instancer --static --update-name-table -o <instance>.ttf <source>.ttf <axes>
uv run --no-project --with fonttools==4.69.1 python -m fontTools.subset <instance or source>.ttf \
  --unicodes=U+0000-00FF,U+0100-024F,U+0250-02FF,U+0300-036F,U+0370-03FF,U+0400-052F,U+1C80-1C8F,U+1E00-1EFF,U+1F00-1FFF,U+2000-206F,U+20A0-20CF,U+2100-214F,U+2190-2193,U+2212,U+2215,U+2C60-2C7F,U+2DE0-2DFF,U+A640-A69F,U+A720-A7FF,U+FEFF,U+FFFD \
  --layout-features='*' --name-IDs='*' --name-languages='*' --name-legacy --notdef-outline --no-hinting \
  --output-file=<file>.ttf
```

## The files
Sizes in bytes; 2,449,252 in all.

| Id | Folder and file | Source | Licence | Reserved name | Made by | Bytes | SHA-256 |
|---|---|---|---|---|---|---|---|
| `inter-bold` | `inter/Inter-Bold.ttf` | `ofl/inter/Inter[opsz,wght].ttf` | OFL-1.1 | none | instance `opsz=14 wght=700`, subset | 254,124 | `3c037a5171945bc054895dfd2b5974937877df45acf217341322c0c2213d2d4a` |
| `inter-black` | `inter/Inter-Black.ttf` | `ofl/inter/Inter[opsz,wght].ttf` | OFL-1.1 | none | instance `opsz=14 wght=900`, subset | 254,920 | `1a421f349bc46a4e2885de7e418482a4626af6aad4219060d404e267220febfd` |
| `archivo-black` | `archivo-black/ArchivoBlack-Regular.ttf` | `ofl/archivoblack/ArchivoBlack-Regular.ttf` | OFL-1.1 | none | subset | 41,936 | `ce3c55c4c070cd526947c86b06b68c3ab2ae2e94c1939e670d9ccbeb2344ea36` |
| `atkinson-hyperlegible-bold` | `atkinson-hyperlegible/AtkinsonHyperlegible-Bold.ttf` | `ofl/atkinsonhyperlegible/AtkinsonHyperlegible-Bold.ttf` | OFL-1.1 | none | subset | 33,560 | `a636f6148d37bb4fda34566194d5f08c0c8ebdd08181fe6a2fdb3034aaf0bce7` |
| `fredoka-bold` | `fredoka/Fredoka-Bold.ttf` | `ofl/fredoka/Fredoka[wdth,wght].ttf` | OFL-1.1 | none | instance `wdth=100 wght=700`, subset | 38,296 | `ee29b087165583b15ba0099979d9bf71055f52078791f8a1789e4700a1e7f514` |
| `nunito-black` | `nunito/Nunito-Black.ttf` | `ofl/nunito/Nunito[wght].ttf` | OFL-1.1 | none | instance `wght=900`, subset | 119,648 | `88fdf92ea2dc5e05ef5f7ffbab7b0a44759525bd2fda7286068215971515b11d` |
| `titan-one` | `titan-one/TitanOne-Regular.ttf` | `ofl/titanone/TitanOne-Regular.ttf` | OFL-1.1 | Titan, Titan One | unchanged | 55,712 | `563ff6de179bbd44bcd7d2a6c448d6dc3bf935834237cf1250e506e65cd86ff1` |
| `pacifico` | `pacifico/Pacifico-Regular.ttf` | `ofl/pacifico/Pacifico-Regular.ttf` | OFL-1.1 | none | subset | 200,992 | `d5aeffba3f6187a1eab3dea957988448246a2ec399015a8ca74d5dcbaf05d81d` |
| `lobster` | `lobster/Lobster-Regular.ttf` | `ofl/lobster/Lobster-Regular.ttf` | OFL-1.1 | Lobster | unchanged | 406,076 | `d6568e697fd50cedc0be04d8aae4127fe95add607e7bff954ca88604be80c205` |
| `leckerli-one` | `leckerli-one/LeckerliOne-Regular.ttf` | `ofl/leckerlione/LeckerliOne-Regular.ttf` | OFL-1.1 | Leckerli, Leckerli One | unchanged | 43,212 | `3f38ed99a07ab426eaa64c7d5773850a5dc8e6719b03125efce2cfbc82b083d7` |
| `dancing-script-bold` | `dancing-script/DancingScript-Variable.ttf` | `ofl/dancingscript/DancingScript[wght].ttf` | OFL-1.1 | Dancing Script | unchanged (drawn at `wght=700`) | 133,636 | `21808625578fe8d8cd10cb684be546dca077b27cd03a53a2f1ec11dc743c924c` |
| `yellowtail` | `yellowtail/Yellowtail-Regular.ttf` | `apache/yellowtail/Yellowtail-Regular.ttf` | Apache-2.0 | n/a | subset | 57,784 | `f3501460cfb30d836ebb2290f8f32c20e9306c4788057d68340617ef0b76757a` |
| `great-vibes` | `great-vibes/GreatVibes-Regular.ttf` | `ofl/greatvibes/GreatVibes-Regular.ttf` | OFL-1.1 | none | subset | 282,836 | `6ab52bbab19817ca7c9022bf79e93c44b5004fa630cc292e66318f52696e0d25` |
| `roboto-slab-bold` | `roboto-slab/RobotoSlab-Bold.ttf` | `apache/robotoslab/RobotoSlab[wght].ttf` | Apache-2.0 | n/a | instance `wght=700`, subset | 114,780 | `039ec21f046d0a94d057b5a6079146e6a416799851669e0431a523e8946d4eed` |
| `allerta-stencil` | `allerta-stencil/AllertaStencil-Regular.ttf` | `ofl/allertastencil/AllertaStencil-Regular.ttf` | OFL-1.1 | Allerta | unchanged | 20,260 | `8c504d1be20768941ab04251a389ad82d5782d647fa1c4029c811dc5bc2abd59` |
| `big-shoulders-stencil-bold` | `big-shoulders-stencil/BigShouldersStencil-Bold.ttf` | `ofl/bigshouldersstencil/BigShouldersStencil[opsz,wght].ttf` | OFL-1.1 | none | instance `opsz=72 wght=700`, subset | 83,752 | `d18c723f0c032bc6f376f5ee5374eef1066b346cde19395d4f123736284e6b36` |
| `bungee` | `bungee/Bungee-Regular.ttf` | `ofl/bungee/Bungee-Regular.ttf` | OFL-1.1 | none | subset | 101,564 | `9d6b84550ec9f38ae0e9089f6f6f6aaa0092e175c3cf713f896ce8da7bdff9ce` |
| `black-ops-one` | `black-ops-one/BlackOpsOne-Regular.ttf` | `ofl/blackopsone/BlackOpsOne-Regular.ttf` | OFL-1.1 | none | subset | 122,076 | `8ad2136c53fc11ada9281664f03005926ae1d277d225688dff89c0b88aed7460` |
| `jetbrains-mono-bold` | `jetbrains-mono/JetBrainsMono-Bold.ttf` | `ofl/jetbrainsmono/JetBrainsMono[wght].ttf` | OFL-1.1 | none | instance `wght=700`, subset | 84,088 | `dcbaf1e2573c61c95f555c8592d6294f704f0dc27a717a70d960814b8304b8f1` |

The hashes are those `sampo3d-text` records for each bundled font; its tests check them against the files.
