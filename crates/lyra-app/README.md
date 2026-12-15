# lyra-app

Lyra's Rune UI (binary `lyra`), written only against `lyra_core::{Catalog, Playback}`.

- `lyra` uses `lyra-apple` and `lyra-player` (`real` feature, enabled by default).
- `lyra --mock` (or building with `--no-default-features`) runs entirely on `lyra_core::mock`.
- Headless snapshot runs default to mock; pass `--real` to hit the live Apple Music catalog.

## Snapshots

Debug builds take Rune's headless flags. Scenes are listed in `src/scenes.rs` (`--list-scenes`):

```sh
lyra --snap snaps/album.png --scene album --size 1440x900 --scale 1 --settle
# mid-transition frames: replay an input script and snap partway through
lyra --scene home --script crates/lyra-app/scripts/open-album.json \
     --snap snaps/mid-open-album-0.48.png --at 0.48 --size 1440x900 --scale 1
```

`snaps/` is git-ignored. Render every scene with `scripts/snap-all.sh` and the mid-transition
frames with `scripts/mid.sh` (run from the workspace root; `LYRA_BIN` overrides the binary).
