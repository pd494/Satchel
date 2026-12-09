// What live.mjs, the eval, runs on: a fake Linq, the Worker under `wrangler dev`, signed Linq
// webhooks, and reading what Satchel sent back.

import { execFileSync, spawn } from "node:child_process";
import { createHmac, randomBytes, randomUUID } from "node:crypto";
import { existsSync, mkdtempSync, readdirSync, readFileSync } from "node:fs";
import { createServer, request } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

const WORKER_PORT = 8787;
const LINQ_PORT = 8788;
const WEBHOOK_KEY = Buffer.from("satchel-e2e-webhook-key");
const BUILD_TIMEOUT_MS = 15 * 60_000;

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function file(name) {
  const id = randomUUID();
  return { id, url: `http://127.0.0.1:${LINQ_PORT}/attachments/partners/e2e/${id}/${name}` };
}

/** Reads a request body as JSON, or null. */
export function readJson(req) {
  return new Promise((resolve) => {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      try {
        resolve(JSON.parse(body));
      } catch {
        resolve(null);
      }
    });
  });
}


/** The fake Linq and its file host. `requests` holds every request except marking the chat read,
 * file downloads, and thread reads. `received` holds each webhook message by its id, with the
 * first message of its thread as `root`, for thread reads. Set `refuseNextSend` to answer the next message send with a 500. */
export const linq = {
  requests: [],
  received: new Map(),
  refused: 0,
  refuseNextSend: false,
  server: createServer(async (req, res) => {
    const download = req.url.match(/^\/attachments\/partners\/e2e\/[^/]+\/([^/]+)$/);
    if (download) {
      const path = new URL(`files/${download[1]}`, import.meta.url);
      if (!existsSync(path)) return res.writeHead(404).end();
      return res.writeHead(200, { "content-type": "application/octet-stream" }).end(readFileSync(path));
    }
    const thread = req.url.match(/\/messages\/([^/]+)\/thread$/);
    if (thread) {
      const root = linq.received.get(thread[1]).root;
      const messages = [...linq.received.values()].filter((message) => message.root === root);
      return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ messages }));
    }
    const body = await readJson(req);
    if (linq.refuseNextSend && req.url.endsWith("/messages")) {
      linq.refuseNextSend = false;
      linq.refused += 1;
      return res.writeHead(500).end();
    }
    if (!req.url.endsWith("/read") && !req.url.endsWith("/typing")) linq.requests.push({ path: req.url, body, at: Date.now() });
    res.writeHead(200, { "content-type": "application/json" }).end("{}");
  }),
};

/** Where `wrangler dev` keeps the Durable Objects. */
export const storage = mkdtempSync(join(tmpdir(), "satchel-e2e-"));
let worker;

/** Stops the fake Linq and the Worker. */
export function stop() {
  linq.server.close();
  try {
    process.kill(-worker.pid);
  } catch {}
}
process.on("SIGINT", () => {
  stop();
  process.exit(130);
});
process.on("SIGTERM", () => {
  stop();
  process.exit(143);
});

const USERNAMES_TABLE = "CREATE TABLE usernames (username TEXT PRIMARY KEY, user_do_id TEXT UNIQUE NOT NULL, claimed_at INTEGER NOT NULL) STRICT";

export async function startWorker(args) {
  await new Promise((resolve) => linq.server.listen(LINQ_PORT, "127.0.0.1", resolve));
  execFileSync("npx", ["wrangler", "d1", "execute", "satchel-usernames", "--local", "--persist-to", storage, "--command", USERNAMES_TABLE], {
    stdio: ["ignore", "ignore", "inherit"],
  });
  worker = spawn(
    "npx",
    [
      "wrangler", "dev",
      "--port", String(WORKER_PORT),
      "--infer-origin-from-routes=false",
      "--persist-to", storage,
      "--var", `LINQ_API:http://127.0.0.1:${LINQ_PORT}`,
      "--var", "LINQ_API_KEY:e2e",
      "--var", `LINQ_WEBHOOK_SECRET:whsec_${WEBHOOK_KEY.toString("base64")}`,
      ...args,
    ],
    {
      env: { ...process.env, CLOUDFLARE_LOAD_DEV_VARS_FROM_DOT_ENV: "false" },
      stdio: ["ignore", "inherit", "inherit"],
      detached: true,
    },
  );

  const deadline = Date.now() + BUILD_TIMEOUT_MS;
  while (Date.now() < deadline) {
    if (worker.exitCode !== null) throw new Error(`wrangler dev exited with ${worker.exitCode}`);
    try {
      const response = await fetch(`http://127.0.0.1:${WORKER_PORT}/`);
      if ((await response.text()) === "hello world") return;
    } catch {}
    await sleep(2_000);
  }
  throw new Error("wrangler dev did not start");
}

/** Requests `path` on the page of username `name`, as a browser on that page would. Returns the
 * status, the session cookie it set, and the body. */
export function page(name, path, { method = "GET", body, cookie } = {}) {
  const headers = { host: `${name}.textsatchel.com`, origin: `https://${name}.textsatchel.com` };
  if (cookie) headers.cookie = cookie;
  if (body) headers["content-type"] = "application/json";
  return new Promise((resolve, reject) => {
    const req = request({ host: "127.0.0.1", port: WORKER_PORT, method, path, headers }, (res) => {
      let text = "";
      res.on("data", (chunk) => (text += chunk));
      res.on("end", () => {
        const session = (res.headers["set-cookie"] ?? []).map((line) => line.split(";")[0]).find((pair) => pair.startsWith("__Host-session="));
        resolve({ status: res.statusCode, type: res.headers["content-type"] ?? "", cookie: session ?? null, text });
      });
    });
    req.on("error", reject);
    req.end(body ? JSON.stringify(body) : undefined);
  });
}

export function live(name, cookie) {
  const headers = {
    host: `${name}.textsatchel.com`,
    origin: `https://${name}.textsatchel.com`,
    connection: "Upgrade",
    upgrade: "websocket",
    "sec-websocket-version": "13",
    "sec-websocket-key": randomBytes(16).toString("base64"),
  };
  if (cookie) headers.cookie = cookie;
  return new Promise((resolve, reject) => {
    const req = request({ host: "127.0.0.1", port: WORKER_PORT, path: "/api/items", headers });
    req.on("response", (res) => {
      res.resume();
      resolve({ status: res.statusCode, messages: [], closed: true, close() {} });
    });
    req.on("upgrade", (res, socket, head) => {
      const opened = { status: res.statusCode, messages: [], closed: false, close: () => socket.destroy() };
      let buffer = Buffer.alloc(0);
      // The first frames can arrive with the 101 response, in `head`.
      const read = (chunk) => {
        buffer = Buffer.concat([buffer, chunk]);
        while (buffer.length >= 2) {
          const opcode = buffer[0] & 0x0f;
          let length = buffer[1] & 0x7f;
          let start = 2;
          if (length === 126) {
            if (buffer.length < 4) return;
            length = buffer.readUInt16BE(2);
            start = 4;
          } else if (length === 127) {
            if (buffer.length < 10) return;
            length = Number(buffer.readBigUInt64BE(2));
            start = 10;
          }
          if (buffer.length < start + length) return;
          const payload = buffer.subarray(start, start + length);
          buffer = buffer.subarray(start + length);
          if (opcode === 1) opened.messages.push(JSON.parse(payload.toString()));
          if (opcode === 8) opened.closed = true;
        }
      };
      read(head);
      socket.on("data", read);
      socket.on("close", () => (opened.closed = true));
      resolve(opened);
    });
    req.on("error", reject);
    req.end();
  });
}

export function newUser() {
  return { sender: `+1555${Math.floor(Math.random() * 1e7)}`, chat: `e2e-${randomUUID()}`, name: username() };
}

export function username() {
  return `e2e-${randomUUID().slice(0, 8)}`;
}

/** Posts `message` from `user` as a Linq webhook, signed unless `signature` is given. `replyTo` is
 * the id of the message it swipe-replies to. */
export async function webhook(user, message, { eventId = `e2e-${randomUUID()}`, group = false, signature, replyTo } = {}) {
  const part = message.includes("/attachments/partners/")
    ? { type: "media", url: message }
    : { type: "text", value: message };
  const body = JSON.stringify({
    event_type: "message.received",
    data: {
      id: eventId,
      chat: { id: user.chat, is_group: group },
      sender_handle: { handle: user.sender },
      parts: [part],
      reply_to: replyTo ? { message_id: replyTo } : null,
    },
  });
  const root = replyTo ? linq.received.get(replyTo).root : eventId;
  linq.received.set(eventId, { id: eventId, is_from_me: false, parts: [part], root });
  const id = `msg_${randomUUID()}`;
  const timestamp = String(Math.floor(Date.now() / 1000));
  signature ??= `v1,${createHmac("sha256", WEBHOOK_KEY).update(`${id}.${timestamp}.${body}`).digest("base64")}`;
  const response = await fetch(`http://127.0.0.1:${WORKER_PORT}/webhook`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "webhook-id": id,
      "webhook-timestamp": timestamp,
      "webhook-signature": signature,
    },
    body,
  });
  return { eventId, response };
}

/** The event a Linq request replies to. A voice memo request carries none. */
export function eventOf(request) {
  const reaction = request.path.match(/\/messages\/([^/]+)\/reactions$/);
  if (reaction) return reaction[1];
  const key = request.body?.message?.idempotency_key;
  if (key) return key.slice(0, key.lastIndexOf(":"));
  return null;
}

/** Reads the reactions, text, links, and files out of the requests for `eventIds`, one event or a
 * list of them. A reply to another event goes in `late`. */
export function summarize(requests, eventIds) {
  const ids = [eventIds].flat();
  const summary = { at: requests[0]?.at, reactions: [], texts: [], links: [], files: [], voices: [], late: [] };
  for (const request of requests) {
    const event = eventOf(request);
    if (event !== null && !ids.includes(event)) {
      summary.late.push(event);
    } else if (request.path.endsWith("/reactions")) {
      summary.reactions.push(request.body.type);
    } else if (request.path.endsWith("/voicememo")) {
      summary.voices.push(request.body.attachment_id);
    } else {
      const part = request.body.message.parts[0];
      if (part.type === "media") summary.files.push(part.attachment_id);
      else if (part.type === "link") summary.links.push(part.value);
      else summary.texts.push(part.value);
    }
  }
  summary.text = summary.texts.join(" ");
  return summary;
}

export function describe(summary) {
  if (!summary) return "(nothing)";
  const items = [];
  for (const reaction of summary.reactions) items.push(`[${reaction}]`);
  for (const text of summary.texts) items.push(JSON.stringify(text));
  for (const link of summary.links) items.push(`link ${link}`);
  for (const id of summary.files) items.push(`file ${id}`);
  for (const id of summary.voices) items.push(`voice ${id}`);
  if (summary.late.length > 0) items.push(`${summary.late.length} late`);
  return items.join(" ") || "(nothing)";
}

/** Paths of the Durable Object databases, one per chat. */
export function userDatabases() {
  return readdirSync(storage, { recursive: true })
    .filter((path) => path.includes("Satchel") && path.endsWith(".sqlite") && !path.endsWith("metadata.sqlite"))
    .map((path) => join(storage, path));
}
