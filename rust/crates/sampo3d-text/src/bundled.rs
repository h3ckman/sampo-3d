// SPDX-License-Identifier: MPL-2.0
//! The bundled fonts: the files in `third_party/fonts/`, compiled in. Their sources, licenses and
//! the commands that subset them are in `third_party/fonts/README.md`.

use crate::fonts::Font;

/// One bundled font, as the table lists it.
#[cfg_attr(not(feature = "bundled-fonts"), allow(dead_code))]
pub(crate) struct Bundled {
    pub id: &'static str,
    pub name: &'static str,
    pub group: crate::FontGroup,
    pub joins_letters: bool,
    pub needs_big_sizes: bool,
    pub license: &'static str,
    /// The file's path under `third_party/fonts/`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub path: &'static str,
    pub sha256: &'static str,
    pub variations: &'static [(&'static [u8; 4], f32)],
}

#[cfg(feature = "bundled-fonts")]
macro_rules! font_file {
    ($path:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../third_party/fonts/",
            $path
        ))
    };
}

#[cfg(feature = "bundled-fonts")]
macro_rules! bundled {
    ($( $id:literal, $name:literal, $group:ident, $joins:literal, $big:literal, $license:literal,
        $path:literal, $sha:literal, $vars:expr; )*) => {
        /// Every bundled font with its bytes, in picker order.
        pub(crate) const BUNDLED: &[(Bundled, &[u8])] = &[$(
            (
                Bundled {
                    id: $id,
                    name: $name,
                    group: crate::FontGroup::$group,
                    joins_letters: $joins,
                    needs_big_sizes: $big,
                    license: $license,
                    path: $path,
                    sha256: $sha,
                    variations: $vars,
                },
                font_file!($path),
            ),
        )*];
    };
}

#[cfg(feature = "bundled-fonts")]
bundled! {
    "inter-bold", "Inter Bold", Bold, false, false, "OFL-1.1",
        "inter/Inter-Bold.ttf",
        "3c037a5171945bc054895dfd2b5974937877df45acf217341322c0c2213d2d4a", &[];
    "inter-black", "Inter Black", Bold, false, false, "OFL-1.1",
        "inter/Inter-Black.ttf",
        "1a421f349bc46a4e2885de7e418482a4626af6aad4219060d404e267220febfd", &[];
    "archivo-black", "Archivo Black", Bold, false, false, "OFL-1.1",
        "archivo-black/ArchivoBlack-Regular.ttf",
        "ce3c55c4c070cd526947c86b06b68c3ab2ae2e94c1939e670d9ccbeb2344ea36", &[];
    "atkinson-hyperlegible-bold", "Atkinson Hyperlegible Bold", Legible, false, false, "OFL-1.1",
        "atkinson-hyperlegible/AtkinsonHyperlegible-Bold.ttf",
        "a636f6148d37bb4fda34566194d5f08c0c8ebdd08181fe6a2fdb3034aaf0bce7", &[];
    "fredoka-bold", "Fredoka Bold", Rounded, false, false, "OFL-1.1",
        "fredoka/Fredoka-Bold.ttf",
        "ee29b087165583b15ba0099979d9bf71055f52078791f8a1789e4700a1e7f514", &[];
    "nunito-black", "Nunito Black", Rounded, false, false, "OFL-1.1",
        "nunito/Nunito-Black.ttf",
        "88fdf92ea2dc5e05ef5f7ffbab7b0a44759525bd2fda7286068215971515b11d", &[];
    "titan-one", "Titan One", Rounded, false, false, "OFL-1.1",
        "titan-one/TitanOne-Regular.ttf",
        "563ff6de179bbd44bcd7d2a6c448d6dc3bf935834237cf1250e506e65cd86ff1", &[];
    "pacifico", "Pacifico", Script, true, false, "OFL-1.1",
        "pacifico/Pacifico-Regular.ttf",
        "d5aeffba3f6187a1eab3dea957988448246a2ec399015a8ca74d5dcbaf05d81d", &[];
    "lobster", "Lobster", Script, true, false, "OFL-1.1",
        "lobster/Lobster-Regular.ttf",
        "d6568e697fd50cedc0be04d8aae4127fe95add607e7bff954ca88604be80c205", &[];
    "leckerli-one", "Leckerli One", Script, true, false, "OFL-1.1",
        "leckerli-one/LeckerliOne-Regular.ttf",
        "3f38ed99a07ab426eaa64c7d5773850a5dc8e6719b03125efce2cfbc82b083d7", &[];
    "dancing-script-bold", "Dancing Script Bold", Script, true, false, "OFL-1.1",
        "dancing-script/DancingScript-Variable.ttf",
        "21808625578fe8d8cd10cb684be546dca077b27cd03a53a2f1ec11dc743c924c", &[(b"wght", 700.0)];
    "yellowtail", "Yellowtail", Script, true, false, "Apache-2.0",
        "yellowtail/Yellowtail-Regular.ttf",
        "f3501460cfb30d836ebb2290f8f32c20e9306c4788057d68340617ef0b76757a", &[];
    "great-vibes", "Great Vibes", Script, true, true, "OFL-1.1",
        "great-vibes/GreatVibes-Regular.ttf",
        "6ab52bbab19817ca7c9022bf79e93c44b5004fa630cc292e66318f52696e0d25", &[];
    "roboto-slab-bold", "Roboto Slab Bold", Slab, false, false, "Apache-2.0",
        "roboto-slab/RobotoSlab-Bold.ttf",
        "039ec21f046d0a94d057b5a6079146e6a416799851669e0431a523e8946d4eed", &[];
    "allerta-stencil", "Allerta Stencil", Stencil, false, false, "OFL-1.1",
        "allerta-stencil/AllertaStencil-Regular.ttf",
        "8c504d1be20768941ab04251a389ad82d5782d647fa1c4029c811dc5bc2abd59", &[];
    "big-shoulders-stencil-bold", "Big Shoulders Stencil Bold", Stencil, false, false, "OFL-1.1",
        "big-shoulders-stencil/BigShouldersStencil-Bold.ttf",
        "d18c723f0c032bc6f376f5ee5374eef1066b346cde19395d4f123736284e6b36", &[];
    "bungee", "Bungee", Display, false, false, "OFL-1.1",
        "bungee/Bungee-Regular.ttf",
        "9d6b84550ec9f38ae0e9089f6f6f6aaa0092e175c3cf713f896ce8da7bdff9ce", &[];
    "black-ops-one", "Black Ops One", Display, false, false, "OFL-1.1",
        "black-ops-one/BlackOpsOne-Regular.ttf",
        "8ad2136c53fc11ada9281664f03005926ae1d277d225688dff89c0b88aed7460", &[];
    "jetbrains-mono-bold", "JetBrains Mono Bold", Mono, false, false, "OFL-1.1",
        "jetbrains-mono/JetBrainsMono-Bold.ttf",
        "dcbaf1e2573c61c95f555c8592d6294f704f0dc27a717a70d960814b8304b8f1", &[];
}

#[cfg(not(feature = "bundled-fonts"))]
pub(crate) const BUNDLED: &[(Bundled, &[u8])] = &[];

/// The table's starting fonts.
pub(crate) fn fonts() -> Vec<Font> {
    BUNDLED
        .iter()
        .map(|(b, bytes)| Font {
            info: crate::FontInfo {
                id: b.id.to_string(),
                name: b.name.to_string(),
                group: Some(b.group),
                joins_letters: b.joins_letters,
                needs_big_sizes: b.needs_big_sizes,
                bundled: true,
                license: Some(b.license.to_string()),
                sha256: b.sha256.to_string(),
            },
            data: crate::fonts::FontData::Static(bytes),
            variations: b.variations,
        })
        .collect()
}

#[cfg(all(test, feature = "bundled-fonts"))]
mod tests {
    use super::BUNDLED;
    use std::path::Path;

    fn folder(path: &str) -> std::path::PathBuf {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../third_party/fonts")
            .join(path);
        file.parent().unwrap().to_path_buf()
    }

    #[test]
    fn each_file_matches_its_recorded_hash() {
        for (b, bytes) in BUNDLED {
            assert_eq!(crate::sha256_hex(bytes), b.sha256, "{}", b.id);
        }
    }

    #[test]
    fn each_font_has_its_licence_beside_it() {
        for (b, _) in BUNDLED {
            let dir = folder(b.path);
            let (file, needle) = match b.license {
                "OFL-1.1" => ("OFL.txt", "SIL OPEN FONT LICENSE Version 1.1"),
                "Apache-2.0" => ("LICENSE.txt", "Version 2.0, January 2004"),
                other => panic!("{}: unexpected license {other}", b.id),
            };
            let text = std::fs::read_to_string(dir.join(file))
                .unwrap_or_else(|e| panic!("{}: {file}: {e}", b.id));
            assert!(text.contains(needle), "{}: {file}", b.id);
        }
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<&str> = BUNDLED.iter().map(|(b, _)| b.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
