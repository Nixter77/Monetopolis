/* Оболочка PWA «Монетополиса». Имя кэша штампует build.sh / prepare_site.sh
   по SHA-256 wasm (monetopolis-shell-v3-<12 hex>).
   HTML и скрипты оболочки — сеть, кэш только как офлайн-запас.
   wasm и /assets — условный запрос по ETag / Last-Modified: 304 — кэш, офлайн — кэш.
   /assets режется LRU (ASSET_LIMIT), wasm в кэше не больше одного.
   ?nosw=1 в адресе документа или в Referer — этот обработчик не вызывает respondWith. */
var CACHE = "monetopolis-shell-v3-__RDG_CACHE_STAMP__";
var ASSET_LIMIT = 64;
var lruQueue = Promise.resolve();
var ASSET_INDEX = "./rdg-asset-lru";
var SHELL = [
  "./",
  "./index.html",
  "./rdg_compat.js",
  "./mq_js_bundle.js",
  "./rdg_storage.js",
  "./rdg_boot.js",
  "./manifest.webmanifest",
  "./icons/icon-192.png",
  "./icons/icon-512.png"
];

self.addEventListener("install", function (event) {
  event.waitUntil(
    caches.open(CACHE).then(function (cache) {
      return Promise.all(SHELL.map(function (url) {
        return fetch(new Request(url, { cache: "reload" })).then(function (res) {
          if (res && res.ok) return cache.put(url, res);
        }).catch(function () {});
      }));
    }).then(function () {
      return self.skipWaiting();
    })
  );
});

self.addEventListener("activate", function (event) {
  event.waitUntil(
    caches.keys().then(function (keys) {
      return Promise.all(keys.map(function (key) {
        if (key !== CACHE) return caches.delete(key);
      }));
    }).then(function () {
      return self.clients.claim();
    })
  );
});

function nosw(event) {
  try {
    var url = new URL(event.request.url);
    if (url.searchParams.get("nosw") === "1") return true;
    if (event.request.referrer) {
      var ref = new URL(event.request.referrer);
      if (ref.searchParams.get("nosw") === "1") return true;
    }
  } catch (e) {}
  return false;
}

function isHtml(event, url) {
  if (event.request.mode === "navigate") return true;
  return url.pathname === "/" || /\/index\.html$/i.test(url.pathname);
}

function isLongLived(url) {
  return /\.wasm$/i.test(url.pathname) || url.pathname.indexOf("/assets/") !== -1;
}

function isShellScript(url) {
  return /\.(js|webmanifest)$/i.test(url.pathname);
}

async function networkFirst(request) {
  var cache = await caches.open(CACHE);
  try {
    var net = await fetch(request, { cache: "no-store" });
    if (net && net.ok && net.status === 200 && !net.redirected) {
      try { await cache.put(request, net.clone()); } catch (e) {}
    }
    return net;
  } catch (e) {
    var cached = await cache.match(request);
    if (cached) return cached;
    if (request.mode === "navigate") {
      cached = await cache.match("./index.html") || await cache.match("./");
      if (cached) return cached;
    }
    throw e;
  }
}


function rememberAsset(cache, url) {
  var task = lruQueue.then(async function () {
    var list = [];
    try {
      var saved = await cache.match(ASSET_INDEX);
      if (saved) list = JSON.parse(await saved.text());
    } catch (e) { list = []; }
    if (!Array.isArray(list)) list = [];
    list = list.filter(function (item) { return item !== url; });
    list.push(url);
    while (list.length > ASSET_LIMIT) {
      var drop = list.shift();
      try { await cache.delete(drop); } catch (e) {}
    }
    try {
      await cache.put(ASSET_INDEX, new Response(JSON.stringify(list), {
        headers: { "Content-Type": "application/json" }
      }));
    } catch (e) {}
  });
  lruQueue = task.catch(function () {});
  return task;
}

async function keepOneWasm(cache, url) {
  var keys = await cache.keys();
  var i;
  for (i = 0; i < keys.length; i++) {
    if (/\.wasm(\?|$)/i.test(keys[i].url) && keys[i].url !== url) {
      try { await cache.delete(keys[i]); } catch (e) {}
    }
  }
}

async function revalidate(request) {
  var cache = await caches.open(CACHE);
  var cached = await cache.match(request);
  var headers = new Headers();
  if (cached) {
    var etag = cached.headers.get("ETag");
    var modified = cached.headers.get("Last-Modified");
    if (etag) headers.set("If-None-Match", etag);
    if (modified) headers.set("If-Modified-Since", modified);
  }
  try {
    var net = await fetch(request, { headers: headers, cache: "no-cache" });
    if (net.status === 304 && cached) return cached;
    if (net.ok && net.status === 200) {
      try {
        await cache.put(request, net.clone());
        var path = new URL(request.url).pathname;
        if (path.indexOf("/assets/") !== -1) await rememberAsset(cache, request.url);
        else if (/\.wasm$/i.test(path)) await keepOneWasm(cache, request.url);
      } catch (e) {}
      return net;
    }
    if (cached) return cached;
    return net;
  } catch (e) {
    if (cached) return cached;
    throw e;
  }
}

self.addEventListener("fetch", function (event) {
  var request = event.request;
  if (request.method !== "GET") return;
  if (nosw(event)) return;
  var url;
  try { url = new URL(request.url); } catch (e) { return; }
  if (url.origin !== self.location.origin) return;
  if (/\/sw\.js$/i.test(url.pathname)) return;

  if (isHtml(event, url) || isShellScript(url) || /\/icons\/.+\.png$/i.test(url.pathname)) {
    event.respondWith(networkFirst(request));
    return;
  }
  if (isLongLived(url)) {
    event.respondWith(revalidate(request));
  }
});
