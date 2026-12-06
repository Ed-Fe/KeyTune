// Reference plugin: the source owns its routing, parsing and result normalization.
// The host API is injected. There are no Node, filesystem, or browser imports.
const origin = "https://archive.example";
const maxPage = 100;

function results(rows, page) {
    return {
        items: rows.slice(0, 50).flatMap((row) => {
            if (!row || typeof row.link !== "string" || typeof row.title !== "string") return [];
            const id = /^\/watch\/(lecture-[a-z0-9-]{1,64})$/.exec(row.link)?.[1];
            const title = row.title.trim().slice(0, 300);
            return id && title ? [{ id, title, pageUrl: origin + row.link }] : [];
        }),
        nextCursor: Number.isInteger(page) && page >= 2 && page <= maxPage ? String(page) : null,
    };
}

function pageNumber(cursor) {
    if (cursor == null) return 1;
    if (typeof cursor !== "string" || !/^[1-9]\d{0,2}$/.test(cursor) || Number(cursor) > maxPage) {
        throw new RangeError("Invalid page cursor");
    }
    return Number(cursor);
}

export function createPlugin(api) {
    async function load(path) {
        const response = await api.http.request({ url: origin + path, method: "GET" });
        if (response.status !== 200) throw new Error(`Source unavailable (HTTP ${response.status})`);
        return response;
    }

    return {
        sources: {
            archive: {
                async search({ query, cursor = null }) {
                    const page = pageNumber(cursor);
                    if (typeof query !== "string" || !query.trim() || query.length > 200) {
                        throw new RangeError("Invalid search");
                    }
                    const response = await load(`/search?q=${encodeURIComponent(query.trim())}&page=${page}`);
                    const parsed = await api.html.select({
                        html: response.body,
                        selector: "a.media-card",
                        fields: { title: "text", link: "attr:href" },
                        limit: 50,
                    });
                    // The source decides its pagination; the app treats the cursor as opaque.
                    const next = await api.html.select({
                        html: response.body, selector: "a[data-next]", fields: { link: "attr:href" }, limit: 1,
                    });
                    return results(parsed, next.length ? page + 1 : null);
                },
                async browse({ categoryId, cursor = null }) {
                    const page = pageNumber(cursor);
                    if (typeof categoryId !== "string" || !/^[a-z0-9-]{1,40}$/.test(categoryId)) {
                        throw new RangeError("Unknown category");
                    }
                    const response = await load(`/category?id=${categoryId}&page=${page}`);
                    const value = JSON.parse(response.body);
                    if (!Array.isArray(value?.items)) throw new Error("Invalid source document");
                    return results(value.items.map(item => ({ title: item.title, link: item.url })), value.next ? page + 1 : null);
                },
            },
        },
    };
}
