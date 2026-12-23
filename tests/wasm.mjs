// Run with Node after cargo build --release. No package installation required.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  mkdtempSync,
  readFileSync,
  writeFileSync,
  rmSync,
  existsSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
const flow = resolve(
  "target/release",
  process.platform === "win32" ? "flow.exe" : "flow",
);
const dir = mkdtempSync(join(tmpdir(), "Flow WebAssembly "));
let count = 0;
function cli(...args) {
  const result = spawnSync(flow, args, {
    encoding: "utf8",
    maxBuffer: 8 << 20,
    timeout: 15000,
  });
  assert.ifError(result.error);
  return result;
}
function compare(source, budget = 1000000) {
  const file = join(dir, "sample.flow"),
    wasm = join(dir, "sample.wasm");
  writeFileSync(file, source);
  const flags = ["--budget", String(budget)];
  const expected = cli("run", file, ...flags);
  const image = join(dir, "sample.flowb");
  const encoded = cli("build", file, "-o", image);
  assert.equal(encoded.status, 0, encoded.stderr);
  const vm = cli("run", image, ...flags);
  rmSync(image);
  assert.equal(vm.status, expected.status);
  assert.equal(vm.stdout, expected.stdout);
  assert.equal(
    vm.stderr.match(/F(\d+)/)?.[1],
    expected.stderr.match(/F(\d+)/)?.[1],
  );
  const built = cli("wasm", file, "-o", wasm, ...flags);
  assert.equal(built.status, 0, built.stderr);
  const bytes = readFileSync(wasm);
  assert.notEqual(cli("wasm", file, "-o", wasm, ...flags).status, 0);
  assert.deepEqual(readFileSync(wasm), bytes);
  rmSync(wasm);
  const mod = new WebAssembly.Module(bytes);
  assert.deepEqual(WebAssembly.Module.imports(mod), []);
  const e = new WebAssembly.Instance(mod).exports;
  for (let repeat = 0; repeat < 2; repeat++) {
    const status = e.run();
    assert.equal(
      status,
      expected.status === 0 ? 0 : Number(expected.stderr.match(/F(\d+)/)?.[1]),
      source,
    );
    assert.equal(
      Buffer.from(e.memory.buffer, 0, e.length.value).toString(),
      expected.stdout,
      source,
    );
  }
  count++;
  return e;
}
try {
  for (const name of ["balance", "hello", "repetition"])
    compare(readFileSync("examples/" + name + ".flow", "utf8"));
  for (const src of [
    "x is -9223372036854775808\nSay x\nSay x times 1\nSay x times 0\nSay x times -1",
    "x is 9223372036854775807\nSay x\nSay x plus 1",
    "Say -9223372036854775808 minus 1",
    "Say 9223372036854775807 times 3",
    "Say -1 times -9223372036854775808",
    "Say -3 times -7\nSay 0 minus 5",
    "Say false and (9223372036854775807 plus 1 is zero)\nSay true or false\nSay not true",
    'x is 1\nWhile x is below 9\nIncrement x by 1\nIf x is 2\nContinue\nElse if x is 5\nBreak\nOtherwise\nSay "🌱" followed by x\nEnd if\nEnd while',
    "Repeat 3 times\nRepeat 2 times\nSay 4\nBreak\nEnd repeat\nEnd repeat\nHalt\nSay 5",
    "Repeat -1 times\nEnd repeat",
    "While true\nEnd while",
    'Repeat 5000 times\nSay "' + "x".repeat(1024) + '"\nEnd repeat',
  ])
    compare(src);
  for (let n = 0; n <= 16; n++)
    compare("Repeat two times\nSay 1 plus 2\nEnd repeat", n);
  const bad = join(dir, "bad.wasm");
  const failure = cli("wasm", "examples/functions.flow", "-o", bad);
  assert.notEqual(failure.status, 0);
  assert.match(failure.stderr, /F5002/);
  assert.ok(!existsSync(bad));
  const e = compare(
    "total is 0\nRepeat 100000 times\nAdd 1 to total\nEnd repeat\nSay total",
  );
  const samples = [];
  for (let i = 0; i < 11; i++) {
    const start = performance.now();
    assert.equal(e.run(), 0);
    samples.push(performance.now() - start);
  }
  console.log(
    count,
    "Wasm parity cases passed. Warm loop median ms",
    samples.sort((a, b) => a - b)[5].toFixed(3),
    "memory bytes",
    e.memory.buffer.byteLength,
  );
} finally {
  rmSync(dir, { recursive: true, force: true });
}
