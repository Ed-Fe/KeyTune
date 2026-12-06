import assert from "node:assert/strict";
import { mkdtemp, writeFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const script = fileURLToPath(new URL("../scripts/plugin_dev.mjs", import.meta.url));
const example = fileURLToPath(new URL("../examples/plugins/portable-source", import.meta.url));
const plugin = join(example, "plugin.mjs");
const html = join(example, "fixtures", "search.html");
const browse = join(example, "fixtures", "browse.json");
const cli = (...args) => {
    const proc = spawnSync(process.execPath, [script, ...args], { encoding: "utf8", timeout: 20_000 });
    assert.ifError(proc.error);
    return { data: JSON.parse(proc.stdout), status: proc.status, stdout: proc.stdout, stderr: proc.stderr };
};
const runSearch = (...flags) => cli("run", "--plugin", plugin, "--source", "archive",
    "--operation", "search", "--query", "PRIVATE_QUERY_TOKEN", ...flags);

async function withFiles(callback) {
    const dir = await mkdtemp(join(tmpdir(), "kt-plugin-dev-"));
    try {
        await callback(dir);
    } finally {
        await rm(dir, { recursive: true, force: true });
    }
}

test("executes the real plugin entrypoint and parses HTML fixtures without HTTP or playback", () => {
    const searched = runSearch("--fixture", "/search", html);
    const listed = cli("run", "--plugin", plugin, "--source", "archive", "--operation", "browse",
        "--category", "history", "--fixture", "/category", browse);
    assert.equal(searched.status, 0);
    assert.equal(listed.status, 0);
    assert.deepEqual(searched.data.result, listed.data.result);
    assert.equal(searched.data.result.items.length, 2);
    assert.equal(searched.data.result.items[0].title, "Introdução & história");
    assert.equal(searched.data.result.nextCursor, "2");
    assert.equal(searched.data.playback, "NOT_TESTED");
    assert.deepEqual(searched.data.trace, [
        { kind: "http", status: 200 }, { kind: "selector", matches: 3 }, { kind: "selector", matches: 1 },
    ]);
    assert.doesNotMatch(searched.stdout + searched.stderr, /PRIVATE_QUERY_TOKEN/);
});

test("classifies HTTP failure, missing fixture, and empty selector results separately", async () => {
    const http = runSearch("--status", "/search", "412");
    const missing = runSearch();
    assert.equal(http.status, 1);
    assert.equal(http.data.status, "HTTP_STATUS");
    assert.equal(http.data.trace[0].status, 412);
    assert.equal(missing.data.status, "FIXTURE_MISSING");
    await withFiles(async dir => {
        const empty = join(dir, "no-results.html");
        await writeFile(empty, "<main><a href='/watch/lecture-01'>not a card</a></main>");
        const result = runSearch("--fixture", "/search", empty);
        assert.equal(result.status, 0);
        assert.deepEqual(result.data.result.items, []);
        assert.equal(result.data.status, "NO_MATCHES");
    });
});

test("select uses descendant/child, class, ID, attributes and groups with inert HTML", async () => {
    await withFiles(async dir => {
        const fixture = join(dir, "cards.html");
        await writeFile(fixture, `<main id="list">
            <div><a class="media-card" href="/watch/good?x=1&amp;y=2">Olá <b>mundo</b></a></div>
            <a class="media-card" href="/other">skip</a>
            <template><a class="media-card" href="/watch/x">skip</a></template>
            <script>throw new Error("script must not run");</script>
            <a id="next" href="/search?page=2">Next</a></main>`);
        const result = cli("select", "--html", fixture,
            "--selector", "main#list div > a.media-card[href^='/watch/'], a#next",
            "--field", "label=text", "--field", "link=attr:href");
        assert.equal(result.status, 0);
        assert.deepEqual(result.data.items, [
            { label: "Olá mundo", link: "/watch/good?x=1&y=2" },
            { label: "Next", link: "/search?page=2" },
        ]);
        const unsupported = cli("select", "--html", fixture, "--selector", "a:has(b)");
        assert.equal(unsupported.status, 1);
        assert.equal(unsupported.data.status, "SELECTOR");
    });
});

test("limits local file input before parsing and supports exact-query fixture routes", async () => {
    await withFiles(async dir => {
        const large = join(dir, "large.html");
        await writeFile(large, Buffer.alloc(512 * 1024 + 1, 32));
        const rejected = cli("select", "--html", large, "--selector", "a");
        assert.equal(rejected.status, 1);
        assert.equal(rejected.data.status, "HTML_INPUT");
        const exact = runSearch("--fixture", "/search?wrong=1", large,
            "--fixture", "/search?q=PRIVATE_QUERY_TOKEN&page=1", html);
        assert.equal(exact.status, 0);
        assert.equal(exact.data.result.items.length, 2);
        assert.doesNotMatch(exact.stdout + exact.stderr, /PRIVATE_QUERY_TOKEN/);
    });
});

test("distinguishes plugin errors, invalid results, and denied fixture origins without disclosing secrets", async () => {
    await withFiles(async dir => {
        const source = join(dir, "plugin.mjs");
        await writeFile(join(dir, "keytune-plugin.json"), JSON.stringify({
            runtime: "javascript", permissions: ["network"], network_origins: ["https://fixture.example"],
            sources: [{ id: "test", operations: ["search"] }],
        }));
        const command = () => cli("run", "--plugin", source, "--source", "test",
            "--operation", "search", "--query", "hello");
        await writeFile(source, 'export function createPlugin(){ return {sources:{test:{search(){throw Error("TOP_SECRET")}}}}}');
        const thrown = command();
        assert.equal(thrown.data.status, "PLUGIN_ERROR");
        assert.doesNotMatch(thrown.stdout + thrown.stderr, /TOP_SECRET/);
        await writeFile(source, 'export function createPlugin(){ return {sources:{test:{search(){return {items:[{id:"a",title:"a",pageUrl:"file:///oops"}]}}}}}}');
        assert.equal(command().data.status, "PLUGIN_RESULT");
        await writeFile(source, 'export function createPlugin(api){ return {sources:{test:{search(){return api.http.request({url:"https://out-of-scope.invalid/SECRET"})}}}}}');
        const denied = command();
        assert.equal(denied.data.status, "HTTP_DENIED");
        assert.doesNotMatch(denied.stdout + denied.stderr, /out-of-scope|SECRET/);
        await writeFile(source, 'export function createPlugin(){ return {sources:{test:{search(){return fetch("https://out-of-scope.invalid/SECRET")}}}}}');
        assert.equal(command().data.status, "HTTP_DENIED");
    });
});
