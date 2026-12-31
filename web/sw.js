/* Rex Rumble offline Service Worker — precaches the full Wasm game runtime
   so iOS "Add to Home Screen" and Android/desktop PWAs play 100% offline. */
const CACHE_NAME = 'rex-rumble-v2';
const PRECACHE_URLS = [
  './',
  './index.html',
  './play.html',
  './audio-worklet.js',
  './manifest.webmanifest',
  './rex_rumble.wasm',
  './apple-touch-icon.png',
  './media/apple-touch-icon.png',
  './media/icon-192.png',
  './media/icon-512.png',
  './media/favicon-32.png',
];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(PRECACHE_URLS)).then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(
        keys
          .filter((key) => key.startsWith('rex-rumble-') && key !== CACHE_NAME)
          .map((key) => caches.delete(key))
      )
    ).then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    fetch(req)
      .then((res) => {
        if (res && res.ok && res.type === 'basic') {
          const copy = res.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(req, copy)).catch(() => {});
        }
        return res;
      })
      .catch(() =>
        caches.match(req, { ignoreSearch: true }).then((hit) => {
          if (hit) return hit;
          if (req.mode === 'navigate') {
            return caches.match('./play.html', { ignoreSearch: true }).then(
              (play) => play || caches.match('./index.html', { ignoreSearch: true })
            );
          }
          return Response.error();
        })
      )
  );
});
