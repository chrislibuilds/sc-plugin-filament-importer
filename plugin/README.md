# Filament Library (SolidCraft plugin)

Search 3D printing filaments, keep your own library and apply them to bodies as materials, with
their colour and finish. Built and tested with SolidCraft 0.76.0.

Filament data from [filamentcolors.xyz](https://filamentcolors.xyz) (CC BY 4.0). Filament data from
[Open Filament Database](https://openfilamentdatabase.org) (MIT).

## Install

You need the plugin zip and a catalog folder (plugins have no network access, so the catalog is
local files: `catalog.tsv`, `catalog-2.tsv`, ...).

1. Get both, either way:
   - **From a release:** download `filament-library-<version>.zip` and `filament-catalog.zip`;
     unzip the catalog into a permanent folder.
   - **From source** (only Docker is needed): `./package.sh` builds `dist/filament-library.zip`,
     `./sync.sh` writes the catalog to `dist/catalog`. Copy that folder somewhere outside `dist/`.
2. SolidCraft › Preferences › Plugins › **Install plugin…** › the plugin zip.
3. For the folder **catalog** choose the folder holding `catalog.tsv` (read access), then **Install**.

After an update, install again and check the folder.

## Use

Open the panel with **Manage** tab › Plugins group › *Filament library* (also in the Plugins menu).

- **Search** tab: type words (maker, colour, material, finish, hex); all must match. The first 50
  matches are shown. Select a row and press **Add to library**.
- **Library** tab: filter, group by folder / material / manufacturer. **Apply to selection** makes
  a design material of the selected filament and assigns it to the selected bodies. **Edit**
  (or double-click), **Add manually** and **Delete** open a form; press Apply in it.
  "Group" is your own folder name.

**Apply to selection** deselects the bodies afterwards, because SolidCraft draws a selected body in
the highlight colour, which hides the result. The status line says what was done. Each button press
is one undo step.

Applying a filament clears a body's appearance override. Looks of single faces are left alone.

| Finish | Look |
|---|---|
| standard | by polymer: PETG glossy (roughness 0.14), PLA 0.38, ABS/ASA 0.45, TPU 0.55 |
| matte | roughness 0.9 |
| silk | metallic 0.35, roughness 0.25 |
| sparkle | metallic 0.5, roughness 0.45 |
| translucent | 55 % opacity |

A roughness set on a library filament replaces the value above (0 = automatic; no effect on
translucent ones).

## For scripts and agents

Entries of `filament-library` (strict inputs; the `ui-*` entries are the panel's buttons):

| Entry | Input |
|---|---|
| `search` | `query`, `limit?` (1–200) |
| `add` | `key` (from `search`), `group?` |
| `add-manual` | `name`, `hex`, `manufacturer?`, `group?`, `material?`, `finish?`, `roughness?`, `notes?` |
| `list` | `filter?`, `group_by?` |
| `edit` | `id`, any field of `add-manual` |
| `delete` | `id` |
| `apply` | `id`, `bodies?` (default: the selection) |

## Limits

- The library is stored in SolidCraft's per-user plugin settings (64 KiB): roughly 900 filaments,
  fewer with long notes. It is not part of a design and has no undo.
- The design material is a copy, named after the filament with its id at the end, so filaments of
  the same name stay apart. Editing a library filament changes it when you apply it again;
  renaming one (or changing its material or finish) makes a new design material and leaves the old.
- The catalog is split into files under 1 MiB (SolidCraft's limit for one file read). The plugin
  reads `catalog.tsv`, `catalog-2.tsv`, ... until one is missing, at most 12. Every search reads and
  scans all of them, on each keystroke.
- SolidCraft panels have no colour swatches: colours are shown as hex codes.
- Translucent is plain opacity. SolidCraft 0.76's path-traced render refuses a design with such a
  body (`gpu-path requires explicit transmission`); the normal viewport shows it.
- If the catalog folder is not approved, search fails with SolidCraft's permission message, and so
  does every library change while a search text is saved: clear the search box, or install the plugin
  again and choose the folder. If the approved folder is deleted or moved, SolidCraft refuses every
  entry of the plugin until it is back or you install again with another folder.
- A saved library the plugin cannot read is refused, never overwritten.

## Development

    ./build.sh cargo test -p filament-library
    ./package.sh
    solidcraft-cli plugin check dist/filament-library
    solidcraft-cli plugin test dist/filament-library --require-cases

`solidcraft-cli` is `/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli` on macOS. The panel
layout is `layouts/filaments.json`; it is compiled into the component too, so rebuild after a change.
