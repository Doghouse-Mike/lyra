//! Starts the real FairPlay session. Needs an installed, signed-in Lyra, with no other
//! Lyra process holding the session: `LYRA_FAIRPLAY_LIVE=1 cargo test -p lyra-fairplay -- --ignored`.

use lyra_fairplay::{FFI_STACK_SIZE, FairPlay, Paths};
use lyra_stream::SampleDecryptor;

#[test]
#[ignore = "needs a signed-in FairPlay session; set LYRA_FAIRPLAY_LIVE=1"]
fn prefetch_key_decrypts() {
    if std::env::var_os("LYRA_FAIRPLAY_LIVE").is_none_or(|v| v != "1") {
        eprintln!("LYRA_FAIRPLAY_LIVE is not 1; skipping");
        return;
    }
    std::thread::Builder::new()
        .stack_size(FFI_STACK_SIZE)
        .spawn(|| {
            let paths = Paths::discover().expect("installed libhybris-core.so and session");
            let fairplay = FairPlay::start(&paths).unwrap();
            assert!(fairplay.media_user_token().is_some());
            let storefront = fairplay.storefront_id().unwrap();
            assert!(
                storefront.bytes().all(|b| b.is_ascii_digit()),
                "{storefront}"
            );

            let mut decryptor = fairplay.decryptor();
            decryptor
                .open_key("0", "skd://itunes.apple.com/P000000000/s1/e1")
                .unwrap();
            let mut data = [0_u8; 32];
            decryptor.decrypt(&mut data).unwrap();

            // A second start in the same process returns the running session.
            assert!(std::sync::Arc::ptr_eq(
                &fairplay,
                &FairPlay::start(&paths).unwrap()
            ));
        })
        .unwrap()
        .join()
        .unwrap();
}
