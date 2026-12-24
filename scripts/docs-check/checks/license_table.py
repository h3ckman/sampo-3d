# SPDX-License-Identifier: MPL-2.0
"""The kit's license table, for the licenses check (licenses.py, D-73): the SPDX ids a third-party.json may
name, and the phrases that identify each license's text.

A new id is a kit PR, checked against the license boundaries decision (D-23) there. The table names a license;
it doesn't allow it: whether a license may sit in a repo is D-23's policy, applied when a row is reviewed.

The ids are those in the family's lists on 2026-12-23 (sampo-3d `rust/NOTICE.md` and
`third_party/fonts/README.md`, SlicerKit `engines/orca/NOTICE.md` and `engines/native/NOTICE.md`, forge-ios's
notices) and in D-23. The phrases were read that day from each license's text: the family's own license files
(`tools/docs/tests/fixtures/licenses/texts/`) and, for the others, SPDX's license-list-data at v3.29.0
(https://github.com/spdx/license-list-data/tree/v3.29.0/text). 0BSD (for adler2's `0BSD OR MIT OR Apache-2.0`)
and ISC's phrases were read on 2026-12-24 from two crates' own files, adler2 2.0.1's `LICENSE-0BSD` and
libloading 0.8.9's `LICENSE` (ISC), copied into the same fixtures folder. They're matched against a text lowercased, with
every run of anything but letters and digits read as one space, so comment markers and line breaks don't count.
"""
from __future__ import annotations

from typing import NamedTuple


class Text(NamedTuple):
    """How a license's text is recognized: any one signature, each a set of phrases that must all appear, and
    no phrase from `none` (which tells a text from the one it contains or resembles)."""
    signatures: tuple[tuple[str, ...], ...]
    none: tuple[str, ...] = ()


MIT_GRANT = "permission is hereby granted free of charge to any person obtaining a copy of this software"
BSD_GRANT = ("redistribution and use in source and binary forms with or without modification are permitted "
             "provided that the following conditions are met")
# ISC's grant is 0BSD's whole grant; only ISC's condition tells the two apart.
ISC_GRANT = "permission to use copy modify and or distribute this software for any purpose with or without fee is hereby granted"
ISC_CONDITION = "provided that the above copyright notice and this permission notice appear in all copies"

# Text id -> how it's recognized. A text id names a license's text; GPL-2.0-only and GPL-2.0-or-later share one.
TEXTS: dict[str, Text] = {
    "MIT": Text(((MIT_GRANT, "the above copyright notice and this permission notice shall be included in all copies"),),
                none=("sgi free software license b",)),
    "MIT-0": Text((("mit no attribution",),
                   (MIT_GRANT, "to permit persons to whom the software is furnished to do so the software is provided as is")),
                  none=("the above copyright notice and this permission notice shall be included",)),
    "Apache-2.0": Text((("apache license version 2 0 january 2004",), ("licensed under the apache license version 2 0",))),
    "LLVM-exception": Text((("llvm exceptions to the apache 2 0 license",),)),
    "MPL-2.0": Text((("mozilla public license version 2 0",),
                     ("subject to the terms of the mozilla public license v 2 0",))),
    "AGPL-3.0": Text((("gnu affero general public license version 3 19 november 2007",),
                      ("gnu affero general public license as published by the free software foundation either version 3",))),
    "GPL-3.0": Text((("gnu general public license version 3 29 june 2007",),
                     ("gnu general public license as published by the free software foundation either version 3",)),
                    none=("gnu lesser general public license version 3 29 june 2007",)),
    # No id in LICENSES names this text yet: it's here so an LGPL-3.0 file isn't read as GPL-3.0.
    "LGPL-3.0": Text((("gnu lesser general public license version 3 29 june 2007",),)),
    "GPL-2.0": Text((("gnu general public license version 2 june 1991",),
                     ("gnu general public license as published by the free software foundation either version 2 of the license",))),
    "LGPL-2.1": Text((("gnu lesser general public license version 2 1 february 1999",),
                      ("gnu lesser general public license as published by the free software foundation either version 2 1",))),
    "BSD-3-Clause": Text(((BSD_GRANT, "neither the name of"),)),
    "BSD-2-Clause": Text(((BSD_GRANT,),), none=("neither the name of",)),
    "BSL-1.0": Text((("boost software license version 1 0",), ("boost org license 1 0 txt",))),
    "Zlib": Text((("this software is provided as is without any express or implied warranty",
                   "permission is granted to anyone to use this software for any purpose including commercial "
                   "applications and to alter it and redistribute it freely"),)),
    "ISC": Text(((ISC_GRANT, ISC_CONDITION),)),
    "0BSD": Text(((ISC_GRANT,),), none=(ISC_CONDITION,)),
    "Unlicense": Text((("this is free and unencumbered software released into the public domain",),)),
    "CC0-1.0": Text((("cc0 1 0 universal",),)),
    "CC-BY-4.0": Text((("creative commons attribution 4 0 international",),)),
    "Unicode-3.0": Text((("unicode license v3",),)),
    "OFL-1.1": Text((("sil open font license version 1 1",),)),
    "SGI-B-2.0": Text((("sgi free software license b version 2 0",),)),
}


class License(NamedTuple):
    name: str
    text: str  # a key of TEXTS


# SPDX license id -> its name and its text.
LICENSES: dict[str, License] = {
    "0BSD": License("BSD Zero Clause License", "0BSD"),
    "AGPL-3.0-only": License("GNU Affero General Public License v3.0 only", "AGPL-3.0"),
    "AGPL-3.0-or-later": License("GNU Affero General Public License v3.0 or later", "AGPL-3.0"),
    "Apache-2.0": License("Apache License 2.0", "Apache-2.0"),
    "BSD-2-Clause": License("BSD 2-Clause \"Simplified\" License", "BSD-2-Clause"),
    "BSD-3-Clause": License("BSD 3-Clause \"New\" or \"Revised\" License", "BSD-3-Clause"),
    "BSL-1.0": License("Boost Software License 1.0", "BSL-1.0"),
    "CC-BY-4.0": License("Creative Commons Attribution 4.0 International", "CC-BY-4.0"),
    "CC0-1.0": License("Creative Commons Zero v1.0 Universal", "CC0-1.0"),
    "GPL-2.0-only": License("GNU General Public License v2.0 only", "GPL-2.0"),
    "GPL-2.0-or-later": License("GNU General Public License v2.0 or later", "GPL-2.0"),
    "GPL-3.0-only": License("GNU General Public License v3.0 only", "GPL-3.0"),
    "GPL-3.0-or-later": License("GNU General Public License v3.0 or later", "GPL-3.0"),
    "ISC": License("ISC License", "ISC"),
    "LGPL-2.1-only": License("GNU Lesser General Public License v2.1 only", "LGPL-2.1"),
    "LGPL-2.1-or-later": License("GNU Lesser General Public License v2.1 or later", "LGPL-2.1"),
    "MIT": License("MIT License", "MIT"),
    "MIT-0": License("MIT No Attribution", "MIT-0"),
    "MPL-2.0": License("Mozilla Public License 2.0", "MPL-2.0"),
    "OFL-1.1": License("SIL Open Font License 1.1", "OFL-1.1"),
    "SGI-B-2.0": License("SGI Free Software License B v2.0", "SGI-B-2.0"),
    "Unicode-3.0": License("Unicode License v3", "Unicode-3.0"),
    "Unlicense": License("The Unlicense", "Unlicense"),
    "Zlib": License("zlib License", "Zlib"),
}

# SPDX exception id -> its name and its text; named only after WITH.
EXCEPTIONS: dict[str, License] = {
    "LLVM-exception": License("LLVM Exception", "LLVM-exception"),
}
