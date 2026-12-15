(() => {
  const nonce = "__LYRA_NONCE__";
  if (window !== window.top || location.origin !== "https://music.apple.com") return;

  // Some storefronts leave /login on an empty or unsupported route.
  const fallback = setTimeout(() => {
    if (location.pathname === "/login" && !document.querySelector("iframe, [role=dialog]"))
      location.replace("/us/browse");
  }, 5000);

  const timer = setInterval(() => {
    try {
      const instance = window.MusicKit?.getInstance();
      if (!instance?.developerToken) return;
      const cookie = document.cookie.match(/(?:^|;\s*)media-user-token=([^;]+)/);
      const mediaUserToken = (instance.isAuthorized && instance.musicUserToken)
        || (cookie && decodeURIComponent(cookie[1]));
      const storefront = instance.storefrontCountryCode || instance.storefrontId;
      if (!mediaUserToken || !storefront) return;

      window.ipc.postMessage(JSON.stringify({
        developerToken: instance.developerToken,
        mediaUserToken,
        storefront: String(storefront).toLowerCase(),
        nonce,
      }));
      clearInterval(timer);
      clearTimeout(fallback);
    } catch {
      // MusicKit can throw while the singleton is being configured.
    }
  }, 500);
})();
