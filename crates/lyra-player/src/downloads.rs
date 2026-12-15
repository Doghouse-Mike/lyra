//! Resolve the pinned rendition with the same catalog credentials as streaming.

use lyra_core::{
    Artwork, QualityPref, Result,
    downloads::{Collection, Progress},
};
use lyra_stream::{
    downloads::Store,
    stream::{Track, Want},
};

use super::{NativePlayback, stream_err, wait_fairplay, want_for};

pub use lyra_stream::cache as media_cache;

pub fn download_store() -> Result<Store> {
    Store::system().map_err(stream_err)
}

pub(super) fn pinned_track(id: &str) -> Result<Option<Track>> {
    Store::system()
        .ok()
        .map_or(Ok(None), |store| store.track(id).map_err(stream_err))
}

impl NativePlayback {
    pub fn download(
        &self,
        collection: Collection,
        quality: QualityPref,
        image: impl FnMut(&Artwork) -> Option<Vec<u8>>,
        progress: impl FnMut(Progress),
    ) -> Result<()> {
        let store = Store::system().map_err(stream_err)?;
        let account = self.account_opt();
        let credentials = self.tokens();
        let want = want_for(quality);
        store
            .pin(
                &self.agent,
                collection,
                |id| {
                    let (dev, user, storefront) = credentials
                        .as_ref()
                        .map_err(|_| lyra_stream::Error::Status(401))?;
                    let resolve = |want| {
                        Track::resolve_with_playlists(
                            &self.agent,
                            dev,
                            user,
                            storefront,
                            id,
                            want,
                            |id| {
                                wait_fairplay(account.as_ref()?, || false)
                                    .ok()??
                                    .hls_url(id)
                            },
                        )
                    };
                    match resolve(want) {
                        Err(lyra_stream::Error::Unavailable(_)) if want != Want::Aac => {
                            resolve(Want::Aac)
                        }
                        result => result,
                    }
                },
                image,
                progress,
            )
            .map_err(stream_err)
    }
}
