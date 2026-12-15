# UGN Worlds title artwork

The native title uses the project owner's existing UGN Worlds design. The
unchanged supplied reference is
`crates/horizon-theme/art/ugn-worlds-source.png`. The supporting hero and wordmark
were generated from that reference using the prompts recorded below in the
original design work; this integration does not generate replacement artwork.

Three PNGs are embedded by `HudAtlas`: `ugn-worlds-hero-ui.png`,
`ugn-worlds-wordmark-ui.png` and `ugn-worlds-emblem.png`. Their original masters
remain beside them. The emblem is a deterministic resize of the supplied image.
The smaller runtime copies retain their masters' proportions and transparency.
Buttons, state, labels, keyboard/controller focus and tooltips are native UI.

## Hero prompt

Create production game key art, landscape 1536 × 1024, matching the supplied
UGN Worlds reference: a floating voxel island, cyan waterfall, purple tree,
pale mountain, glowing crystals and one luminous orbit. Place the subject in
the right 60 percent and leave the left 35 percent very dark navy for native
menu controls. Use restrained planets and stars, crisp dimensional stylized
game art, and the reference's purple/cyan identity. No text, logo, interface,
or watermark.

Saved master: `crates/horizon-theme/art/ugn-worlds-hero.png`.
Game-sized copy: `crates/horizon-theme/art/ugn-worlds-hero-ui.png`.

## Wordmark prompt

Faithfully extract the lower metallic UGN lettering and cyan WORLDS lettering
from the supplied reference, retaining the existing swoosh and shield edge.
Remove the upper island and background. Use a transparent background and a
wide composition around 2.2:1. Preserve the spelling, colors and identity; add
no new lettering or interface.

Saved master: `crates/horizon-theme/art/ugn-worlds-wordmark.png`.
Game-sized copy: `crates/horizon-theme/art/ugn-worlds-wordmark-ui.png`.

## Integrity and notices

`crates/horizon-theme/art/ugn-art-manifest.json` records the dimensions and
SHA-256 of every embedded PNG, its master and the unchanged owner reference.
The imported bytes match the original local design files. The title's art is
decorative; it does not represent a measured playable area or tested gameplay.

The existing project licensing and upstream attribution remain in `LICENSE`,
`LICENSES` and `THIRD_PARTY_NOTICES.md`. About & Credits and the Mojang/Microsoft
non-affiliation notice remain accessible from the title. This provenance record
does not replace those notices. Launcher artwork, global palette and app icons
are outside this native-title change.
