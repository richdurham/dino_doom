/* Rex Rumble offline Service Worker — precaches the full Wasm game runtime
   so iOS "Add to Home Screen" and Android/desktop PWAs play 100% offline. */
const CACHE_NAME = 'rex-rumble-v3';
const CORE_PRECACHE_URLS = [
  './',
  './index.html',
  './play.html',
  './audio-worklet.js',
  './manifest.webmanifest',
  './rex_rumble.wasm',
];
const ICON_PRECACHE_URLS = [
  './apple-touch-icon.png',
  './media/apple-touch-icon.png',
  './media/icon-192.png',
  './media/icon-512.png',
  './media/favicon-32.png',
];

function canonicalKey(req) {
  const url = new URL(req.url);
  url.search = '';
  url.hash = '';
  return url.toString();
}

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then(async (cache) => {
      await Promise.all(
        CORE_PRECACHE_URLS.map((u) =>
          cache.add(new Request(u, { cache: 'reload' }))
        )
      );
      await Promise.allSettled(
        ICON_PRECACHE_URLS.map((u) =>
          cache.add(new Request(u, { cache: 'reload' }))
        )
      );
    }).then(() => self.skipWaiting())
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

function fetchWithTimeout(req, ms) {
  if (typeof AbortController === 'undefined') return fetch(req);
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), ms);
  return fetch(req, { signal: ctrl.signal }).finally(() => clearTimeout(timer));
}

function cachedFallback(req) {
  return caches.match(canonicalKey(req)).then((hit) => {
    if (hit) return hit;
    return caches.match(req, { ignoreSearch: true }).then((hit2) => {
      if (hit2) return hit2;
      if (req.mode === 'navigate') {
        return caches.match('./play.html', { ignoreSearch: true }).then(
          (play) => play || caches.match('./index.html', { ignoreSearch: true })
        );
      }
      return Response.error();
    });
  });
}

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    fetchWithTimeout(req, 4000)
      .then((res) => {
        if (res && res.ok && res.type === 'basic') {
          const copy = res.clone();
          const key = canonicalKey(req);
          caches.open(CACHE_NAME).then((cache) => cache.put(key, copy)).catch(() => {});
          return res;
        }
        if (res && res.status >= 500) {
          return cachedFallback(req).then((hit) => hit || res);
        }
        return res;
      })
      .catch(() => cachedFallback(req))
  );
});
