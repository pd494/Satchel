// Private staging gate. The key link sets a cookie; everyone else gets a 404.
const enc = new TextEncoder();
async function same(a, b) {
  const [x, y] = await Promise.all([a, b].map((s) => crypto.subtle.digest("SHA-256", enc.encode(s))));
  return crypto.subtle.timingSafeEqual(x, y);
}
export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const key = url.searchParams.get("key");
    const safe = { "Cache-Control": "private, no-store", "X-Robots-Tag": "noindex, nofollow", "Referrer-Policy": "no-referrer" };
    if (key && (await same(key, env.KEY))) {
      return new Response(null, { status: 302, headers: { ...safe, Location: url.pathname, "Set-Cookie": `k=${key}; Path=/; Max-Age=2592000; HttpOnly; Secure; SameSite=Lax` } });
    }
    const cookie = /(?:^|; )k=([^;]+)/.exec(request.headers.get("Cookie") ?? "")?.[1] ?? "";
    if (!env.KEY || !(await same(cookie, env.KEY))) return new Response("Not found", { status: 404, headers: safe });
    if (url.pathname === "/") return new Response(null, { status: 302, headers: { ...safe, Location: "/clean/" } });
    const res = await env.ASSETS.fetch(request);
    const out = new Response(res.body, res);
    for (const [k, v] of Object.entries(safe)) out.headers.set(k, v);
    return out;
  },
};
