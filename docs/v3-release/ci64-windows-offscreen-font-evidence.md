# CI64 Windows source capture is not readable visual proof

Actual candidate 00cf24105b10fd1f84df10cea7a60193dee06d40a4ee2236d33a176e761e6155,
run 52698455100, windows-2025 job 163091787088: 9/16 desktop groups passed.
The known fixture/path/width and GD007 historical comparison failures are
separate fixes. No independent new functional failure was found in the audit.

Actual artifact 18219768292: 408,012 bytes, ZIP SHA-256
59bdfece06443f876a66bb2443295c729f466441755fd12434f63d9a61c51732,
manifest SHA-256 6666c3898d170a318355a8fb91a1b09eafd89fb928eae9086bf6e60b25b1d1ee.
All 100 PNGs passed length/CRC/unique archive membership, reference digest,
file hash and actual image decoding/dimension validation; 84 distinct GD IDs
and FLOW08/10. However actual visible GD013 1100x650 PNG has only missing-glyph
rectangles in place of the brand, Latin and Chinese text. Repeated actual Qt
log says `QFontDatabase: Cannot find font directory .../Qt/6.8.3/msvc2022_64/lib/fonts`.
Median CI64 individual PNG is 5,465 bytes. The screenshot collection is not
usable for human visual acceptance. A decoded identical-image pair labelled
GD206/GD207 SHA-1 is a shared blocker, not proof of distinct pages.

CI62 Windows artifact 18218468778 (343,256 bytes, ZIP SHA-256
e8d06e99839764ee2204f7fb95a0588fca0667bb39ddac1c765083bd7a0840d3)
was independently decoded and validated against its exact run 52694795338,
candidate 3e534212b09a78a9951eae94a28245314ad32e307e345f5b5b528f438dc637f5.
91 PNGs, 81 distinct GD IDs and FLOW08/10; two GD206/GD207 decoded duplicate
pairs. CI64 added GD013/066/081, lost no IDs. Both manifests declare source
failure, visual_review pending, installed false and release_eligible false.

Correction: dedicated Windows desktop model source test step copies a bounded
allowlist of already-installed system Latin/CJK fonts into a fresh runner-only
directory, checks regular non-reparse source/destination, sizes and SHA-256
before/after copy. No network/download, installation, fixed original design
family, source modifications, or packaging environment exposure. Only the
desktop test process receives QT_QPA_FONTDIR; absent installed candidates
fail the step. A filename or font family does not prove glyph coverage.

Immediately before every actual Windows source screenshot, verify shaped
QTextLayout/QGlyphRun/QRawFont runs of representative Latin, digit and Chinese
characters with each distinct visible text control's effective font plus
application/window fonts. Require valid raw font, nonzero glyphs, complete
source-string index coverage and raw font character support. If missing,
return capture failure before grab/save; no skipped test or substitute pixels.
The Qt source test rejects empty/noncharacter samples and checks actual Windows
capture theme/bold label glyph coverage. Existing geometry, scope and functional
assertions remain unchanged; no screenshot file renaming/overwriting, no
duplicate evidence approval. This source-only correction has passed isolated
helper C++ syntax against Qt headers and git diff check; Windows PowerShell
and native Qt runtime still await actual CI. If the runner has no eligible
CJK fonts or offscreen plugin cannot resolve fallback, fail closed and explicitly
report the prerequisite instead of treating unreadable captures as evidence.
