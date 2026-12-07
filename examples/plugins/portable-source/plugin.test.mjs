import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { test } from "node:test";
import { createPlugin } from "./plugin.mjs";

const browse = await readFile(new URL("./fixtures/browse.json", import.meta.url), "utf8");
const html = await readFile(new URL("./fixtures/search.html", import.meta.url), "utf8");

function setup(status = 200) {
    const calls = [];
    const api = {
        http: { async request({ url, method }) {
            calls.push([url, method]);
            return { status, body: url.includes("/search?") ? html : browse };
        } },
        html: { async select(request) {
            assert.equal(request.html, html);
            if (request.selector === "a[data-next]") return [{ link: "/search?page=2" }];
            assert.equal(request.selector, "a.media-card");
            return [
                { title: "Introdução & história", link: "/watch/lecture-01" },
                { title: "Os instrumentos", link: "/watch/lecture-02" },
                { title: "Trap", link: "https://not-this-source.example/fake" },
            ];
        } },
    };
    return { provider: createPlugin(api).sources.archive, calls };
}

test("plugin owns extraction and returns equivalent items across HTML and JSON", async () => {
    const { provider, calls } = setup();
    const search = await provider.search({ query: "música &page=99" });
    const category = await provider.browse({ categoryId: "history" });
    assert.deepEqual(search, category);
    assert.deepEqual(search.items.map(item => item.id), ["lecture-01", "lecture-02"]);
    assert.equal(search.nextCursor, "2");
    assert.deepEqual(calls[0], ["https://archive.example/search?q=m%C3%BAsica%20%26page%3D99&page=1", "GET"]);
});

test("invalid cursor is rejected before HTTP and server errors are not empty lists", async () => {
    const { provider, calls } = setup(412);
    await assert.rejects(provider.search({ query: "música", cursor: "https://other.example/" }), RangeError);
    assert.equal(calls.length, 0);
    await assert.rejects(provider.search({ query: "música" }), /HTTP 412/);
});
