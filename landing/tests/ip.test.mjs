import assert from "node:assert/strict";
import test from "node:test";

import { clientKey } from "../ip.js";

test("addresses in one IPv6 /64 share a key", () => {
  assert.equal(clientKey("2001:db8:1:2:3:4:5:6"), "2001:db8:1:2");
  assert.equal(clientKey("2001:0DB8:1:2::9"), "2001:db8:1:2");
  assert.equal(clientKey("2001:db8::1"), "2001:db8:0:0");
  assert.equal(clientKey("::1"), "0:0:0:0");
});

test("other networks and IPv4 addresses keep their own key", () => {
  assert.notEqual(clientKey("2001:db8:1:2::1"), clientKey("2001:db8:1:3::1"));
  assert.equal(clientKey("203.0.113.7"), "203.0.113.7");
  assert.equal(clientKey("::ffff:203.0.113.7"), "::ffff:203.0.113.7");
  assert.equal(clientKey("unknown"), "unknown");
});
