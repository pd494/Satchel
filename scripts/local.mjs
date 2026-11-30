// Text Satchel from your phone and get the replies from the Worker on this Mac. Until you press
// Ctrl-C, Linq sends texts to the dev subscription, which goes through the satchel-dev tunnel, and
// production Satchel does not reply. Your page is https://<username>.textsatchel.com, also through
// the tunnel.
//
// Once: put LINQ_API_KEY in .env, run `node --env-file=.env scripts/local.mjs --setup`, and add the
// LINQ_WEBHOOK_SECRET line it prints to .env.
// Run: node --env-file=.env scripts/local.mjs <username>
// If the script died without Ctrl-C: node --env-file=.env scripts/local.mjs --restore

import { execFileSync, spawn } from "node:child_process";

const LINQ_API = "https://api.linqapp.com/api/partner/v3";
const PRODUCTION_WEBHOOK = "https://api.textsatchel.com/webhook";
const LOCAL_WEBHOOK = "https://webhook.textsatchel.com/webhook";
const TUNNEL = "satchel-dev";
const ZONE = "textsatchel.com";

async function linq(method, path, body) {
  const response = await fetch(`${LINQ_API}${path}`, {
    method,
    headers: { authorization: `Bearer ${process.env.LINQ_API_KEY}`, "content-type": "application/json" },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!response.ok) throw new Error(`Linq ${method} ${path} returned ${response.status}: ${await response.text()}`);
  return response.json();
}

async function subscriptionTo(targetUrl) {
  const listed = await linq("GET", "/webhook-subscriptions");
  const subscriptions = Array.isArray(listed) ? listed : (listed.data ?? listed.subscriptions ?? []);
  return subscriptions.find((subscription) => subscription.target_url === targetUrl) ?? null;
}

async function setUp() {
  if (await subscriptionTo(LOCAL_WEBHOOK)) {
    console.log(`A Linq subscription to ${LOCAL_WEBHOOK} already exists. Its secret was shown when it was made.`);
    return;
  }
  const production = await subscriptionTo(PRODUCTION_WEBHOOK);
  const created = await linq("POST", "/webhook-subscriptions", { target_url: LOCAL_WEBHOOK, subscribed_events: production.subscribed_events });
  const subscription = created.data ?? created;
  await linq("PUT", `/webhook-subscriptions/${subscription.id}`, { is_active: false });
  console.log(`Add this line to .env:\nLINQ_WEBHOOK_SECRET=${subscription.signing_secret}`);
}

async function sendTextsTo(active, inactive) {
  const off = await subscriptionTo(inactive);
  const on = await subscriptionTo(active);
  if (!on) throw new Error(`no Linq subscription to ${active}. Run with --setup first.`);
  await linq("PUT", `/webhook-subscriptions/${off.id}`, { is_active: false });
  await linq("PUT", `/webhook-subscriptions/${on.id}`, { is_active: true });
  console.log(`Linq now sends texts to ${active}`);
}

async function cloudflare(method, path, body) {
  const token = execFileSync("npx", ["wrangler", "auth", "token"], { encoding: "utf8" }).trim().split("\n").pop();
  const response = await fetch(`https://api.cloudflare.com/client/v4${path}`, {
    method,
    headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
    body: body ? JSON.stringify(body) : undefined,
  });
  const result = await response.json();
  if (!result.success) throw new Error(`Cloudflare ${method} ${path}: ${JSON.stringify(result.errors)}`);
  return result.result;
}

// Production's Worker route *.textsatchel.com/* would answer the page before the tunnel. A route
// with no Worker for this one host lets the request through, as dev.textsatchel.com/* does.
async function routePageToTunnel(username) {
  const host = `${username}.${ZONE}`;
  execFileSync("cloudflared", ["tunnel", "route", "dns", "--overwrite-dns", TUNNEL, host], { stdio: "inherit" });
  const [zone] = await cloudflare("GET", `/zones?name=${ZONE}`);
  const routes = await cloudflare("GET", `/zones/${zone.id}/workers/routes`);
  const pattern = `${host}/*`;
  if (!routes.some((route) => route.pattern === pattern)) {
    await cloudflare("POST", `/zones/${zone.id}/workers/routes`, { pattern });
  }
  console.log(`https://${host} now goes to this Mac`);
}

if (!process.env.LINQ_API_KEY) {
  console.error("LINQ_API_KEY is missing. Run with: node --env-file=.env scripts/local.mjs <username>");
  process.exit(1);
}
if (process.argv[2] === "--setup") {
  await setUp();
  process.exit(0);
}
if (process.argv[2] === "--restore") {
  await sendTextsTo(PRODUCTION_WEBHOOK, LOCAL_WEBHOOK);
  process.exit(0);
}
if (!process.env.LINQ_WEBHOOK_SECRET) {
  console.error("LINQ_WEBHOOK_SECRET is missing. Run with --setup first.");
  process.exit(1);
}
const username = process.argv[2];
if (!username) {
  console.error("Run: node --env-file=.env scripts/local.mjs <username>");
  process.exit(1);
}

await routePageToTunnel(username);
const tunnel = spawn("cloudflared", ["tunnel", "run", "--url", "http://localhost:8787", TUNNEL], { stdio: "ignore" });
const worker = spawn("npx", ["wrangler", "dev", "--port", "8787", "--infer-origin-from-routes=false"], { stdio: "inherit" });
await sendTextsTo(LOCAL_WEBHOOK, PRODUCTION_WEBHOOK);
console.log(`Text Satchel from your phone. Claim the username ${username}. Press Ctrl-C to stop.`);

let stopping = false;
async function stop() {
  if (stopping) return;
  stopping = true;
  tunnel.kill();
  worker.kill();
  await sendTextsTo(PRODUCTION_WEBHOOK, LOCAL_WEBHOOK);
  process.exit(0);
}
process.on("SIGINT", stop);
process.on("SIGTERM", stop);
worker.on("exit", stop);
